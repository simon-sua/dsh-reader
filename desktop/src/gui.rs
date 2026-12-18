//! Cross-platform desktop UI (eframe/egui).
//!
//! Everything in this module is shared by Windows, macOS and Linux: the same
//! toolbar, table of contents, reader canvas, themes, focus mode, bookmarks,
//! font picker and local progress store.

use crate::epub::Book;
use crate::flat::FlatBook;
use crate::fonts::{FontCatalog, LoadedFont, BUNDLED_FONT};
use crate::state::{
    book_key, now_ms, Bookmark, Progress, RecentEntry, Settings, StateStore, BUILTIN_FONT_LABEL,
    DEFAULT_FONT_SIZE, MAX_FONT_SIZE, MIN_FONT_SIZE,
};
use eframe::egui::{
    self, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Key, Layout,
    Margin, Modifiers, Order, RichText, ScrollArea, Sense, Stroke, TextEdit, Vec2,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const READER_FAMILY: &str = "reader";
const MAX_CHAPTER_CACHE: usize = 4;
/// Continuous scrolling keeps only a sliding window of laid-out chapters.
/// Usually that is previous + current + next; very short chapters may pull in
/// more until the viewport and a look-ahead buffer are covered.
const MAX_WINDOW_CHAPTERS: usize = 12;
const SCROLL_LOOKAHEAD: f32 = 320.0;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Theme {
    id: &'static str,
    label: &'static str,
    bg: Color32,
    fg: Color32,
    chrome: Color32,
    border: Color32,
    accent: Color32,
    on_accent: Color32,
    button: Color32,
    hover: Color32,
    muted: Color32,
    heading: Color32,
    dark: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const THEMES: [Theme; 6] = [
    Theme {
        id: "paper",
        label: "米黄",
        bg: rgb(245, 239, 224),
        fg: rgb(56, 50, 42),
        chrome: rgb(236, 227, 208),
        border: rgb(217, 207, 184),
        accent: rgb(40, 102, 97),
        on_accent: rgb(255, 255, 255),
        button: rgb(244, 236, 219),
        hover: rgb(228, 217, 195),
        muted: rgb(122, 112, 96),
        heading: rgb(40, 34, 28),
        dark: false,
    },
    Theme {
        id: "white",
        label: "纯白",
        bg: rgb(255, 255, 255),
        fg: rgb(36, 41, 47),
        chrome: rgb(242, 243, 245),
        border: rgb(216, 220, 225),
        accent: rgb(40, 102, 97),
        on_accent: rgb(255, 255, 255),
        button: rgb(248, 249, 250),
        hover: rgb(232, 236, 240),
        muted: rgb(107, 114, 128),
        heading: rgb(24, 29, 36),
        dark: false,
    },
    Theme {
        id: "green",
        label: "护眼",
        bg: rgb(207, 230, 205),
        fg: rgb(31, 45, 32),
        chrome: rgb(191, 220, 189),
        border: rgb(159, 195, 156),
        accent: rgb(26, 99, 78),
        on_accent: rgb(255, 255, 255),
        button: rgb(220, 238, 218),
        hover: rgb(180, 213, 177),
        muted: rgb(76, 105, 80),
        heading: rgb(24, 40, 26),
        dark: false,
    },
    Theme {
        id: "sepia",
        label: "羊皮纸",
        bg: rgb(233, 217, 184),
        fg: rgb(58, 47, 30),
        chrome: rgb(221, 202, 164),
        border: rgb(196, 177, 138),
        accent: rgb(131, 82, 38),
        on_accent: rgb(255, 255, 255),
        button: rgb(240, 226, 197),
        hover: rgb(213, 191, 150),
        muted: rgb(112, 92, 62),
        heading: rgb(52, 39, 22),
        dark: false,
    },
    Theme {
        id: "gray",
        label: "浅灰",
        bg: rgb(233, 236, 239),
        fg: rgb(37, 41, 47),
        chrome: rgb(221, 225, 230),
        border: rgb(195, 201, 208),
        accent: rgb(40, 102, 97),
        on_accent: rgb(255, 255, 255),
        button: rgb(242, 244, 246),
        hover: rgb(211, 217, 224),
        muted: rgb(95, 105, 118),
        heading: rgb(31, 36, 43),
        dark: false,
    },
    Theme {
        id: "dark",
        label: "夜间",
        bg: rgb(30, 33, 38),
        fg: rgb(215, 217, 221),
        chrome: rgb(39, 43, 49),
        border: rgb(58, 63, 71),
        accent: rgb(109, 184, 173),
        on_accent: rgb(18, 32, 35),
        button: rgb(48, 53, 61),
        hover: rgb(61, 68, 79),
        muted: rgb(138, 146, 158),
        heading: rgb(238, 240, 243),
        dark: true,
    },
];

impl Theme {
    fn by_id(id: &str) -> Theme {
        THEMES.iter().copied().find(|t| t.id == id).unwrap_or(THEMES[0])
    }

    fn tint(&self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(self.accent.r(), self.accent.g(), self.accent.b(), alpha)
    }

    fn error_colors(&self) -> (Color32, Color32) {
        if self.dark {
            (rgb(86, 36, 36), rgb(255, 196, 196))
        } else {
            (rgb(253, 232, 232), rgb(153, 27, 27))
        }
    }

    fn visuals(&self) -> egui::Visuals {
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.dark_mode = self.dark;
        v.panel_fill = self.bg;
        v.window_fill = self.chrome;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.extreme_bg_color = if self.dark { rgb(24, 27, 31) } else { rgb(255, 253, 247) };
        v.faint_bg_color = self.button;
        v.hyperlink_color = self.accent;
        v.selection.bg_fill = self.tint(if self.dark { 100 } else { 64 });
        v.selection.stroke = Stroke::new(1.0, self.fg);
        let r = egui::CornerRadius::same(8);
        v.widgets.noninteractive.bg_fill = self.chrome;
        v.widgets.noninteractive.weak_bg_fill = self.chrome;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.fg);
        v.widgets.noninteractive.corner_radius = r;

        v.widgets.inactive.bg_fill = self.button;
        v.widgets.inactive.weak_bg_fill = self.button;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, self.fg);
        v.widgets.inactive.corner_radius = r;

        v.widgets.hovered.bg_fill = self.hover;
        v.widgets.hovered.weak_bg_fill = self.hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, self.fg);
        v.widgets.hovered.corner_radius = r;

        v.widgets.active.bg_fill = self.hover;
        v.widgets.active.weak_bg_fill = self.border;
        v.widgets.active.bg_stroke = Stroke::new(1.0, self.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.5, self.fg);
        v.widgets.active.corner_radius = r;

        v.widgets.open.bg_fill = self.button;
        v.widgets.open.weak_bg_fill = self.hover;
        v.widgets.open.bg_stroke = Stroke::new(1.0, self.accent);
        v.widgets.open.fg_stroke = Stroke::new(1.0, self.fg);
        v.widgets.open.corner_radius = r;
        v.window_corner_radius = egui::CornerRadius::same(10);
        v.menu_corner_radius = egui::CornerRadius::same(8);
        v
    }
}

// ---------------------------------------------------------------------------
// Books and chapter cache
// ---------------------------------------------------------------------------

enum BookData {
    Epub(Book),
    Flat(FlatBook),
}

impl BookData {
    fn title(&self) -> String {
        match self {
            BookData::Epub(b) => b.title.clone(),
            BookData::Flat(b) => b.title.clone(),
        }
    }

    fn chapter_count(&self) -> usize {
        match self {
            BookData::Epub(b) => b.chapters.len(),
            BookData::Flat(b) => b.chapter_count(),
        }
    }

    fn chapter_title(&self, idx: usize) -> String {
        match self {
            BookData::Epub(b) => b.chapters.get(idx).map(|c| c.title.clone()).unwrap_or_default(),
            BookData::Flat(b) => b.title_of(idx),
        }
    }

    fn chapter_text(&self, idx: usize) -> Result<(String, String), String> {
        match self {
            BookData::Epub(b) => b.chapter_text(idx).map(|t| (t.heading, t.body)),
            BookData::Flat(b) => Ok(b.chapter_text(idx)),
        }
    }
}

fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn load_book_data(path: &Path) -> Result<BookData, String> {
    let ext = ext_of(path);
    match ext.as_str() {
        "epub" => Book::open(path).map(BookData::Epub),
        "txt" | "md" | "markdown" | "docx" | "doc" | "pdf" => {
            let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败: {}", e))?;
            FlatBook::open(path, &bytes, &ext).map(BookData::Flat)
        }
        other => {
            if other.is_empty() {
                Err("无法识别文件类型（缺少扩展名）".to_string())
            } else {
                Err(format!("不支持的文件格式 .{}；支持 EPUB / TXT / Markdown / DOCX / DOC / PDF", other))
            }
        }
    }
}

struct CachedChapter {
    heading: String,
    paragraphs: Vec<String>,
}

