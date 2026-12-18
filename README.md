# Reader

**在 DeepSeek Harness（DSH）里与桌面上，安静地读完一本书。**

Reader 现在包含两个同源版本：

- **DSH 插件**：纯 JavaScript、零运行时依赖、离线运行，在 DSH 左侧边栏打开阅读面板。
- **跨平台桌面版**：Rust + egui 重写的原生桌面程序，一份源码同时构建 **Windows / macOS / Linux**。

[![Release](https://github.com/simon-sua/dsh-reader/actions/workflows/release.yml/badge.svg)](https://github.com/simon-sua/dsh-reader/actions/workflows/release.yml)
[![CI](https://github.com/simon-sua/dsh-reader/actions/workflows/ci.yml/badge.svg)](https://github.com/simon-sua/dsh-reader/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-2f6f6a.svg)](LICENSE)

![Reader 桌面版：米黄主题阅读《山海之间》](https://raw.githubusercontent.com/simon-sua/dsh-reader/main/docs/screenshots/desktop-paper.png)

<p align="center"><sub>桌面版 v2.1.0 实际界面截图 · 示例文本为原创演示内容</sub></p>

## 下载桌面版

前往 **[GitHub Releases](https://github.com/simon-sua/dsh-reader/releases/latest)** 下载 v2.1.0：

| 平台 | 发布文件 | 使用方式 |
| --- | --- | --- |
| Windows 10/11 x64 | `Reader-2.1.0-windows-x64.zip` | 解压后运行 `Reader.exe`；便携版，无需安装，也不依赖 DSH。 |
| macOS 11+（Apple Silicon / Intel） | `Reader-2.1.0-macos-universal.zip` 或 `.dmg` | zip 解压得到 `Reader.app`，拖入「应用程序」；DMG 打开后拖到 Applications。 |
| Linux x86_64 | `Reader-2.1.0-linux-x86_64.tar.gz` 或 `Reader-2.1.0-linux-amd64.deb` | 解压后 `./dsh-reader`；或 `sudo apt install ./Reader-2.1.0-linux-amd64.deb`。 |

所有产物都在 GitHub Actions 对应的原生系统上构建；发布页附带 `SHA256SUMS.txt`。桌面版不依赖 DSH 版本，也不会上传文件。

> **关于系统签名**：Windows 便携版与 macOS 包未使用商业代码签名证书；macOS 包为 ad-hoc 签名，未经过 Apple 公证。首次打开若被 Gatekeeper 拦截，请在 Finder 中右键 `Reader.app` →「打开」；或仅对从本仓库 Release 下载的文件执行 `xattr -dr com.apple.quarantine /Applications/Reader.app`。Linux `.deb` 需要 Ubuntu 24.04 同代或更新的 glibc；其他发行版可直接用便携 tar.gz（需要 X11/Wayland、OpenGL 与常见字体库）。

## 两个版本能做什么

| 能力 | DSH 插件 v2.1.0 | 桌面版 v2.1.0 |
| --- | --- | --- |
| 格式 | EPUB 2/3、TXT、Markdown、DOCX、旧版 DOC（启发式）、PDF 文字层；扫描 PDF 可显示 JPEG / Flate 位图 | EPUB 2/3、TXT、Markdown、DOCX、旧版 DOC（启发式）、PDF 文字层 |
| 目录与翻章 | 窗口化目录、上一章/下一章、章节号直达；向下滚过章末续入下一章，**在章首继续向上滚/触控板回滑会落到上一章末尾** | 左侧可调宽目录、标题筛选、章节号直达、手动跳章；正文**上下两个方向跨章无缝连续滚动**，前一章、当前章、后一章自然相接 |
| 离线 / 隐私 | 解析全部在浏览器内完成，无网络请求 | 文件只在本机解析；进度、书签、偏好只写入本机配置目录 |
| 外观 | 六种阅读背景、自定义静态/动态背景图（适应、缩放、位置、暗化） | 六种阅读主题（米黄、纯白、护眼、羊皮纸、浅灰、夜间）；选中文本可复制 |
| 字体 | 浏览器可访问的本机字体；不支持时回退常见字体清单 | 跨平台枚举本机字体并即时切换；内置 Noto Sans CJK SC，缺字自动回退；支持放大/缩小与 `Ctrl+0` 复位 |
| 专注阅读 | 隐藏工具栏和目录，保留正文，`Esc` 恢复 | `Ctrl+H` 或按钮进入，`Esc`/右下角退出 |
| 打开文件 | 选择文件或拖入面板 | 原生文件对话框、拖放文件、命令行传路径、启动时自动恢复上次阅读 |
| 最近与进度 | 最近 20 条，保存文件副本到 IndexedDB；每本书独立进度，可在「最近」删除缓存 | 最近 20 条（只记路径，不复制书籍内容）；按书保存章节与滚动位置；可移除记录并清除该书本地进度/书签 |
| 书签 | — | 按书保存章节书签；工具栏「☆ 书签」或 `Ctrl+D` 收藏/取消；目录以 ★ 标出；在书签列表点击跳回章节 |

下面是桌面版连续滚动到**第二章末尾**时的真实截图：第三章标题与正文自然接在下方，状态栏仍显示当前为第 2 / 4 章；继续向下或向上滚动，视口跨过接缝时当前章自动切换，画面不会跳回章首。

![Reader 桌面版连续滚动：第二章末尾自然衔接第三章](https://raw.githubusercontent.com/simon-sua/dsh-reader/main/docs/screenshots/desktop-continuous.png)

![Reader 桌面版夜间主题，书中第二、第三章已加书签](https://raw.githubusercontent.com/simon-sua/dsh-reader/main/docs/screenshots/desktop-dark.png)

<details>
<summary><strong>桌面版快捷键与交互速查</strong></summary>

| 操作 | 快捷键 / 手势 |
| --- | --- |
| 打开文件 | `Ctrl+O`（macOS 为 `Cmd+O`）或工具栏「打开文件」 |
| 拖入文件 | 把文件拖到窗口任意位置，松开即可 |
| 上一章 / 下一章 | `Ctrl+←` / `Ctrl+→` |
| 直达章节 | 工具栏章号输入框输入数字后回车 |
| 放大 / 缩小正文 | `Ctrl+=` / `Ctrl+-`、`Ctrl+鼠标滚轮`、`A+` / `A−` |
| 字号复位 | `Ctrl+0` |
| 专注阅读 | `Ctrl+H`；`Esc` 或右下角「退出专注」恢复 |
| 收藏 / 取消当前章 | `Ctrl+D`，或打开「☆ 书签」面板 |
| 显示 / 隐藏目录 | 工具栏「目录」；左侧边缘可拖动调整宽度 |
| 筛选目录 | 目录顶部输入关键词，只显示标题匹配的章节 |
| 切换正文字体 | 工具栏「字体：…」→ 搜索并选择本机字体 |
| 切换主题 | 工具栏六个色块；当前主题外有描边环 |
| 连续滚动 | 鼠标滚轮、触控板、拖动滚动条或选中文字自动滚动；滚过章末进入下一章，继续向上滚会回到上一章末尾，无需点击翻章 |

</details>

### 桌面版在 v1 基础上的提升

原桌面版是仅 Windows 的 Win32/RichEdit 工程（约 310 KB，只支持单机当前章查看）。v2 **重写了界面层**，保留并改进了纯 Rust 零 GUI 依赖的解析内核：

- **真正跨平台**：GUI 改用 `eframe/egui`（OpenGL 渲染，纯 Rust 生态），移除 `win32.rs` 对 `user32/gdi32/comctl32` 的依赖；一份代码在 Windows、macOS、Linux 原生编译。
- **v2.1 双向无缝跨章**：正文是连续长卷——向下滑自然读到下一章，向上滑回上一章无需点按钮或二次定位。窗口只保留当前章、前一章与前方覆盖视口的少量章节（通常 3 章）；通过预先测量文本布局高度重定位滚动坐标，跨章瞬间原地无缝衔接，不一次性把全书抽进内存。
- **中文不再乱码**：移除 `MultiByteToWideChar` 的 Windows ANSI 依赖，改用 `encoding_rs`。TXT/Markdown 现在在三个平台都支持 UTF-8、带 BOM 的 UTF-16 LE/BE、无 BOM 的 ASCII UTF-16 与 GBK/GB2312（按 GB18030 解码）。
- **记住你读到哪**：每本书独立记录章节与滚动位置，重新启动自动续读；最近记录可点击继续。
- **书签与目录筛选**：按书保存书签、目录星标；上千章的目录只渲染可视区，并可即时按标题筛选。
- **可用的字体系统**：`fontdb` 跨平台枚举本机字体并即时加载；程序内置开源 Noto Sans CJK SC，即使系统没有任何中文字体也能读；缺字自动回退。
- **完整的阅读界面**：六套主题、专注模式、可调宽目录、原生文件对话框、拖放、状态栏与错误提示；读到最后一章末尾会自然显示「全书完」。
- **更稳的解析**：修复纯文本分章把「第二章的正文，……」这类句子误当标题的问题；更严格的章节边界判断。
- **可诊断的发布产物**：保留并扩展 `--check` / `--flat` / `--fonts` / `--dump` 无界面检查；CI 在三种系统上运行单元测试与 CLI 冒烟检查。

### 桌面版已知限制

- 桌面版只呈现文字，不渲染 EPUB 插图、封面与书中 CSS；纯文本优先。
- 扫描型 PDF 在桌面版仍不显示原图（仅抽取文字层，扫描页会看起来为空）；需要直接看扫描页时请用 DSH 插件版。
- 加密 PDF、DRM 保护的 EPUB、ZIP64 EPUB 不支持；桌面版 EPUB 字体/编码以 UTF-8 为主，其他格式限制见下文。
- 旧版 `.doc` 为尽力恢复正文的启发式实现，复杂表格与版式不保证完整。
- 桌面界面文案为中文；未提供系统级安装器、自动更新或公证签名。

## 安装 DSH 插件

要求：DeepSeek Harness **0.3.0-rc.4**（清单声明 `engines.dsh: ^0.3.0-rc.4`，实际在运行中的 DSH Desktop 0.3.0-rc.4 核验）。插件无 npm 运行时依赖、无构建步骤。

**方式 A：本地目录安装（开发推荐）**

1. 克隆本仓库到固定目录，例如 `git clone https://github.com/simon-sua/dsh-reader.git`。
2. DSH → **Plugins → Add plugin → 选择本地目录**，指向仓库根目录（含 `package.json`）。这是 link 安装，修改 `client.js` 后刷新页面即生效；清单/Host 改动后把 Reader 关→开一次。
3. 侧边栏点击书形图标「阅读」。如果没出现，先刷新一次页面，或在 Plugins 中确认 Reader 已启用。

**方式 B：安装发布包**

- 从 [Releases](https://github.com/simon-sua/dsh-reader/releases/latest) 下载 `dsh-reader-2.1.0.tgz`，通过 DSH 插件管理安装该 tgz；或
- 在已发行到 npm 后，使用插件市场的安装按钮/`Add plugin` 输入包名 `@simon-sua/dsh-reader`。首次发包与市场收录步骤见 [插件发布指南](https://github.com/simon-sua/dsh-reader/blob/main/docs/PUBLISHING.zh-CN.md)。

> 本仓库的发布包名是 `@simon-sua/dsh-reader`（v1 开发包名为 `@local/dsh-reader`）。若之前装过 v1 本地包，请先卸载旧包再装 v2，避免两个 bundle 同时注册 `reader` 槽位。阅读设置键 `dsh-reader-settings-v1` 与 IndexedDB 结构保持兼容。

### 插件 v2.1.0 的优化与修复

- **兼容 DSH 0.3.0-rc.4**：`engines.dsh` 更新为 `^0.3.0-rc.4`，并在升级后的 DSH Desktop 0.3.0-rc.4 运行时核验模块加载与注册。仍只使用公开的 `sidebar.panellist` / `main` 槽位、React `createElement` 与 `ctx.slots`，不依赖旧版 Host 私有接口。
- **上滑回到上一章（边界翻页）**：在非首章顶部继续用滚轮/触控板向上滑（`deltaY < 0`），插件会切到上一章并定位到其末尾；残余滚动惯性可继续向上阅读。落点由程序设置时不会被误判成向下的自动续读手势，避免在两章之间来回弹跳；首章顶部与章中普通滚动不触发。

- **现代与旧式文本编码**：`decodeTextBytes` 依次识别 UTF-8 BOM、UTF-16 LE/BE BOM、无 BOM 的 ASCII UTF-16 零字节模式、严格 UTF-8，最后用 `TextDecoder('gb18030')` 解码旧 GBK/GB2312 小说，不再把中文 txt 解成 `�`。同一解码器也用于 EPUB XHTML/OPF/NCX/nav 与 DOCX XML。
- **分章误判修复**：`CHAPTER_LINE` 原先会把正文中以「第X章」开头的句子（如「第二章的正文，仍然属于第一章。」）当成新章节，导致正文被切碎、真正的下一章消失。现在章节标题必须是不含句读标点的独立短行；桌面 Rust 引擎同步修复。GBK 小说分章回归覆盖此场景。
- **设置读取修复**：背景图横向/纵向位置为 `0`、暗化为 `0` 时，旧版用 `Number(...) || 默认值` 会把合法的 0 当成缺失而重置为 50/20；现在保留 0。字号恢复校验并夹在 12–40；缩放/暗化/位置非法值有安全回退。
- **目录回退更可靠**：EPUB 的 NCX 读取失败、为空或没有可用 `navPoint` 时，才回退到 EPUB3 `nav` 文档；之前只要清单里有 NCX 文件就假定目录成功，不读 nav。书名元数据为空时用文件名兜底。
- **包元数据可发布**：模块 id、`cordis.patch.yml`、包名统一为 `@simon-sua/dsh-reader`；补齐许可证、仓库、关键词、导出与 npm `files` 白名单；中英文 locale 描述与行为保持一致。

**资源约束（两个版本一致的设计原则）**：桌面 EPUB 通过文件 seek 按需读取、按需解压，只缓存少量最近章节、只对滑动窗口排版；插件章节缓存上限 6 章、目录只挂载可视区、扫描图一次只解码一页、背景图先缩放再存。连续阅读能力不会触发「整本预渲染」或「全书 DOM」。

### 插件支持的格式细节

- `.epub`：EPUB 2/3，读取 container → OPF → spine，优先 NCX，回退 nav；只渲染正文文字，不显示插图/封面，不套用书中 CSS；不支持 DRM 加密、ZIP64、非 UTF-8 编码的 XHTML。
- `.txt` / `.md` / `.markdown`：识别中文「第X章/节/回/卷/篇」或 `#` 标题分章；没有标题时按约 7000 字分节。
- `.docx`：读取 `word/document.xml`，按 Heading 样式或章节行分章，保留首行/左缩进与空行；不保留图片、页眉页脚和复杂表格。`.doc` 为 Word 97-2003 OLE 的 UTF-16 启发式正文恢复，失败会提示另存为 `.docx`。这两项依赖浏览器 `DOMParser`，离线 Node 脚本只覆盖到 ZIP/DEFLATE 层。
- `.pdf`：浏览器内自实现对象扫描、FlateDecode、ToUnicode CMap，文字页按页提取；低文字量的页尝试显示 JPEG 或 Flate 灰度/RGB 位图扫描页；JPX（JPEG 2000）显示不支持提示；加密 PDF 拒绝；多栏/表格阅读顺序与少数嵌入字体可能不完美。

### 插件开发与测试

```bash
npm test                    # 4 个离线脚本：注册、ZIP、分章格式、编码/设置回归
npm run pack:plugin         # 生成 dist/dsh-reader-2.1.0.tgz（白名单运行时与说明文件）
```

更详细的架构、存储键与调试方法见 [DEV.md](https://github.com/simon-sua/dsh-reader/blob/main/DEV.md)。插件 `client.js` 仍是零构建的单文件；`dev-tools` 只依赖 Node 内置模块。

## 从源码构建桌面版

要求 Rust 稳定工具链（本项目在 Rust 1.96 验证）、Linux 需 X11/Wayland/OpenGL 开发库；GitHub Actions 的步骤可直接参考 [release.yml](.github/workflows/release.yml)。

```bash
cd desktop
cargo test --release --locked
cargo build --release --locked
./target/release/dsh-reader ./tests/fixtures/sample.epub
```

> 在 Windows GNU 工具链下产物为 `desktop/target/release/dsh-reader.exe`。macOS 上先 `rustup target add aarch64-apple-darwin x86_64-apple-darwin`，分别编译再用 `lipo` 合并；打包脚本见下。

无界面自查（三种平台均可，不打开窗口）：

```bash
dsh-reader --version
dsh-reader --check desktop/tests/fixtures/sample.epub report.txt   # EPUB 结构、目录与章节抽查
dsh-reader --flat  desktop/tests/fixtures/sample.md report.txt     # TXT/MD/DOCX/DOC/PDF 抽取
dsh-reader --dump  book.epub report.txt                            # 列出所有章节及字数
dsh-reader --fonts fonts.txt                                       # 内置字体 + 本机已安装字体
```

打包（发布工作流自动调用）：

```powershell
# Windows，在仓库根目录
pwsh scripts/package-windows.ps1 -Binary desktop/target/release/dsh-reader.exe -Version 2.1.0
```

```bash
# Linux：便携 tar.gz + Debian 包
bash scripts/package-linux.sh desktop/target/release/dsh-reader
# macOS：传入 lipo 合并后的 universal 二进制，输出 ad-hoc 签名的 Reader.app zip 与 dmg
bash scripts/package-macos.sh desktop/target/universal/dsh-reader
```

桌面版状态默认保存在系统配置目录（由 `directories::ProjectDirs` 解析，目录名 `dsh-reader`），文件为 `state.json`。它只包含设置、最近文件路径、章节/滚动位置与书签标题，不含书籍正文、账号或网络凭据。设置环境变量 `DSH_READER_STATE_FILE` 可以指定其他位置，便于便携或自动化测试。测试夹具与图标/截图均可由 `scripts/make-fixtures.mjs`、`scripts/make-icons.py` 重现。

## 仓库结构

```text
.
├─ package.json / cordis.patch.yml / index.js / client.js   # DSH 插件（仓库根即 npm 包根）
├─ locale/  icon.svg                                         # 插件中英文元数据与图标
├─ dev-tools/                                               # 插件离线测试与生成夹具
├─ desktop/
│  ├─ Cargo.toml / Cargo.lock / src/                         # 跨平台 Rust 引擎与 egui 界面
│  ├─ assets/fonts/                                         # 内置 Noto Sans CJK SC 及其 OFL 许可证
│  ├─ assets/icons/                                         # PNG 图标
│  ├─ linux/dsh-reader.desktop                              # Linux 桌面入口
│  └─ tests/fixtures/                                       # 自包含 EPUB/TXT/MD 夹具
├─ scripts/                                                 # 打包、图标生成、夹具生成
├─ docs/                                                    # 插件发布指南、截图、版本说明
├─ assets/                                                  # 应用图标（PNG/ICO/ICNS）与商店图标
├─ .github/workflows/ci.yml, release.yml                    # 三平台测试与发布流水线
├─ README.md  CHANGELOG.md  DEV.md  LICENSE  THIRD_PARTY_NOTICES.md
```

## 发布到 DSH 插件市场

本项目已准备好 npm 包元数据、发布 tgz、GitHub topic 与市场条目草稿。由于 **DSH 生态的市场使用各自的目录**，且当前环境没有 npm 登录凭据，实际 `npm publish` 与向目录仓库提交 PR 需要你按 [docs/PUBLISHING.zh-CN.md](https://github.com/simon-sua/dsh-reader/blob/main/docs/PUBLISHING.zh-CN.md) 操作。首选路径是：发布 npm → 等待新包可解析 → 向 `awesome-dsh-plugin` 提交一个条目文件；你本机安装的 `dshmarket@1.88.2` 正从该目录取数。**收录不等于安全审计或背书**，请自行核对条目与许可证。

## 许可

本项目代码采用 [MIT License](LICENSE)。内置字体与第三方 Rust crates 的许可说明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。原始 Reader 开发版由项目提供者所有的代码、文档、图标与测试素材继续在本仓库中演化。
