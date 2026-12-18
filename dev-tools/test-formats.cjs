// 离线检查：TXT / Markdown 分章，可选 PDF 文字或扫描页识别。
// 用法: node dev-tools/test-formats.cjs
//       set PDF_FIXTURE=D:\docs\test.pdf && node dev-tools/test-formats.cjs
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const code = fs.readFileSync(path.join(__dirname, '..', 'client.js'), 'utf8');
let loaded = null;
const sandbox = {
  window: { __ModuleLoader__: { load: (m) => { loaded = m; } } },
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
  throw new Error(name);
});
const t = mod.__test;

function arrayBufferOf(bytes) {
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength);
}

function textBytes(text) {
  return arrayBufferOf(new TextEncoder().encode(text));
}

const tx = '前言\n\n第1章 开始\n这是第一章。\n\n第2章 继续\n这是第二章。\n';
const txBook = t.parseAny(textBytes(tx), 'demo.txt');
console.log('OK  TXT chapters:', txBook.chapters.map((c) => c.title).join(' | '));
console.log('OK  TXT body2:', JSON.stringify(t.fetchChapter(txBook, 1).body));

const md = '# 书名\n\n引言\n\n## 第一章\n正文一\n\n## 第二章\n正文二\n';
const mdBook = t.parseAny(textBytes(md), 'demo.md');
console.log('OK  MD chapters:', mdBook.chapters.map((c) => c.title).join(' | '));

const pdf = process.env.PDF_FIXTURE || '';
if (pdf && fs.existsSync(pdf)) {
  const buf = fs.readFileSync(pdf);
  const started = Date.now();
  const book = t.parseAny(arrayBufferOf(buf), path.basename(pdf));
  const first = t.fetchChapter(book, 0);
  console.log(
    'OK  PDF pages:', book.chapters.length,
    'openMs:', Date.now() - started,
    'scan:', first.scan ? first.scan.kind : null,
    'textChars:', first.body.length,
  );
} else {
  console.log('SKIP: 未设置 PDF_FIXTURE');
}

console.log('NOTE: DOCX/DOC 解析依赖浏览器 DOMParser，上面脚本不覆盖（浏览器里实测或加 jsdom 之类的环境）。');