impl CachedChapter {
    fn new(heading: String, body: String, kind: &str) -> CachedChapter {
        let raw: Vec<&str> = match kind {
            // EPUB paragraphs are separated by CRLF; PDF extraction emits one line per text run.
            "epub" | "pdf" => body.lines().collect(),
            // TXT/Markdown/DOCX keep the author's blank-line paragraphs (single newlines stay inside one).
            _ => body.split("\n\n").collect(),
        };
        let paragraphs = raw
            .into_iter()
            .map(|p| p.trim_matches(|c| c == '\r' || c == '\n').to_string())
            .filter(|p| !p.trim().is_empty())
            .collect();
        CachedChapter { heading, paragraphs }
    }
}

struct LoadedBook {
    path: PathBuf,
    key: String,
    title: String,
    kind: String,
    inner: BookData,
    titles: Vec<String>,
    cache: Vec<(usize, Arc<CachedChapter>)>,
}

impl LoadedBook {
    fn open(path: &Path) -> Result<LoadedBook, String> {
        let inner = load_book_data(path)?;
        let count = inner.chapter_count();
        if count == 0 {
            return Err("这本书没有可阅读的章节".to_string());
        }
        let titles: Vec<String> = (0..count).map(|i| inner.chapter_title(i)).collect();
        Ok(LoadedBook {
            path: path.to_path_buf(),
            key: book_key(path),
            title: inner.title(),
            kind: ext_of(path),
            inner,
            titles,
            cache: Vec::new(),
        })
    }

    fn chapter(&mut self, idx: usize) -> Result<Arc<CachedChapter>, String> {
        if let Some((_, chapter)) = self.cache.iter().find(|(i, _)| *i == idx) {
            return Ok(chapter.clone());
        }
        let (heading, body) = self.inner.chapter_text(idx)?;
        let chapter = Arc::new(CachedChapter::new(heading, body, &self.kind));
        self.cache.push((idx, chapter.clone()));
        if self.cache.len() > MAX_CHAPTER_CACHE {
            self.cache.remove(0);
        }
        Ok(chapter)
    }

    fn bookmarked_chapters(&self, bookmarks: &std::collections::HashMap<String, Vec<Bookmark>>) -> HashSet<usize> {
        bookmarks
            .get(&self.key)
            .map(|list| list.iter().map(|b| b.chapter).collect())
            .unwrap_or_default()
    }
}

