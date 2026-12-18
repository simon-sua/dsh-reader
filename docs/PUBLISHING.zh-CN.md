# 把 Reader 发布到 DSH 插件市场

> 适用版本：Reader **2.3.0**。规则核验日期：**2026-12-18**。市场由社区维护、规则会调整，正式提交前请以 [awesome-dsh-plugin 的 contributing.md](https://github.com/awesome-dsh-plugin/awesome-dsh-plugin/blob/main/contributing.md) 与 [dsh-market README](https://github.com/dsh-market/dsh-market#readme) 为准。

## 0. 先弄清两个不同的「发布」

DSH 生态**没有唯一官方市场**，插件上架通常由两件事组成，不要混淆：

| 动作 | 位置 | 作用 |
| --- | --- | --- |
| **发布 npm 包** | `https://registry.npmjs.org/`，包名 `@simon-sua/dsh-reader` | 让插件可以被 `dsh plugin add @simon-sua/dsh-reader` / 市场一键安装。 |
| **提交市场条目** | 目录仓库 [awesome-dsh-plugin/awesome-dsh-plugin](https://github.com/awesome-dsh-plugin/awesome-dsh-plugin)，在 `data/plugins/` 新增一个 YAML | 让插件出现在目录、[dshmarket](https://github.com/dsh-market/dsh-market)（你本机已安装 `dshmarket@1.88.2`）等展示端。 |

`dsh-market/dsh-market` 是市场**应用本身**。它安装在本机后读取精选目录 `awesome-dsh-plugin`；其 README 明确写着：插件上架请到 `awesome-dsh-plugin` 提 PR，**不要**往 `dsh-market/dsh-market` 提交插件条目。

### 已经完成与尚待你执行的部分

| 项目 | 状态 |
| --- | --- |
| 可发布的插件源码、锁定的 DSH 版本范围、离线测试 | ✅ 已完成，见仓库根 [package.json](../package.json)、[client.js](../client.js)、[DEV.md](../DEV.md)。 |
| 带版本号的预构建 tgz、GitHub Release 三平台桌面产物 | ✅ 由本仓库 Release 工作流生成，见 [v2.3.0 Release](https://github.com/simon-sua/dsh-reader/releases/tag/v2.3.0)。 |
| GitHub 仓库公开、topics（含 `dsh-plugin`）、条目草稿 | ✅ 仓库元数据与 [market 草稿](market/awesome-dsh-plugin.yml) 已准备。 |
| `npm publish` | ⏳ **未执行**：当前环境 `npm whoami` 返回 `ENEEDAUTH`，需要你登录 npm 或提供有发布权限的 Granular Access Token。不要把令牌提交或发到公开 Issue。 |
| 向 `awesome-dsh-plugin` 提 PR | ⏳ **未提交**：该目录自动校验要求仓库创建满 **1 天**；新仓库当天提交会被 CI 拒绝。请等满 24 小时后按第 3 步操作，并以你本人 GitHub 身份完成对外投稿。 |

## 1. 发布 npm 包（推荐先做，启用一键安装）

在仓库根目录打开终端（PowerShell 或 bash 均可）：

```powershell
# 1) 登录（交互式输入 npmjs.com 账号密码/一次性验证码；也可自行设置 NODE_AUTH_TOKEN）
npm login
npm whoami                         # 应打印你的 npm 用户名

# 2) 打包前再次验证并检查实际入包文件（运行时代码 + README + LICENSE）
npm test
node scripts/pack-plugin.mjs
npm pack --dry-run

# 3) 公开发布（package.json 已设 publishConfig.access=public，--access public 可显式重申）
npm publish --access public
```

说明：

- 包名是在 npm 上查询为可用的 scope 包 `@simon-sua/dsh-reader`。若你希望改用自己拥有的其它 scope，请同时改 `package.json`、`cordis.patch.yml`、`client.js` 的模块 id，并重跑 `npm test`、重打 Release tgz，三处不一致会导致注册失败。
- `private` 已移除；`engines.dsh` 为 `^0.3.0-rc.4`（实际由运行中的 DSH 0.3.0-rc.4 核验）；`dsh.bundle.patch` 指向 `./cordis.patch.yml`，这是可安装 bundle 的必需声明，不能只保留 `dsh.client`。
- 本项目无原生构建、无 `install`/`postinstall` 脚本，不要添加会触发构建授权的依赖。
- 自动化发布可后续在 npmjs.com 为该包配置 Trusted Publisher（GitHub OIDC）或使用仅对该包有 publish 权限的 Granular Token，只存放在本地环境变量或 CI Secret 中，不写进仓库。第一次发布通常仍需在网页或 CLI 完成登录/2FA。
- **验证发布成功要看 registry 的实际内容**，不要只看命令打印的 `+ @simon-sua/dsh-reader@2.3.0`：

```powershell
npm view "@simon-sua/dsh-reader" version dist-tags dist.tarball
# 可选：检查拉下来的清单确实包含 dsh.bundle.patch
npm view "@simon-sua/dsh-reader@2.3.0" dsh --json
```

若刚发布遇到新包占位/`tarball Not found`/镜像仍显示旧数据：等待几分钟后重新查询；国内镜像可尝试 `curl -X PUT https://registry.npmmirror.com/@simon-sua%2Fdsh-reader/sync`。在 tarball 真正可下载前不要提交目录 PR。

### 立即在 DSH 里试用

优先用 DSH Desktop 的 **Plugins → Add plugin** 输入完整包名和版本 `@simon-sua/dsh-reader@2.3.0`；CLI 等价形式为：

```bash
dsh plugin --profile desktop add @simon-sua/dsh-reader@2.3.0
```

社区指南实测过：pnpm 可能**跳过发布不满 24 小时的最新版**，所以首次验收要显式写 `@2.3.0`。若本机没有 `dsh` 命令，直接用 DSH Desktop 的插件页即可。未发布 npm 前，也可先用 Release 附件 `dsh-reader-2.3.0.tgz` 或本地目录安装验证功能。

## 2. 确认 GitHub Release 与仓库元数据

发布页：<https://github.com/simon-sua/dsh-reader/releases/tag/v2.3.0>。附件应包含：

| 资产 | 用途 |
| --- | --- |
| `dsh-reader-2.3.0.tgz` | DSH 插件包；也是目录条目 `tarball` 字段指向的预构建包。 |
| `Reader-2.3.0-windows-x64.zip` | Windows 便携桌面版。 |
| `Reader-2.3.0-macos-universal.zip`、`.dmg` | macOS Universal 桌面包（ad-hoc 签名，未公证）。 |
| `Reader-2.3.0-linux-x86_64.tar.gz`、`Reader-2.3.0-linux-amd64.deb` | Linux 桌面版。 |
| `SHA256SUMS.txt` | 所有附件 SHA-256。 |

仓库 topics 已添加 `dsh-plugin`、`deepseek-harness`、`dsh`、`epub-reader`、`desktop-app`、`rust`、`egui`。其中 `dsh-plugin` 是目录与多个聚合站发现插件的关键标记。**不要**给仓库添加 `dsh` 之外的误导 topic 或夸张宣传语；维护者会逐项对照源码检查描述。

## 3. 提交到 `awesome-dsh-plugin`（dshmarket 的数据源）

### 3.1 硬性条件（务必先核对）

- [x] 公开 GitHub 仓库，默认分支 `main` 的**根目录**有 `package.json`，声明非空 `dsh.bundle.patch`，且 `cordis.patch.yml` 真实存在；根目录本身即可安装的 bundle。
- [x] 有真实可运行的代码、README、MIT LICENSE、中英文 locale、图标；`npm test` 与桌面版构建/测试通过。
- [x] 仓库 topics 含 `dsh-plugin`。
- [ ] **仓库创建满 1 天（24 小时）**。此项由目录 CI 自动检查，不满足会直接红灯；到期后重跑即可，无需关闭重开。本仓库 `created_at` 为 `2026-12-18T04:25:50Z`（北京时间 2026-12-18 12:25:50），因此最早请在北京时间 **2026-12-19 12:26** 之后提交；可先运行 `gh api repos/simon-sua/dsh-reader --jq .created_at` 再确认。
- [ ] 若走 npm 一键安装：`@simon-sua/dsh-reader@2.3.0` 在 registry 的 `dist-tags.latest` 与 tarball 均可解析。若不发 npm，草稿里的 `tarball:` 指向已上传的版本化 Release tgz，仍可供前端展示预构建安装来源。

### 3.2 只改一个文件

条目文件名必须由仓库 URL 推导：`owner__repo.yml`，这里是 **`data/plugins/simon-sua__dsh-reader.yml`**。仓库里已准备内容完全一致的 [docs/market/awesome-dsh-plugin.yml](market/awesome-dsh-plugin.yml)：

```yaml
url: https://github.com/simon-sua/dsh-reader
name: simon-sua/dsh-reader
category: ui
description:
  en: Offline reading panel inside DSH for EPUB, Markdown, plain text, Word and PDF, with themes, local fonts, focus mode and per-book progress.
  zh: 在 DSH 内离线阅读 EPUB、Markdown、纯文本、Word 与 PDF 的阅读面板，支持主题、本机字体、专注模式和按书保存进度。
icon: https://raw.githubusercontent.com/simon-sua/dsh-reader/main/assets/icon-180.png
tarball: https://github.com/simon-sua/dsh-reader/releases/download/v2.3.0/dsh-reader-2.3.0.tgz
```

- 不要写注释、不要改生成的 `README.md`/`README.zh.md`，也不要顺手改别人的条目；一个 PR 只新增这一个文件（规则上限是 3 条，但新增插件应一条一 PR）。
- `category: ui` 表示界面增强类阅读面板；分类不是完全固定，评审认为更合适会调整，不会因此拒绝。
- `icon` 是可选 GitHub 托管的方形位图（PNG），`tarball` 是可选 GitHub Release `.tgz`。两者都已放在本仓库/Release 中；若你之后改包名或撤掉附件，请同步删除/更新对应字段。
- 如果发布到 npm 后不想让市场优先展示 Release tarball，可以只保留 `icon` 字段并删掉 `tarball`；`dshmarket` 会优先使用验证过的 npm 包。保留版本化 tarball 也没有问题（不要用带版本文件名搭配 `/latest/download/`，那样下次发版会 404）。

### 3.3 用 `gh` 完成 Fork → 分支 → PR

以下命令在仓库根目录的 PowerShell/终端执行，需要 `gh auth login` 已登录你的 GitHub 账号（本机已登录 `simon-sua`）。把 `<你的工作目录>` 换成你希望克隆目录仓库的位置。

```powershell
gh repo fork awesome-dsh-plugin/awesome-dsh-plugin --clone=true --remote=false
# gh 会在当前目录创建 awesome-dsh-plugin 并设置 origin 为你的 fork

Set-Location awesome-dsh-plugin
git checkout -b add-simon-sua-dsh-reader
Copy-Item "..\docs\market\awesome-dsh-plugin.yml" "data\plugins\simon-sua__dsh-reader.yml"

# 只暂存这一个新增文件
git add -- data/plugins/simon-sua__dsh-reader.yml
git status --short
git commit -m "Add simon-sua/dsh-reader"
git push -u origin add-simon-sua-dsh-reader

# gh pr create 会交互询问是否推送到 fork；也可直接用网页在 fork 上 Compare & pull request
gh pr create --repo awesome-dsh-plugin/awesome-dsh-plugin --title "Add simon-sua/dsh-reader" --body-file "..\docs\market\pr-body.md"
```

macOS/Linux 用 `cp ../docs/market/awesome-dsh-plugin.yml data/plugins/simon-sua__dsh-reader.yml`。若你不想用命令行，也可在 GitHub 网页 Fork 该仓库 → 在你的 fork 中进入 `data/plugins` → Add file → Create new file → 文件名 `simon-sua__dsh-reader.yml` → 粘贴上述内容 → Propose changes → 向上游发 Pull request 即可。

也可以在仓库根先预览条目（可选，不要求提交生成的 README）：

```bash
git clone --depth 1 https://github.com/awesome-dsh-plugin/awesome-dsh-plugin.git /tmp/awesome-check
cd /tmp/awesome-check
cp /path/to/dsh-reader/docs/market/awesome-dsh-plugin.yml data/plugins/simon-sua__dsh-reader.yml
npm ci && node scripts/generate-readme.mjs
```

`generate-readme.mjs` 会跑与 CI 相同的条目校验并重建列表。若你按可选步骤改了 README，保持与数据一致或干脆不提交 README 改动。

### 3.4 评审与合并后

- 目录 CI 依次检查：条目数量 → `package.json` 的 `dsh.bundle` → 仓库年龄 ≥1 天 → awesome-lint / 站点构建（locale、日期、截图等格式）。它只验证形式，不等于功能审核。
- 维护者会阅读源码核对描述是否准确（是否真的离线、支持哪些格式、是否无需联网）。如被打上 **`held: author`**：在同一分支推修复，再留**一条**评论说明改了什么即可，不需要重开 PR；只有重新评审才会摘标签。
- 合并后站点与本机 dshmarket 的 `plugins.json` 会在每日刷新周期内收录；市场卡片大约数分钟到一天可见。`dshmarket` 明确声明「只允许安装 awesome-dsh-plugin 精选列表内来源」且「收录 ≠ 背书」。
- 可在 dshmarket/DSH 插件页搜索 `Reader` 或 `simon-sua/dsh-reader` 验证；也可检查目录页面条目链接、npm 映射、图标显示。安装后验证：
  1. Plugins 里出现带图标的 Reader，启停正常、无元数据诊断；
  2. 侧边栏书形图标打开面板，侧边栏/主面板槽位注册成功；
  3. 打开一本 EPUB、TXT（最好含一个 GBK 旧小说）与 PDF，试目录、字号、主题、专注模式、最近记录在刷新后恢复；
  4. 关闭/卸载后入口消失，不留奇怪文件。

## 4. 其它目录与后续维护

- DSH 生态还有 [1024 Store / imsai-sh 目录](https://github.com/imsai-sh/awesome-deepseek-harness-plugins)、dsh.so、dsh.market 等社区聚合。它们不是同一个仓库，规则各自独立；`dsh-plugin` topic 通常会被部分聚合自动发现，但不保证收录，也不要在未读规则时批量投稿。dshmarket 才是你本机当前实际安装的市场应用，以上路线以它为准。
- 升级版本时：改 `package.json` 版本 → 更新 [CHANGELOG.md](../CHANGELOG.md) → 更新 `.github/workflows/release.yml` 的 `READER_VERSION` 与 `docs/release-notes/` → 打新 tag `vX.Y.Z` → `git push origin vX.Y.Z` → `npm publish` → 目录条目通常无需修改（`url` 不变，tarball 若用版本化地址则需更新到新 tag，或改成无版本文件名搭配 `releases/latest/download/`）。
- 任何声称「官方市场」「官方认证」「已审计」的文案都不要写；目录只是社区精选，安全性由用户和作者共同负责。保持源码公开、描述如实、及时响应 Issue 是最有效的维护方式。

## 参考

- [awesome-dsh-plugin 贡献指南（本次核验的上游规则）](https://github.com/awesome-dsh-plugin/awesome-dsh-plugin/blob/main/contributing.md)
- [dsh-market 仓库与其 README「提交你的插件」](https://github.com/dsh-market/dsh-market#readme)
- 本机核验依据：`%USERPROFILE%\.dsh\profiles\desktop\node_modules\dshmarket\package.json` 版本 `1.88.2`；其 `README.zh.md` 列出精选目录来源与「请不要往本仓库提插件条目」。
- 本仓库 [PUBLISHING 配套 PR 正文草稿](market/pr-body.md)、[发布说明](release-notes/v2.3.0.md)。
