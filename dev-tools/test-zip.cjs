// 离线检查：EPUB ZIP/DEFLATE 解码。
// 用法: set EPUB_FIXTURE=D:\books\test.epub && node dev-tools/test-zip.cjs
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const epub = process.env.EPUB_FIXTURE || '';
if (!epub || !fs.existsSync(epub)) {
  console.log('SKIP: 未设置 EPUB_FIXTURE（指向一个 .epub 文件）');
  process.exit(0);
}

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

const buf = fs.readFileSync(epub);
const files = t.unzip(buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength));
if (files.size < 4) throw new Error('ZIP 条目过少: ' + files.size);
if (!t.findEntry(files, 'META-INF/container.xml')) throw new Error('缺少 META-INF/container.xml');
if (!t.findEntry(files, 'mimetype')) throw new Error('缺少 mimetype');
const container = t.readFile(files, 'META-INF/container.xml');
if (!container || !new TextDecoder().decode(container).includes('rootfile')) {
  throw new Error('container.xml 解析异常');
}
const mimetype = t.findEntry(files, 'mimetype');
if (mimetype.method !== 0) throw new Error('mimetype 应以 store 方式保存');
if (new TextDecoder().decode(t.readFile(files, 'mimetype')) !== 'application/epub+zip') {
  throw new Error('mimetype 内容异常');
}
// Deflated entries must round-trip through the pure-JS inflater.
const opf = t.findEntry(files, 'OEBPS/content.opf') || t.findEntry(files, 'OEBPS/content.opf.xml');
if (opf) {
  const bytes = t.readFile(files, opf === t.findEntry(files, 'OEBPS/content.opf') ? 'OEBPS/content.opf' : 'OEBPS/content.opf.xml');
  if (!new TextDecoder().decode(bytes).includes('<package')) throw new Error('OPF deflate 解压异常');
}
console.log('OK  entries:', files.size);
console.log('OK  container.xml bytes:', container.byteLength);