fn abbrev(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn fade(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Map a global scroll offset inside the rendered window to the canonical
/// `(slot position, offset inside that chapter)`. The first chapter whose span
/// contains the viewport's top edge is current; at an exact boundary this is
/// the following chapter, which is what lets the sliding window rebase without
/// moving a single pixel.
fn locate_offset(heights: &[f32], offset: f32) -> Option<(usize, f32)> {
    let last = heights.len().saturating_sub(1);
    let mut accumulated = 0.0f32;
    for (pos, raw) in heights.iter().enumerate() {
        let height = raw.max(1.0);
        if offset < accumulated + height - 0.01 || pos == last {
            return Some((pos, (offset - accumulated).clamp(0.0, height)));
        }
        accumulated += height;
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LayoutKey {
    width_bits: u32,
    font_size_bits: u32,
    font_generation: u64,
}

#[derive(Clone)]
struct WindowSlot {
    index: usize,
    chapter: Arc<CachedChapter>,
    /// Predicted layout height in logical pixels. The renderer allocates the
    /// same amount, which makes window rebasing exact and jump-free.
    height: f32,
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

pub struct ReaderApp {
    store: StateStore,
    settings: Settings,
    catalog: FontCatalog,
    font_generation: u64,
    book: Option<LoadedBook>,
    current: Option<Arc<CachedChapter>>,
    window: Vec<WindowSlot>,
    window_layout: Option<LayoutKey>,
    viewport_height: f32,
    cur: usize,
    /// Canonical reading position: vertical offset inside the current chapter.
    /// This is what gets persisted; the window can slide without changing it.
    scroll_offset: f32,
    focus_mode: bool,
    jump_text: String,
    toc_filter: String,
    toc_indices: Vec<usize>,
    toc_scroll_to: Option<usize>,
    recent_open: bool,
    fonts_open: bool,
    font_filter: String,
    bookmarks_open: bool,
    error: Option<String>,
    notice: Option<(String, Instant)>,
    dirty: bool,
    dirty_since: Option<Instant>,
    last_persist_attempt: Instant,
}

fn app_icon() -> egui::IconData {
    const S: usize = 64;
    let mut rgba = vec![0u8; S * S * 4];
    for y in 0..S {
        for x in 0..S {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Rounded square teal tile with an open paper-coloured book.
            let dx = (fx - 32.0).abs();
            let dy = (fy - 32.0).abs();
            let qx = (dx - 22.0).max(0.0);
            let qy = (dy - 22.0).max(0.0);
            if qx * qx + qy * qy > 6.0 * 6.0 {
                continue;
            }
            let mut color = rgb(47, 111, 106);
            let page = fx > 14.0 && fx < 50.0 && fy > 18.0 && fy < 47.0;
            if page {
                color = rgb(247, 243, 232);
                let line = fy > 24.0 && fy < 41.0 && ((fy as i32 - 24) % 4 == 0) && (fx > 18.0 && fx < 30.0 || fx > 35.0 && fx < 47.0);
                if line {
                    color = rgb(109, 125, 119);
                }
                if (fx - 32.0).abs() < 1.2 {
                    color = rgb(47, 111, 106);
                }
            }
            let i = (y * S + x) * 4;
            rgba[i] = color.r();
            rgba[i + 1] = color.g();
            rgba[i + 2] = color.b();
            rgba[i + 3] = 255;
        }
    }
    egui::IconData { rgba, width: S as u32, height: S as u32 }
}

pub fn run(initial_file: Option<PathBuf>) -> i32 {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Reader")
            .with_inner_size([1180.0, 820.0])
            .with_min_inner_size([700.0, 500.0])
            .with_icon(Arc::new(app_icon())),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Reader",
        options,
        Box::new(move |cc| Ok(Box::new(ReaderApp::new(cc, initial_file)))),
    );
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("Reader: unable to start the desktop window: {e}");
            1
        }
    }
}

impl ReaderApp {
    fn new(cc: &eframe::CreationContext<'_>, initial_file: Option<PathBuf>) -> ReaderApp {
        let ctx = &cc.egui_ctx;
        ctx.style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            s.spacing.interact_size.y = 28.0;
            s.spacing.scroll.bar_width = 9.0;
            s.spacing.scroll.floating = false;
            s.spacing.window_margin = Margin::same(12);
            s.animation_time = 0.12;
        });
        let store = StateStore::load();
        let settings = store.data.settings.clone();
        let catalog = FontCatalog::discover();
        let mut app = ReaderApp {
            store,
            settings,
            catalog,
            font_generation: 0,
            book: None,
            current: None,
            window: Vec::new(),
            window_layout: None,
            viewport_height: 640.0,
            cur: 0,
            scroll_offset: 0.0,
            focus_mode: false,
            jump_text: String::new(),
            toc_filter: String::new(),
            toc_indices: Vec::new(),
            toc_scroll_to: None,
            recent_open: false,
            fonts_open: false,
            font_filter: String::new(),
            bookmarks_open: false,
            error: None,
            notice: None,
            dirty: false,
            dirty_since: None,
            last_persist_attempt: Instant::now(),
        };
        // Load the saved body font; a family uninstalled since last launch falls back safely.
        let loaded = app.catalog.load(&app.settings.font_family).or_else(|| {
            app.settings.font_family = BUILTIN_FONT_LABEL.to_string();
            app.catalog.load(BUILTIN_FONT_LABEL)
        });
        if let Some(font) = loaded {
            app.apply_loaded_font(ctx, font);
        }
        let theme = Theme::by_id(&app.settings.theme);
        ctx.style_mut(|s| s.visuals = theme.visuals());
        if let Some(path) = initial_file {
            app.open_path(ctx, &path);
        } else if let Some(first) = app.store.data.recent.first().cloned() {
            let path = PathBuf::from(&first.path);
            if path.is_file() {
                app.open_path(ctx, &path);
            }
        }
        app
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        if self.dirty_since.is_none() {
            self.dirty_since = Some(Instant::now());
        }
    }

    fn persist_now(&mut self) {
        self.store.data.settings = self.settings.clone();
        match self.store.save() {
            Ok(()) => {
                self.dirty = false;
                self.dirty_since = None;
            }
            Err(e) => {
                self.dirty = false;
                self.dirty_since = None;
                self.error = Some(format!("保存阅读状态失败：{e}"));
            }
        }
        self.last_persist_attempt = Instant::now();
    }

    fn tick_persist(&mut self, ctx: &egui::Context) {
        if self.dirty {
            let due = self.dirty_since.map(|t| t.elapsed() >= Duration::from_millis(650)).unwrap_or(true);
            if due && self.last_persist_attempt.elapsed() >= Duration::from_millis(300) {
                self.persist_now();
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
    }

    fn apply_loaded_font(&mut self, ctx: &egui::Context, loaded: LoadedFont) {
        self.font_generation = self.font_generation.wrapping_add(1);
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "reader_body".to_owned(),
            Arc::new(FontData { font: loaded.bytes, index: loaded.index, tweak: Default::default() }),
        );
        fonts.font_data.insert(
            "reader_cjk_fallback".to_owned(),
            Arc::new(FontData::from_static(BUNDLED_FONT)),
        );
        fonts
            .families
            .entry(FontFamily::Name(READER_FAMILY.into()))
            .or_default()
            .extend(["reader_body".to_owned(), "reader_cjk_fallback".to_owned()]);
        // Toolbar, dialogs and status text also need CJK glyphs.
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&family) {
                list.push("reader_cjk_fallback".to_owned());
            }
        }
        ctx.set_fonts(fonts);
    }

    fn body_family() -> FontFamily {
        FontFamily::Name(READER_FAMILY.into())
    }

    fn set_notice(&mut self, msg: impl Into<String>) {
        self.notice = Some((msg.into(), Instant::now()));
    }

    // ----- book lifecycle -------------------------------------------------

    fn record_progress(&mut self) {
        let (Some(book), Some(_)) = (self.book.as_ref(), self.current.as_ref()) else { return };
        let key = book.key.clone();
        let offset = self.scroll_offset;
        let chapter = self.cur;
        let changed = match self.store.data.progress.get(&key) {
            Some(old) => old.chapter != chapter || (old.scroll - offset).abs() > 0.5,
            None => true,
        };
        if changed {
            self.store.data.progress.insert(
                key,
                Progress { chapter, scroll: offset, updated_at: now_ms() },
            );
            self.mark_dirty();
        }
    }

    fn open_path(&mut self, ctx: &egui::Context, path: &Path) {
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(path)
        };
        self.record_progress();
        let mut loaded = match LoadedBook::open(&path) {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(format!("无法打开 {}：{}", path.display(), e));
                return;
            }
        };
        let total = loaded.titles.len();
        let saved = self.store.data.progress.get(&loaded.key).cloned();
        let start = saved.as_ref().map(|p| p.chapter.min(total - 1)).unwrap_or(0);
        let scroll = saved.as_ref().map(|p| if p.scroll.is_finite() { p.scroll.max(0.0) } else { 0.0 }).unwrap_or(0.0);
        // Read the first chapter before committing so a corrupt spine never leaves a half-opened book.
        let chapter = match loaded.chapter(start) {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(format!("读取章节失败：{e}"));
                return;
            }
        };
        let key = loaded.key.clone();
        let title = loaded.title.clone();
        let kind = loaded.kind.clone();
        let path_string = loaded.path.to_string_lossy().into_owned();
        let cache_key = key.clone();
        self.book = Some(loaded);
        self.current = Some(chapter);
        self.window.clear();
        self.window_layout = None;
        self.cur = start;
        self.scroll_offset = scroll;
        self.toc_filter.clear();
        self.toc_indices = (0..total).collect();
        self.toc_scroll_to = Some(start);
        self.jump_text.clear();
        self.focus_mode = false;
        self.error = None;
        let entry = RecentEntry { key: cache_key.clone(), path: path_string, title: title.clone(), kind, last_opened: now_ms() };
        self.store.data.recent.retain(|r| r.key != entry.key);
        self.store.data.recent.insert(0, entry);
        self.store.data.recent.truncate(20);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("Reader — {}", title)));
        self.record_progress();
        self.mark_dirty();
    }

    fn goto_chapter(&mut self, idx: usize) {
        if self.book.is_none() {
            return;
        }
        self.record_progress();
        let total = self.book.as_ref().map(|b| b.titles.len()).unwrap_or(0);
        if total == 0 {
            return;
        }
        let idx = idx.min(total - 1);
        let loaded = match self.book.as_mut() {
            Some(book) => book.chapter(idx),
            None => return,
        };
        match loaded {
            Ok(chapter) => {
                self.cur = idx;
                self.current = Some(chapter);
                self.window.clear();
                self.window_layout = None;
                self.scroll_offset = 0.0;
                self.toc_scroll_to = Some(idx);
                self.error = None;
                self.record_progress();
                self.mark_dirty();
            }
            Err(e) => self.error = Some(format!("读取章节失败：{e}")),
        }
    }

    fn step(&mut self, delta: isize) {
        let Some(book) = self.book.as_ref() else { return };
        let total = book.titles.len() as isize;
        if total == 0 {
            return;
        }
        let target = (self.cur as isize + delta).clamp(0, total - 1) as usize;
        if target != self.cur {
            self.goto_chapter(target);
        }
    }

    fn apply_jump(&mut self) {
        let Some(book) = self.book.as_ref() else { return };
        let total = book.titles.len();
        let raw: String = self.jump_text.chars().filter(|c| c.is_ascii_digit()).collect();
        match raw.parse::<usize>() {
            Ok(n) if n >= 1 && n <= total => {
                self.jump_text.clear();
                self.goto_chapter(n - 1);
            }
            _ => {
                self.error = Some(format!("请输入 1 – {} 之间的章节号", total));
            }
        }
    }

    fn adjust_font(&mut self, delta: f32) {
        let next = (self.settings.font_size + delta).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        if (next - self.settings.font_size).abs() > f32::EPSILON {
            self.settings.font_size = next;
            self.mark_dirty();
        }
    }

    fn enter_focus(&mut self) {
        if self.book.is_none() {
            return;
        }
        self.focus_mode = true;
        self.set_notice("已进入专注阅读 · 按 Esc 或点击右下角按钮退出");
    }

    fn exit_focus(&mut self) {
        if self.focus_mode {
            self.focus_mode = false;
            self.set_notice("已退出专注阅读");
        }
    }

    fn remove_recent(&mut self, key: &str) {
        self.store.data.recent.retain(|r| r.key != key);
        self.store.data.progress.remove(key);
        self.store.data.bookmarks.remove(key);
        self.mark_dirty();
    }

    fn is_current_bookmarked(&self) -> bool {
        let Some(book) = self.book.as_ref() else { return false };
        self.store
            .data
            .bookmarks
            .get(&book.key)
            .map(|list| list.iter().any(|b| b.chapter == self.cur))
            .unwrap_or(false)
    }

    fn toggle_bookmark(&mut self) {
        let Some(book) = self.book.as_ref() else { return };
        if self.current.is_none() {
            return;
        }
        let key = book.key.clone();
        let chapter = self.cur;
        let title = book.titles.get(chapter).cloned().unwrap_or_default();
        let list = self.store.data.bookmarks.entry(key).or_default();
        if let Some(pos) = list.iter().position(|b| b.chapter == chapter) {
            list.remove(pos);
            self.set_notice("已移除本章书签");
        } else {
            list.push(Bookmark { chapter, title, created_at: now_ms() });
            list.sort_by_key(|b| b.chapter);
            self.set_notice(format!("已收藏第 {} 章", chapter + 1));
        }
        self.mark_dirty();
    }

    fn rebuild_toc_indices(&mut self) {
        let Some(book) = self.book.as_ref() else {
            self.toc_indices.clear();
            return;
        };
        let needle = self.toc_filter.trim().to_lowercase();
        self.toc_indices = if needle.is_empty() {
            (0..book.titles.len()).collect()
        } else {
            book.titles
                .iter()
                .enumerate()
                .filter(|(_, title)| title.to_lowercase().contains(&needle))
                .map(|(i, _)| i)
                .collect()
        };
        if self.toc_indices.contains(&self.cur) {
            self.toc_scroll_to = Some(self.cur);
        }
    }

    // ----- input ----------------------------------------------------------

    fn open_dialog(&mut self, ctx: &egui::Context) {
        let picked = rfd::FileDialog::new()
            .set_title("选择书籍或文档")
            .add_filter("书籍与文档", &["epub", "txt", "md", "markdown", "docx", "doc", "pdf"])
            .add_filter("EPUB 电子书", &["epub"])
            .add_filter("文本与 Markdown", &["txt", "md", "markdown"])
            .add_filter("Word 文档", &["docx", "doc"])
            .add_filter("PDF 文档", &["pdf"])
            .add_filter("所有文件", &["*"])
            .pick_file();
        if let Some(path) = picked {
            self.open_path(ctx, &path);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (open, prev, next, toggle_focus, esc, bookmark, zoom_in, zoom_out, zoom_reset) = ctx.input_mut(|i| {
            let open = i.consume_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::O));
            let prev = i.consume_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowLeft));
            let next = i.consume_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowRight));
            let toggle_focus = i.consume_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::H));
            let esc = i.key_pressed(Key::Escape);
            let bookmark = i.consume_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::D));
            let cmd = i.modifiers.command;
            let zoom_in = cmd && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals));
            let zoom_out = cmd && i.key_pressed(Key::Minus);
            let zoom_reset = cmd && (i.key_pressed(Key::Num0) || i.key_pressed(Key::Num0));
            (open, prev, next, toggle_focus, esc, bookmark, zoom_in, zoom_out, zoom_reset)
        });
        let pinch = ctx.input(|i| i.zoom_delta());
        if open {
            self.open_dialog(ctx);
        }
        if prev {
            self.step(-1);
        }
        if next {
            self.step(1);
        }
        if toggle_focus {
            if self.focus_mode {
                self.exit_focus();
            } else {
                self.enter_focus();
            }
        }
        if esc && self.focus_mode {
            self.exit_focus();
        }
        if bookmark {
            self.toggle_bookmark();
        }
        if zoom_in || pinch > 1.02 {
            self.adjust_font(2.0);
        } else if zoom_out || pinch < 0.98 {
            self.adjust_font(-2.0);
        } else if zoom_reset && (self.settings.font_size - DEFAULT_FONT_SIZE).abs() > f32::EPSILON {
            self.settings.font_size = DEFAULT_FONT_SIZE;
            self.mark_dirty();
            self.set_notice("字号已恢复默认");
        }
    }

    fn handle_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if let Some(path) = dropped.into_iter().next() {
            self.open_path(ctx, &path);
        }
    }

    // ----- panels ---------------------------------------------------------

    fn toolbar(&mut self, ctx: &egui::Context, theme: Theme) {
        egui::TopBottomPanel::top("reader_toolbar")
            .frame(
                egui::Frame::new()
                    .fill(theme.chrome)
                    .inner_margin(Margin::symmetric(12, 8))
                    .stroke(Stroke::new(1.0, theme.border)),
            )
            .show(ctx, |ui| {
                let has_book = self.book.is_some() && self.current.is_some();
                let total = self.book.as_ref().map(|b| b.titles.len()).unwrap_or(0);
                let mut open_clicked = false;
                let mut zoom_delta = 0.0f32;
                let mut jump_clicked = false;
                let mut font_clicked = false;
                let mut bookmark_clicked = false;
                let mut focus_clicked = false;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    if bar_button(ui, "打开文件", false, theme, true)
                        .on_hover_text("打开本地书籍或文档（EPUB / TXT / Markdown / Word / PDF）  Ctrl+O")
                        .clicked()
                    {
                        open_clicked = true;
                    }
                    let recent_label = if self.store.data.recent.is_empty() {
                        "最近".to_string()
                    } else {
                        format!("最近 {}", self.store.data.recent.len())
                    };
                    if bar_button(ui, &recent_label, self.recent_open, theme, true)
                        .on_hover_text("最近打开的文件，可继续阅读或移除记录")
                        .clicked()
                    {
                        self.recent_open = !self.recent_open;
                    }
                    ui.separator();
                    if bar_button(ui, "上一章", false, theme, has_book && self.cur > 0)
                        .on_hover_text("上一章  Ctrl+←")
                        .clicked()
                    {
                        self.step(-1);
                    }
                    if bar_button(ui, "下一章", false, theme, has_book && self.cur + 1 < total)
                        .on_hover_text("下一章  Ctrl+→")
                        .clicked()
                    {
                        self.step(1);
                    }
                    let jump_edit = ui
                        .add_enabled(
                            has_book,
                            TextEdit::singleline(&mut self.jump_text)
                                .hint_text("章号")
                                .desired_width(48.0)
                                .font(FontId::new(13.5, FontFamily::Proportional)),
                        )
                        .on_hover_text(format!("输入 1 – {} 的章节号，按回车跳转", total.max(1)));
                    if jump_edit.changed() {
                        self.jump_text.retain(|c| c.is_ascii_digit());
                        self.jump_text.truncate(6);
                    }
                    if jump_edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        jump_clicked = true;
                    }
                    if bar_button(ui, "跳转", false, theme, has_book).clicked() {
                        jump_clicked = true;
                    }
                    ui.separator();
                    if bar_button(ui, "A−", false, theme, has_book)
                        .on_hover_text("缩小正文字号  Ctrl+- 或 Ctrl+滚轮")
                        .clicked()
                    {
                        zoom_delta = -2.0;
                    }
                    ui.label(RichText::new(format!("{:.0}", self.settings.font_size)).size(12.5).color(theme.muted));
                    if bar_button(ui, "A+", false, theme, has_book)
                        .on_hover_text("放大正文字号  Ctrl+= 或 Ctrl+滚轮")
                        .clicked()
                    {
                        zoom_delta = 2.0;
                    }
                    let font_label = format!("字体：{}", abbrev(&self.settings.font_family, 14));
                    if bar_button(ui, &font_label, self.fonts_open, theme, true)
                        .on_hover_text("选择本机已安装字体作为正文字体")
                        .clicked()
                    {
                        font_clicked = true;
                    }
                    for t in THEMES {
                        let swatch = theme_swatch(ui, t, self.settings.theme == t.id, theme.fg);
                        if swatch.on_hover_text(format!("{}主题", t.label)).clicked() && self.settings.theme != t.id {
                            self.settings.theme = t.id.to_string();
                            self.mark_dirty();
                        }
                    }
                    ui.separator();
                    let starred = has_book && self.is_current_bookmarked();
                    let bookmark_label = if starred { "★ 已收藏" } else { "☆ 书签" };
                    if bar_button(ui, bookmark_label, self.bookmarks_open || starred, theme, has_book)
                        .on_hover_text("打开书签列表  ·  Ctrl+D 收藏或取消当前章")
                        .clicked()
                    {
                        bookmark_clicked = true;
                    }
                    let toc_active = self.settings.toc_open;
                    if bar_button(ui, "目录", toc_active, theme, has_book)
                        .on_hover_text("显示或隐藏章节目录")
                        .clicked()
                        && has_book
                    {
                        self.settings.toc_open = !self.settings.toc_open;
                        self.mark_dirty();
                    }
                    if bar_button(ui, "专注阅读", false, theme, has_book)
                        .on_hover_text("隐藏工具栏和目录，只留正文  Ctrl+H · Esc 退出")
                        .clicked()
                    {
                        focus_clicked = true;
                    }
                });
                if open_clicked {
                    self.open_dialog(ctx);
                }
                if zoom_delta != 0.0 {
                    self.adjust_font(zoom_delta);
                }
                if jump_clicked {
                    self.apply_jump();
                }
                if font_clicked {
                    self.fonts_open = true;
                    self.recent_open = false;
                    self.bookmarks_open = false;
                }
                if bookmark_clicked {
                    self.bookmarks_open = true;
                    self.fonts_open = false;
                    self.recent_open = false;
                }
                if focus_clicked {
                    self.enter_focus();
                }
            });
    }

    fn toc_panel(&mut self, ctx: &egui::Context, theme: Theme) {
        if self.book.is_none() {
            return;
        }
        egui::SidePanel::left("reader_toc")
            .resizable(true)
            .default_width(276.0)
            .width_range(210.0..=430.0)
            .frame(egui::Frame::new().fill(theme.chrome).inner_margin(Margin::same(10)))
            .show(ctx, |ui| {
                let total = self.book.as_ref().map(|b| b.titles.len()).unwrap_or(0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("目录").size(15.0).strong().color(theme.heading));
                    ui.label(RichText::new(format!("{} 章", total)).size(12.0).color(theme.muted));
                });
                ui.add_space(2.0);
                let filter_resp = ui.add(
                    TextEdit::singleline(&mut self.toc_filter)
                        .hint_text("筛选章节标题…")
                        .desired_width(f32::INFINITY)
                        .font(FontId::new(13.0, FontFamily::Proportional)),
                );
                if filter_resp.changed() {
                    self.rebuild_toc_indices();
                }
                ui.add_space(2.0);
                let Some(book) = self.book.as_ref() else { return };
                let bookmarks = book.bookmarked_chapters(&self.store.data.bookmarks);
                let cur = self.cur;
                let mut clicked: Option<usize> = None;
                let row_h = 28.0f32;
                let row_spacing = 2.0f32;
                if self.toc_indices.is_empty() {
                    ui.add_space(18.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("没有匹配的章节").size(13.0).color(theme.muted));
                        if ui.small_button("清空筛选").clicked() {
                            clicked = Some(usize::MAX);
                        }
                    });
                } else {
                    let target_pos = self
                        .toc_scroll_to
                        .take()
                        .and_then(|idx| self.toc_indices.iter().position(|i| *i == idx));
                    let mut area = ScrollArea::vertical().id_salt("toc_scroll").auto_shrink([false, false]);
                    if let Some(pos) = target_pos {
                        let approx_viewport = 300.0f32;
                        let offset = (pos as f32 * (row_h + row_spacing) - approx_viewport * 0.35).max(0.0);
                        area = area.vertical_scroll_offset(offset);
                    }
                    ui.spacing_mut().item_spacing.y = row_spacing;
                    let titles = &book.titles;
                    let indices = &self.toc_indices;
                    area.show_rows(ui, row_h, indices.len(), |ui, range| {
                        for pos in range {
                            let idx = indices[pos];
                            let starred = bookmarks.contains(&idx);
                            let prefix = if starred { "★  " } else { "" };
                            let label = format!("{}{}", prefix, abbrev(&titles[idx], 32));
                            let active_color = if theme.dark { theme.heading } else { theme.accent };
                            let text = RichText::new(label)
                                .size(13.5)
                                .color(if idx == cur { active_color } else { theme.fg });
                            let mut button = egui::Button::new(text)
                                .wrap_mode(egui::TextWrapMode::Truncate)
                                .min_size(egui::vec2(ui.available_width(), row_h))
                                .corner_radius(6);
                            if idx == cur {
                                button = button.frame(true).fill(theme.tint(if theme.dark { 70 } else { 38 }));
                            } else {
                                button = button.frame(false);
                            }
                            let resp = ui.add(button).on_hover_text(format!("第 {} 章 · {}", idx + 1, titles[idx]));
                            if resp.clicked() {
                                clicked = Some(idx);
                            }
                        }
                    });
                }
                match clicked {
                    Some(usize::MAX) => {
                        self.toc_filter.clear();
                        self.rebuild_toc_indices();
                    }
                    Some(idx) => self.goto_chapter(idx),
                    None => {}
                }
            });
    }

    fn status_bar(&mut self, ctx: &egui::Context, theme: Theme) {
        let Some(book) = self.book.as_ref() else { return };
        let total = book.titles.len();
        let title = abbrev(&book.title, 30);
        let starred = self.is_current_bookmarked();
        let line = format!(
            "《{}》   ·   第 {} / {} 章   ·   字号 {:.0} pt   ·   {}主题{}",
            title,
            self.cur + 1,
            total,
            self.settings.font_size,
            theme.label,
            if starred { "   ·   本章已收藏" } else { "" }
        );
        egui::TopBottomPanel::bottom("reader_status")
            .frame(
                egui::Frame::new()
                    .fill(theme.chrome)
                    .inner_margin(Margin::symmetric(14, 5))
                    .stroke(Stroke::new(1.0, theme.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(line).size(12.0).color(theme.muted));
                });
            });
    }

    fn error_banner(&mut self, ui: &mut egui::Ui, theme: Theme) {
        let Some(msg) = self.error.clone() else { return };
        let (bg, fg) = theme.error_colors();
        egui::Frame::new()
            .fill(bg)
            .corner_radius(8)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(msg).size(13.5).color(fg));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("知道了").size(12.5).color(fg)).frame(false)).clicked() {
                            self.error = None;
                        }
                    });
                });
            });
        ui.add_space(8.0);
    }

    /// Lazily build the sliding render window around the canonical reading
    /// position. Only the previous chapter (for seamless upward scrolling),
    /// the current chapter, and as many following chapters as needed to cover
    /// the viewport plus a look-ahead buffer are held as laid-out blocks.
    /// Heights come from the same text layouts the renderer uses, so sliding
    /// the window never changes what the reader sees.
    fn ensure_window(&mut self, ctx: &egui::Context, width: f32, font_size: f32) {
        let Some(book) = self.book.as_ref() else {
            self.window.clear();
            self.window_layout = None;
            return;
        };
        let total = book.titles.len();
        if total == 0 || self.current.is_none() {
            self.window.clear();
            self.window_layout = None;
            return;
        }
        let key = LayoutKey {
            width_bits: width.to_bits(),
            font_size_bits: font_size.to_bits(),
            font_generation: self.font_generation,
        };
        let mut preserve_fraction: Option<f32> = None;
        if self.window_layout != Some(key) {
            // Width, zoom or font changed: keep the same relative place inside
            // the current chapter, then rebuild its height for the new layout.
            if let Some(old) = self.window.iter().find(|slot| slot.index == self.cur) {
                if old.height.is_finite() && old.height > 0.0 {
                    preserve_fraction = Some((self.scroll_offset / old.height).clamp(0.0, 1.0));
                }
            }
            self.window.clear();
            self.window_layout = Some(key);
        }
        let cur = self.cur.min(total - 1);
        let start = cur.saturating_sub(1);
        let viewport = self.viewport_height.max(1.0);
        let mut slots: Vec<WindowSlot> = Vec::new();
        let mut total_height = 0.0f32;
        let mut idx = start;
        let mut failure: Option<String> = None;
        loop {
            let existing = self.window.iter().find(|slot| slot.index == idx).cloned();
            let slot = if let Some(slot) = existing {
                slot
            } else {
                let loaded = self.book.as_mut().map(|book| book.chapter(idx));
                let chapter = match loaded {
                    Some(Ok(chapter)) => chapter,
                    Some(Err(e)) => {
                        failure = Some(e);
                        break;
                    }
                    None => break,
                };
                let is_last = idx + 1 >= total;
                let height = measure_chapter_height(ctx, &chapter, width, font_size, is_last).max(1.0);
                WindowSlot { index: idx, chapter, height }
            };
            total_height += slot.height;
            slots.push(slot);
            if idx + 1 >= total {
                break;
            }
            // Keep at least one chapter below the current one so downward
            // scrolling is continuous; short chapters pull in more look-ahead.
            if idx >= cur + 1 && total_height >= viewport + SCROLL_LOOKAHEAD {
                break;
            }
            if slots.len() >= MAX_WINDOW_CHAPTERS {
                break;
            }
            idx += 1;
        }
        if let Some(error) = failure {
            self.error = Some(format!("读取章节失败：{error}"));
        }
        if let Some(cur_slot) = slots.iter().find(|slot| slot.index == cur) {
            let cur_height = cur_slot.height;
            if let Some(fraction) = preserve_fraction {
                self.scroll_offset = (fraction * cur_height).clamp(0.0, cur_height);
            }
            self.scroll_offset = self.scroll_offset.clamp(0.0, (cur_height - 0.5).max(0.0));
            self.window = slots;
            #[cfg(debug_assertions)]
            if std::env::var_os("DSH_READER_DEBUG_LAYOUT").is_some() {
                let spans: Vec<String> = self
                    .window
                    .iter()
                    .map(|slot| format!("ch{}={:.1}px", slot.index + 1, slot.height))
                    .collect();
                eprintln!(
                    "Reader window: cur={} offset={:.1} column={:.1} viewport={:.1} [{}]",
                    cur + 1,
                    self.scroll_offset,
                    width,
                    self.viewport_height,
                    spans.join(", ")
                );
            }
        } else {
            // A corrupt previous chapter must not make the readable current one
            // disappear: fall back to a window that starts at the current chapter.
            let loaded = self.book.as_mut().map(|book| book.chapter(cur));
            if let Some(Ok(chapter)) = loaded {
                let is_last = cur + 1 >= total;
                let height = measure_chapter_height(ctx, &chapter, width, font_size, is_last).max(1.0);
                self.scroll_offset = self.scroll_offset.clamp(0.0, (height - 0.5).max(0.0));
                self.window = vec![WindowSlot { index: cur, chapter, height }];
            } else {
                self.window = slots;
            }
        }
    }

    fn central(&mut self, ctx: &egui::Context, theme: Theme) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme.bg).inner_margin(Margin::symmetric(16, 0)))
            .show(ctx, |ui| {
                self.error_banner(ui, theme);
                if self.book.is_none() || self.current.is_none() {
                    self.empty_state(ui, theme);
                    return;
                }
                let font_size = self.settings.font_size;
                // Reserve a small gutter for the scroll bar; the column itself
                // never grows wider than a comfortable reading measure.
                let column = ((ui.available_width() - 14.0) - 24.0).clamp(240.0, 780.0);
                let egui_ctx = ui.ctx().clone();
                self.ensure_window(&egui_ctx, column, font_size);
                let total = self.book.as_ref().map(|book| book.titles.len()).unwrap_or(0);
                let prefix: f32 = self
                    .window
                    .iter()
                    .take_while(|slot| slot.index < self.cur)
                    .map(|slot| slot.height)
                    .sum();
                let target_offset = (prefix + self.scroll_offset).max(0.0);
                let out = ScrollArea::vertical()
                    .id_salt("reading_pane")
                    .auto_shrink([false, false])
                    .vertical_scroll_offset(target_offset)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let mut actual_heights = Vec::with_capacity(self.window.len());
                        for slot in &self.window {
                            let is_last = slot.index + 1 >= total;
                            actual_heights.push(render_chapter_block(
                                ui, &slot.chapter, theme, font_size, column, is_last,
                            ));
                        }
                        actual_heights
                    });
                let new_offset = out.state.offset.y.max(0.0);
                self.viewport_height = out.inner_rect.height().max(1.0);
                let actual_heights = out.inner;
                #[cfg(debug_assertions)]
                if std::env::var_os("DSH_READER_DEBUG_LAYOUT").is_some() {
                    let sum_heights: f32 = self.window.iter().map(|slot| slot.height).sum();
                    eprintln!(
                        "Reader scroll: target={:.2} -> offset={:.2} content={:.2} viewport={:.2} sum_heights={:.2}",
                        target_offset, new_offset, out.content_size.y, out.inner_rect.height(), sum_heights
                    );
                }
                for (pos, slot) in self.window.iter_mut().enumerate() {
                    if let Some(actual) = actual_heights.get(pos) {
                        if actual.is_finite() && *actual > 0.0 {
                            #[cfg(debug_assertions)]
                            if (*actual - slot.height).abs() > 0.5 {
                                eprintln!(
                                    "Reader layout drift: chapter {} predicted {:.2} actual {:.2}",
                                    slot.index, slot.height, actual
                                );
                            }
                            slot.height = *actual;
                        }
                    }
                }
                let heights: Vec<f32> = self.window.iter().map(|slot| slot.height).collect();
                if let Some((pos, offset_in_chapter)) = locate_offset(&heights, new_offset) {
                    let slot = &self.window[pos];
                    let index = slot.index;
                    let chapter = slot.chapter.clone();
                    let crossed = index != self.cur;
                    self.cur = index;
                    self.scroll_offset = offset_in_chapter;
                    self.current = Some(chapter);
                    if crossed {
                        self.toc_scroll_to = Some(index);
                        self.mark_dirty();
                    }
                }
            });
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, theme: Theme) {
        let recent = self.store.data.recent.clone();
        let mut open_request: Option<PathBuf> = None;
        let mut remove_request: Option<String> = None;
        let mut browse_clicked = false;
        ScrollArea::vertical().id_salt("empty_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space((ui.available_height() * 0.085).clamp(18.0, 72.0));
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(78.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 38.0, theme.accent);
                ui.painter().text(
                    rect.center() + Vec2::new(0.0, -1.0),
                    Align2::CENTER_CENTER,
                    "阅",
                    FontId::new(38.0, FontFamily::Proportional),
                    theme.on_accent,
                );
                ui.add_space(12.0);
                ui.label(RichText::new("Reader").size(32.0).strong().color(theme.heading));
                ui.add_space(2.0);
                ui.label(RichText::new("专注、安静地读完一本书").size(15.0).color(theme.muted));
                ui.add_space(18.0);
                let primary = egui::Button::new(RichText::new("打开本地文件").size(15.5).color(theme.on_accent))
                    .fill(theme.accent)
                    .stroke(Stroke::NONE)
                    .corner_radius(10)
                    .min_size(egui::vec2(188.0, 42.0));
                if ui.add(primary).on_hover_text("Ctrl+O").clicked() {
                    browse_clicked = true;
                }
                ui.add_space(6.0);
                ui.label(RichText::new("也可以把文件直接拖进窗口").size(12.5).color(theme.muted));
                ui.add_space(20.0);
                let (line_rect, _) = ui.allocate_exact_size(egui::vec2(420.0f32.min(ui.available_width()), 1.0), Sense::hover());
                ui.painter().rect_filled(line_rect, 0.0, fade(theme.border, 140));
                ui.add_space(14.0);
                ui.label(
                    RichText::new("支持 EPUB · TXT · Markdown · Word（DOCX / DOC）· PDF")
                        .size(13.0)
                        .color(theme.fg),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new("文件只在本机解析，不上传、不联网；阅读进度与书签也只保存在本机。")
                        .size(12.0)
                        .color(theme.muted),
                );
                if !recent.is_empty() {
                    ui.add_space(22.0);
                    ui.label(RichText::new("继续阅读").size(14.0).strong().color(theme.heading));
                    ui.add_space(6.0);
                    let width = 460.0f32.min(ui.available_width());
                    for entry in recent.iter().take(6) {
                        egui::Frame::new()
                            .fill(theme.button)
                            .stroke(Stroke::new(1.0, theme.border))
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.set_width(width - 20.0);
                                ui.horizontal(|ui| {
                                    let kind = if entry.kind.is_empty() { "FILE".to_string() } else { entry.kind.to_uppercase() };
                                    ui.label(RichText::new(kind).size(10.5).color(theme.accent));
                                    let title = abbrev(&entry.title, 26);
                                    if ui
                                        .add(egui::Button::new(RichText::new(title).size(13.5).color(theme.fg)).frame(false))
                                        .on_hover_text(format!("{}\n{}", entry.title, entry.path))
                                        .clicked()
                                    {
                                        open_request = Some(PathBuf::from(&entry.path));
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add(egui::Button::new(RichText::new("移除").size(11.5).color(theme.muted)).frame(false))
                                            .on_hover_text("从最近记录中移除，并清除本书的本地进度与书签")
                                            .clicked()
                                        {
                                            remove_request = Some(entry.key.clone());
                                        }
                                    });
                                });
                            });
                        ui.add_space(4.0);
                    }
                }
                ui.add_space(24.0);
            });
        });
        if browse_clicked {
            self.open_dialog(ui.ctx());
        }
        if let Some(key) = remove_request {
            self.remove_recent(&key);
        }
        if let Some(path) = open_request {
            self.open_path(ui.ctx(), &path);
        }
    }

    fn windows(&mut self, ctx: &egui::Context, theme: Theme) {
        if self.recent_open {
            self.recent_window(ctx, theme);
        }
        if self.fonts_open {
            self.fonts_window(ctx, theme);
        }
        if self.bookmarks_open {
            self.bookmarks_window(ctx, theme);
        }
    }

    fn recent_window(&mut self, ctx: &egui::Context, theme: Theme) {
        let mut open = self.recent_open;
        let recent = self.store.data.recent.clone();
        let mut open_request: Option<PathBuf> = None;
        let mut remove_request: Option<String> = None;
        egui::Window::new(RichText::new("最近打开").size(15.0).strong().color(theme.heading))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(372.0)
            .anchor(Align2::RIGHT_TOP, egui::vec2(-18.0, 56.0))
            .show(ctx, |ui| {
                if recent.is_empty() {
                    ui.label(RichText::new("还没有阅读记录。打开过的文件会出现在这里，并记住各自的进度。").size(13.0).color(theme.muted));
                } else {
                    ScrollArea::vertical().id_salt("recent_list").max_height(348.0).auto_shrink([false, false]).show(ui, |ui| {
                        for entry in &recent {
                            ui.horizontal(|ui| {
                                let title = abbrev(&entry.title, 24);
                                if ui
                                    .add(egui::Button::new(RichText::new(title).size(13.5).color(theme.fg)).frame(false).truncate())
                                    .on_hover_text(format!("{}\n{}", entry.title, entry.path))
                                    .clicked()
                                {
                                    open_request = Some(PathBuf::from(&entry.path));
                                }
                                ui.label(RichText::new(entry.kind.to_uppercase()).size(10.5).color(theme.accent));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("移除").size(11.5).color(theme.muted)).frame(false))
                                        .on_hover_text("移除最近记录，并清除本书的本地进度与书签（不删除原文件）")
                                        .clicked()
                                    {
                                        remove_request = Some(entry.key.clone());
                                    }
                                });
                            });
                        }
                    });
                }
                ui.add_space(4.0);
                ui.label(RichText::new("最多保留 20 条；移除记录不会删除原文件。").size(11.5).color(theme.muted));
            });
        self.recent_open = open;
        if let Some(key) = remove_request {
            self.remove_recent(&key);
        }
        if let Some(path) = open_request {
            self.recent_open = false;
            self.open_path(ctx, &path);
        }
    }

    fn fonts_window(&mut self, ctx: &egui::Context, theme: Theme) {
        let mut open = self.fonts_open;
        let mut chosen: Option<String> = None;
        let current = self.settings.font_family.clone();
        egui::Window::new(RichText::new("选择正文字体").size(15.0).strong().color(theme.heading))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(372.0)
            .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("当前：{}", current)).size(12.5).color(theme.muted));
                ui.add_space(3.0);
                ui.add(
                    TextEdit::singleline(&mut self.font_filter)
                        .hint_text("搜索本机字体…")
                        .desired_width(f32::INFINITY)
                        .font(FontId::new(13.5, FontFamily::Proportional)),
                );
                ui.add_space(4.0);
                let needle = self.font_filter.trim().to_lowercase();
                let items: Vec<String> = self
                    .catalog
                    .families()
                    .into_iter()
                    .filter(|name| needle.is_empty() || name.to_lowercase().contains(&needle))
                    .collect();
                if items.is_empty() {
                    ui.add_space(16.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new("没有匹配的字体").size(13.0).color(theme.muted)));
                    ui.add_space(16.0);
                } else {
                    let row_h = 28.0;
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ScrollArea::vertical()
                        .id_salt("font_list")
                        .max_height(318.0)
                        .min_scrolled_height(160.0)
                        .auto_shrink([false, false])
                        .show_rows(ui, row_h, items.len(), |ui, range| {
                            for i in range {
                                let name = &items[i];
                                let selected = name == &current;
                                let label = if selected { format!("当前  {}", name) } else { name.clone() };
                                let active_color = if theme.dark { theme.heading } else { theme.accent };
                                let text = RichText::new(label)
                                    .size(13.5)
                                    .color(if selected { active_color } else { theme.fg });
                                let mut button = egui::Button::new(text)
                                    .wrap_mode(egui::TextWrapMode::Truncate)
                                    .min_size(egui::vec2(ui.available_width(), row_h))
                                    .corner_radius(6);
                                if selected {
                                    button = button.frame(true).fill(theme.tint(if theme.dark { 70 } else { 38 }));
                                } else {
                                    button = button.frame(false);
                                }
                                if ui.add(button).clicked() {
                                    chosen = Some(name.clone());
                                }
                            }
                        });
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "内置思源黑体（Noto Sans CJK）随程序分发，共发现 {} 个本机字体。所选字体缺字时自动回退到内置字体。",
                        self.catalog.installed_count()
                    ))
                    .size(11.5)
                    .color(theme.muted),
                );
            });
        self.fonts_open = open;
        if let Some(name) = chosen {
            match self.catalog.load(&name) {
                Some(font) => {
                    self.settings.font_family = name.clone();
                    self.apply_loaded_font(ctx, font);
                    self.mark_dirty();
                    self.set_notice(format!("正文字体已切换为 {}", abbrev(&name, 20)));
                }
                None => self.error = Some(format!("无法加载字体：{name}")),
            }
        }
    }

    fn bookmarks_window(&mut self, ctx: &egui::Context, theme: Theme) {
        let Some(book) = self.book.as_ref() else {
            self.bookmarks_open = false;
            return;
        };
        let key = book.key.clone();
        let current_title = abbrev(book.titles.get(self.cur).cloned().unwrap_or_default().as_str(), 26);
        let current_chapter = self.cur;
        let starred = self.is_current_bookmarked();
        let list = self.store.data.bookmarks.get(&key).cloned().unwrap_or_default();
        let mut open = self.bookmarks_open;
        let mut jump: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut toggle = false;
        egui::Window::new(RichText::new("书签").size(15.0).strong().color(theme.heading))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .anchor(Align2::RIGHT_TOP, egui::vec2(-18.0, 56.0))
            .show(ctx, |ui| {
                let toggle_label = if starred { "★ 取消收藏当前章" } else { "☆ 收藏当前章" };
                if ui.button(toggle_label).on_hover_text("Ctrl+D").clicked() {
                    toggle = true;
                }
                ui.add_space(2.0);
                ui.label(RichText::new(format!("当前：第 {} 章 · {}", current_chapter + 1, current_title)).size(11.5).color(theme.muted));
                ui.separator();
                if list.is_empty() {
                    ui.label(RichText::new("还没有书签。\n读到想记住的章节时按 Ctrl+D，或在工具栏点「☆ 书签」。\n书签按书保存，重新打开这本书仍可从书签跳回该章。").size(13.0).color(theme.muted));
                } else {
                    ScrollArea::vertical().id_salt("bookmark_list").max_height(310.0).auto_shrink([false, false]).show(ui, |ui| {
                        for bm in &list {
                            ui.horizontal(|ui| {
                                let label = format!("第 {} 章 · {}", bm.chapter + 1, abbrev(&bm.title, 24));
                                if ui
                                    .add(egui::Button::new(RichText::new(label).size(13.5).color(theme.fg)).frame(false).truncate())
                                    .on_hover_text(format!("{}\n点击跳转到这一章", bm.title))
                                    .clicked()
                                {
                                    jump = Some(bm.chapter);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("移除").size(11.5).color(theme.muted)).frame(false))
                                        .clicked()
                                    {
                                        remove = Some(bm.chapter);
                                    }
                                });
                            });
                        }
                    });
                }
            });
        self.bookmarks_open = open;
        if toggle {
            self.toggle_bookmark();
        }
        if let Some(chapter) = remove {
            if let Some(vec) = self.store.data.bookmarks.get_mut(&key) {
                vec.retain(|b| b.chapter != chapter);
                if vec.is_empty() {
                    self.store.data.bookmarks.remove(&key);
                }
            }
            self.mark_dirty();
            self.set_notice("已移除书签");
        }
        if let Some(chapter) = jump {
            self.bookmarks_open = false;
            self.goto_chapter(chapter);
        }
    }

    fn overlays(&mut self, ctx: &egui::Context, theme: Theme) {
        if self.focus_mode {
            let mut exit = false;
            egui::Area::new(egui::Id::new("focus_restore"))
                .order(Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -18.0))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(theme.chrome)
                        .stroke(Stroke::new(1.0, theme.border))
                        .corner_radius(18)
                        .inner_margin(Margin::symmetric(14, 7))
                        .show(ui, |ui| {
                            let btn = egui::Button::new(RichText::new("退出专注  Esc").size(12.5).color(theme.fg)).frame(false);
                            if ui.add(btn).clicked() {
                                exit = true;
                            }
                        });
                });
            if exit {
                self.exit_focus();
            }
        }
        if let Some((msg, when)) = self.notice.clone() {
            let lifetime = Duration::from_millis(2800);
            if when.elapsed() < lifetime {
                let msg = abbrev(&msg, 52);
                egui::Area::new(egui::Id::new("reader_toast"))
                    .order(Order::Foreground)
                    .anchor(Align2::CENTER_BOTTOM, egui::vec2(0.0, -26.0))
                    .interactable(false)
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(24, 25, 28, 225))
                            .corner_radius(18)
                            .inner_margin(Margin::symmetric(16, 8))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).size(13.0).color(Color32::from_rgb(246, 246, 244)));
                            });
                    });
                ctx.request_repaint_after(lifetime.saturating_sub(when.elapsed()));
            } else {
                self.notice = None;
            }
        }
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering {
            egui::Area::new(egui::Id::new("drop_overlay"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(theme.chrome)
                        .stroke(Stroke::new(2.0, theme.accent))
                        .corner_radius(14)
                        .inner_margin(Margin::symmetric(30, 20))
                        .show(ui, |ui| {
                            ui.label(RichText::new("松开鼠标，打开这本书").size(18.0).strong().color(theme.heading));
                            ui.add_space(3.0);
                            ui.label(RichText::new("支持 EPUB / TXT / Markdown / DOCX / DOC / PDF").size(12.5).color(theme.muted));
                        });
                });
        }
    }
}

