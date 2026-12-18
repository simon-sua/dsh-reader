# Reader 插件开发说明

插件是**纯 JavaScript、零运行时依赖**的 DSH Client 插件（Host 半边为空 `apply()`），不需要构建。包名/模块 id 自 v2.1.0 起为 `@simon-sua/dsh-reader`（v1 开发包是 `@local/dsh-reader`）。

| 文件 | 作用 |
| --- | --- |
| `client.js` | 全部逻辑：ZIP/DEFLATE、EPUB、TXT/MD/DOCX/DOC/PDF 解析、阅读器 UI、背景图、最近记录、进度存储、文本编码检测 |
| `index.js` | Host 半边（空 `apply()`） |
| `package.json` | 插件清单（`dsh.bundle.patch`、`dsh.client`、`exports`、`engines.dsh`、npm 白名单） |
| `cordis.patch.yml` | 插入 profile 的 patch 行 |
| `locale/*.json` | 插件管理器里的中英文 `meta.title` / `meta.description` |
| `icon.svg` | 侧边栏与插件页图标 |
| `dev-tools/*.cjs` | 离线自测脚本（Node 运行，不需要浏览器） |
| `scripts/` | `npm test` 入口、tgz 打包、图标/夹具生成和桌面三平台打包脚本 |

## 运行环境

- DSH **0.3.0-rc.4**（已用运行时 `Runtime.getVersion` 核验；`engines.dsh: ^0.3.0-rc.4`），换大版本先核验再改范围。
- 注册点：`sidebar.panellist`（id=`reader`，order=20）+ `main`（key=`reader`）。
- 插件无网络请求、无 npm 依赖；EPUB/DOCX 解析使用自实现的 ZIP+DEFLATE，不依赖 `DecompressionStream` 等浏览器压缩 API；PDF 用自带对象解码 + ToUnicode CMap。旧式中文编码回退使用 `TextDecoder('gb18030')`，现代浏览器与 Node 均支持。

## 开发方式

1. 把仓库根目录放在固定位置，如 `D:\dev\dsh-reader`。
2. DSH → **Plugins → Add plugin → 选择本地目录**（指向含 `package.json` 的仓库根目录）。link 安装下改 `client.js` 刷新页面即可；`index.js`/清单/locale 改动后在 Plugins 页把 Reader 关→开触发重组合。
3. 调试可用 `cordis_inspect` 查 Client → Slots 的 `sidebar.panellist` / `main` 是否 active，或看页面 Console。
4. 要分发时运行 `npm run pack:plugin`，产物为 `dist/dsh-reader-2.1.0.tgz`，只含白名单里的运行时文件与 README/LICENSE/CHANGELOG。

不要直接改 `node_modules` 里的 tgz 安装副本；tgz 安装是拷贝，link 安装才是链接。

## 数据与存储约定（保持向后兼容）

浏览器 IndexedDB（库 `dsh-reader`，store `state`）键：

| Key | 内容 |
| --- | --- |
| `book:<id>` | 文件字节副本 `buffer` + 书名/kind（`id = encodeURIComponent(文件名)|字节数`） |
| `progress:<id>` | 每本书的 `chapterIdx` / `scrollTop` / 时间戳 |
| `recent-files` | `{ items: [{id,name,title,kind,size,lastOpened}] }`，最多 20 条 |
| `bg-image` | 背景图 Blob（最长边 ≤2400px 的 WebP） |

`localStorage` 键 `dsh-reader-settings-v1`：`fontFamily`、`fontSize`（12–40）、`bg`、`tocOpen`、`autoNext`、`bgImage:{mode,fit,scale,x,y,dim,animate}`。v2 未改键名或数据结构；修复了 `x=0 / y=0 / dim=0` 被误重置的读取逻辑，并对历史值做范围校验。旧版单本 `last-book/last-progress` 迁移逻辑保留。

## 关键实现位置（`client.js` 导航）

