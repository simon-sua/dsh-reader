window.__ModuleLoader__.load({
  id: '@simon-sua/dsh-reader',
  factory(require) {
    const React = require('react');
    const h = React.createElement;
    const { useState, useEffect, useRef, useMemo } = React;

    const decoder = new TextDecoder('utf-8');
    const SETTINGS_KEY = 'dsh-reader-settings-v1';
    const TURN_COOLDOWN_MS = 450;
    const QUICKLOOK_TAB_ID = '@simon-sua/dsh-reader/quicklook';
    const QUICKLOOK_TAB_KIND = 'dsh-reader-quicklook';
    const QUICKLOOK_TRIGGER_ID = 'reader-quicklook';
    const QUICKLOOK_TRIGGER_ORDER = 5;
    const QUICKLOOK_GUIDE_ENTRY_ID = 'reader-quicklook';
    const QUICKLOOK_GUIDE_ORDER = 60;

    /**
     * Toggle the Quick Look panel in the right Sidebar. The control lives in the
     * session header of every conversation. Opening reveals the docked,
     * non-kept-mounted page (only the active session holds it in memory);
     * clicking again while it is the expanded active tab closes just that tab.
     */
    function toggleQuickLook(sidebarRight) {
      if (!sidebarRight || typeof sidebarRight.openTab !== 'function') return false;
      const active = typeof sidebarRight.active === 'function' ? sidebarRight.active() : undefined;
      const expanded = typeof sidebarRight.isExpanded === 'function' ? sidebarRight.isExpanded() : false;
      if (active && active.kind === QUICKLOOK_TAB_KIND && expanded && typeof sidebarRight.close === 'function') {
        sidebarRight.close(active.id);
        return false;
      }
      sidebarRight.openTab(QUICKLOOK_TAB_KIND);
      return true;
    }

    /**
     * Boundary page-turn rule for continuous reading: pulling upward with the
     * wheel/trackpad while already at the top of a non-first chapter lands on
     * the previous chapter (positioned at its end). Only a bounded chapter cache
     * is kept, never the whole rendered book.
     */
    function shouldTurnPrevious(scrollTop, deltaY, chapterIdx) {
      return chapterIdx > 0 && deltaY < 0 && scrollTop <= 0.5;
    }

    /**
     * Decode a text file the way desktop readers do: honour UTF-8/UTF-16 BOMs,
     * recognise BOM-less UTF-16 by its zero-byte pattern, prefer strict UTF-8,
     * and fall back to GB18030 for legacy GBK/GB2312 Chinese text instead of
     * silently producing Unicode replacement characters.
     */
    function decodeTextBytes(input) {
      const bytes = input instanceof Uint8Array ? input : new Uint8Array(input || 0);
      if (!bytes.length) return '';
      if (bytes.length >= 3 && bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf) {
        return new TextDecoder('utf-8').decode(bytes.subarray(3));
      }
      if (bytes.length >= 2 && bytes[0] === 0xff && bytes[1] === 0xfe) {
        try {
          return new TextDecoder('utf-16le').decode(bytes.subarray(2));
        } catch (e) {
          /* fall through to other encodings */
        }
      }
      if (bytes.length >= 2 && bytes[0] === 0xfe && bytes[1] === 0xff) {
        try {
          return new TextDecoder('utf-16be').decode(bytes.subarray(2));
        } catch (e) {
          /* fall through to other encodings */
        }
      }
      if (bytes.length >= 4 && bytes.length % 2 === 0) {
        // BOM-less UTF-16 ASCII/Latin text has a zero high byte in every code unit.
        const sample = Math.min(bytes.length, 4096);
        let evenZero = 0;
        let oddZero = 0;
        for (let i = 0; i + 1 < sample; i += 2) {
          if (bytes[i] === 0) evenZero++;
          if (bytes[i + 1] === 0) oddZero++;
        }
        const pairs = sample / 2;
        try {
          if (oddZero > pairs * 0.3 && evenZero < pairs * 0.05) return new TextDecoder('utf-16le').decode(bytes);
          if (evenZero > pairs * 0.3 && oddZero < pairs * 0.05) return new TextDecoder('utf-16be').decode(bytes);
        } catch (e) {
          /* keep trying */
        }
      }
      try {
        return new TextDecoder('utf-8', { fatal: true }).decode(bytes).replace(/^\ufeff/, '');
      } catch (e) {
        /* not UTF-8: legacy Chinese encodings below */
      }
      try {
        const text = new TextDecoder('gb18030').decode(bytes);
        if (text) return text.replace(/^\ufeff/, '');
      } catch (e) {
        /* TextDecoder in this runtime lacks the legacy Chinese encoding */
      }
      return decoder.decode(bytes);
    }

    /* ---------------------------------- ZIP ---------------------------------- */

    function rd16(b, o) {
      return b[o] | (b[o + 1] << 8);
    }

    function rd32(b, o) {
      return (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16) | (b[o + 3] << 24)) >>> 0;
    }

    function Huff(lengths) {
      const counts = new Array(16).fill(0);
      for (let i = 0; i < lengths.length; i++) counts[lengths[i]]++;
      counts[0] = 0;
      const offs = new Array(16).fill(0);
      for (let i = 1; i < 16; i++) offs[i] = offs[i - 1] + counts[i - 1];
      const symbols = new Array(lengths.length).fill(0);
      for (let i = 0; i < lengths.length; i++) {
        const l = lengths[i];
        if (l) symbols[offs[l]++] = i;
      }
      this.counts = counts;
      this.symbols = symbols;
    }

    Huff.prototype.decode = function (bits) {
      let code = 0;
      let first = 0;
      let index = 0;
      for (let len = 1; len < 16; len++) {
        code |= bits(1);
        const count = this.counts[len];
        if (code - first < count) return this.symbols[index + (code - first)];
        index += count;
        first = (first + count) << 1;
        code <<= 1;
      }
      throw new Error('非法的 Huffman 编码');
    };

    const LEN_BASE = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    const LEN_EXTRA = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
    const DIST_BASE = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
    const DIST_EXTRA = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

    function inflateRaw(input) {
      const out = [];
      let pos = 0;
      let bitbuf = 0;
      let bitcnt = 0;

      function bits(n) {
        while (bitcnt < n) {
          if (pos >= input.length) throw new Error('deflate 数据意外结束');
          bitbuf |= input[pos++] << bitcnt;
          bitcnt += 8;
        }
        const v = bitbuf & ((1 << n) - 1);
        bitbuf >>>= n;
        bitcnt -= n;
        return v;
      }

      function align() {
        bitbuf = 0;
        bitcnt = 0;
      }

      function fixedTables() {
        const lit = new Array(288);
        for (let i = 0; i < 288; i++) lit[i] = i < 144 ? 8 : i < 256 ? 9 : i < 280 ? 7 : 8;
        const dist = new Array(32).fill(5);
        return [new Huff(lit), new Huff(dist)];
      }

      function dynamicTables() {
        const hlit = bits(5) + 257;
        const hdist = bits(5) + 1;
        const hclen = bits(4) + 4;
        const order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
        const cl = new Array(19).fill(0);
        for (let i = 0; i < hclen; i++) cl[order[i]] = bits(3);
        const codeHuff = new Huff(cl);
        const lengths = [];
        while (lengths.length < hlit + hdist) {
          const sym = codeHuff.decode(bits);
          if (sym < 16) lengths.push(sym);
          else if (sym === 16) {
            if (!lengths.length) throw new Error('码长重复缺少前值');
            const prev = lengths[lengths.length - 1];
            const rep = 3 + bits(2);
            for (let i = 0; i < rep; i++) lengths.push(prev);
          } else if (sym === 17) {
            const rep = 3 + bits(3);
            for (let i = 0; i < rep; i++) lengths.push(0);
          } else {
            const rep = 11 + bits(7);
            for (let i = 0; i < rep; i++) lengths.push(0);
          }
        }
        lengths.length = hlit + hdist;
        return [new Huff(lengths.slice(0, hlit)), new Huff(lengths.slice(hlit))];
      }

      function codes(lit, dist) {
        for (;;) {
          const sym = lit.decode(bits);
          if (sym < 256) {
            out.push(sym);
            continue;
          }
          if (sym === 256) return;
          const li = sym - 257;
          const len = LEN_BASE[li] + bits(LEN_EXTRA[li]);
          const dsym = dist.decode(bits);
          const d = DIST_BASE[dsym] + bits(DIST_EXTRA[dsym]);
          const start = out.length - d;
          if (start < 0) throw new Error('deflate 距离越界');
          for (let i = 0; i < len; i++) out.push(out[start + i]);
        }
      }

      for (;;) {
        const last = bits(1);
        const btype = bits(2);
        if (btype === 0) {
          align();
          const len = input[pos] | (input[pos + 1] << 8);
          const nlen = input[pos + 2] | (input[pos + 3] << 8);
          pos += 4;
          if ((len ^ 0xffff) !== nlen) throw new Error('deflate 存储块校验失败');
          for (let i = 0; i < len; i++) out.push(input[pos++]);
        } else if (btype === 1) {
          const t = fixedTables();
          codes(t[0], t[1]);
        } else if (btype === 2) {
          const t = dynamicTables();
          codes(t[0], t[1]);
        } else {
          throw new Error('非法的 deflate 块类型');
        }
        if (last) break;
      }
      return new Uint8Array(out);
    }

    function unzip(buffer) {
      const b = new Uint8Array(buffer);
      let eocd = -1;
      const limit = Math.max(0, b.length - 66000);
      for (let i = b.length - 22; i >= limit; i--) {
        if (rd32(b, i) === 0x06054b50) {
          eocd = i;
          break;
        }
      }
      if (eocd < 0) throw new Error('不是有效的 EPUB / ZIP 文件');
      const count = rd16(b, eocd + 10);
      const cdSize = rd32(b, eocd + 12);
      let cdOff = rd32(b, eocd + 16);
      if (cdOff + cdSize > eocd) cdOff = eocd - cdSize;
      const files = new Map();
      let p = cdOff;
      for (let k = 0; k < count; k++) {
        if (p + 46 > b.length || rd32(b, p) !== 0x02014b50) break;
        const method = rd16(b, p + 10);
        const csize = rd32(b, p + 20);
        const nlen = rd16(b, p + 28);
        const elen = rd16(b, p + 30);
        const clen = rd16(b, p + 32);
        const lho = rd32(b, p + 42);
        const name = decoder.decode(b.subarray(p + 46, p + 46 + nlen)).replace(/\\/g, '/');
        try {
          const lnlen = rd16(b, lho + 26);
          const lelen = rd16(b, lho + 28);
          const dataStart = lho + 30 + lnlen + lelen;
          const raw = b.subarray(dataStart, dataStart + csize);
          files.set(name, { method, raw: raw.slice(), data: null });
        } catch (e) {
          files.set(name, null);
        }
        p += 46 + nlen + elen + clen;
      }
      return files;
    }

    /* ---------------------------------- OPF ---------------------------------- */

    function xmlDoc(bytes) {
      return new DOMParser().parseFromString(decodeTextBytes(bytes), 'application/xml');
    }

    function tags(doc, name) {
      try {
        const withNs = doc.getElementsByTagNameNS('*', name);
        if (withNs && withNs.length) return Array.from(withNs);
      } catch (e) {
        /* ignore */
      }
      return Array.from(doc.getElementsByTagName(name));
    }

    function dirOf(path) {
      const i = path.lastIndexOf('/');
      return i < 0 ? '' : path.slice(0, i);
    }

    function joinPath(base, rel) {
      const clean = String(rel || '').split('#')[0].replace(/\\/g, '/');
      const parts = [];
      if (!clean.startsWith('/') && base) parts.push(...base.split('/').filter((s) => s && s !== '.'));
      for (const seg of clean.split('/')) {
        if (!seg || seg === '.') continue;
        if (seg === '..') parts.pop();
        else parts.push(seg);
      }
      return parts.join('/');
    }

    function findEntry(files, path) {
      if (files.has(path)) return files.get(path);
      const lower = path.toLowerCase();
      for (const key of files.keys()) {
        if (key.toLowerCase() === lower) return files.get(key);
      }
      return undefined;
    }

    // Entries are inflated on demand so opening a book does not decompress every image.
    function readFile(files, path) {
      const entry = findEntry(files, path);
      if (!entry) return undefined;
      if (entry.data == null) {
        entry.data = entry.method === 0 ? entry.raw : inflateRaw(entry.raw);
      }
      return entry.data;
    }

    function openEpub(buffer) {
      const files = unzip(buffer);
      const containerBytes = readFile(files, 'META-INF/container.xml');
      if (!containerBytes) throw new Error('缺少 META-INF/container.xml，无法读取 EPUB');
      const container = xmlDoc(containerBytes);
      const rootfile = tags(container, 'rootfile')[0];
      const opfPath = rootfile && rootfile.getAttribute('full-path');
      if (!opfPath) throw new Error('container.xml 里没有 OPF 路径');
      const opfBytes = readFile(files, opfPath);
      if (!opfBytes) throw new Error('找不到 OPF 文件: ' + opfPath);
      const opf = xmlDoc(opfBytes);
      const opfDir = dirOf(opfPath);

      const titleEl = tags(opf, 'title')[0];
      const title = titleEl ? titleEl.textContent.trim() : '未命名书籍';

      const manifest = new Map();
      for (const item of tags(opf, 'item')) {
        const id = item.getAttribute('id');
        const href = item.getAttribute('href');
        if (!id || !href) continue;
        manifest.set(id, {
          href: joinPath(opfDir, href),
          mediaType: item.getAttribute('media-type') || '',
          properties: item.getAttribute('properties') || '',
        });
      }

      const chapters = [];
      for (const ref of tags(opf, 'itemref')) {
        const idref = ref.getAttribute('idref');
        const item = manifest.get(idref);
        if (!item) continue;
        chapters.push({ href: item.href, title: '' });
      }
      if (!chapters.length) throw new Error('EPUB 没有可阅读的章节（spine 为空）');

      function fillFromNcx(ncxPath) {
        const bytes = readFile(files, ncxPath);
        if (!bytes) return false;
        const doc = xmlDoc(bytes);
        const base = dirOf(ncxPath);
        let seen = false;
        for (const np of tags(doc, 'navPoint')) {
          const label = tags(np, 'text')[0];
          const content = tags(np, 'content')[0];
          if (!label || !content) continue;
          const src = content.getAttribute('src');
          if (!src) continue;
          const full = joinPath(base, src);
          const idx = chapters.findIndex((c) => c.href === full);
          seen = true;
          if (idx >= 0 && !chapters[idx].title) chapters[idx].title = label.textContent.trim();
        }
        return seen;
      }

      function fillFromNav(navPath) {
        const bytes = readFile(files, navPath);
        if (!bytes) return false;
        const doc = xmlDoc(bytes);
        const base = dirOf(navPath);
        let seen = false;
        for (const a of tags(doc, 'a')) {
          const href = a.getAttribute('href');
          if (!href) continue;
          const full = joinPath(base, href);
          const idx = chapters.findIndex((c) => c.href === full);
          seen = true;
          if (idx >= 0 && !chapters[idx].title) chapters[idx].title = a.textContent.trim();
        }
        return seen;
      }

      let tocDone = false;
      for (const item of manifest.values()) {
        if (item.mediaType === 'application/x-dtbncx+xml' || /\.ncx$/i.test(item.href)) {
          try {
            if (fillFromNcx(item.href)) {
              tocDone = true;
              break;
            }
          } catch (e) {
            /* unreadable NCX: try the EPUB3 nav document next */
          }
        }
      }
      if (!tocDone) {
        for (const item of manifest.values()) {
          if (item.properties.split(/\s+/).includes('nav')) {
            try {
              if (fillFromNav(item.href)) {
                tocDone = true;
                break;
              }
            } catch (e) {
              /* continue with fallback titles */
            }
          }
        }
      }

      chapters.forEach((c, i) => {
        if (!c.title || !c.title.trim()) c.title = '第 ' + (i + 1) + ' 节';
      });

      return { title, chapters, files };
    }

    const BLOCK_TAGS = new Set(['P', 'DIV', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'LI', 'BLOCKQUOTE', 'PRE', 'TD', 'SECTION', 'ARTICLE', 'DT', 'DD']);

    function chapterText(files, href) {
      const bytes = readFile(files, href);
      if (!bytes) throw new Error('找不到章节正文: ' + href);
      const doc = new DOMParser().parseFromString(decodeTextBytes(bytes), 'text/html');
      doc.querySelectorAll('script,style,noscript,head').forEach((n) => n.remove());
      const body = doc.body;
      if (!body) return { heading: '', body: '' };
      let heading = '';
      const headEl = body.querySelector('h1,h2,h3');
      if (headEl) heading = (headEl.textContent || '').replace(/\s+/g, ' ').trim();
      const blocks = [];
      const candidates = body.querySelectorAll('p,h1,h2,h3,h4,h5,h6,li,blockquote,pre,div,td,dd,dt');
      for (const el of candidates) {
        let nestedBlock = false;
        for (const child of el.children) {
          if (BLOCK_TAGS.has(child.tagName)) {
            nestedBlock = true;
            break;
          }
        }
        if (nestedBlock) continue;
        // Keep explicit <br>: collapse only spaces/tabs inside a line.
        const clone = el.cloneNode(true);
        clone.querySelectorAll('br').forEach((br) => br.replaceWith('\n'));
        const text = (clone.textContent || '')
          .replace(/[ \t\u00a0]+/g, ' ')
          .replace(/\n{3,}/g, '\n\n')
          .trim();
        if (text) blocks.push(text);
      }
      if (!blocks.length) {
        const raw = (body.textContent || '').split(/\n+/);
        for (const line of raw) {
          const t = line.replace(/\s+/g, ' ').trim();
          if (t) blocks.push(t);
        }
      }
      const bodyText = blocks.join('\n\n');
      const headingKey = heading.replace(/\s+/g, ' ').trim();
      const trimmed = bodyText.startsWith(headingKey) ? bodyText.slice(headingKey.length).trim() : bodyText;
      return { heading, body: trimmed };
    }

    /* ----------------------------- other formats ----------------------------- */

    function baseName(name) {
      const clean = name || '';
      const i = clean.lastIndexOf('.');
      return i > 0 ? clean.slice(0, i) : clean;
    }

    function detectKind(name) {
      const ext = (name || '').toLowerCase().split('.').pop();
      if (ext === 'epub') return 'epub';
      if (ext === 'docx') return 'docx';
      if (ext === 'pdf') return 'pdf';
      if (ext === 'txt') return 'txt';
      if (ext === 'md' || ext === 'markdown') return 'md';
      if (ext === 'doc') return 'doc';
      return 'txt';
    }

    // A heading is a short standalone line. Sentence punctuation excludes ordinary
    // prose such as "第二章的正文，用于……" that merely starts with a chapter marker.
    const CHAPTER_LINE = /^[ \t]*((第[0-9零一二三四五六七八九十百千两]+[章节回卷篇部][^\n。！？；，、.!?;,]{0,40})|((Chapter|CHAPTER)[ \t]+\d+[^\n。！？；，、.!?;,]{0,40}))[ \t]*$/;

    /** Split mapped text into chapters; returns [{heading,start,end}] slices. */
    function plainParts(text, kind) {
      const parts = [];
      const lines = [];
      let offset = 0;
      for (const line of text.split('\n')) {
        lines.push({ text: line, start: offset });
        offset += line.length + 1;
      }
      const total = text.length;

      function flush(startIdx, endIdx, heading) {
        const bodyIdx = heading ? Math.min(startIdx + 1, endIdx) : startIdx;
        let start = bodyIdx < lines.length ? lines[bodyIdx].start : total;
        let end = endIdx < lines.length ? lines[endIdx].start : total;
        if (end <= start) return;
        parts.push({ heading: (heading || '').trim(), start, end });
      }

      if (kind === 'md') {
        const heads = [];
        lines.forEach((line, i) => {
          const m = /^(#{1,6})[ \t]+(.+?)[ \t]*$/.exec(line.text);
          if (m) heads.push({ idx: i, title: m[2].trim() });
        });
        if (heads.length >= 2) {
          if (heads[0].idx > 0) flush(0, heads[0].idx, '前言');
          heads.forEach((h, k) => {
            flush(h.idx, k + 1 < heads.length ? heads[k + 1].idx : lines.length, h.title);
          });
          return parts;
        }
      }

      const chapterHeads = [];
      lines.forEach((line, i) => {
        if (CHAPTER_LINE.test(line.text)) chapterHeads.push({ idx: i, title: line.text.trim() });
      });
      if (chapterHeads.length >= 2) {
        chapterHeads.forEach((h, k) => {
          flush(h.idx, k + 1 < chapterHeads.length ? chapterHeads[k + 1].idx : lines.length, h.title);
        });
        return parts;
      }

      // No headings: split at paragraph boundaries into readable chunks.
      const MAX = 7000;
      let chunkStartIdx = 0;
      for (let i = 0; i < lines.length; i++) {
        const len = lines[i].start + lines[i].text.length - lines[chunkStartIdx].start;
        if (len > MAX) {
          flush(chunkStartIdx, i, '');
          chunkStartIdx = i;
        }
      }
      flush(chunkStartIdx, lines.length, '');
      parts.forEach((p, i) => {
        if (!p.heading) p.heading = '第 ' + (i + 1) + ' 节';
      });
      return parts;
    }

    function docxParts(buffer) {
      const files = unzip(buffer);
      const xmlBytes = readFile(files, 'word/document.xml');
      if (!xmlBytes) throw new Error('不是有效的 .docx 文件（缺少 word/document.xml）');
      const doc = new DOMParser().parseFromString(decodeTextBytes(xmlBytes), 'application/xml');
      const paras = [];
      let all = doc.getElementsByTagNameNS('*', 'p');
      if (!all || !all.length) all = doc.getElementsByTagName('w:p');
      for (const p of all) {
        let text = '';
        const els = p.getElementsByTagName('*');
        for (const el of els) {
          const ln = (el.localName || el.tagName || '').toLowerCase();
          if (ln === 't') text += el.textContent || '';
          else if (ln === 'tab') text += '\t';
          else if (ln === 'br' || ln === 'cr') text += '\n';
        }
        const clean = text.replace(/[ \t]+/g, ' ').replace(/\s*\n\s*/g, '\n').replace(/^\n+|\n+$/g, '');
        let style = '';
        const styleEl = p.getElementsByTagNameNS('*', 'pStyle')[0];
        if (styleEl) style = styleEl.getAttribute('w:val') || styleEl.getAttribute('val') || '';
        // Keep paragraph indentation so the document reads like the original page.
        let indent = '';
        const indEl = p.getElementsByTagNameNS('*', 'ind')[0];
        if (indEl) {
          const get = (name) =>
            parseInt(indEl.getAttribute('w:' + name) || indEl.getAttribute(name) || '0', 10) || 0;
          const firstRaw = get('firstLineChars');
          const firstTwips = get('firstLine');
          const leftRaw = get('leftChars');
          const leftTwips = get('left');
          const first = firstRaw ? Math.round(firstRaw / 100) : Math.round(firstTwips / 240);
          const left = leftRaw ? Math.round(leftRaw / 100) : Math.round(leftTwips / 240);
          const leftChars = Math.max(0, Math.min(12, left));
          const firstChars = Math.max(0, Math.min(12, first));
          indent = '\u3000'.repeat(leftChars + firstChars);
        }
        paras.push({ text: clean, style, indent, blank: !clean });
      }
      if (!paras.some((p) => p.text)) throw new Error('这个 .docx 没有可提取的正文');

      const parts = [];
      const headingStyle = paras.some((p) => /^Heading/i.test(p.style));
      let current = null;
      const pushCurrent = () => {
        if (current && current.lines.some((line) => line.trim())) {
          parts.push({ heading: current.heading, body: current.lines.join('\n\n') });
        }
      };
      for (const p of paras) {
        if (p.blank) {
          // Blank paragraphs are the document's own spacing; keep at most one in a row.
          if (current && current.lines.length && current.lines[current.lines.length - 1] !== '') {
            current.lines.push('');
          }
          continue;
        }
        const isHeading = headingStyle ? /^Heading/i.test(p.style) : CHAPTER_LINE.test(p.text);
        if (isHeading) {
          pushCurrent();
          current = { heading: p.text, lines: [] };
        } else {
          if (!current) current = { heading: '', lines: [] };
          current.lines.push(p.indent + p.text);
        }
      }
      pushCurrent();
      if (parts.length < 2) {
        parts.length = 0;
        const MAX = 7000;
        let buf = [];
        let size = 0;
        for (const p of paras) {
          const line = p.blank ? '' : p.indent + p.text;
          buf.push(line);
          size += line.length + 2;
          if (size > MAX) {
            parts.push({ heading: '第 ' + (parts.length + 1) + ' 节', body: buf.join('\n\n') });
            buf = [];
            size = 0;
          }
        }
        if (buf.length) parts.push({ heading: '第 ' + (parts.length + 1) + ' 节', body: buf.join('\n\n') });
      } else {
        parts.forEach((p, i) => {
          if (!p.heading) p.heading = '第 ' + (i + 1) + ' 节';
        });
      }
      return parts;
    }

    /**
     * Best-effort Word 97-2003 (.doc) text recovery: Word stores body text as
     * UTF-16LE runs inside the OLE container, so extract readable runs without
     * implementing the whole compound-file + piece-table stack.
     */
    function legacyDocExtract(buffer) {
      const bytes = new Uint8Array(buffer);
      if (!(bytes[0] === 0xd0 && bytes[1] === 0xcf && bytes[2] === 0x11 && bytes[3] === 0xe0)) {
        throw new Error('不是有效的 Word 97-2003 .doc 文件');
      }
      const paragraphs = [];
      let current = '';
      const flush = () => {
        const clean = current
          .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, ' ')
          .replace(/\t/g, '\u3000')
          .replace(/[ ]{2,}/g, ' ')
          .replace(/\s+$/g, '');
        if (clean.replace(/\s/g, '').length >= 2) paragraphs.push(clean);
        current = '';
      };
      const readable = (code) =>
        code === 9 ||
        code === 32 ||
        (code >= 33 && code < 127) ||
        (code >= 0x3000 && code <= 0x303f) ||
        (code >= 0x4900 && code <= 0x9fff) ||
        (code >= 0xff00 && code <= 0xffef);
      for (let i = 0; i + 1 < bytes.length; i += 2) {
        const code = bytes[i] | (bytes[i + 1] << 8);
        if (code === 13 || code === 7) {
          // Paragraph mark / table cell mark: a real break in the document flow.
          flush();
        } else if (code === 10) {
          current += ' ';
        } else if (readable(code)) {
          current += String.fromCharCode(code);
        } else if (current.length >= 8) {
          flush();
        } else {
          current = '';
        }
      }
      flush();
      const seen = new Set();
      const blocks = [];
      for (const para of paragraphs) {
        const key = para.trim();
        if (seen.has(key)) continue;
        seen.add(key);
        blocks.push(para);
      }
      const text = blocks.join('\n\n');
      if (text.replace(/\s/g, '').length < 40) {
        throw new Error('这个 .doc 无法提取正文（可能是加密或特殊格式），请用 Word 另存为 .docx 后再打开');
      }
      return text;
    }

    /** Best-effort PDF text extraction (FlateDecode + ToUnicode CMaps). */
    function binaryString(bytes) {
      let out = '';
      const CHUNK = 8192;
      for (let i = 0; i < bytes.length; i += CHUNK) {
        out += String.fromCharCode.apply(null, bytes.subarray(i, i + CHUNK));
      }
      return out;
    }

    function hexToUtf16BE(hex) {
      let s = '';
      for (let i = 0; i + 3 < hex.length; i += 4) {
        s += String.fromCharCode(parseInt(hex.slice(i, i + 4), 16));
      }
      return s;
    }

    function hexPad(value, digits) {
      let s = value.toString(16);
      while (s.length < digits) s = '0' + s;
      return s;
    }

    function parseCMap(bytes) {
      const s = binaryString(bytes);
      const map = new Map();
      let twoByte = false;
      for (const block of s.match(/beginbfchar([\s\S]*?)endbfchar/g) || []) {
        const re = /<([0-9a-fA-F]+)>\s*<([0-9a-fA-F]+)>/g;
        let m;
        while ((m = re.exec(block))) {
          map.set(m[1].toLowerCase(), hexToUtf16BE(m[2]));
          if (m[1].length >= 4) twoByte = true;
        }
      }
      for (const block of s.match(/beginbfrange([\s\S]*?)endbfrange/g) || []) {
        const re = /<([0-9a-fA-F]+)>\s*<([0-9a-fA-F]+)>\s*(?:<([0-9a-fA-F]+)>|\[([\s\S]*?)\])/g;
        let m;
        while ((m = re.exec(block))) {
          const lo = parseInt(m[1], 16);
          const hi = parseInt(m[2], 16);
          const digits = m[1].length;
          if (m[3]) {
            const base = parseInt(m[3], 16);
            for (let c = lo; c <= hi && c - lo < 4096; c++) {
              map.set(hexPad(c, digits).toLowerCase(), String.fromCharCode(base + (c - lo)));
              if (digits >= 4) twoByte = true;
            }
          } else if (m[4]) {
            const items = (m[4].match(/<([0-9a-fA-F]+)>/g) || []).map((h) => h.replace(/[<>]/g, ''));
            for (let k = 0; k <= hi - lo && k < items.length; k++) {
              map.set(hexPad(lo + k, digits).toLowerCase(), hexToUtf16BE(items[k]));
              if (digits >= 4) twoByte = true;
            }
          }
        }
      }
      return { map, twoByte };
    }

    function decodePdfBytes(bytes, cmap) {
      if (!cmap) {
        let s = '';
        for (let i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
        return s;
      }
      let out = '';
      const step = cmap.twoByte ? 2 : 1;
      for (let i = 0; i < bytes.length; i += step) {
        let key = '';
        for (let k = 0; k < step && i + k < bytes.length; k++) key += hexPad(bytes[i + k], 2);
        const hit = cmap.map.get(key.toLowerCase());
        if (hit !== undefined) out += hit;
        else if (step === 1) out += String.fromCharCode(bytes[i]);
      }
      return out;
    }

    function readPdfParen(s, start) {
      const bytes = [];
      let depth = 1;
      let i = start + 1;
      const n = s.length;
      while (i < n && depth > 0) {
        const ch = s[i];
        if (ch === '\\') {
          const nx = s[i + 1];
          const esc = { n: '\n', r: '\r', t: '\t', b: '\b', f: '\f', '(': '(', ')': ')', '\\': '\\' };
          if (esc[nx] !== undefined) {
            bytes.push(esc[nx].charCodeAt(0));
            i += 2;
            continue;
          }
          if (/[0-7]/.test(nx || '')) {
            let oct = '';
            let j = i + 1;
            while (j < n && oct.length < 3 && /[0-7]/.test(s[j])) oct += s[j++];
            bytes.push(parseInt(oct, 8) & 0xff);
            i = j;
            continue;
          }
          i += 2;
          continue;
        }
        if (ch === '(') depth++;
        if (ch === '(') {
          bytes.push(40);
          i++;
          continue;
        }
        if (ch === ')') {
          depth--;
          if (depth === 0) break;
          bytes.push(41);
          i++;
          continue;
        }
        bytes.push(ch.charCodeAt(0) & 0xff);
        i++;
      }
      return { bytes: Uint8Array.from(bytes), next: i + 1 };
    }

    function pdfContentText(bytes, fonts) {
      const s = binaryString(bytes);
      const out = [];
      let font = null;
      let pendingName = '';
      let lastY = null;
      let nums = [];
      let i = 0;
      const n = s.length;
      const lastNums = (count) => nums.slice(Math.max(0, nums.length - count));
      const clearNums = () => {
        nums = [];
      };
      const moveTo = (y) => {
        if (typeof y !== 'number' || isNaN(y)) return;
        // PDF text is often positioned glyph by glyph horizontally; only a vertical
        // jump means a new line, otherwise Chinese text would break after every character.
        if (lastY !== null && Math.abs(y - lastY) > 2) out.push('\n');
        lastY = y;
      };
      while (i < n) {
        const ch = s[i];
        if (ch === '(') {
          const r = readPdfParen(s, i);
          out.push(decodePdfBytes(r.bytes, font));
          i = r.next;
          continue;
        }
        if (ch === '<' && s[i + 1] !== '<') {
          const e = s.indexOf('>', i);
          if (e < 0) break;
          const hex = s.slice(i + 1, e).replace(/[^0-9a-fA-F]/g, '');
          const bytes2 = new Uint8Array(Math.floor(hex.length / 2));
          for (let k = 0; k < bytes2.length; k++) bytes2[k] = parseInt(hex.slice(k * 2, k * 2 + 2), 16);
          out.push(decodePdfBytes(bytes2, font));
          i = e + 1;
          continue;
        }
        if (ch === '/') {
          let j = i + 1;
          while (j < n && !/[\s/[\]()<>]/.test(s[j])) j++;
          pendingName = s.slice(i + 1, j);
          i = j;
          continue;
        }
        if (/[-0-9.]/.test(ch)) {
          let j = i + 1;
          while (j < n && /[-0-9.]/.test(s[j])) j++;
          const value = parseFloat(s.slice(i, j));
          if (!isNaN(value)) {
            nums.push(value);
            if (nums.length > 16) nums.shift();
          }
          i = j;
          continue;
        }
        if (ch === 'T' && s[i + 1] === 'm') {
          const v = lastNums(6);
          if (v.length >= 6) moveTo(v[5]);
          clearNums();
          i += 2;
          continue;
        }
        if (ch === 'T' && s[i + 1] === 'd') {
          const v = lastNums(2);
          if (v.length >= 2) moveTo((lastY === null ? 0 : lastY) + v[1]);
          clearNums();
          i += 2;
          continue;
        }
        if (ch === 'T' && s[i + 1] === 'D') {
          const v = lastNums(2);
          if (v.length >= 2) moveTo((lastY === null ? 0 : lastY) + v[1]);
          clearNums();
          i += 2;
          continue;
        }
        if (ch === 'T' && s[i + 1] === '*') {
          out.push('\n');
          lastY = null;
          clearNums();
          i += 2;
          continue;
        }
        if (ch === 'T' && s[i + 1] === 'f') {
          font = fonts.get(pendingName) || null;
          clearNums();
          i += 2;
          continue;
        }
        if (ch === 'T' && (s[i + 1] === 'j' || s[i + 1] === 'J')) {
          clearNums();
          i += 2;
          continue;
        }
        if (ch === "'" || ch === '"') {
          out.push('\n');
          lastY = null;
          clearNums();
          i++;
          continue;
        }
        if (ch === 'B' && s[i + 1] === 'T') {
          lastY = null;
          clearNums();
          i += 2;
          continue;
        }
        if (ch === 'E' && s[i + 1] === 'T') {
          out.push('\n');
          lastY = null;
          clearNums();
          i += 2;
          continue;
        }
        if (/[A-Za-z]/.test(ch)) {
          let j = i + 1;
          while (j < n && /[A-Za-z*'"]/.test(s[j])) j++;
          clearNums();
          i = j;
          continue;
        }
        i++;
      }
      const rawLines = out
        .join('')
        .replace(/[ \t]+/g, ' ')
        .replace(/[^\S\n]+$/gm, '')
        .split('\n')
        .map((line) => line.trim());
      // Glyph-by-glyph positioning can split one label across lines; join tiny fragments.
      const mergedLines = [];
      for (const line of rawLines) {
        const prev = mergedLines.length ? mergedLines[mergedLines.length - 1] : '';
        if (prev && (line.length <= 2 || prev.length <= 2) && (prev + line).length <= 12) {
          mergedLines[mergedLines.length - 1] = prev + line;
        } else {
          mergedLines.push(line);
        }
      }
      return mergedLines.filter((line) => line.length > 0).join('\n').trim();
    }

    function isWsByte(b) {
      return b === 0 || b === 9 || b === 10 || b === 12 || b === 13 || b === 32;
    }

    function isDigitByte(b) {
      return b >= 48 && b <= 57;
    }

    function findSeq(bytes, seq, from, limit) {
      const end = Math.min(limit, bytes.length);
      let i = from;
      while (i < end) {
        i = bytes.indexOf(seq[0], i);
        if (i < 0 || i >= end) return -1;
        let hit = true;
        for (let k = 1; k < seq.length; k++) {
          if (i + k >= end || bytes[i + k] !== seq[k]) {
            hit = false;
            break;
          }
        }
        if (hit) return i;
        i++;
      }
      return -1;
    }

    function bytesToLatin(bytes, start, end) {
      let out = '';
      const CHUNK = 8192;
      for (let i = start; i < end; i += CHUNK) {
        out += String.fromCharCode.apply(null, bytes.subarray(i, Math.min(end, i + CHUNK)));
      }
      return out;
    }

    const SEQ_END_OBJ = [101, 110, 100, 111, 98, 106];
    const SEQ_STREAM = [115, 116, 114, 101, 97, 109];
    const SEQ_END_STREAM = [101, 110, 100, 115, 116, 114, 101, 97, 109];
    const SEQ_ENCRYPT = [47, 69, 110, 99, 114, 121, 112, 116];

    function pdfParts(buffer) {
      const bytes = new Uint8Array(buffer);
      if (findSeq(bytes, SEQ_ENCRYPT, 0, bytes.length) >= 0) {
        throw new Error('这个 PDF 已加密，暂不支持阅读');
      }
      // Index objects by scanning raw bytes; we never build one giant string for the file,
      // so a 100MB scanned PDF does not double its memory before anything is shown.
      const objs = new Map();
      let pos = 0;
      const total = bytes.length;
      while (pos < total) {
        let idx = bytes.indexOf(111, pos); // 'o' of "obj"
        if (idx < 0) break;
        if (idx + 2 < total && bytes[idx + 1] === 98 && bytes[idx + 2] === 106) {
          let j = idx - 1;
          while (j >= 0 && isWsByte(bytes[j])) j--;
          while (j >= 0 && isDigitByte(bytes[j])) j--;
          while (j >= 0 && isWsByte(bytes[j])) j--;
          const numEnd = j + 1;
          while (j >= 0 && isDigitByte(bytes[j])) j--;
          const numStart = j + 1;
          const bodyStart = idx + 3;
          const endObj = findSeq(bytes, SEQ_END_OBJ, bodyStart, total);
          if (numStart < numEnd && endObj > bodyStart) {
            const objNum = parseInt(bytesToLatin(bytes, numStart, numEnd), 10);
            if (!isNaN(objNum) && !objs.has(objNum)) {
              const streamPos = findSeq(bytes, SEQ_STREAM, bodyStart, endObj);
              const dictEnd = streamPos >= 0 ? streamPos : endObj;
              const dict = bytesToLatin(bytes, bodyStart, dictEnd);
              let stream = null;
              if (streamPos >= 0) {
                let ds = streamPos + SEQ_STREAM.length;
                if (bytes[ds] === 13) ds++;
                if (bytes[ds] === 10) ds++;
                const endStream = findSeq(bytes, SEQ_END_STREAM, ds, endObj);
                if (endStream > ds) stream = bytes.subarray(ds, endStream);
              }
              objs.set(objNum, { num: objNum, dict, stream, dec: undefined });
            }
            pos = endObj + SEQ_END_OBJ.length;
            continue;
          }
        }
        pos = idx + 1;
      }
      if (!objs.size) throw new Error('无法解析这个 PDF 的结构');

      function decodeObj(o) {
        if (!o || !o.stream) return null;
        if (o.dec !== undefined) return o.dec;
        let data = o.stream;
        if (/\/FlateDecode/.test(o.dict)) {
          try {
            let payload = data;
            if (payload.length > 2) {
              const cmf = payload[0];
              const flg = payload[1];
              if ((cmf & 0x0f) === 8 && ((cmf << 8) | flg) % 31 === 0) {
                payload = payload.subarray(2 + (flg & 0x20 ? 4 : 0));
              }
            }
            data = inflateRaw(payload);
          } catch (e) {
            o.err = e && e.message;
            data = null;
          }
        }
        o.dec = data;
        return data;
      }

      // Expand object streams (page/font dictionaries are often stored compressed).
      for (const o of [...objs.values()]) {
        if (!/\/Type\s*\/ObjStm/.test(o.dict)) continue;
        const data = decodeObj(o);
        if (!data) continue;
        const s = binaryString(data);
        const n = parseInt((s.match(/\/N\s+(\d+)/) || [])[1], 10);
        const first = parseInt((s.match(/\/First\s+(\d+)/) || [])[1], 10);
        if (!n || isNaN(first)) continue;
        const head = s.slice(0, first).trim().split(/\s+/);
        for (let k = 0; k < n; k++) {
          const on = parseInt(head[2 * k], 10);
          const off = parseInt(head[2 * k + 1], 10);
          if (isNaN(on) || isNaN(off)) continue;
          const nextOff = k + 1 < n ? parseInt(head[2 * k + 3], 10) : NaN;
          const chunk = s.slice(first + off, isNaN(nextOff) ? undefined : first + nextOff);
          if (!objs.has(on)) objs.set(on, { num: on, dict: chunk, stream: null, dec: undefined });
        }
      }

      // Font name -> ToUnicode CMap.
      const fonts = new Map();
      for (const o of objs.values()) {
        const fm = /\/Font\s*<<([\s\S]*?)>>/.exec(o.dict);
        if (!fm) continue;
        const pair = /\/([^\s/[\]()<>]+)\s+(\d+)\s+\d+\s+R/g;
        let p;
        while ((p = pair.exec(fm[1]))) {
          const fontObj = objs.get(parseInt(p[2], 10));
          if (!fontObj) continue;
          const tu = /\/ToUnicode\s+(\d+)\s+\d+\s+R/.exec(fontObj.dict);
          if (!tu) continue;
          const cmapObj = objs.get(parseInt(tu[1], 10));
          if (!cmapObj) continue;
          const data = decodeObj(cmapObj);
          if (data) fonts.set(p[1], parseCMap(data));
        }
      }

      function resolveDictRef(dict, key) {
        // Balanced << >> scan: nested Font/XObject dictionaries would break a lazy regex.
        const inlineMatch = new RegExp('/' + key + '\\s*<<').exec(dict);
        if (inlineMatch) {
          let i = inlineMatch.index + inlineMatch[0].length;
          const start = i;
          let depth = 1;
          while (i < dict.length && depth > 0) {
            if (dict[i] === '<' && dict[i + 1] === '<') {
              depth++;
              i += 2;
              continue;
            }
            if (dict[i] === '>' && dict[i + 1] === '>') {
              depth--;
              if (depth === 0) break;
              i += 2;
              continue;
            }
            i++;
          }
          if (depth === 0) return dict.slice(start, i);
        }
        const ref = new RegExp('/' + key + '\\s+(\\d+)\\s+\\d+\\s+R').exec(dict);
        if (ref) {
          const obj = objs.get(parseInt(ref[1], 10));
          if (obj) return obj.dict;
        }
        return '';
      }

      function imageDesc(refNum) {
        const obj = objs.get(refNum);
        if (!obj || !obj.stream) return null;
        if (!/\/Subtype\s*\/Image/.test(obj.dict)) return null;
        const width = parseInt((obj.dict.match(/\/Width\s+(\d+)/) || [])[1], 10);
        const height = parseInt((obj.dict.match(/\/Height\s+(\d+)/) || [])[1], 10);
        const filter = (obj.dict.match(/\/Filter\s*(\[[^\]]*\]|\/\w+)/) || [])[1] || '';
        const cs = (obj.dict.match(/\/ColorSpace\s*\/(\w+)/) || [])[1] || 'DeviceRGB';
        const bpc = parseInt((obj.dict.match(/\/BitsPerComponent\s+(\d+)/) || [])[1], 10) || 8;
        if (!width || !height) return null;
        if (/DCTDecode/.test(filter)) {
          return { kind: 'jpeg', blob: new Blob([obj.stream], { type: 'image/jpeg' }), width, height };
        }
        if (/JPXDecode/.test(filter)) return { kind: 'unsupported', width, height };
        let pixels = null;
        if (/FlateDecode/.test(filter) || filter === '') {
          pixels = decodeObj(obj);
        }
        if (!pixels) return null;
        // Colour spaces are often indirect refs; infer the channel count from decoded size.
        let channels = 0;
        if (pixels.length >= width * height * 4) channels = 4;
        else if (pixels.length >= width * height * 3) channels = 3;
        else if (pixels.length >= width * height) channels = 1;
        if (!channels) return null;
        return { kind: 'raw', pixels, width, height, channels, colorSpace: cs, bpc };
      }

      const pages = [...objs.values()]
        .filter((o) => /\/Type\s*\/Page[^s]/.test(o.dict))
        .sort((a, b) => a.num - b.num);

      // Global picture list is a fallback for scanned documents whose page dictionaries
      // reference images indirectly (common in printer/scanner output).
      const globalImages = [...objs.values()]
        .filter((o) => /\/Subtype\s*\/Image/.test(o.dict))
        .sort((a, b) => a.num - b.num)
        .map((o) => imageDesc(o.num))
        .filter(Boolean)
        .sort((a, b) => b.width * b.height - a.width * a.height);

      function pageImage(page, index) {
        function resourceImages(resDict, depth) {
          if (!resDict || depth > 2) return [];
          const xobj = resolveDictRef(resDict, 'XObject');
          if (!xobj) return [];
          const refs = [...xobj.matchAll(/\/([^\s/[\]()<>]+)\s+(\d+)\s+\d+\s+R/g)].map((m) => parseInt(m[2], 10));
          const found = [];
          for (const r of refs) {
            const obj = objs.get(r);
            if (!obj) continue;
            if (/\/Subtype\s*\/Image/.test(obj.dict)) {
              const desc = imageDesc(r);
              if (desc) found.push(desc);
            } else if (/\/Subtype\s*\/Form/.test(obj.dict)) {
              // Scanned pages usually wrap the picture in a Form XObject.
              const inner = resolveDictRef(obj.dict, 'Resources') || obj.dict;
              found.push(...resourceImages(inner, depth + 1));
            }
          }
          return found;
        }
        const resources = resolveDictRef(page.dict, 'Resources') || page.dict;
        const images = resourceImages(resources, 0);
        let best = null;
        for (const desc of images) {
          if (desc && (!best || desc.width * desc.height > best.width * best.height)) best = desc;
        }
        if (!best && globalImages.length) {
          best = globalImages[Math.min(index || 0, globalImages.length - 1)];
        }
        return best;
      }

      function pageText(page) {
        const cm = /\/Contents\s*(\[[^\]]*\]|\d+\s+\d+\s+R)/.exec(page.dict);
        if (!cm) return '';
        const refs = [...cm[1].matchAll(/(\d+)\s+\d+\s+R/g)].map((x) => parseInt(x[1], 10));
        const chunks = [];
        for (const r of refs) {
          const data = decodeObj(objs.get(r));
          if (data) chunks.push(pdfContentText(data, fonts));
        }
        return chunks.join('\n');
      }

      function mergedText() {
        const chunks = [];
        for (const o of objs.values()) {
          if (!o.stream || /\/Type\s*\/(XRef|ObjStm|Metadata|Image)/.test(o.dict)) continue;
          const data = decodeObj(o);
          if (!data || !binariesLookLikeContent(data)) continue;
          const text = pdfContentText(data, fonts);
          if (text) chunks.push(text);
        }
        return chunks.join('\n\n').trim();
      }

      if (pages.length) {
        // Text pages stay text; pages without a usable text layer display their scanned picture.
        return pages.map((page, index) => ({
          heading: '第 ' + (index + 1) + ' 页',
          lazy: () => {
            const text = annotatePdfText(pageText(page));
            if (text.replace(/\s/g, '').length > 40) {
              return { heading: '第 ' + (index + 1) + ' 页', body: text };
            }
            const scan = pageImage(page, index);
            if (scan) {
              return { heading: '第 ' + (index + 1) + ' 页', body: '', scan };
            }
            return {
              heading: '第 ' + (index + 1) + ' 页',
              body: text || '（本页没有可显示的正文或图片）',
            };
          },
        }));
      }

      let mergedCache = null;
      return [
        {
          heading: '全文',
          lazy: () => {
            if (mergedCache == null) {
              mergedCache = mergedText();
              if (!mergedCache.replace(/\s/g, '')) {
                throw new Error('未能从这个 PDF 提取到文字（可能是扫描图片版）。可先用 pdf_extract_text 转成文本，另存为 .txt 再打开。');
              }
            }
            return { heading: '全文', body: annotatePdfText(mergedCache) };
          },
        },
      ];
    }

    function binariesLookLikeContent(data) {
      const probe = binaryString(data.subarray(0, Math.min(4096, data.length)));
      return /BT/.test(probe) && /(Tj|TJ)/.test(probe);
    }

    /** Warn when a PDF's text layer is missing or uses an unmapped font encoding. */
    function annotatePdfText(body) {
      const sample = body.slice(0, 2500);
      if (!sample.trim()) return body;
      let bad = 0;
      let latinExtras = 0;
      for (const ch of sample) {
        const code = ch.codePointAt(0);
        if (code >= 0x80 && code <= 0xff) latinExtras++;
        const readable =
          (code >= 0x4e00 && code <= 0x9fff) ||
          (code >= 0x3000 && code <= 0x303f) ||
          (code >= 0xff00 && code <= 0xffef) ||
          (code >= 32 && code < 127) ||
          ch === '\n';
        if (!readable) bad++;
      }
      if (bad / sample.length > 0.22 || latinExtras / sample.length > 0.03) {
        return (
          body +
          '\n\n（提示：这个 PDF 的文字层可能缺失或字体编码特殊，显示可能有乱码。可先在对话里用 pdf_extract_text 转成文本，另存为 .txt 再用 Reader 打开。）'
        );
      }
      return body;
    }

    function parseAny(buffer, name) {
      const kind = detectKind(name);
      if (kind === 'epub') {
        const book = openEpub(buffer);
        if (!book.title || !book.title.trim()) book.title = baseName(name) || '未命名书籍';
        book.kind = 'epub';
        book.fileName = name || '';
        book.source = buffer;
        return book;
      }
      const title = baseName(name) || '未命名';
      if (kind === 'docx') {
        const parts = docxParts(buffer);
        return {
          kind: 'docx',
          title,
          fileName: name,
          parts,
          chapters: parts.map((p, i) => ({ title: p.heading || '第 ' + (i + 1) + ' 节' })),
          source: buffer,
        };
      }
      if (kind === 'pdf') {
        const parts = pdfParts(buffer);
        return {
          kind: 'pdf',
          title,
          fileName: name,
          parts,
          chapters: parts.map((p, i) => ({ title: p.heading || '第 ' + (i + 1) + ' 页' })),
          source: buffer,
        };
      }
      if (kind === 'doc') {
        const text = legacyDocExtract(buffer);
        const parts = plainParts(text, 'txt');
        return {
          kind: 'doc',
          title,
          fileName: name,
          text,
          parts,
          chapters: parts.map((p, i) => ({ title: p.heading || '第 ' + (i + 1) + ' 节' })),
          source: buffer,
        };
      }
      const text = decodeTextBytes(buffer).replace(/\r\n?/g, '\n');
      const parts = plainParts(text, kind);
      return {
        kind,
        title,
        fileName: name,
        text,
        parts,
        chapters: parts.map((p, i) => ({ title: p.heading || '第 ' + (i + 1) + ' 节' })),
        source: buffer,
      };
    }

    function fetchChapter(book, idx) {
      if (!book) return { heading: '', body: '' };
      if (book.kind === 'epub') return chapterText(book.files, book.chapters[idx].href);
      const part = book.parts[idx] || {};
      if (typeof part.lazy === 'function') return part.lazy();
      let body = part.body;
      if (book.text && typeof part.start === 'number') body = book.text.slice(part.start, part.end);
      return { heading: part.heading || '', body: body || '' };
    }

    /* --------------------------------- fonts --------------------------------- */

    const CURATED_FONTS = [
      'Microsoft YaHei', 'Microsoft YaHei UI', 'SimSun', 'SimHei', 'KaiTi', 'FangSong', 'DengXian',
      'YouYuan', 'NSimSun', 'STSong', 'STKaiti', 'STZhongsong', 'LiSu', 'Source Han Sans SC',
      'Source Han Serif SC', 'Noto Sans SC', 'Noto Serif SC', 'LXGW WenKai', 'PingFang SC',
      'Segoe UI', 'Georgia', 'Times New Roman', 'Cambria', 'Arial', 'Verdana', 'Consolas',
    ];

    const FONT_LABELS = {
      'Microsoft YaHei': '微软雅黑',
      'Microsoft YaHei UI': '微软雅黑 UI',
      SimSun: '宋体',
      SimHei: '黑体',
      KaiTi: '楷体',
      FangSong: '仿宋',
      DengXian: '等线',
      YouYuan: '幼圆',
      NSimSun: '新宋体',
      STSong: '华文宋体',
      STKaiti: '华文楷体',
      STZhongsong: '华文中宋',
      LiSu: '隶书',
      'Source Han Sans SC': '思源黑体',
      'Source Han Serif SC': '思源宋体',
      'Noto Sans SC': 'Noto 简体黑体',
      'Noto Serif SC': 'Noto 简体宋体',
      'LXGW WenKai': '霞鹜文楷',
      'PingFang SC': '苹方',
      'Segoe UI': 'Segoe UI',
      Georgia: 'Georgia',
      'Times New Roman': 'Times New Roman',
      Cambria: 'Cambria',
      Arial: 'Arial',
      Verdana: 'Verdana',
      Consolas: 'Consolas',
    };

    function fontExists(family) {
      const canvas = document.createElement('canvas');
      const ctx = canvas.getContext('2d');
      if (!ctx) return false;
      const probe = 'mmmmmmmmmmlli思源';
      const bases = ['monospace', 'serif', 'sans-serif'];
      for (const base of bases) {
        ctx.font = '40px ' + base;
        const w0 = ctx.measureText(probe).width;
        ctx.font = '40px "' + family + '", ' + base;
        const w1 = ctx.measureText(probe).width;
        if (Math.abs(w0 - w1) > 0.5) return true;
      }
      return false;
    }

    async function listInstalledFonts() {
      try {
        if (typeof window.queryLocalFonts === 'function') {
          const found = await window.queryLocalFonts();
          const families = Array.from(new Set(found.map((f) => f.family).filter(Boolean))).sort((a, b) => a.localeCompare(b));
          if (families.length) return families;
        }
      } catch (e) {
        /* permission denied or unsupported: fall back to probing known families */
      }
      return CURATED_FONTS.filter((f) => fontExists(f)).sort((a, b) => a.localeCompare(b));
    }

    /* -------------------------------- palette -------------------------------- */

    const BG_PRESETS = [
      { id: 'paper', label: '米黄', bg: '#f5efe0', fg: '#38322a', chrome: '#ece3d0', border: '#d9cfb8' },
      { id: 'white', label: '纯白', bg: '#ffffff', fg: '#24292f', chrome: '#f2f3f5', border: '#d8dce1' },
      { id: 'green', label: '护眼', bg: '#cfe6cd', fg: '#1f2d20', chrome: '#bfdcbd', border: '#9fc39c' },
      { id: 'sepia', label: '羊皮纸', bg: '#e9d9b8', fg: '#3a2f1e', chrome: '#ddcaa4', border: '#c4b18a' },
      { id: 'gray', label: '浅灰', bg: '#e9ecef', fg: '#25292f', chrome: '#dde1e6', border: '#c3c9d0' },
      { id: 'dark', label: '夜间', bg: '#1e2126', fg: '#d7d9dd', chrome: '#272b31', border: '#3a3f47' },
    ];

    function presetOf(id) {
      return BG_PRESETS.find((p) => p.id === id) || BG_PRESETS[0];
    }

    function clampSetting(value, min, max, fallback) {
      if (value === null || value === undefined || value === '') return fallback;
      if (typeof value !== 'number' && typeof value !== 'string') return fallback;
      const n = Number(value);
      if (!Number.isFinite(n)) return fallback;
      return Math.min(max, Math.max(min, n));
    }

    function loadSettings() {
      const fallback = {
        fontFamily: 'Microsoft YaHei',
        fontSize: 18,
        bg: 'paper',
        tocOpen: true,
        autoNext: true,
        bgImage: { mode: 'static', fit: 'cover', scale: 100, x: 50, y: 50, dim: 20, animate: false },
      };
      try {
        const raw = window.localStorage.getItem(SETTINGS_KEY);
        if (!raw) return fallback;
        const parsed = JSON.parse(raw);
        if (!parsed || typeof parsed !== 'object') return fallback;
        const image = parsed.bgImage && typeof parsed.bgImage === 'object' ? parsed.bgImage : {};
        return {
          fontFamily: typeof parsed.fontFamily === 'string' && parsed.fontFamily ? parsed.fontFamily : fallback.fontFamily,
          fontSize: clampSetting(parsed.fontSize, 12, 40, fallback.fontSize),
          bg: presetOf(parsed.bg).id,
          tocOpen: parsed.tocOpen !== false,
          autoNext: parsed.autoNext !== false,
          bgImage: {
            mode: image.mode === 'fixed' ? 'fixed' : 'static',
            fit: image.fit === 'contain' ? 'contain' : 'cover',
            scale: clampSetting(image.scale, 100, 250, 100),
            // 0 is a valid crop/dim value; only missing or non-finite values use the default.
            x: clampSetting(image.x, 0, 100, 50),
            y: clampSetting(image.y, 0, 100, 50),
            dim: clampSetting(image.dim, 0, 85, 20),
            animate: !!image.animate,
          },
        };
      } catch (e) {
        return fallback;
      }
    }

    function saveSettings(settings) {
      try {
        window.localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
      } catch (e) {
        /* storage may be unavailable */
      }
    }

    /* ------------------------------ saved session ---------------------------- */

    const DB_NAME = 'dsh-reader';
    const DB_STORE = 'state';
    const BOOK_PREFIX = 'book:';
    const PROGRESS_PREFIX = 'progress:';
    const RECENT_KEY = 'recent-files';
    const LEGACY_BOOK_KEY = 'last-book';
    const LEGACY_PROGRESS_KEY = 'last-progress';
    const IMAGE_KEY = 'bg-image';

    function openDb() {
      return new Promise((resolve, reject) => {
        if (typeof indexedDB === 'undefined') {
          reject(new Error('IndexedDB unavailable'));
          return;
        }
        const req = indexedDB.open(DB_NAME, 1);
        req.onupgradeneeded = () => {
          const db = req.result;
          if (!db.objectStoreNames.contains(DB_STORE)) db.createObjectStore(DB_STORE);
        };
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => reject(req.error);
      });
    }

    function idbGet(key) {
      return openDb().then(
        (db) =>
          new Promise((resolve, reject) => {
            const tx = db.transaction(DB_STORE, 'readonly');
            const req = tx.objectStore(DB_STORE).get(key);
            req.onsuccess = () => resolve(req.result);
            req.onerror = () => reject(req.error);
          }),
      );
    }

    function idbSet(key, value) {
      return openDb().then(
        (db) =>
          new Promise((resolve, reject) => {
            const tx = db.transaction(DB_STORE, 'readwrite');
            tx.objectStore(DB_STORE).put(value, key);
            tx.oncomplete = () => resolve(true);
            tx.onerror = () => reject(tx.error);
          }),
      );
    }

    function idbDelete(key) {
      return openDb().then(
        (db) =>
          new Promise((resolve) => {
            const tx = db.transaction(DB_STORE, 'readwrite');
            tx.objectStore(DB_STORE).delete(key);
            tx.oncomplete = () => resolve(true);
            tx.onerror = () => resolve(false);
          }),
      );
    }

    function bookIdFor(name, size) {
      return encodeURIComponent(name || 'untitled') + '|' + (size || 0);
    }

    async function loadRecent() {
      try {
        const record = await idbGet(RECENT_KEY);
        return record && Array.isArray(record.items) ? record.items : [];
      } catch (e) {
        return [];
      }
    }

    async function saveRecent(items) {
      try {
        await idbSet(RECENT_KEY, { items: items.slice(0, 20) });
      } catch (e) {
        /* history is a convenience; ignore quota errors */
      }
    }

    async function pushRecent(entry) {
      const items = await loadRecent();
      const next = [entry, ...items.filter((item) => item.id !== entry.id)];
      await saveRecent(next);
      return next.slice(0, 20);
    }

    async function deleteRecentEntry(id) {
      const items = await loadRecent();
      const next = items.filter((item) => item.id !== id);
      await saveRecent(next);
      try {
        await idbDelete(BOOK_PREFIX + id);
        await idbDelete(PROGRESS_PREFIX + id);
      } catch (e) {
        /* ignore */
      }
      return next;
    }

    /** Downscale a picked picture so a wallpaper does not eat memory on low-end machines. */
    async function prepareBackgroundImage(file) {
      const MAX_EDGE = 2400;
      let bitmap;
      try {
        bitmap = await createImageBitmap(file);
      } catch (e) {
        bitmap = await new Promise((resolve, reject) => {
          const img = new Image();
          img.onload = () => resolve(img);
          img.onerror = reject;
          img.src = URL.createObjectURL(file);
        });
      }
      const w = bitmap.width || bitmap.naturalWidth || 0;
      const h = bitmap.height || bitmap.naturalHeight || 0;
      if (!w || !h) throw new Error('无法读取这张图片');
      const ratio = Math.min(1, MAX_EDGE / Math.max(w, h));
      const cw = Math.max(1, Math.round(w * ratio));
      const ch = Math.max(1, Math.round(h * ratio));
      const canvas = document.createElement('canvas');
      canvas.width = cw;
      canvas.height = ch;
      const ctx = canvas.getContext('2d');
      ctx.drawImage(bitmap, 0, 0, cw, ch);
      if (bitmap.close) bitmap.close();
      const blob = await new Promise((resolve) => {
        canvas.toBlob(
          (b) => {
            if (b) resolve(b);
            else canvas.toBlob((b2) => resolve(b2), 'image/jpeg', 0.85);
          },
          'image/webp',
          0.86,
        );
      });
      if (!blob) throw new Error('图片压缩失败');
      return { blob, name: file.name, w: cw, h: ch };
    }

    /** Turn a scanned PDF page image descriptor into a displayable object URL. */
    async function scanImageUrl(scan) {
      if (!scan) return '';
      if (scan.kind === 'jpeg') return URL.createObjectURL(scan.blob);
      if (scan.kind !== 'raw') return '';
      const { width, height, pixels, channels, colorSpace, bpc } = scan;
      if (!pixels || !width || !height) return '';
      // Skip gigantic raw bitmaps rather than allocating tens of megabytes on a low-end PC.
      if (width * height > 24_000_000) return '';
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = height;
      const ctx = canvas.getContext('2d');
      if (!ctx) return '';
      const image = ctx.createImageData(width, height);
      const data = image.data;
      if (channels === 1 && bpc && bpc < 8) {
        const maxVal = (1 << bpc) - 1;
        const rowBytes = Math.ceil((width * bpc) / 8);
        for (let y = 0; y < height; y++) {
          for (let x = 0; x < width; x++) {
            const bitIndex = x * bpc;
            const byte = pixels[y * rowBytes + (bitIndex >> 3)] || 0;
            const shift = 8 - bpc - (bitIndex & 7);
            const raw = (byte >> Math.max(0, shift)) & maxVal;
            const v = Math.round((raw * 255) / maxVal);
            const j = (y * width + x) * 4;
            data[j] = v;
            data[j + 1] = v;
            data[j + 2] = v;
            data[j + 3] = 255;
          }
        }
      } else if ((channels === 1 || colorSpace === 'DeviceGray') && bpc === 8) {
        for (let i = 0, j = 0; i < width * height; i++, j += 4) {
          const v = pixels[i] || 0;
          data[j] = v;
          data[j + 1] = v;
          data[j + 2] = v;
          data[j + 3] = 255;
        }
      } else if (bpc === 8 && (channels === 3 || channels === 4)) {
        const need = width * height * 3;
        if (pixels.length < need) return '';
        const step = channels === 4 ? 4 : 3;
        for (let i = 0, j = 0, k = 0; i < width * height; i++, j += 4, k += step) {
          data[j] = pixels[k];
          data[j + 1] = pixels[k + 1];
          data[j + 2] = pixels[k + 2];
          data[j + 3] = 255;
        }
      } else {
        return '';
      }
      ctx.putImageData(image, 0, 0);
      const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/jpeg', 0.86));
      return blob ? URL.createObjectURL(blob) : '';
    }

    /* --------------------------------- styles -------------------------------- */

    const CSS = `
      .dsh-reader-root { height: 100%; min-height: 0; display: flex; flex-direction: column; font-family: inherit; }
      .dsh-reader-root * { box-sizing: border-box; }
      .dsh-reader-bar { position: relative; z-index: 2; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 8px 12px; border-bottom: 1px solid; }
      .dsh-reader-btn { border: 1px solid; border-radius: 8px; padding: 4px 10px; font-size: 12px; line-height: 20px; cursor: pointer; background: transparent; color: inherit; }
      .dsh-reader-btn:hover { filter: brightness(0.94); }
      .dsh-reader-btn:disabled { opacity: 0.45; cursor: default; }
      .dsh-reader-btn[data-active='true'] { font-weight: 600; box-shadow: inset 0 0 0 1px currentColor; }
      .dsh-reader-select { border: 1px solid; border-radius: 8px; padding: 3px 6px; font-size: 12px; max-width: 190px; background: transparent; color: inherit; }
      .dsh-reader-input { border: 1px solid; border-radius: 8px; padding: 3px 6px; font-size: 12px; width: 84px; background: transparent; color: inherit; }
      .dsh-reader-swatch { width: 22px; height: 22px; border-radius: 50%; border: 1px solid rgba(0,0,0,0.25); cursor: pointer; padding: 0; }
      .dsh-reader-swatch[data-active='true'] { box-shadow: 0 0 0 2px currentColor; }
      .dsh-reader-body { position: relative; z-index: 2; flex: 1 1 auto; min-height: 0; display: flex; }
      .dsh-reader-toc { flex: 0 0 232px; overflow-y: auto; border-right: 1px solid; padding: 8px; }
      .dsh-reader-toc-item { display: block; width: 100%; text-align: left; border: 0; background: transparent; color: inherit; padding: 6px 8px; border-radius: 8px; font-size: 13px; cursor: pointer; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .dsh-reader-toc-item:hover { filter: brightness(0.94); }
      .dsh-reader-toc-item[data-active='true'] { font-weight: 600; background: rgba(127,127,127,0.22); }
      .dsh-reader-main { flex: 1 1 auto; min-width: 0; overflow-y: auto; }
      .dsh-reader-article { max-width: 780px; margin: 0 auto; padding: 32px 36px 80px; }
      .dsh-reader-article h1 { font-size: 1.25em; font-weight: 600; margin: 0 0 20px; }
      .dsh-reader-article p { margin: 0 0 0.9em; white-space: pre-wrap; text-align: justify; }
      .dsh-reader-empty { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; height: 100%; padding: 24px; text-align: center; }
      .dsh-reader-hint { font-size: 12px; opacity: 0.72; max-width: 460px; line-height: 1.7; }
      .dsh-reader-error { position: relative; z-index: 3; margin: 12px 16px 0; padding: 8px 12px; border-radius: 8px; background: rgba(220, 38, 38, 0.12); color: #b91c1c; font-size: 12px; }
      .dsh-reader-focusbar { position: absolute; right: 16px; bottom: 16px; display: flex; gap: 8px; z-index: 5; }
      .dsh-reader-positions { position: relative; height: 100%; }
      .dsh-reader-progress { margin-left: auto; font-size: 12px; opacity: 0.7; }
      .dsh-reader-bglayer { position: absolute; inset: 0; z-index: 0; background-repeat: no-repeat; pointer-events: none; }
      .dsh-reader-bglayer[data-animate='true'] { animation: dsh-reader-drift 40s ease-in-out infinite alternate; }
      .dsh-reader-bgdimmer { position: absolute; inset: 0; z-index: 1; pointer-events: none; }
      .dsh-reader-content { position: relative; z-index: 2; flex: 1 1 auto; min-height: 0; display: flex; flex-direction: column; }
      .dsh-reader-toc-scroller { position: relative; overflow-y: auto; padding: 8px; }
      .dsh-reader-toc-inner { position: relative; }
      .dsh-reader-toc-slot { position: absolute; left: 8px; right: 8px; height: 32px; }
      .dsh-reader-toc-slot button { width: 100%; height: 30px; }
      .dsh-reader-bgpanel { position: absolute; top: 52px; right: 12px; z-index: 40; width: 288px; border: 1px solid; border-radius: 10px; padding: 10px 12px; display: flex; flex-direction: column; gap: 8px; font-size: 12px; box-shadow: 0 8px 24px rgba(0,0,0,0.18); }
      .dsh-reader-bgrow { display: flex; align-items: center; gap: 8px; justify-content: space-between; }
      .dsh-reader-bgrow input[type='range'] { flex: 1 1 auto; min-width: 90px; }
      .dsh-reader-bgrow label { opacity: 0.85; white-space: nowrap; }
      @keyframes dsh-reader-drift { from { transform: scale(1) translate3d(0,0,0); } to { transform: scale(1.08) translate3d(0,-1.5%,0); } }
      @media (prefers-reduced-motion: reduce) { .dsh-reader-bglayer[data-animate='true'] { animation: none; } }
      .dsh-reader-scanwrap { max-width: 900px; margin: 0 auto; padding: 24px 20px 40px; }
      .dsh-reader-scanwrap img { display: block; width: 100%; height: auto; border-radius: 6px; box-shadow: 0 2px 12px rgba(0,0,0,0.14); }
      .dsh-reader-next { margin: 48px auto 24px; max-width: 780px; padding: 0 36px; cursor: pointer; opacity: 0.35; transition: opacity 0.25s ease; user-select: none; }
      .dsh-reader-next:hover { opacity: 0.85; }
      .dsh-reader-next-line { height: 1px; background: currentColor; opacity: 0.35; margin-bottom: 10px; }
      .dsh-reader-next-label { font-size: 13px; text-align: center; }
      .dsh-reader-next-auto { display: block; width: auto; margin: 6px auto 0; border: 0; background: transparent; color: inherit; font-size: 11px; opacity: 0.75; text-decoration: underline; cursor: pointer; padding: 2px 4px; }
      .dsh-reader-toast { position: absolute; left: 50%; bottom: 22px; transform: translateX(-50%); z-index: 30; padding: 6px 14px; border-radius: 999px; font-size: 12px; background: rgba(20,20,20,0.78); color: #fff; cursor: pointer; box-shadow: 0 4px 16px rgba(0,0,0,0.25); }
      .dsh-reader-recentlist { display: flex; flex-direction: column; gap: 2px; max-height: 320px; overflow-y: auto; }
      .dsh-reader-recentitem { display: flex; align-items: center; gap: 6px; padding: 6px 8px; border-radius: 8px; cursor: pointer; }
      .dsh-reader-recentitem:hover { background: rgba(127,127,127,0.16); }
      .dsh-reader-recentname { flex: 1 1 auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }
      .dsh-reader-recentkind { font-size: 10px; opacity: 0.6; text-transform: uppercase; }
      .dsh-reader-recentdel { border: 0; background: transparent; color: inherit; cursor: pointer; font-size: 13px; opacity: 0.45; padding: 0 4px; }
      .dsh-reader-recentdel:hover { opacity: 1; color: #b91c1c; }
      /* 速览：停在会话右侧栏的紧凑阅读面板，不抢占聊天主区域 */
      .dsh-reader-btn--compact { padding: 2px 6px; line-height: 18px; font-size: 11.5px; border-radius: 6px; }
      .dsh-reader-swatch--cycle { flex: none; }
      .dsh-reader-root--quicklook .dsh-reader-bar--quicklook { gap: 5px; padding: 6px 8px; }
      .dsh-reader-root--quicklook .dsh-reader-article { max-width: 720px; padding: 22px 22px 68px; }
      .dsh-reader-root--quicklook .dsh-reader-next { margin: 30px auto 14px; padding: 0 22px; }
      .dsh-reader-root--quicklook .dsh-reader-empty { padding: 16px; gap: 9px; }
      .dsh-reader-root--quicklook .dsh-reader-hint { max-width: 360px; }
      .dsh-reader-root--quicklook .dsh-reader-bgpanel { top: 44px; right: 8px; width: min(288px, calc(100% - 16px)); }
      .dsh-reader-toc-scrim { position: absolute; inset: 0; z-index: 24; background: rgba(0,0,0,0.12); }
      .dsh-reader-root--quicklook .dsh-reader-toc-scroller { position: absolute; z-index: 25; top: 0; bottom: 0; left: 0; width: min(272px, 82%); flex: none; box-shadow: 8px 0 24px rgba(0,0,0,0.18); border-right: 1px solid; }
    `;

    // The trigger renders inside DSH's conversation header before Reader itself is mounted.
    const QUICKLOOK_TRIGGER_CSS = `
      .dsh-reader-quicklook-trigger { display: inline-flex; align-items: center; gap: 5px; height: 28px; padding: 0 8px; border: 0; border-radius: 8px; background: transparent; color: inherit; font: inherit; font-size: 12px; line-height: 1; cursor: pointer; opacity: 0.78; white-space: nowrap; }
      .dsh-reader-quicklook-trigger:hover { background: rgba(127,127,127,0.16); opacity: 1; }
      .dsh-reader-quicklook-trigger:focus-visible { outline: 2px solid currentColor; outline-offset: 1px; opacity: 1; }
      .dsh-reader-quicklook-trigger svg { flex: none; }
    `;

    /* --------------------------------- widgets -------------------------------- */

    function El(tag, props, ...children) {
      return h(tag, props, ...children);
    }

    function Icon(props) {
      const size = (props && props.size) || 22;
      const active = props && props.active;
      return h(
        'svg',
        {
          width: size,
          height: size,
          viewBox: '0 0 64 64',
          'aria-hidden': true,
          className: props && props.className,
          style: { display: 'block' },
        },
        h('rect', { x: 6, y: 10, width: 52, height: 44, rx: 7, fill: active ? '#2f6f6a' : 'currentColor', opacity: active ? 1 : 0.82 }),
        h('rect', { x: 10, y: 14, width: 44, height: 36, rx: 4, fill: '#f7f3e8' }),
        h('path', { d: 'M33 14v36', stroke: '#cfc6b2', strokeWidth: 2 }),
        h('path', { d: 'M16 22h11M16 28h11M16 34h9M37 22h11M37 28h11M37 34h9', stroke: '#5d6b66', strokeWidth: 2.2, strokeLinecap: 'round' }),
        h('path', { d: 'M33 15v34', stroke: '#2f6f6a', strokeWidth: 2.4, strokeLinecap: 'round' }),
      );
    }

    /** Neutral document glyph used by the compact Quick Look surface and its session-header control. */
    function QuickLookGlyph(props) {
      const size = (props && props.size) || 22;
      return h(
        'svg',
        {
          width: size,
          height: size,
          viewBox: '0 0 24 24',
          fill: 'none',
          stroke: 'currentColor',
          strokeWidth: 1.7,
          strokeLinecap: 'round',
          strokeLinejoin: 'round',
          'aria-hidden': true,
          className: props && props.className,
          style: { display: 'block' },
        },
        h('rect', { x: 4.5, y: 3.5, width: 15, height: 17, rx: 2.2 }),
        h('path', { d: 'M8.2 8.2h7.6M8.2 12h7.6M8.2 15.8h4.8' }),
      );
    }

    const TOC_ITEM_H = 32;

    /**
     * Windowed table of contents: only the visible slice is mounted, so a
     * 1300-chapter novel costs the same as a 30-chapter one.
     */
    const TocList = React.memo(function TocList(props) {
      const { book, chapterIdx, onSelect, chrome, border } = props;
      const total = book.chapters.length;
      const [range, setRange] = useState({ start: 0, end: 80 });
      const boxRef = useRef(null);

      const update = () => {
        const el = boxRef.current;
        if (!el) return;
        const visible = Math.ceil((el.clientHeight || 600) / TOC_ITEM_H);
        const start = Math.max(0, Math.floor(el.scrollTop / TOC_ITEM_H) - 8);
        const end = Math.min(total, start + visible + 16);
        setRange((prev) => (prev.start === start && prev.end === end ? prev : { start, end }));
      };

      useEffect(() => {
        update();
      }, [total]);

      useEffect(() => {
        const el = boxRef.current;
        if (!el) return;
        const top = chapterIdx * TOC_ITEM_H;
        if (top < el.scrollTop || top + TOC_ITEM_H > el.scrollTop + el.clientHeight) {
          el.scrollTop = Math.max(0, top - el.clientHeight / 2 + TOC_ITEM_H);
          update();
        }
      }, [chapterIdx]);

      const items = [];
      for (let idx = range.start; idx < range.end && idx < total; idx++) {
        const chapter = book.chapters[idx];
        items.push(
          El(
            'div',
            { key: idx, className: 'dsh-reader-toc-slot', style: { top: idx * TOC_ITEM_H + 'px' } },
            El(
              'button',
              {
                className: 'dsh-reader-toc-item',
                'data-active': idx === chapterIdx ? 'true' : 'false',
                title: chapter.title,
                onClick: () => onSelect(idx),
              },
              chapter.title,
            ),
          ),
        );
      }

      return El(
        'div',
        {
          ref: boxRef,
          className: 'dsh-reader-toc-scroller',
          style: { flex: '0 0 232px', borderRight: '1px solid', borderColor: border, background: chrome },
          onScroll: update,
        },
        El('div', { className: 'dsh-reader-toc-inner', style: { height: `${total * TOC_ITEM_H}px` } }, items),
      );
    });

    function ReaderPanel(props) {
      const quicklook = !!(props && props.quicklook);
      const [settings, setSettings] = useState(loadSettings);
      const [fonts, setFonts] = useState([]);
      const [book, setBook] = useState(null);
      const [chapterIdx, setChapterIdx] = useState(0);
      const [chapter, setChapter] = useState({ heading: '', body: '' });
      const [error, setError] = useState('');
      const [busy, setBusy] = useState(false);
      const [showBar, setShowBar] = useState(true);
      const [showToc, setShowToc] = useState(quicklook ? false : settings.tocOpen);
      const [focus, setFocus] = useState(false);
      const [jump, setJump] = useState('');
      const [bgUrl, setBgUrl] = useState('');
      const [bgPanelOpen, setBgPanelOpen] = useState(false);
      const [bgBusy, setBgBusy] = useState(false);
      const [docHidden, setDocHidden] = useState(false);
      const [scanUrl, setScanUrl] = useState('');
      const [autoHint, setAutoHint] = useState('');
      const [recent, setRecent] = useState([]);
      const [recentOpen, setRecentOpen] = useState(false);
      const mainRef = useRef(null);
      const fileRef = useRef(null);
      const bgInputRef = useRef(null);
      const pendingScrollRef = useRef(null);
      const saveTimerRef = useRef(null);
      const sentinelRef = useRef(null);
      const lastScrollRef = useRef({ ts: 0, dir: 0 });
      const lastTopRef = useRef(0);
      const advancingRef = useRef(false);
      const turnCooldownRef = useRef(0);
      const programmaticScrollRef = useRef(false);
      const programmaticTimerRef = useRef(null);
      const hintTimerRef = useRef(null);
      const latestRef = useRef({ book: null, chapterIdx: 0 });
      const latestScrollTopRef = useRef(0);
      const chapterCacheRef = useRef(new Map());

      function cachedChapter(bookValue, idx) {
        const cache = chapterCacheRef.current;
        if (cache.has(idx)) return cache.get(idx);
        const loaded = fetchChapter(bookValue, idx);
        cache.set(idx, loaded);
        // Keep a small window of chapters in memory; large books stay light.
        if (cache.size > 6) {
          const oldest = cache.keys().next().value;
          cache.delete(oldest);
        }
        return loaded;
      }

      function updateBgImage(patch) {
        setSettings((prev) => ({ ...prev, bgImage: { ...prev.bgImage, ...patch } }));
      }

      async function onPickBackground(event) {
        const file = event.target.files && event.target.files[0];
        event.target.value = '';
        if (!file) return;
        setBgBusy(true);
        try {
          const prepared = await prepareBackgroundImage(file);
          await idbSet(IMAGE_KEY, prepared);
          const url = URL.createObjectURL(prepared.blob);
          setBgUrl(url);
          updateBgImage({ animate: false });
          setError('');
        } catch (e) {
          setError('背景图片处理失败：' + (e && e.message ? e.message : String(e)));
        } finally {
          setBgBusy(false);
        }
      }

      async function clearBackground() {
        try {
          await idbDelete(IMAGE_KEY);
        } catch (e) {
          /* ignore */
        }
        setBgUrl('');
        updateBgImage({ animate: false });
      }

      async function openRecentEntry(entry) {
        setRecentOpen(false);
        try {
          const record = await idbGet(BOOK_PREFIX + entry.id);
          if (!record || !record.buffer) {
            setError('这本书的本地缓存已丢失，请重新打开原文件');
            return;
          }
          const progress = await idbGet(PROGRESS_PREFIX + entry.id);
          openBuffer(record.buffer, record.name, {
            chapterIdx: progress ? progress.chapterIdx : 0,
            scrollTop: progress ? progress.scrollTop : 0,
          });
        } catch (e) {
          setError('恢复这本书失败：' + (e && e.message ? e.message : String(e)));
        }
      }

      async function removeRecent(entry, event) {
        if (event) {
          event.stopPropagation();
          event.preventDefault();
        }
        const next = await deleteRecentEntry(entry.id);
        setRecent(next);
      }

      function saveLastState(bookValue, idx, scrollTop) {
        if (!bookValue) return;
        const id =
          bookValue.bookId ||
          bookIdFor(bookValue.fileName || '', bookValue.source ? bookValue.source.byteLength : 0);
        bookValue.bookId = id;
        // The chapter/scroll record is tiny and written often.
        idbSet(PROGRESS_PREFIX + id, {
          name: bookValue.fileName || '',
          title: bookValue.title,
          kind: bookValue.kind || '',
          chapterIdx: idx,
          scrollTop: scrollTop || 0,
          savedAt: Date.now(),
        }).catch(() => {
          /* quota or private mode: reading still works without persistence */
        });
        // The EPUB bytes are stored once per opened book instead of on every scroll tick.
        if (bookValue.source && !bookValue.__bookSaved) {
          bookValue.__bookSaved = true;
          idbSet(BOOK_PREFIX + id, {
            name: bookValue.fileName || '',
            title: bookValue.title,
            kind: bookValue.kind || '',
            buffer: bookValue.source,
            savedAt: Date.now(),
          }).catch(() => {
            bookValue.__bookSaved = false;
          });
        }
      }

      useEffect(() => {
        let alive = true;
        listInstalledFonts().then((list) => {
          if (alive) setFonts(list.length ? list : CURATED_FONTS);
        });
        return () => {
          alive = false;
        };
      }, []);

      useEffect(() => {
        // Slider drags should not hammer localStorage on every tick.
        const timer = window.setTimeout(() => saveSettings(settings), 250);
        return () => window.clearTimeout(timer);
      }, [settings]);

      useEffect(() => {
        if (!focus) return undefined;
        const onKey = (event) => {
          if (event.key === 'Escape') {
            setFocus(false);
            setShowBar(true);
            setShowToc(quicklook ? false : settings.tocOpen);
          }
        };
        window.addEventListener('keydown', onKey);
        return () => window.removeEventListener('keydown', onKey);
      }, [focus, settings.tocOpen, quicklook]);

      // Keep the latest reading position in a ref for scroll/pagehide persistence.
      useEffect(() => {
        latestRef.current = { book, chapterIdx };
      }, [book, chapterIdx]);

      // Reopen the last book after a panel remount or a DSH restart.
      useEffect(() => {
        let alive = true;
        (async () => {
          const items = await loadRecent();
          if (!alive) return;
          setRecent(items);
          let savedBook = null;
          let savedProgress = null;
          if (items.length) {
            savedBook = await idbGet(BOOK_PREFIX + items[0].id);
            savedProgress = await idbGet(PROGRESS_PREFIX + items[0].id);
          }
          // One-time migration from the single-book layout used by earlier versions.
          if (!savedBook) {
            savedBook = await idbGet(LEGACY_BOOK_KEY);
            savedProgress = await idbGet(LEGACY_PROGRESS_KEY);
            if (savedBook && savedBook.buffer) {
              const migratedId = bookIdFor(savedBook.name || '', savedBook.buffer.byteLength);
              savedBook.bookId = migratedId;
            }
          }
          if (!alive || !savedBook || !savedBook.buffer) return;
          openBuffer(savedBook.buffer, savedBook.name, {
            chapterIdx: savedProgress ? savedProgress.chapterIdx : 0,
            scrollTop: savedProgress ? savedProgress.scrollTop : 0,
          });
        })().catch(() => {
          /* no saved session yet */
        });
        return () => {
          alive = false;
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
      }, []);

      // Restore the saved scroll offset once the restored chapter has rendered.
      useEffect(() => {
        const pending = pendingScrollRef.current;
        if (!pending || !book || pending.idx !== chapterIdx) return undefined;
        const timer = window.setTimeout(() => {
          if (mainRef.current && pendingScrollRef.current === pending) {
            const el = mainRef.current;
            const target =
              pending.scrollTop === 'bottom' ? Math.max(0, el.scrollHeight - el.clientHeight) : pending.scrollTop;
            programmaticScrollRef.current = true;
            el.scrollTop = target;
            pendingScrollRef.current = null;
            lastTopRef.current = target;
            latestScrollTopRef.current = target;
            lastScrollRef.current = { ts: 0, dir: 0 };
            if (programmaticTimerRef.current) window.clearTimeout(programmaticTimerRef.current);
            programmaticTimerRef.current = window.setTimeout(() => {
              programmaticScrollRef.current = false;
            }, 180);
            saveLastState(book, chapterIdx, target);
          }
        }, 80);
        return () => window.clearTimeout(timer);
      }, [book, chapterIdx]);

      // Throttled save while the user scrolls the current chapter.
      function onScrollBody() {
        if (!book) return;
        const top = mainRef.current ? mainRef.current.scrollTop : 0;
        latestScrollTopRef.current = top;
        if (programmaticScrollRef.current) {
          // Landing on the bottom of the previous chapter is programmatic; it
          // must not be mistaken for a downward gesture that triggers auto-next.
          lastTopRef.current = top;
          lastScrollRef.current = { ts: 0, dir: 0 };
          if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
          saveTimerRef.current = window.setTimeout(() => {
            saveLastState(book, chapterIdx, mainRef.current ? mainRef.current.scrollTop : top);
          }, 120);
          return;
        }
        lastScrollRef.current = { ts: Date.now(), dir: top >= lastTopRef.current ? 1 : -1 };
        lastTopRef.current = top;
        if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = window.setTimeout(() => {
          saveLastState(book, chapterIdx, mainRef.current ? mainRef.current.scrollTop : 0);
        }, 600);
      }

      useEffect(() => {
        const flush = () => {
          const latest = latestRef.current;
          if (latest.book) {
            saveLastState(latest.book, latest.chapterIdx, latestScrollTopRef.current);
          }
        };
        window.addEventListener('pagehide', flush);
        return () => window.removeEventListener('pagehide', flush);
        // eslint-disable-next-line react-hooks/exhaustive-deps
      }, []);

      // Right-sidebar quick-view panes may unmount whenever the session changes,
      // a tab is hidden or the sidebar collapses. Flush the latest position and
      // release pending timers so the next pane/restart resumes exactly here.
      useEffect(() => {
        return () => {
          if (saveTimerRef.current) {
            window.clearTimeout(saveTimerRef.current);
            saveTimerRef.current = null;
          }
          if (programmaticTimerRef.current) window.clearTimeout(programmaticTimerRef.current);
          if (hintTimerRef.current) window.clearTimeout(hintTimerRef.current);
          const latest = latestRef.current;
          if (latest.book) saveLastState(latest.book, latest.chapterIdx, latestScrollTopRef.current);
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
      }, []);

      // Restore a saved wallpaper, and release its object URL when it changes.
      useEffect(() => {
        let alive = true;
        idbGet(IMAGE_KEY)
          .then((record) => {
            if (alive && record && record.blob) setBgUrl(URL.createObjectURL(record.blob));
          })
          .catch(() => {
            /* no wallpaper saved */
          });
        return () => {
          alive = false;
        };
      }, []);

      useEffect(() => {
        if (!bgUrl) return undefined;
        return () => URL.revokeObjectURL(bgUrl);
      }, [bgUrl]);

      // Drop cached chapters when the book changes.
      useEffect(() => {
        chapterCacheRef.current.clear();
      }, [book]);

      // Build/release the picture for a scanned PDF page (one mounted image keeps memory bounded).
      useEffect(() => {
        let alive = true;
        let url = '';
        const scan = chapter && chapter.scan;
        if (!scan) {
          setScanUrl('');
          return undefined;
        }
        Promise.resolve(scanImageUrl(scan))
          .then((created) => {
            if (!alive) {
              if (created) URL.revokeObjectURL(created);
              return;
            }
            url = created;
            setScanUrl(created);
          })
          .catch(() => {
            if (alive) setScanUrl('');
          });
        return () => {
          alive = false;
          if (url) URL.revokeObjectURL(url);
        };
      }, [chapter]);

      useEffect(() => {
        advancingRef.current = false;
      }, [chapterIdx, book]);

      useEffect(() => {
        if (!autoHint) return undefined;
        const timer = window.setTimeout(() => setAutoHint(''), 2600);
        hintTimerRef.current = timer;
        return () => window.clearTimeout(timer);
      }, [autoHint]);

      // When the reader scrolls past the end of a chapter, continue into the next one on its own.
      useEffect(() => {
        if (!book || !settings.autoNext) return undefined;
        const target = sentinelRef.current;
        const root = mainRef.current;
        if (!target || !root) return undefined;
        if (typeof IntersectionObserver === 'undefined') return undefined;
        const observer = new IntersectionObserver(
          (entries) => {
            if (!entries[0] || !entries[0].isIntersecting) return;
            if (programmaticScrollRef.current) return;
            const rec = lastScrollRef.current;
            const freshlyScrolled = Date.now() - rec.ts < 1600 && rec.dir > 0;
            const overflowing = root.scrollHeight > root.clientHeight + 48;
            if (!freshlyScrolled || !overflowing) return;
            if (advancingRef.current) return;
            if (chapterIdx >= book.chapters.length - 1) return;
            advancingRef.current = true;
            window.setTimeout(() => {
              advancingRef.current = false;
              gotoChapter(chapterIdx + 1);
              setAutoHint('已自动进入下一章 · 点此关闭自动续读');
            }, 130);
          },
          { root, rootMargin: '0px 0px 200px 0px', threshold: 0.01 },
        );
        observer.observe(target);
        return () => observer.disconnect();
        // eslint-disable-next-line react-hooks/exhaustive-deps
      }, [book, settings.autoNext, chapterIdx]);

      // Stop background animation work while the reader panel is not visible.
      useEffect(() => {
        const onVisibility = () => setDocHidden(!!document.hidden);
        document.addEventListener('visibilitychange', onVisibility);
        return () => document.removeEventListener('visibilitychange', onVisibility);
      }, []);

      function openBuffer(buffer, name, restore) {
        if (busy) return;
        // Persist where we were in the previous document before switching.
        const previous = latestRef.current.book;
        if (previous) {
          saveLastState(previous, latestRef.current.chapterIdx, latestScrollTopRef.current);
        }
        setBusy(true);
        setError('');
        // Yield one frame so the "opening" state paints before the synchronous parse starts.
        window.setTimeout(() => {
          try {
            const parsed = parseAny(buffer, name || '');
            parsed.fileName = name || '';
            parsed.source = buffer;
            parsed.bookId = bookIdFor(name || '', buffer.byteLength);
            chapterCacheRef.current.clear();
            const startIdx =
              restore && typeof restore.chapterIdx === 'number'
                ? Math.max(0, Math.min(restore.chapterIdx, parsed.chapters.length - 1))
                : 0;
            // Parse the target chapter before committing, so a failure never leaves a half-switched book.
            const first = fetchChapter(parsed, startIdx);
            setBook(parsed);
            setChapterIdx(startIdx);
            setChapter(first);
            setError('');
            setBusy(false);
            latestScrollTopRef.current = restore && restore.scrollTop > 0 ? restore.scrollTop : 0;
            if (restore && restore.scrollTop > 0) {
              pendingScrollRef.current = { idx: startIdx, scrollTop: restore.scrollTop };
            }
            saveLastState(parsed, startIdx, restore && restore.scrollTop ? restore.scrollTop : 0);
            pushRecent({
              id: parsed.bookId,
              name: parsed.fileName,
              title: parsed.title,
              kind: parsed.kind,
              size: buffer.byteLength,
              lastOpened: Date.now(),
            }).then(setRecent);
          } catch (e) {
            setBusy(false);
            setError('无法打开 ' + (name || 'EPUB') + '：' + (e && e.message ? e.message : String(e)));
          }
        }, 30);
      }

      function onPickFile(event) {
        const file = event.target.files && event.target.files[0];
        if (!file) return;
        const reader = new FileReader();
        reader.onload = () => openBuffer(reader.result, file.name);
        reader.onerror = () => setError('读取文件失败');
        reader.readAsArrayBuffer(file);
        event.target.value = '';
      }

      function onDrop(event) {
        event.preventDefault();
        const file = event.dataTransfer && event.dataTransfer.files && event.dataTransfer.files[0];
        if (!file) return;
        const reader = new FileReader();
        reader.onload = () => openBuffer(reader.result, file.name);
        reader.onerror = () => setError('读取文件失败');
        reader.readAsArrayBuffer(file);
      }

      function gotoChapter(index, opts) {
        if (!book) return;
        const clamped = Math.max(0, Math.min(book.chapters.length - 1, index));
        const landBottom = !!(opts && opts.land === 'bottom') && clamped > 0;
        try {
          const parsed = cachedChapter(book, clamped);
          setChapter(parsed);
          setChapterIdx(clamped);
          setError('');
          if (mainRef.current) {
            programmaticScrollRef.current = true;
            mainRef.current.scrollTop = 0;
            lastTopRef.current = 0;
            lastScrollRef.current = { ts: 0, dir: 0 };
            if (programmaticTimerRef.current) window.clearTimeout(programmaticTimerRef.current);
            programmaticTimerRef.current = window.setTimeout(() => {
              programmaticScrollRef.current = false;
            }, 180);
          }
          // Boundary hand-off: entering the previous chapter from below lands at
          // its end, so continued upward scrolling reads backwards seamlessly.
          pendingScrollRef.current = landBottom ? { idx: clamped, scrollTop: 'bottom' } : null;
          latestScrollTopRef.current = 0;
          saveLastState(book, clamped, 0);
        } catch (e) {
          setError('读取章节失败：' + (e && e.message ? e.message : String(e)));
        }
      }

      /** A wheel/trackpad gesture that keeps pulling upward at a chapter's top flips to the previous chapter. */
      function onReaderWheel(event) {
        if (!book) return;
        const el = mainRef.current;
        if (!el || programmaticScrollRef.current) return;
        if (!shouldTurnPrevious(el.scrollTop, event.deltaY, chapterIdx)) return;
        const now = Date.now();
        if (now - turnCooldownRef.current < TURN_COOLDOWN_MS) return;
        turnCooldownRef.current = now;
        if (event.cancelable && typeof event.preventDefault === 'function') event.preventDefault();
        gotoChapter(chapterIdx - 1, { land: 'bottom' });
      }

      function applyJump() {
        const n = parseInt(String(jump).replace(/\D+/g, ''), 10);
        if (!book) return;
        if (!n || n < 1 || n > book.chapters.length) {
          setError('请输入 1 – ' + book.chapters.length + ' 之间的章节号');
          return;
        }
        gotoChapter(n - 1);
        setJump('');
      }

      const p = presetOf(settings.bg);
      const fontStack = '"' + settings.fontFamily + '", "Microsoft YaHei", PingFang SC, sans-serif';
      const paragraphs = useMemo(
        () => (chapter.body ? chapter.body.split(/\n{2,}/) : []),
        [chapter.body],
      );

      /**
        * Quick Look compact toolbar: occupies one slim row in DSH's right sidebar.
        * Advanced full-screen controls (font list, chapter jump, wallpaper) stay
        * in the main Reader panel while sharing the same settings and progress.
       */
      function renderQuickLookBar() {
        const compact = 'dsh-reader-btn dsh-reader-btn--compact';
        const style = { borderColor: p.border };
        const presetIndex = Math.max(0, BG_PRESETS.findIndex((preset) => preset.id === settings.bg));
        const cycleBackground = () => {
          const next = BG_PRESETS[(presetIndex + 1) % BG_PRESETS.length];
          setSettings({ ...settings, bg: next.id });
        };
        return El(
          'div',
          { className: 'dsh-reader-bar dsh-reader-bar--quicklook', style: { background: p.chrome, borderColor: p.border } },
          El('button', {
            className: compact,
            style,
            disabled: busy,
            onClick: () => fileRef.current && fileRef.current.click(),
            title: '打开本地书或文档（仅在本机解析，不上传）',
          }, busy ? '…' : '打开'),
          El('input', {
            ref: fileRef,
            type: 'file',
            accept: '.epub,.txt,.md,.markdown,.docx,.doc,.pdf',
            style: { display: 'none' },
            onChange: onPickFile,
          }),
          El('button', {
            className: compact,
            style,
            'data-active': recentOpen ? 'true' : 'false',
            onClick: () => setRecentOpen((open) => !open),
            title: '最近打开过的文件（可恢复到上次进度）',
          }, '最近' + (recent.length ? ' ' + recent.length : '')),
          El('button', {
            className: compact,
            style,
            disabled: !book,
            onClick: () => gotoChapter(chapterIdx - 1),
            title: '上一章',
          }, '上一章'),
          El('button', {
            className: compact,
            style,
            disabled: !book,
            onClick: () => gotoChapter(chapterIdx + 1),
            title: '下一章',
          }, '下一章'),
          El('button', {
            className: compact,
            style,
            onClick: () => setSettings({ ...settings, fontSize: Math.max(12, settings.fontSize - 2) }),
            title: '缩小字号',
          }, 'A−'),
          El('button', {
            className: compact,
            style,
            onClick: () => setSettings({ ...settings, fontSize: Math.min(40, settings.fontSize + 2) }),
            title: '放大字号',
          }, 'A+'),
          El('button', {
            className: 'dsh-reader-swatch dsh-reader-swatch--cycle',
            style: { background: p.bg, borderColor: p.border },
            onClick: cycleBackground,
            title: '切换阅读背景（当前：' + p.label + '）',
            'aria-label': '切换阅读背景，当前' + p.label,
          }),
          El('button', {
            className: compact,
            style,
            'data-active': tocVisible ? 'true' : 'false',
            disabled: !book,
            onClick: () => setShowToc(!showToc),
            title: '显示或隐藏目录（在右侧栏内浮出，不挤压正文）',
          }, '目录'),
          El('button', {
            className: compact,
            style,
            disabled: !book,
            onClick: () => {
              setFocus(true);
              setShowBar(false);
              setShowToc(false);
            },
            title: '隐藏工具栏和目录，只留正文（Esc 或右下角按钮恢复）',
          }, '专注'),
        );
      }

      const barVisible = showBar;
      const tocVisible = showToc && !!book;

      return El(
        'div',
        {
          className: 'dsh-reader-root' + (quicklook ? ' dsh-reader-root--quicklook' : ''),
          'data-reader-mode': quicklook ? 'quicklook' : 'full',
          style: { background: p.bg, color: p.fg, position: 'relative' },
          onDragOver: (event) => event.preventDefault(),
          onDrop,
        },
        El('style', null, CSS),
        bgUrl
          ? El('div', {
              className: 'dsh-reader-bglayer',
              'data-animate': settings.bgImage.animate && !docHidden ? 'true' : 'false',
              style: {
                backgroundImage: 'url("' + bgUrl + '")',
                backgroundSize: settings.bgImage.fit,
                backgroundPosition: settings.bgImage.x + '% ' + settings.bgImage.y + '%',
                transform:
                  !settings.bgImage.animate && settings.bgImage.scale > 100
                    ? 'scale(' + settings.bgImage.scale / 100 + ')'
                    : 'none',
                animationPlayState: docHidden ? 'paused' : 'running',
                willChange: settings.bgImage.animate ? 'transform' : 'auto',
              },
            })
          : null,
        bgUrl
          ? El('div', {
              className: 'dsh-reader-bgdimmer',
              style: { background: 'rgba(0,0,0,' + settings.bgImage.dim / 100 + ')' },
            })
          : null,
        barVisible
          ? (quicklook ? renderQuickLookBar() : El(
              'div',
              { className: 'dsh-reader-bar', style: { background: p.chrome, borderColor: p.border } },
              El('button', {
                className: 'dsh-reader-btn',
                style: { borderColor: p.border },
                disabled: busy,
                onClick: () => fileRef.current && fileRef.current.click(),
                title: '打开本地书或文档（EPUB / TXT / Markdown / Word / PDF）',
              }, busy ? '打开中…' : '打开文件'),
              El('input', {
                ref: fileRef,
                type: 'file',
                accept: '.epub,.txt,.md,.markdown,.docx,.doc,.pdf',
                style: { display: 'none' },
                onChange: onPickFile,
              }),
              El('button', {
                className: 'dsh-reader-btn',
                'data-active': recentOpen ? 'true' : 'false',
                style: { borderColor: p.border },
                onClick: () => setRecentOpen((open) => !open),
                title: '最近打开过的文件（可恢复到上次进度，也可删除记录）',
              }, '最近' + (recent.length ? ' ' + recent.length : '')),
              El('button', {
                className: 'dsh-reader-btn',
                style: { borderColor: p.border },
                disabled: !book,
                onClick: () => gotoChapter(chapterIdx - 1),
                title: '上一章',
              }, '上一章'),
              El('button', {
                className: 'dsh-reader-btn',
                style: { borderColor: p.border },
                disabled: !book,
                onClick: () => gotoChapter(chapterIdx + 1),
                title: '下一章',
              }, '下一章'),
              El('input', {
                className: 'dsh-reader-input',
                style: { borderColor: p.border },
                placeholder: '章节号',
                value: jump,
                onChange: (event) => setJump(event.target.value),
                onKeyDown: (event) => {
                  if (event.key === 'Enter') applyJump();
                },
              }),
              El('button', {
                className: 'dsh-reader-btn',
                style: { borderColor: p.border },
                disabled: !book,
                onClick: applyJump,
              }, '跳转'),
              El('button', {
                className: 'dsh-reader-btn',
                style: { borderColor: p.border },
                onClick: () => setSettings({ ...settings, fontSize: Math.max(12, settings.fontSize - 2) }),
                title: '缩小字号',
              }, 'A−'),
              El('button', {
                className: 'dsh-reader-btn',
                style: { borderColor: p.border },
                onClick: () => setSettings({ ...settings, fontSize: Math.min(40, settings.fontSize + 2) }),
                title: '放大字号',
              }, 'A+'),
              El(
                'select',
                {
                  className: 'dsh-reader-select',
                  style: { borderColor: p.border },
                  value: settings.fontFamily,
                  onChange: (event) => setSettings({ ...settings, fontFamily: event.target.value }),
                  title: '正文字体（浏览器可访问的本机字体；不可用时为常见字体探测列表）',
                },
                fonts.includes(settings.fontFamily)
                  ? null
                  : El('option', { value: settings.fontFamily }, FONT_LABELS[settings.fontFamily] || settings.fontFamily),
                fonts.map((f) => El('option', { key: f, value: f }, FONT_LABELS[f] || f)),
              ),
              El(
                'span',
                { style: { display: 'flex', gap: '6px', alignItems: 'center' } },
                BG_PRESETS.map((preset) =>
                  El('button', {
                    key: preset.id,
                    className: 'dsh-reader-swatch',
                    title: preset.label,
                    'data-active': preset.id === settings.bg ? 'true' : 'false',
                    style: { background: preset.bg, borderColor: p.border },
                    onClick: () => setSettings({ ...settings, bg: preset.id }),
                  }),
                ),
              ),
              El('button', {
                className: 'dsh-reader-btn',
                'data-active': bgPanelOpen || !!bgUrl ? 'true' : 'false',
                style: { borderColor: p.border },
                disabled: bgBusy,
                onClick: () => setBgPanelOpen((open) => !open),
                title: '背景图片：静态 / 动态 / 裁切调整',
              }, bgBusy ? '背景…' : '背景图'),
              El('input', {
                ref: bgInputRef,
                type: 'file',
                accept: 'image/*',
                style: { display: 'none' },
                onChange: onPickBackground,
              }),
              El('button', {
                className: 'dsh-reader-btn',
                'data-active': tocVisible ? 'true' : 'false',
                style: { borderColor: p.border },
                disabled: !book,
                onClick: () => {
                  setShowToc(!showToc);
                  setSettings({ ...settings, tocOpen: !showToc });
                },
                title: '显示或隐藏目录',
              }, '目录'),
              El('button', {
                className: 'dsh-reader-btn',
                style: { borderColor: p.border },
                disabled: !book,
                onClick: () => {
                  setFocus(true);
                  setShowBar(false);
                  setShowToc(false);
                },
                title: '隐藏工具栏和目录，只留正文（Esc 恢复）',
              }, '专注阅读'),
              book
                ? El('span', {
                    title: book.title,
                    style: { fontSize: '12px', opacity: 0.8, maxWidth: '220px', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' },
                  }, book.title)
                : null,
              book
                ? El('span', { className: 'dsh-reader-progress' }, '第 ' + (chapterIdx + 1) + ' / ' + book.chapters.length + ' 章')
                : null,
            ))
          : null,
        error ? El('div', { className: 'dsh-reader-error' }, error) : null,
        El(
          'div',
          { className: 'dsh-reader-body' },
          tocVisible && quicklook
            ? El('div', { className: 'dsh-reader-toc-scrim', onClick: () => setShowToc(false) })
            : null,
          tocVisible
            ? El(TocList, {
                book,
                chapterIdx,
                onSelect: (idx) => {
                  gotoChapter(idx);
                  if (quicklook) setShowToc(false);
                },
                chrome: p.chrome,
                border: p.border,
              })
            : null,
          El(
            'div',
            { className: 'dsh-reader-main', ref: mainRef, onScroll: onScrollBody, onWheel: onReaderWheel },
            book
              ? El(
                  'article',
                  {
                    className: 'dsh-reader-article',
                    style: {
                      fontFamily: fontStack,
                      fontSize: settings.fontSize + 'px',
                      lineHeight: 1.9,
                      ...(chapter.scan || scanUrl ? { maxWidth: '980px' } : {}),
                      ...(bgUrl
                        ? {
                            background: p.id === 'dark' ? 'rgba(24,27,31,0.82)' : 'rgba(252,250,246,0.86)',
                            borderRadius: '10px',
                            paddingTop: '28px',
                            paddingBottom: '64px',
                          }
                        : {}),
                    },
                  },
                  chapter.heading ? El('h1', null, chapter.heading) : null,
                  scanUrl
                    ? El(
                        'div',
                        { className: 'dsh-reader-scanwrap' },
                        El('img', {
                          src: scanUrl,
                          alt: chapter.heading || '扫描页',
                          loading: 'lazy',
                          decoding: 'async',
                        }),
                      )
                    : chapter.scan
                      ? El(
                          'p',
                          { style: { opacity: 0.6 } },
                          chapter.scan.kind === 'unsupported'
                            ? '这一页的图片格式（JPX / JPEG 2000）浏览器暂不支持，可先用 pdf_extract_text 或转换工具导出图片/文本。'
                            : '正在渲染扫描页…',
                        )
                      : paragraphs.length
                        ? paragraphs.map((para, i) => El('p', { key: i }, para))
                        : El('p', { style: { opacity: 0.6 } }, '（本章没有可提取的文字内容）'),
                  book && chapterIdx < book.chapters.length - 1
                    ? El(
                        'div',
                        {
                          className: 'dsh-reader-next',
                          ref: sentinelRef,
                          onClick: () => gotoChapter(chapterIdx + 1),
                          title: '点击进入下一章',
                        },
                        El('div', { className: 'dsh-reader-next-line' }),
                        El('div', { className: 'dsh-reader-next-label' },
                          '下一章：' + (book.chapters[chapterIdx + 1].title || '继续')),
                        El('button', {
                          className: 'dsh-reader-next-auto',
                          onClick: (event) => {
                            event.stopPropagation();
                            setSettings({ ...settings, autoNext: !settings.autoNext });
                          },
                        }, settings.autoNext ? '自动续读：开（点此关闭）' : '自动续读：关（点此开启）'),
                      )
                    : null,
                )
              : El(
                  'div',
                  { className: 'dsh-reader-empty' },
                  El(quicklook ? QuickLookGlyph : Icon, { size: quicklook ? 40 : 56 }),
                  El('div', { style: { fontSize: quicklook ? 14 : 15, fontWeight: 600 } }, quicklook ? '速览' : '还没有打开书籍'),
                  El('button', {
                    className: 'dsh-reader-btn',
                    style: { borderColor: p.border },
                    onClick: () => fileRef.current && fileRef.current.click(),
                  }, '选择本地文件'),
                  El('div', { className: 'dsh-reader-hint' },
                    quicklook
                      ? El(React.Fragment, null,
                          '在右侧栏快速查看本地文档，不切换当前会话。支持 EPUB / TXT / Markdown / Word / PDF，仅在本机解析。',
                          El('br'),
                          '再次点击顶部「速览」可收起；刷新后恢复上次位置。')
                      : El(React.Fragment, null,
                          '支持 EPUB / TXT / Markdown(.md) / Word(.docx/.doc) / PDF；图片扫描型 PDF 会直接按页显示原图。也可以把文件拖进面板；文件只在浏览器内解析，不会上传。',
                          El('br'),
                          '打开后可用工具栏切换字号与本机字体、更换阅读背景色；点「专注阅读」会隐藏工具栏和目录，只保留正文，按 Esc 或右下角按钮恢复。',
                          El('br'),
                          '字体列表来自浏览器可访问的本机字体；若未授权或浏览器不支持，会退回到常见字体探测结果。')),
                  recent.length
                    ? El(
                        'div',
                        { className: 'dsh-reader-recentlist', style: { width: '100%', maxWidth: '420px', marginTop: '6px' } },
                        recent.slice(0, 6).map((entry) =>
                          El(
                            'div',
                            {
                              key: entry.id,
                              className: 'dsh-reader-recentitem',
                              title: entry.name,
                              onClick: () => openRecentEntry(entry),
                            },
                            El('span', { className: 'dsh-reader-recentkind' }, entry.kind || 'file'),
                            El('span', { className: 'dsh-reader-recentname' }, entry.title || entry.name),
                            El('button', {
                              className: 'dsh-reader-recentdel',
                              onClick: (event) => removeRecent(entry, event),
                            }, '×'),
                          ),
                        ),
                      )
                    : null,
                ),
          ),
        ),
        autoHint
          ? El(
              'div',
              {
                className: 'dsh-reader-toast',
                onClick: () => {
                  setSettings((prev) => ({ ...prev, autoNext: false }));
                  setAutoHint('自动续读已关闭');
                },
              },
              autoHint,
            )
          : null,
        recentOpen
          ? El(
              'div',
              {
                className: 'dsh-reader-bgpanel',
                style: { background: p.chrome, borderColor: p.border, color: p.fg },
              },
              El(
                'div',
                { className: 'dsh-reader-bgrow' },
                El('div', { style: { fontWeight: 600 } }, '最近打开'),
                El('button', {
                  className: 'dsh-reader-btn',
                  style: { borderColor: p.border },
                  onClick: () => setRecentOpen(false),
                }, '收起'),
              ),
              recent.length
                ? El(
                    'div',
                    { className: 'dsh-reader-recentlist' },
                    recent.map((entry) =>
                      El(
                        'div',
                        {
                          key: entry.id,
                          className: 'dsh-reader-recentitem',
                          title: entry.name,
                          onClick: () => openRecentEntry(entry),
                        },
                        El('span', { className: 'dsh-reader-recentkind' }, entry.kind || 'file'),
                        El('span', { className: 'dsh-reader-recentname' }, entry.title || entry.name),
                        El('button', {
                          className: 'dsh-reader-recentdel',
                          title: '删除这条记录（连同本地缓存）',
                          onClick: (event) => removeRecent(entry, event),
                        }, '×'),
                      ),
                    ),
                  )
                : El('div', { style: { opacity: 0.65 } }, '还没有打开记录。打开过的文件会自动出现在这里。'),
              El('div', { style: { opacity: 0.6, lineHeight: 1.5 } },
                '每条记录保存了文件副本与阅读进度；删除记录会同时清掉本地缓存。最多保留 20 条。'),
            )
          : null,
        bgPanelOpen
          ? El(
              'div',
              {
                className: 'dsh-reader-bgpanel',
                style: { background: p.chrome, borderColor: p.border, color: p.fg },
              },
              El('div', { style: { fontWeight: 600 } }, '背景图片'),
              El(
                'div',
                { className: 'dsh-reader-bgrow' },
                El('button', {
                  className: 'dsh-reader-btn',
                  style: { borderColor: p.border },
                  disabled: bgBusy,
                  onClick: () => bgInputRef.current && bgInputRef.current.click(),
                }, bgBusy ? '处理中…' : bgUrl ? '更换图片' : '选择图片'),
                El('button', {
                  className: 'dsh-reader-btn',
                  style: { borderColor: p.border },
                  disabled: !bgUrl,
                  onClick: clearBackground,
                }, '清除'),
                El('button', {
                  className: 'dsh-reader-btn',
                  style: { borderColor: p.border },
                  onClick: () => setBgPanelOpen(false),
                  title: '收起',
                }, '收起'),
              ),
              El(
                'div',
                { className: 'dsh-reader-bgrow' },
                El('label', null, '动态'),
                El('input', {
                  type: 'checkbox',
                  checked: !!settings.bgImage.animate,
                  disabled: !bgUrl,
                  onChange: (event) => updateBgImage({ animate: event.target.checked }),
                }),
                El('label', null, '适应'),
                El(
                  'select',
                  {
                    className: 'dsh-reader-select',
                    style: { borderColor: p.border, maxWidth: '96px' },
                    value: settings.bgImage.fit,
                    disabled: !bgUrl,
                    onChange: (event) => updateBgImage({ fit: event.target.value }),
                  },
                  El('option', { value: 'cover' }, '铺满'),
                  El('option', { value: 'contain' }, '完整'),
                ),
              ),
              El(
                'div',
                { className: 'dsh-reader-bgrow' },
                El('label', null, '缩放'),
                El('input', {
                  type: 'range',
                  min: 100,
                  max: 250,
                  step: 5,
                  value: settings.bgImage.scale,
                  disabled: !bgUrl,
                  onChange: (event) => updateBgImage({ scale: Number(event.target.value) }),
                }),
                El('span', null, settings.bgImage.scale + '%'),
              ),
              El(
                'div',
                { className: 'dsh-reader-bgrow' },
                El('label', null, '横向'),
                El('input', {
                  type: 'range',
                  min: 0,
                  max: 100,
                  step: 1,
                  value: settings.bgImage.x,
                  disabled: !bgUrl,
                  onChange: (event) => updateBgImage({ x: Number(event.target.value) }),
                }),
              ),
              El(
                'div',
                { className: 'dsh-reader-bgrow' },
                El('label', null, '纵向'),
                El('input', {
                  type: 'range',
                  min: 0,
                  max: 100,
                  step: 1,
                  value: settings.bgImage.y,
                  disabled: !bgUrl,
                  onChange: (event) => updateBgImage({ y: Number(event.target.value) }),
                }),
              ),
              El(
                'div',
                { className: 'dsh-reader-bgrow' },
                El('label', null, '暗化'),
                El('input', {
                  type: 'range',
                  min: 0,
                  max: 85,
                  step: 5,
                  value: settings.bgImage.dim,
                  disabled: !bgUrl,
                  onChange: (event) => updateBgImage({ dim: Number(event.target.value) }),
                }),
                El('span', null, settings.bgImage.dim + '%'),
              ),
              El(
                'div',
                { style: { opacity: 0.7, lineHeight: 1.5 } },
                '静态图可用「缩放 / 横向 / 纵向」裁切取景；勾选「动态」会让图片缓慢平移缩放；支持 GIF / 动态 WebP 原样播放。图片会自动压缩到最长边 2400px 以节省内存。',
              ),
            )
          : null,
        focus
          ? El(
              'div',
              { className: 'dsh-reader-focusbar' },
              El('button', {
                className: 'dsh-reader-btn',
                style: { borderColor: p.border, background: p.chrome },
                onClick: () => {
                  setFocus(false);
                  setShowBar(true);
                  setShowToc(quicklook ? false : settings.tocOpen);
                },
              }, '退出专注'),
            )
          : null,
      );
    }

    /** Build the compact trigger rendered in every conversation's session header. */
    function createQuickLookTrigger(ctx) {
      return function QuickLookTrigger() {
      const onClick = (event) => {
        if (event && typeof event.preventDefault === 'function') event.preventDefault();
        try {
          toggleQuickLook(ctx.sidebarRight);
        } catch (e) {
          console.error('[dsh-reader] 速览面板打开失败：', e);
        }
      };
      return El(
        React.Fragment,
        null,
        El('style', null, QUICKLOOK_TRIGGER_CSS),
        El(
          'button',
          {
            type: 'button',
            className: 'dsh-reader-quicklook-trigger',
            'data-reader-quicklook-trigger': '',
            'aria-label': '速览：在右侧边栏打开，不切换当前会话',
            title: '速览 · 在右侧边栏打开，不离开当前会话（再次点击收起）',
            onClick,
          },
          El(QuickLookGlyph, { size: 15 }),
          El('span', null, '速览'),
        ),
        );
      };
    }

    /** Right-sidebar Quick Look body; shares IndexedDB/settings with the main Reader panel. */
    function QuickLookPane() {
      return El(ReaderPanel, { quicklook: true });
    }

    const QUICKLOOK_TAB_DEFINITION = {
      id: QUICKLOOK_TAB_ID,
      kind: QUICKLOOK_TAB_KIND,
      priority: 'extension',
      // Do not keepMounted: only the active session should hold a document in memory.
      keepMounted: false,
      title: () => '速览',
      guide: [
        {
          id: QUICKLOOK_GUIDE_ENTRY_ID,
          order: QUICKLOOK_GUIDE_ORDER,
          title: () => '速览',
          description: () => '在右侧边栏快速查看本地文档，不离开当前会话',
          icon: QuickLookGlyph,
        },
      ],
    };

    function apply(ctx) {
      const QuickLookTrigger = createQuickLookTrigger(ctx);
      ctx.slots.inject('sidebar.panellist', () =>
        ctx.slots.register(
          { name: 'sidebar.panellist', id: 'reader', order: 20, label: () => '阅读' },
          Icon,
        ),
      );
      ctx.slots.inject('main', () => ctx.slots.register({ name: 'main', key: 'reader' }, ReaderPanel));

      // 速览：rc.4 右侧 Sidebar 的公开扩展席位。
      // 1) 注册页面类型（右侧栏的“+”/引导页会生成入口卡片）。
      ctx.effect(() => ctx.sidebarRightTabs.register(QUICKLOOK_TAB_DEFINITION), 'dsh-reader: quicklook tab type');
      // 2) 注册该类型在每会话右侧栏中的正文。
      ctx.effect(
        () => ctx.slots.inject('sidebar.right.pane.tab', () =>
          ctx.slots.register({ name: 'sidebar.right.pane.tab', key: QUICKLOOK_TAB_ID }, QuickLookPane),
        ),
        'dsh-reader: quicklook tab body',
      );
      // 3) 在每个会话头部工具区放一个紧凑入口，一键展开右侧栏阅读。
      ctx.effect(
        () => ctx.slots.inject('conversation.session.header.utilities', () =>
          ctx.slots.register(
            { name: 'conversation.session.header.utilities', id: QUICKLOOK_TRIGGER_ID, order: QUICKLOOK_TRIGGER_ORDER },
            QuickLookTrigger,
          ),
        ),
        'dsh-reader: quicklook session trigger',
      );
    }

    return {
      inject: ['slots', 'sidebarRightTabs', 'sidebarRight'],
      apply,
      /** Internal helpers, exposed for offline checks only. */
      __test: {
        unzip,
        inflateRaw,
        joinPath,
        dirOf,
        readFile,
        findEntry,
        parseAny,
        plainParts,
        pdfParts,
        docxParts,
        fetchChapter,
        decodeTextBytes,
        loadSettings,
        saveSettings,
        shouldTurnPrevious,
        toggleQuickLook,
        QUICKLOOK_TAB_ID,
        QUICKLOOK_TAB_KIND,
        QUICKLOOK_TRIGGER_ID,
      },
    };
  },
});