impl eframe::App for ReaderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Persist before the window goes away, even if the platform skips destructors.
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty {
            self.record_progress();
            self.persist_now();
        }
        let theme = Theme::by_id(&self.settings.theme);
        ctx.style_mut(|s| {
            s.visuals = theme.visuals();
        });
        self.handle_shortcuts(ctx);
        self.handle_drop(ctx);
        if !self.focus_mode {
            self.toolbar(ctx, theme);
            if self.book.is_some() && self.settings.toc_open {
                self.toc_panel(ctx, theme);
            }
            if self.book.is_some() {
                self.status_bar(ctx, theme);
            }
        }
        self.central(ctx, theme);
        self.windows(ctx, theme);
        self.overlays(ctx, theme);
        self.record_progress();
        self.tick_persist(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.dirty {
            self.record_progress();
            self.persist_now();
        }
    }
}

impl Drop for ReaderApp {
    fn drop(&mut self) {
        if self.dirty {
            self.record_progress();
            self.persist_now();
        }
    }
}

// ---------------------------------------------------------------------------
// Widgets / text layout
// ---------------------------------------------------------------------------

fn bar_button(ui: &mut egui::Ui, text: &str, active: bool, theme: Theme, enabled: bool) -> egui::Response {
    let mut rich = RichText::new(text).font(FontId::new(13.5, FontFamily::Proportional));
    if active {
        rich = rich.color(theme.accent).strong();
    } else {
        rich = rich.color(if enabled { theme.fg } else { theme.muted });
    }
    let mut button = egui::Button::new(rich).corner_radius(8);
    if active {
        button = button.fill(theme.hover).stroke(Stroke::new(1.0, theme.tint(150)));
    }
    ui.add_enabled(enabled, button)
}

