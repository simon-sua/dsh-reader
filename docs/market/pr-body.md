### What this adds

Adds `simon-sua/dsh-reader` under **UI Enhancements** (`category: ui`).

Reader is a zero-dependency, offline DSH reading plugin registered in `sidebar.panellist` and `main`. It also ships a compact **Quick Look (速览) panel**: a secondary document-icon button in every conversation's header opens it in that session's right Sidebar via the public `sidebarRightTabs` / `sidebarRight` extensions, so the chat remains visible; clicking again collapses its own tab. Users can open local documents from either surface. It reads EPUB 2/3, TXT, Markdown, DOCX, legacy DOC and PDF; supports table-of-contents navigation, six reading backgrounds, custom static/animated wallpapers, local fonts, focus mode, recent files and per-book progress. Scrolling into the next chapter continues automatically, and pulling upward at the top of a chapter returns to the end of the previous chapter. Files stay in the browser and the plugin makes no network requests.

The same repository also ships an independent cross-platform desktop reader for Windows, macOS and Linux in its GitHub Releases. The DSH plugin runtime itself is only the root `client.js` / `index.js` bundle.

### Why it fits the list

- Root `package.json` declares `dsh.bundle.patch` → `./cordis.patch.yml`; the package has no runtime dependencies or install scripts.
- Declared `engines.dsh: ^0.3.0-rc.4`, verified against DSH Desktop 0.3.0-rc.4.
- UI strings are Chinese; `locale/en.json` and `locale/zh.json` provide both metadata languages.
- Real, working code with an MIT license, README, screenshots, unit tests and CI.

### Validation performed

- `npm test` — registration (including right-Sidebar tab type, guide entry, every-conversation header trigger and open/close toggle), ZIP/DEFLATE, TXT/MD formatting, text encoding (UTF-8/UTF-16/GBK) and settings regression scripts pass on Node 24.
- Live DSH Desktop 0.3.0-rc.4 introspection reports both `reader-quicklook` in `conversation.session.header.utilities` and `@simon-sua/dsh-reader/quicklook` in `sidebar.right.pane.tab` active after hot reload.
- `cargo test --release --locked` — 18 desktop Rust tests, including five scroll-offset/window-rebase tests for two-way continuous chapter scrolling, pass on Windows and run in CI on Windows, macOS and Linux.
- `npm run pack:plugin` produces `dist/dsh-reader-2.3.0.tgz`; actual packed file list is ten whitelisted files (runtime `client.js`, `index.js`, patch, locale metadata, icon, plus package manifest and README/LICENSE/CHANGELOG docs).
- Release assets (including the pinned `dsh-reader-2.3.0.tgz`, desktop builds and `SHA256SUMS.txt`) are attached to tag `v2.3.0`.

### Notes for reviewers

- Repository is new; submitted after the 24-hour repository age requirement.
- No user data or credentials are collected. Optional `icon` and `tarball` fields point only to this repository's GitHub-hosted files.
- This PR adds exactly one file: `data/plugins/simon-sua__dsh-reader.yml`.
