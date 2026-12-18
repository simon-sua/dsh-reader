// 离线检查：client.js 能被加载，并向 sidebar.panellist / main 注册。
// 用法: node dev-tools/test-registration.cjs
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const clientPath = path.join(__dirname, '..', 'client.js');
const code = fs.readFileSync(clientPath, 'utf8');

let loaded = null;
const sandbox = {
  window: { __ModuleLoader__: { load: (module) => { loaded = module; } } },
  TextDecoder,
  TextEncoder,
  DOMParser: class {},
  console,
  Blob: globalThis.Blob,
};
vm.createContext(sandbox);
vm.runInContext(code, sandbox, { filename: 'client.js' });

const reactStub = {
  createElement: () => null,
  memo: (fn) => fn,
  useState: () => [null, () => {}],
  useEffect: () => {},
  useRef: () => ({ current: null }),
  useMemo: (fn) => fn(),
};
const mod = loaded.factory((name) => {
  if (name === 'react') return reactStub;
  throw new Error('unexpected import: ' + name);
});

const registrations = [];
mod.apply({
  slots: {
    inject: (_key, callback) => callback(),
    register: (options) => {
      registrations.push(options);
      return () => {};
    },
  },
});

const icon = registrations.find((r) => r.name === 'sidebar.panellist');
const panel = registrations.find((r) => r.name === 'main');
if (!icon || icon.id !== 'reader') throw new Error('缺少 sidebar.panellist id=reader 注册');
if (!panel || panel.key !== 'reader') throw new Error('缺少 main key=reader 注册');
if (!mod.__test) throw new Error('缺少 __test 导出');
if (loaded.id !== '@simon-sua/dsh-reader') throw new Error('模块 id 应为 @simon-sua/dsh-reader，实际为 ' + loaded.id);
console.log('OK  registrations:', JSON.stringify(registrations));
console.log('OK  module id:', loaded.id);