fn theme_swatch(ui: &mut egui::Ui, theme: Theme, selected: bool, ring: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(23.0, 24.0), Sense::click());
    let painter = ui.painter_at(rect.expand(2.0));
    let c = rect.center();
    if selected {
        painter.circle_stroke(c, 10.2, Stroke::new(1.6, ring));
    }
    painter.circle_filled(c, 7.6, theme.bg);
    painter.circle_stroke(c, 7.6, Stroke::new(1.0, theme.border));
    resp
}

// ---------------------------------------------------------------------------
// Continuous text layout
// ---------------------------------------------------------------------------
//
// A chapter is one deterministic block: zero item spacing, explicit gaps, and
// wrapped galleys whose heights are known before the window slides. The same
// spacing functions drive measurement and rendering.

fn chapter_top_pad(font_size: f32) -> f32 {
    (font_size * 1.25).max(24.0)
}

fn heading_gap(font_size: f32) -> f32 {
    (font_size * 0.92).max(12.0)
}

fn paragraph_gap(font_size: f32) -> f32 {
    (font_size * 0.62).max(6.0)
}

/// Whitespace after a non-final chapter before the next chapter's top pad.
fn chapter_tail_gap(font_size: f32) -> f32 {
    (font_size * 3.1).max(52.0)
}