- `decodeTextBytes`：BOM → 严格 UTF-8 → GB18030 的文本解码，EPUB XML/XHTML、DOCX XML 与纯文本共用。
- `unzip` / `inflateRaw`：ZIP + DEFLATE（EPUB/DOCX 共用）。
- `openEpub` / `chapterText`：container → OPF → spine；NCX 优先，失败/为空回退 EPUB3 nav。
- `plainParts` / `CHAPTER_LINE`：TXT/MD 分章；标题行不得包含句读标点，避免正文句子被误判。
- `docxParts` / `legacyDocExtract`：DOCX 缩进/空行与旧 DOC 启发式。
- `pdfParts` / `pdfContentText` / `parseCMap`：PDF 扫描对象、ObjStm、内容流、ToUnicode；`scanImageUrl` 为扫描位图生成显示用 Blob URL。
- `TocList`：React.memo 窗口化目录，只挂载可视区附近条目。
- `ReaderPanel`：全部 UI 状态；`apply(ctx)` 注册两个槽位。`onReaderWheel` + `shouldTurnPrevious(scrollTop, deltaY, chapterIdx)` 实现章首继续上滑回到上一章；`gotoChapter(index, { land: 'bottom' })` 的落点写入 `pendingScrollRef`，由恢复 effect 在新章节渲染完成后设置到底部。
- `programmaticScrollRef` 与 `onScrollBody` / IntersectionObserver：程序设置滚动位置（恢复进度、回上一章、自动进入下一章）不记为向下用户手势，也不会触发自动续读反弹。`turnCooldownRef` 为边界翻页提供 450ms 防抖；到达上一章底部后，同一次触控板惯性里的剩余向上滚动继续自然消耗在该章内。
- `__test.shouldTurnPrevious` 是纯函数，可离线验证；真实 DOM 滚动/触控板惯性仍依赖浏览器端体验测试。

## 性能约束（低配机器）

- ZIP 条目惰性解压；PDF 页流惰性解码、扫描图一次只挂载一页；
- 目录只渲染可视区附近条目；章节缓存最多 6 章；
- 跨章回读只切换当前挂载的一章，不会把相邻章节同时铺进 DOM、也不会预渲染整本；新增的边界手势只读取上一章文本并维持原有缓存上限；
- 背景图先缩放到 ≤2400px WebP 再存 Blob，不使用 `createImageBitmap` 的系统会退回 `<img>`；
- 设置写入防抖 250ms、进度记录防抖 600ms；背景动画在页面隐藏时暂停、系统减少动态效果时不播放。

打开书籍时不要一次性解压所有条目或所有 PDF 页。

## 离线自测

需要 Node 18+（v2 已在 Node 24.16 验证）。仓库根执行：

```bash
npm test
```

等价于依次执行 `scripts/run-tests.cjs`，默认使用 `dev-tools/fixtures/sample.epub`：

- `test-registration.cjs`：client.js 可加载、模块 id 正确、注册 sidebar/main。
- `test-zip.cjs`：真实 ZIP 读取、mimetype store、DEFLATE 解压（`EPUB_FIXTURE` 可换真实大书）。
- `test-formats.cjs`：TXT/MD 分章；可选 `PDF_FIXTURE` 测文字/扫描页识别。
- `test-regression.cjs`：UTF-8/BOM/UTF-16 LE/BE/无 BOM ASCII UTF-16/GBK→GB18030 解码；GBK 分章不误判正文；设置范围与 0 值保留。夹具由 `node scripts/make-fixtures.mjs` 生成，文本均为自写测试数据。

**未由 Node 覆盖**：DOCX/DOC 的 DOM 解析、完整 React 界面渲染、IndexedDB、字体权限与浏览器内 PDF 显示需在 DSH 页面实测。`node --check client.js` 可做语法检查。

## 与桌面版的关系

`desktop/` 是独立的 Rust 实现（`eframe/egui`），与插件共享产品体验与部分算法思路，但不是同一份运行时代码：插件改动不会自动进入桌面版，反之亦然。`desktop/README.md` 记录了模块划分、跨平台差异与测试方法。桌面版新增的进度/书签等本地状态在 Rust 的 `state.rs`，与浏览器 IndexedDB 不互通。

## 仍可深化

- 插件界面本地化（接入 `ctx.locale`；目前面板文案为中文，locale JSON 仅用于插件管理器元数据）。
- 插件端全文搜索、书签、桌面端扫描 PDF 原图渲染 / OCR 入口。
- 桌面版 PDF/加密文档能力深化；更完整的字体排版（禁则换行、粗体字重等）。
- 商业代码签名与 macOS 公证、自动更新通道。
