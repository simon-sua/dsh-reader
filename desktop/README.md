# Reader desktop v2.3.0

A focused, offline desktop reader for **Windows, macOS and Linux**, written in Rust with an `eframe/egui` interface. It is the cross-platform successor to the original Win32-only RichEdit sample; only the GUI layer was replaced — the zero-dependency EPUB/ZIP/DEFLATE/PDF engine evolved from that project.

![Reader desktop — paper theme](../docs/screenshots/desktop-paper.png)

## Features

- **EPUB 2/3**: container → OPF → spine; NCX or EPUB 3 nav table of contents; on-demand ZIP entry reads through file seeks; only a bounded chapter cache is kept (four rendered chapter objects).
- **True two-way continuous scrolling (v2.1)**: the previous chapter is already laid out above the viewport and the following chapter is already below it. Scrolling or flicking up at the start of a chapter simply enters the end of the previous chapter; scrolling down at the end flows into the next chapter. There is no page-turn click, snap, or jump to the top of the previous chapter.
- **TXT / Markdown / DOCX / legacy DOC / PDF text**: same pure-Rust parsing engine, now with cross-platform text decoding through `encoding_rs` (UTF-8, UTF-16 with BOM, BOM-less ASCII UTF-16, GBK/GB2312 via GB18030).
- **Windowed TOC** with width resizing and instant title filtering for books with over a thousand chapters.
- **Six themes**: paper, white, eye-care green, sepia, light gray and dark. The whole interface, not only the page background, follows the theme.
- **Local fonts**: `fontdb` enumerates installed families on Windows, macOS and Linux; selecting a family loads its Regular face immediately. A bundled **Noto Sans CJK SC** guarantees CJK rendering on machines with no East Asian fonts and acts as the per-glyph fallback for every other font.
- **Resumable reading**: per-book chapter + scroll offset in a small local JSON state file; automatic resume of the last book on launch; up to 20 recent books with individual removal.
- **Bookmarks**: per-book bookmarks with TOC stars and a bookmark window; `Ctrl+D` toggles the current chapter.
- **Focus mode**: hides toolbar, TOC and status bar, leaving the text; restore via `Esc` or the floating button.
- **Comfort and safety**: native file chooser (`rfd`), drag and drop, Ctrl+wheel zoom, manual chapter jumps, atomic state writes, error banner, transient toast notices. Nothing is uploaded; no telemetry or network code exists in the app.

## Run

```bash
dsh-reader path/to/book.epub
```

Or launch with no arguments and choose/drag a file. Supported extensions: `.epub`, `.txt`, `.md`, `.markdown`, `.docx`, `.doc`, `.pdf`.

Headless inspection modes (no window or GPU required):

```bash
dsh-reader --version
dsh-reader --check book.epub report.txt     # metadata, TOC titles, sampled chapter text
dsh-reader --flat notes.md report.txt       # plain/Markdown/Word/PDF extraction
dsh-reader --dump book.epub report.txt      # every chapter title and character count
dsh-reader --fonts fonts.txt                # bundled font + discovered local families
```

Exit status is non-zero for a failed `--check`/`--flat`/`--dump`; errors are also written to the report.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+O` | Open a local file |
| `Ctrl+←` / `Ctrl+→` | Previous / next chapter |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+mouse wheel` | Larger / smaller body text (12–48 logical px) |
| `Ctrl+0` | Reset text size to 20 |
| `Ctrl+H` | Toggle focus mode |
| `Esc` | Leave focus mode |
| `Ctrl+D` | Bookmark / un-bookmark the current chapter |

On macOS, `Ctrl` in these shortcuts means the platform Command key (`Modifiers::COMMAND`).

## How seamless reading stays light

The reader is a continuous scroll of chapters, not a single huge text widget:

1. Only the previous chapter, the current chapter, and enough following chapters to cover the viewport plus a 320 px look-ahead buffer are held as rendered blocks — usually **three chapters**. Very short chapters (poems, PDF pages) may contribute more small blocks up to a hard cap of 12; large chapters never cause the whole book to load.
2. Each block's height is predicted with the same wrapped text layouts the renderer uses. The window is rebased around the new current chapter after the scroll pass; the offset inside that chapter is preserved exactly, so entering either neighbour moves zero pixels.
3. `LoadedBook` caches at most **four** chapter objects in a small bounded FIFO cache. Dropping a rendered block releases its chapter when it is no longer cached. Changing column width, focus mode or font rebuilds only the window's heights, preserving relative reading position.
4. EPUB text stays compressed on disk until its chapter is needed: `Zip::read` seeks directly to the entry's local header, inflates that entry only, and drops raw compressed bytes immediately. Opening a book reads only `container.xml`, the OPF/nav and the starting chapter.
5. Progress is stored as `(chapter, offset inside chapter)` and is upgraded transparently from v2.0 state files. The scroll offset is debounced before atomic JSON writes; no book bytes or rendered text ever enter the state file.

The existing flat-format parsers (TXT/Markdown/Word/PDF) still materialise their decoded or extracted text when opened — that behaviour is unchanged from the original zero-dependency engine. The continuous window does not eagerly pre-extract all their chapters into rendered widgets and does not copy the whole book into the GPU layout; only the bounded visible window is laid out at once.

## State and privacy