fn ending_gap(font_size: f32) -> f32 {
    (font_size * 2.1).max(32.0)
}

fn ending_tail_pad(font_size: f32) -> f32 {
    // Generous breathing room after "全书完" lets the final chapter's heading
    // and closing lines rise naturally toward the top of typical windows, so
    // the last chapter can stay the canonical current chapter at book's end.
    (font_size * 28.0).max(560.0)
}

fn styled_job(
    text: &str,
    font_id: FontId,
    color: Color32,
    line_height: f32,
    width: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id,
            color,
            line_height: Some(line_height),
            ..Default::default()
        },
    );
    job
}

fn body_font(font_size: f32) -> FontId {
    FontId::new(font_size, ReaderApp::body_family())
}

fn heading_font(font_size: f32) -> FontId {
    FontId::new((font_size * 1.38).max(font_size + 4.0), ReaderApp::body_family())
}

fn ending_font(font_size: f32) -> FontId {
    FontId::new((font_size * 0.8).max(12.5), ReaderApp::body_family())
}

fn headline(text: &str) -> &str {
    text.trim()
}

/// Lay out one wrapped run exactly as the renderer will and return its height.
fn run_height(
    ctx: &egui::Context,
    text: &str,
    font_id: FontId,
    line_height: f32,
    width: f32,
) -> f32 {
    let job = styled_job(text, font_id, Color32::from_gray(96), line_height, width);
    ctx.fonts(|fonts| fonts.layout_job(job).size().y)
}

