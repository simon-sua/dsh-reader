// Offline registration checks for both Reader surfaces:
//   - main panel + left-sidebar entry
//   - 速览 right-sidebar tab type/body + every-conversation header trigger
// Usage: node dev-tools/test-registration.cjs
const assert = require('node:assert/strict');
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

// Tiny element tree stub: enough to render pure presentational wrappers without a browser.
const reactStub = {
  Fragment: 'Fragment',
  createElement: (type, props, ...children) => ({ type, props: props || {}, children }),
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

const slots = [];
const tabTypes = [];
const effects = [];
let activeTab = null;
let expanded = false;
const sidebarCalls = [];
const sidebarRight = {
  openTab(kind, options) {
    sidebarCalls.push(['openTab', kind, options]);
    activeTab = { id: 'tab-reader-1', kind };
    expanded = true;
  },
  close(tabId) {
    sidebarCalls.push(['close', tabId]);
    if (activeTab && activeTab.id === tabId) activeTab = null;
    expanded = false;
  },
  active: () => activeTab,
  isExpanded: () => expanded,
};
const ctx = {
  effect(fn, label) {
    const dispose = fn();
    effects.push({ label, dispose });
    return dispose;
  },
  sidebarRight,
  sidebarRightTabs: {
    register(definition) {
      assert.ok(!tabTypes.some((registered) => registered.id === definition.id), 'duplicate tab type id');
      tabTypes.push(definition);
      return () => {};
    },
  },
  slots: {
    inject: (_key, callback) => callback(),
    register: (options, component) => {
      const entry = { options, component };
      slots.push(entry);
      return () => {};
    },
  },
};
function findNode(tree, predicate) {
  if (!tree || typeof tree !== 'object') return null;
  if (predicate(tree)) return tree;
  for (const child of tree.children || []) {
    const hit = findNode(child, predicate);
    if (hit) return hit;
  }
  return null;
}

assert.deepEqual(Array.from(mod.inject), ['slots', 'sidebarRightTabs', 'sidebarRight']);
mod.apply(ctx);

const byName = (name) => slots.filter((entry) => entry.options.name === name);
const icon = byName('sidebar.panellist').find((entry) => entry.options.id === 'reader');
const panel = byName('main').find((entry) => entry.options.key === 'reader');
if (!icon || icon.options.label() !== '阅读') throw new Error('缺少 sidebar.panellist id=reader 注册');
if (!panel) throw new Error('缺少 main key=reader 注册');
if (!mod.__test) throw new Error('缺少 __test 导出');
if (loaded.id !== '@simon-sua/dsh-reader') throw new Error('模块 id 应为 @simon-sua/dsh-reader，实际为 ' + loaded.id);

// ----- 速览: right Sidebar tab type + body ---------------------------------
const tab = tabTypes.find((entry) => entry.id === '@simon-sua/dsh-reader/quicklook');
assert.ok(tab, 'right Sidebar tab type must be registered');
assert.equal(tab.kind, 'dsh-reader-quicklook');
assert.equal(tab.priority, 'extension');
assert.equal(tab.keepMounted, false, 'inactive sessions must not keep whole books mounted');
assert.equal(tab.title(), '速览');
assert.equal(tab.guide.length, 1);
assert.equal(tab.guide[0].id, 'reader-quicklook');
assert.ok(tab.guide[0].title().includes('速览'));
assert.ok(tab.guide[0].description().includes('右侧边栏'));
assert.equal(typeof tab.guide[0].icon, 'function');
assert.equal(typeof tab.guide[0].title(), 'string');

const pane = byName('sidebar.right.pane.tab').find((entry) => entry.options.key === tab.id);
assert.ok(pane, 'right Sidebar tab body must be keyed by the definition id');
const paneTree = pane.component();
assert.equal(paneTree.type, panel.component, 'right pane must reuse ReaderPanel');
assert.equal(paneTree.props.quicklook, true, 'right pane must run in compact QuickLook mode');

// ----- 速览: trigger in every conversation header --------------------------
const triggerReg = byName('conversation.session.header.utilities').find((entry) => entry.options.id === 'reader-quicklook');
assert.ok(triggerReg, 'QuickLook trigger must register in conversation.session.header.utilities');
assert.equal(typeof triggerReg.options.order, 'number');
const tree = triggerReg.component();
const button = findNode(tree, (node) => node.type === 'button' && node.props.className === 'dsh-reader-quicklook-trigger');
assert.ok(button, 'conversation header must render a 速览 button');
assert.ok(findNode(tree, (node) => node.type === 'style' && String(node.children[0]).includes('.dsh-reader-quicklook-trigger')));
assert.ok(button.children.some((child) => child.children && child.children.includes('速览')));
assert.ok(button.props['aria-label'].includes('右侧边栏'));
assert.equal(typeof button.props.onClick, 'function');

// Click opens the right Sidebar tab in the current session; clicking again toggles it closed.
button.props.onClick({ preventDefault() {} });
assert.deepEqual(Array.from(sidebarCalls[0]), ['openTab', 'dsh-reader-quicklook', undefined]);
assert.equal(sidebarRight.isExpanded(), true);
button.props.onClick({ preventDefault() {} });
assert.deepEqual(Array.from(sidebarCalls[1]), ['close', 'tab-reader-1']);
assert.equal(sidebarRight.isExpanded(), false);
button.props.onClick({ preventDefault() {} });
assert.equal(sidebarCalls[2][0], 'openTab');

// A different active right-sidebar tab must never be closed by the toggle.
activeTab = { id: 'tab-terminal', kind: 'terminal' };
expanded = true;
assert.equal(mod.__test.toggleQuickLook(sidebarRight), true);
assert.equal(sidebarCalls[3][0], 'openTab');

assert.equal(effects.length, 3, 'tab type, tab body and header trigger are owned effects');
for (const effect of effects) assert.ok(effect.label.startsWith('dsh-reader:'), 'effects should be labelled for cleanup diagnosis');

// Guard the compact-layout details found by real-browser QA.
assert.ok(code.includes('.dsh-reader-root--quicklook .dsh-reader-toc-scroller'), 'QuickLook TOC overlay must target the real TocList class');
assert.ok(code.includes("className: 'dsh-reader-toc-scrim'"), 'QuickLook TOC overlay must render a dismissable scrim');
assert.ok(code.includes("if (quicklook) setShowToc(false)"), 'choosing a chapter in QuickLook mode must close the overlay');
assert.ok(code.includes('saveLastState(latest.book, latest.chapterIdx, latestScrollTopRef.current)'), 'unmount cleanup must flush the latest tracked scroll position');

console.log('OK  registrations:', JSON.stringify(slots.map((entry) => entry.options)));
console.log('OK  module id:', loaded.id);
console.log('OK  quicklook tab:', tab.id, '/', tab.kind, '| guide:', tab.guide[0].title());
console.log('OK  quicklook trigger: opens in right Sidebar, closes only its own active tab, reopens from the header');
console.log('OK  effects:', effects.map((effect) => effect.label).join(' | '));
