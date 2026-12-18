# Third-party notices

Reader's own source code is released under the MIT License in [LICENSE](LICENSE). The packaged applications also contain the following third-party components.

## Bundled typeface

- **Noto Sans CJK SC Regular** (`desktop/assets/fonts/NotoSansCJKsc-Regular.otf`), from the [Noto CJK project](https://github.com/notofonts/noto-cjk), is redistributed unmodified as the built-in reading font and as the CJK fallback for the interface and user-selected fonts. It is licensed under the **SIL Open Font License, Version 1.1**. The complete license text is in [NotoSansCJK-LICENSE.txt](desktop/assets/fonts/NotoSansCJK-LICENSE.txt) and is copied beside the packaged applications.

## Rust dependencies

Reader's desktop application is built with open-source Rust crates. Their names, exact versions and checksums are pinned in [desktop/Cargo.lock](desktop/Cargo.lock). Major components include:

- [eframe / egui / epaint / glow](https://github.com/emilk/egui) — MIT OR Apache-2.0 (windowing and immediate-mode GUI)
- [winit](https://github.com/rust-windowing/winit) — Apache-2.0 (window creation)
- [rfd](https://github.com/PolyMechanism/rfd) — MIT (native file chooser)
- [fontdb](https://github.com/RazrFalcon/fontdb) — MIT (system font enumeration)
- [encoding_rs](https://github.com/hsivonen/encoding_rs) — Apache-2.0 OR MIT (UTF-16 and GB18030 decoding)
- [serde](https://github.com/serde-rs/serde) / [serde_json](https://github.com/serde-rs/json) — Apache-2.0 OR MIT (local preferences)
- [directories](https://github.com/dirs-dev/directories-rs) — MIT OR Apache-2.0 (per-user config location)

Each crate remains under its own copyright and license. Source distributions and complete license texts are available from the upstream projects and from the corresponding crates on crates.io.

## DSH plugin

The DSH plugin (`client.js`, `index.js`) is plain JavaScript with no bundled third-party libraries and makes no network requests.