/// Total block height for `chapter` at a given column width and font size.
fn measure_chapter_height(
    ctx: &egui::Context,
    chapter: &CachedChapter,
    width: f32,
    font_size: f32,
    is_last: bool,
) -> f32 {
    let mut height = chapter_top_pad(font_size);
    let heading = headline(&chapter.heading);
    if !heading.is_empty() {
        let font = heading_font(font_size);
        let line_height = (font_size * 1.38).max(font_size + 4.0) * 1.5;
        height += run_height(ctx, heading, font, line_height, width);
        height += heading_gap(font_size);
    }
    let font = body_font(font_size);
    let line_height = font_size * 1.86;
    if chapter.paragraphs.is_empty() {
        height += run_height(ctx, "（本章没有可提取的文字内容）", font, line_height, width);
    } else {
        for (index, paragraph) in chapter.paragraphs.iter().enumerate() {
            height += run_height(ctx, paragraph, font.clone(), line_height, width);
            if index + 1 < chapter.paragraphs.len() {
                height += paragraph_gap(font_size);
            }
        }
    }
    if is_last {
        height += ending_gap(font_size);
        let font = ending_font(font_size);
        let line_height = (font_size * 0.8).max(12.5) * 1.6;
        height += run_height(ctx, "— 全书完 —", font, line_height, width);
        height += ending_tail_pad(font_size);
    } else {
        height += chapter_tail_gap(font_size);
    }
    height.max(font_size * 4.0)
}