`directories::ProjectDirs("io.github", "simon-sua", "dsh-reader")` selects the per-user config directory. `state.json` there stores:

- `settings`: font size, theme id, font family, TOC visibility (the legacy `auto_next` boolean is accepted for v2.0 state compatibility and no longer needed by continuous mode);
- `recent`: key, absolute path, title, kind and timestamp (no book bytes);
- `progress`: chapter index and scroll offset keyed by canonical path;
- `bookmarks`: chapter indexes and titles keyed by canonical path.

Set `DSH_READER_STATE_FILE=/path/state.json` to override the location. Saves are atomic (temp + rename), debounced during scrolling, and also attempted on window close. Removing a recent entry clears that book's local progress and bookmarks; it never deletes the original file. The bundled font adds roughly 16 MB to the binary but avoids requiring users to install CJK fonts.

## Source layout

| File | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point, headless CLI modes |
| `src/lib.rs` | Library exports |
| `src/gui.rs` | All egui UI: toolbar, TOC, sliding-window continuous reader, themes, font picker, bookmark/recent windows, input, height measurement/rebase and unit-tested offset mapping |
| `src/state.rs` | Typed persistent settings/progress/bookmarks and atomic JSON store |
| `src/fonts.rs` | Cross-platform font discovery and bundled Noto font loader |
| `src/zip.rs`, `src/inflate.rs` | ZIP central directory + streaming read, pure-Rust DEFLATE decoder |
| `src/xml.rs`, `src/html.rs` | Tolerant XML/NCX/OPF parsing and XHTML-to-paragraph extraction |
| `src/epub.rs` | EPUB structure and TOC resolution |
| `src/flat.rs`, `src/pdftext.rs` | TXT/MD/DOCX/DOC/PDF parsing and cross-platform decoding |
| `src/win32.rs` | **Removed in v2** (was the Windows-only GUI layer) |

The parsing modules contain no OS-specific calls after the v2 refactor. GUI, persistence and fonts are compiled on all three targets; CI additionally builds universal macOS binaries with `lipo`.

## Build and test

Rust stable (validated with 1.96.0). `Cargo.lock` is committed; every build uses `--locked`.

```bash
cargo test --release --locked
cargo build --release --locked
```

Linux packages needed on Ubuntu for building (runtime also needs a working OpenGL/X11 or Wayland desktop):

```bash
sudo apt-get install -y libxkbcommon-dev libxkbcommon-x11-dev libx11-dev libxcb1-dev \
  libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxcb-xkb-dev \
  libgl1-mesa-dev libegl1-mesa-dev libwayland-dev pkg-config
```

The `screenshot` Cargo feature is for visual regression checks only: it enables eframe's internal `__screenshot` hook. Running `EFRAME_SCREENSHOT_TO=/tmp/shot.png dsh-reader book.epub` with such a build renders two frames to PNG and exits. Release artifacts never enable this feature.

```bash
cargo build --features screenshot
EFRAME_SCREENSHOT_TO=/tmp/reader-shot.png cargo run --features screenshot -- tests/fixtures/sample.epub
```

All fixtures under `tests/fixtures/` are synthetic and regenerated by `node ../scripts/make-fixtures.mjs`; screenshots in the repository use original demonstration prose generated outside the shipped binary. Icon files come from `python ../scripts/make-icons.py`. Debug builds optionally print measured window/scroller values when `DSH_READER_DEBUG_LAYOUT=1` is set; release builds contain neither the diagnostic output nor the `screenshot` hook.

## Packaging

- Windows: `scripts/package-windows.ps1` → portable zip containing `Reader.exe`, icon and notices. No installer or Authenticode signature.
- macOS: build both `aarch64-apple-darwin` and `x86_64-apple-darwin`, merge with `lipo`, then `scripts/package-macos.sh` builds `Reader.app` (Info.plist, ICNS icon, license files), ad-hoc signs it with `codesign`, and creates zip + drag-to-Applications DMG. This is **not Developer ID signed or notarized**; Gatekeeper requires right-click Open or clearing quarantine on first launch.
- Linux: `scripts/package-linux.sh` → portable tar.gz and Debian amd64 package. The portable binary is built on Ubuntu 24.04 in CI; older distributions may need a newer glibc or their own build.

## Known limitations

- Text-first rendering: EPUB images, covers and CSS are not drawn. Scanned/image-only PDF pages are not rendered in the desktop app (the DSH plugin has this capability); PDF decryption/DRM/ZIP64 are unsupported.
- A rendered chapter can itself be very large in an unusual EPUB; the window bounds the number of chapters, not an author's single giant chapter. Splitting oversized spine items is not performed. Flat-format parsing keeps its existing whole-document decoded text (see memory model above).
- PDF text order in multi-column/table layouts and a few embedded-font encodings may be imperfect. Legacy `.doc` recovery is heuristic.
- UI strings are Chinese only; there is no full-text search or synchronization across devices. CJK line breaking is provided by egui and does not implement full kinsoku punctuation prohibition.
- Windows binary uses the console-less GUI subsystem in release; CLI modes still work but stdout is intended mainly for `--version`/`--help` from a terminal. On all platforms the primary CLI contract is the report file.

## License

MIT for Reader code; Noto Sans CJK SC is SIL OFL 1.1. See the repository root `LICENSE` and `THIRD_PARTY_NOTICES.md`.
