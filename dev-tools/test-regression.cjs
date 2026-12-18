// Deterministic offline regressions for v2.3.0:
//   - modern + legacy text decoding (UTF-8 BOM, UTF-16, GBK via GB18030)
//   - README / plain-text splitting after decoding
//   - settings validation, including valid zero values for background crop & dimming
// Usage: node dev-tools/test-regression.cjs   (Node 18+, no dependencies)
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const code = fs.readFileSync(path.join(__dirname, '..', 'client.js'), 'utf8');
const storage = new Map();
let loaded = null;
const sandbox = {
  window: {
    __ModuleLoader__: { load: (m) => { loaded = m; } },
    localStorage: {
      getItem: (key) => (storage.has(key) ? storage.get(key) : null),
      setItem: (key, value) => { storage.set(key, String(value)); },
      removeItem: (key) => { storage.delete(key); },
    },
  },
  TextDecoder,
  TextEncoder,
  DOMParser: class {},
  console,
  Blob: globalThis.Blob,
};
vm.createContext(sandbox);
vm.runInContext(code, sandbox, { filename: 'client.js' });

const mod = loaded.factory((name) => {
  if (name === 'react') {
    return {
      createElement: () => null,
      memo: (fn) => fn,
      useState: () => [null, () => {}],
      useEffect: () => {},
      useRef: () => ({ current: null }),
      useMemo: (fn) => fn(),
    };
  }
  throw new Error('unexpected import: ' + name);
});
const t = mod.__test;
const arrayBufferOf = (bytes) => bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength);

// ----- decoding -----------------------------------------------------------
assert.equal(t.decodeTextBytes(new TextEncoder().encode('中文 UTF-8')), '中文 UTF-8');
assert.equal(
  t.decodeTextBytes(Uint8Array.from([0xef, 0xbb, 0xbf, ...new TextEncoder().encode('带 BOM 的 UTF-8')])),
  '带 BOM 的 UTF-8',
);
const utf16le = Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from('中文标记 Reader', 'utf16le')]);
assert.equal(t.decodeTextBytes(utf16le), '中文标记 Reader');
const bePayload = Buffer.from('中文标记 Reader', 'utf16le');
for (let i = 0; i < bePayload.length; i += 2) [bePayload[i], bePayload[i + 1]] = [bePayload[i + 1], bePayload[i]];
assert.equal(t.decodeTextBytes(Buffer.concat([Buffer.from([0xfe, 0xff]), bePayload])), '中文标记 Reader');
// UTF-16LE without BOM: ASCII high bytes are zero and detectable.
assert.equal(t.decodeTextBytes(Buffer.from('Reader desktop', 'utf16le')), 'Reader desktop');

const gbkHex =
  'b5dad2bbd5c220bfaacabc0ad5e2cac7bec9b0e6d6d0cec4cec4b1bea3acd3c32047424b20b1a3b4e6a1a30a0a' +
  'b5dab6fed5c220bcccd0f80ab5dab6fed5c2b5c4d5fdcec4a1a30a';
const gbk = Buffer.from(gbkHex, 'hex');
assert.equal(
  t.decodeTextBytes(gbk),
  '第一章 开始\n这是旧版中文文本，用 GBK 保存。\n\n第二章 继续\n第二章的正文。\n',
);
const gbkBook = t.parseAny(arrayBufferOf(gbk), '旧版小说.txt');
assert.equal(gbkBook.kind, 'txt');
const titlesOf = (book) => Array.from(book.chapters, (c) => c.title);
assert.deepEqual(titlesOf(gbkBook), ['第一章 开始', '第二章 继续']);
assert.ok(t.fetchChapter(gbkBook, 1).body.includes('第二章的正文'));

const utf16Text = '第一章 开始\nUTF-16 的第一章。\n\n第二章 继续\nUTF-16 的第二章。\n';
const utf16Book = t.parseAny(
  arrayBufferOf(Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from(utf16Text, 'utf16le')])),
  'utf16.txt',
);
assert.deepEqual(titlesOf(utf16Book), ['第一章 开始', '第二章 继续']);
assert.ok(t.fetchChapter(utf16Book, 0).body.includes('UTF-16 的第一章'));
console.log('OK  text decoding: UTF-8 / UTF-8 BOM / UTF-16 LE+BE (BOM and BOM-less) / GBK via GB18030');
console.log('OK  GBK TXT parsed into chapters:', gbkBook.chapters.map((c) => c.title).join(' | '));

// ----- settings -----------------------------------------------------------
const KEY = 'dsh-reader-settings-v1';
storage.set(
  KEY,
  JSON.stringify({
    fontFamily: 'KaiTi',
    fontSize: 999,
    bg: 'dark',
    tocOpen: false,
    autoNext: false,
    bgImage: { mode: 'bogus', fit: 'contain', scale: 125, x: 0, y: 0, dim: 0, animate: true },
  }),
);
let s = t.loadSettings();
assert.equal(s.fontFamily, 'KaiTi');
assert.equal(s.fontSize, 40, 'font size must be clamped to 12..40');
assert.equal(s.bg, 'dark');
assert.equal(s.tocOpen, false);
assert.equal(s.autoNext, false);
assert.deepEqual({ ...s.bgImage }, { mode: 'static', fit: 'contain', scale: 125, x: 0, y: 0, dim: 0, animate: true });

storage.set(KEY, JSON.stringify({ fontFamily: '', fontSize: -3, bg: 'not-a-theme', bgImage: { scale: 0, x: 'bad', y: null, dim: null } }));
s = t.loadSettings();
assert.equal(s.fontFamily, 'Microsoft YaHei');
assert.equal(s.fontSize, 12);
assert.equal(s.bg, 'paper');
assert.equal(s.tocOpen, true);
assert.equal(s.autoNext, true);
assert.deepEqual({ ...s.bgImage }, { mode: 'static', fit: 'cover', scale: 100, x: 50, y: 50, dim: 20, animate: false });

storage.set(KEY, 'not valid json');
assert.equal(t.loadSettings().fontSize, 18);
storage.delete(KEY);
assert.equal(t.loadSettings().bgImage.dim, 20);

t.saveSettings({ ...s, bgImage: { ...s.bgImage, x: 0, dim: 0 } });
assert.ok(storage.get(KEY).includes('"x":0'));
assert.equal(JSON.parse(storage.get(KEY)).bgImage.dim, 0);
console.log('OK  settings: invalid values clamped/fallback; x=0, y=0, dim=0 preserved across reload');

// ----- cross-chapter reading ----------------------------------------------
assert.equal(t.shouldTurnPrevious(0, -1, 2), true, 'pulling upward at the top of chapter 3 flips to chapter 2');
assert.equal(t.shouldTurnPrevious(0, 40, 2), false, 'scrolling back down inside a chapter must not page-turn');
assert.equal(t.shouldTurnPrevious(12, -120, 2), false, 'mid-chapter upward scrolling is ordinary scrolling');
assert.equal(t.shouldTurnPrevious(0, -1, 0), false, 'there is no previous chapter before the first chapter');
const clientSource = fs.readFileSync(path.join(__dirname, '..', 'client.js'), 'utf8');
assert.ok(clientSource.includes('onWheel: onReaderWheel'), 'the reader pane must bind the wheel boundary handler');
assert.ok(clientSource.includes("land: 'bottom'"), 'upward hand-off must restore the previous chapter at its bottom');
assert.ok(clientSource.includes('programmaticScrollRef.current'), 'programmatic landings must be excluded from auto-next');
console.log('OK  chapter boundaries: upward hand-off rule, no previous at first chapter, auto-next guard present');
console.log('All Reader plugin offline regressions passed.');