/// Render one chapter block and return its actual allocated height. The caller
/// stacks blocks with zero spacing, so actual heights feed the next window
/// rebase and keep the scroll position pixel-stable across chapter boundaries.
fn render_chapter_block(
    ui: &mut egui::Ui,
    chapter: &CachedChapter,
    theme: Theme,
    font_size: f32,
    width: f32,
    is_last: bool,
) -> f32 {
    let response = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let available = ui.available_width();
        let left = ((available - width) * 0.5).max(0.0);
        ui.add_space(left);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(width);
            ui.set_max_width(width);
            ui.add_space(chapter_top_pad(font_size));

            let heading = headline(&chapter.heading);
            if !heading.is_empty() {
                let font = heading_font(font_size);
                let line_height = (font_size * 1.38).max(font_size + 4.0) * 1.5;
                let job = styled_job(heading, font, theme.heading, line_height, width);
                ui.add(egui::Label::new(job).wrap().selectable(true));
                ui.add_space(heading_gap(font_size));
            }

            let font = body_font(font_size);
            let line_height = font_size * 1.86;
            if chapter.paragraphs.is_empty() {
                let job = styled_job("（本章没有可提取的文字内容）", font, theme.muted, line_height, width);
                ui.add(egui::Label::new(job).wrap().selectable(true));
            } else {
                for (index, paragraph) in chapter.paragraphs.iter().enumerate() {
                    let job = styled_job(paragraph, font.clone(), theme.fg, line_height, width);
                    ui.add(egui::Label::new(job).wrap().selectable(true));
                    if index + 1 < chapter.paragraphs.len() {
                        ui.add_space(paragraph_gap(font_size));
                    }
                }
            }

            if is_last {
                ui.add_space(ending_gap(font_size));
                let font = ending_font(font_size);
                let line_height = (font_size * 0.8).max(12.5) * 1.6;
                let job = styled_job("— 全书完 —", font, theme.muted, line_height, width);
                ui.vertical_centered(|ui| {
                    ui.add(egui::Label::new(job).wrap().selectable(true));
                });
                ui.add_space(ending_tail_pad(font_size));
            } else {
                ui.add_space(chapter_tail_gap(font_size));
            }
        });
    });
    response.response.rect.height().max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_inside_first_chapter_stays_in_first_chapter() {
        let heights = [726.4, 603.0, 644.0];
        let (pos, local) = locate_offset(&heights, 0.0).unwrap();
        assert_eq!(pos, 0);
        assert!(local.abs() < 1e-6);
        let (pos, local) = locate_offset(&heights, 500.25).unwrap();
        assert_eq!(pos, 0);
        assert!((local - 500.25).abs() < 1e-4);
    }

    #[test]
    fn exact_chapter_boundary_belongs_to_following_chapter() {
        let heights = [726.4f32, 603.0, 644.0];
        let boundary = heights[0];
        let (pos, local) = locate_offset(&heights, boundary).unwrap();
        assert_eq!(pos, 1, "the first pixel row of chapter 2 is the new canonical chapter");
        assert!(local.abs() < 1e-4);
        let (pos, local) = locate_offset(&heights, boundary - 0.25).unwrap();
        assert_eq!(pos, 0, "a quarter pixel above the seam still belongs to chapter 1");
        assert!((local - (boundary - 0.25)).abs() < 1e-3);
    }

    #[test]
    fn rebase_preserves_visual_offset_when_previous_chapter_is_added() {
        // Viewport top was 80px into B in window [B, C]. The next frame renders
        // [A, B, C]; adding A above B shifts the global offset by A's height.
        let window_bc = [603.0f32, 644.0];
        let (pos, local) = locate_offset(&window_bc, 80.0).unwrap();
        assert_eq!(pos, 0);
        assert!((local - 80.0).abs() < 1e-4);
        let window_abc = [726.4f32, 603.0, 644.0];
        let (pos, local_after) = locate_offset(&window_abc, 726.4 + local).unwrap();
        assert_eq!(pos, 1);
        assert!((local_after - local).abs() < 0.01, "same chapter, same pixel inside it");
    }

    #[test]
    fn rebase_preserves_visual_offset_when_previous_chapter_is_dropped() {
        // Viewport top is inside D in [B, C, D] (120px below D's heading).
        // The canonical chapter advanced to D, so recentring to [C, D, E]
        // drops B above the viewport. The pixel offset inside D must not change.
        let window_bcd = [603.0f32, 644.0, 500.0];
        let global = 603.0 + 644.0 + 120.0;
        let (pos, local) = locate_offset(&window_bcd, global).unwrap();
        assert_eq!(pos, 2);
        assert!((local - 120.0).abs() < 1e-4);
        let window_cde = [644.0f32, 500.0, 720.0];
        let (pos, local_after) = locate_offset(&window_cde, 644.0 + local).unwrap();
        assert_eq!(pos, 1);
        assert!((local_after - local).abs() < 0.01);
    }

    #[test]
    fn short_chapter_windows_can_span_several_blocks() {
        let heights = vec![90.0f32; 9];
        let (pos, local) = locate_offset(&heights, 8.0 * 90.0 + 12.0).unwrap();
        assert_eq!(pos, 8);
        assert!((local - 12.0).abs() < 1e-4);
        // Scrolling past content is clamped to the last chapter's end.
        let (pos, local) = locate_offset(&heights, 10_000.0).unwrap();
        assert_eq!(pos, 8);
        assert!((local - 90.0).abs() < 1e-4);
        assert_eq!(locate_offset(&[], 0.0), None);
    }
}
