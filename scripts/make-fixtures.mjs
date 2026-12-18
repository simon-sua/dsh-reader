// Generates small, self-owned regression fixtures for the plugin and desktop engine.
// Usage: node scripts/make-fixtures.mjs
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const desktopFixtures = path.join(root, 'desktop', 'tests', 'fixtures');
const pluginFixtures = path.join(root, 'dev-tools', 'fixtures');
fs.mkdirSync(desktopFixtures, { recursive: true });
fs.mkdirSync(pluginFixtures, { recursive: true });

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();
function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = CRC_TABLE[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

/** Build a standard ZIP archive. `entries` = [{ name, data, method?: 0|8 }]. */
export function makeZip(entries) {
  const localParts = [];
  const centralParts = [];
  let offset = 0;
  for (const entry of entries) {
    const name = Buffer.from(entry.name, 'utf8');
    const raw = Buffer.isBuffer(entry.data) ? entry.data : Buffer.from(entry.data, 'utf8');
    const method = entry.method ?? 8;
    const compressed = method === 8 ? zlib.deflateRawSync(raw, { level: 9 }) : raw;
    const crc = crc32(raw);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6); // UTF-8 names
    local.writeUInt16LE(method, 8);
    local.writeUInt16LE(0, 10);
    local.writeUInt16LE(0x0021, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(compressed.length, 18);
    local.writeUInt32LE(raw.length, 22);
    local.writeUInt16LE(name.length, 26);
    local.writeUInt16LE(0, 28);
    localParts.push(local, name, compressed);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(method, 10);
    central.writeUInt16LE(0, 12);
    central.writeUInt16LE(0x0021, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(compressed.length, 20);
    central.writeUInt32LE(raw.length, 24);
    central.writeUInt16LE(name.length, 28);
    central.writeUInt16LE(0, 30);
    central.writeUInt16LE(0, 32);
    central.writeUInt16LE(0, 34);
    central.writeUInt16LE(0, 36);
    central.writeUInt32LE(0, 38);
    central.writeUInt32LE(offset, 42);
    centralParts.push(central, name);
    offset += local.length + name.length + compressed.length;
  }
  const centralSize = centralParts.reduce((n, b) => n + b.length, 0);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(entries.length, 8);
  eocd.writeUInt16LE(entries.length, 10);
  eocd.writeUInt32LE(centralSize, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);
  return Buffer.concat([...localParts, ...centralParts, eocd]);
}

const container = `<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>`;
const opf = `<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="bookid">urn:uuid:reader-fixture-0001</dc:identifier>
    <dc:title>Reader 样章：本地阅读</dc:title>
    <dc:creator>Reader 项目</dc:creator>
    <dc:language>zh-CN</dc:language>
    <meta property="dcterms:modified">2026-12-18T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch2" href="text/ch2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/><itemref idref="ch2"/></spine>
</package>`;
const nav = `<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>目录</title></head><body>
<nav epub:type="toc"><ol><li><a href="text/ch1.xhtml">第一章 初见</a></li><li><a href="text/ch2.xhtml">第二章 回声</a></li></ol></nav>
</body></html>`;
const ch1 = `<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>第一章 初见</title><style>.x{color:red}</style></head><body>
<h1>第一章 初见</h1>
<p>第一段正文：这是一本用于自动测试的样章。</p>
<p>Reader &amp; 朋友一起读书。</p>
<p>第二段正文：包含中文标点，和 English words。</p>
</body></html>`;
const ch2 = `<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>第二章 回声</title></head><body>
<h1>第二章 回声</h1>
<p>第二章的正文，用于验证目录跳转与章节读取。</p>
<p>最后一段。</p>
</body></html>`;
const epub = makeZip([
  { name: 'mimetype', data: 'application/epub+zip', method: 0 },
  { name: 'META-INF/container.xml', data: container },
  { name: 'OEBPS/content.opf', data: opf },
  { name: 'OEBPS/nav.xhtml', data: nav },
  { name: 'OEBPS/text/ch1.xhtml', data: ch1 },
  { name: 'OEBPS/text/ch2.xhtml', data: ch2 },
]);
fs.writeFileSync(path.join(desktopFixtures, 'sample.epub'), epub);
fs.writeFileSync(path.join(pluginFixtures, 'sample.epub'), epub);
fs.writeFileSync(path.join(desktopFixtures, 'not-a-book.epub'), 'this is not a zip archive');
fs.writeFileSync(path.join(desktopFixtures, 'not-a-book.txt'), 'plain text that must not be opened as epub');
fs.writeFileSync(path.join(desktopFixtures, 'sample.txt'), '第一章 开始\n这是第一章正文。\n第二段。\n\n第二章 继续\n这是第二章正文。\n');
fs.writeFileSync(path.join(desktopFixtures, 'sample.md'), '# 书名\n\n前言文字。\n\n## 第一章\n正文一。\n\n## 第二章\n正文二。\n');
fs.writeFileSync(path.join(pluginFixtures, 'sample.txt'), '第一章 开始\n这是第一章正文。\n第二段。\n\n第二章 继续\n这是第二章正文。\n');
fs.writeFileSync(path.join(pluginFixtures, 'sample.md'), '# 书名\n\n前言文字。\n\n## 第一章\n正文一。\n\n## 第二章\n正文二。\n');
console.log('fixtures written:', fs.statSync(path.join(desktopFixtures, 'sample.epub')).size, 'bytes EPUB');
