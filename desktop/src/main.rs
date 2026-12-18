//! Reader desktop entry point.
//!
//! GUI: `dsh-reader [book.epub|file.pdf|...]`
//! Headless inspection modes (used by tests and packaging smoke checks):
//!   `--version`
//!   `--check <book.epub> <report.txt>`      EPUB structure and sampled chapters
//!   `--flat <file> <report.txt>`            TXT/MD/DOCX/DOC/PDF extraction
//!   `--fonts <report.txt>`                  installed font families
//!   `--dump <file> <report.txt>`            every chapter title/char count

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

use dsh_reader_desktop::{epub, flat, fonts, gui};
use std::io::Write;
use std::path::{Path, PathBuf};

fn write_report(path: &Path, body: &str) -> Result<(), String> {
    let mut f = std::fs::File::create(path).map_err(|e| format!("cannot create {}: {}", path.display(), e))?;
    f.write_all(body.as_bytes()).map_err(|e| e.to_string())
}

fn ext_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn check_mode(epub_path: &Path) -> String {
    let mut report = String::new();
    match epub::Book::open(epub_path) {
        Ok(book) => {
            report.push_str(&format!(
                "title={}\nauthor={}\nchapters={}\n",
                book.title,
                book.author,
                book.chapters.len()
            ));
            for (i, ch) in book.chapters.iter().take(12).enumerate() {
                report.push_str(&format!("  [{}] {}\n", i, ch.title));
            }
            if !book.chapters.is_empty() {
                let mid = book.chapters.len() / 2;
                let samples = if book.chapters.len() == 1 { vec![0] } else { vec![0, mid, book.chapters.len() - 1] };
                for idx in samples {
                    match book.chapter_text(idx) {
                        Ok(t) => report.push_str(&format!(
                            "chapter {}: heading={:?} chars={}\n  head: {}\n",
                            idx,
                            t.heading,
                            t.body.chars().count(),
                            t.body.chars().take(80).collect::<String>()
                        )),
                        Err(e) => report.push_str(&format!("chapter {}: ERROR {}\n", idx, e)),
                    }
                }
            }
        }
        Err(e) => report.push_str(&format!("ERROR {}\n", e)),
    }
    report
}

fn flat_mode(path: &Path) -> String {
    let mut report = String::new();
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return format!("ERROR cannot read {}: {}\n", path.display(), e),
    };
    let ext = ext_of(path);
    match flat::FlatBook::open(path, &bytes, &ext) {
        Ok(book) => {
            report.push_str(&format!("title={}\nchapters={}\n", book.title, book.chapter_count()));
            for i in 0..book.chapter_count().min(12) {
                report.push_str(&format!("  [{}] {}\n", i, book.title_of(i)));
            }
            for idx in [0usize, book.chapter_count().saturating_sub(1)] {
                let (title, body) = book.chapter_text(idx);
                report.push_str(&format!(
                    "chapter {}: heading={:?} chars={}\n  head: {}\n",
                    idx,
                    title,
                    body.chars().count(),
                    body.chars().take(160).collect::<String>()
                ));
            }
        }
        Err(e) => report.push_str(&format!("ERROR {}\n", e)),
    }
    report
}

fn dump_mode(path: &Path) -> String {
    let mut report = String::new();
    let ext = ext_of(path);
    let loaded: Result<(String, Vec<String>, Vec<String>), String> = if ext == "epub" {
        epub::Book::open(path).map(|b| {
            let mut bodies = Vec::new();
            for i in 0..b.chapters.len() {
                bodies.push(b.chapter_text(i).map(|t| t.body).unwrap_or_default());
            }
            (b.title, b.chapters.iter().map(|c| c.title.clone()).collect(), bodies)
        })
    } else {
        std::fs::read(path)
            .map_err(|e| format!("cannot read: {}", e))
            .and_then(|bytes| {
                flat::FlatBook::open(path, &bytes, &ext).map(|b| {
                    let titles = (0..b.chapter_count()).map(|i| b.title_of(i)).collect();
                    let bodies = (0..b.chapter_count()).map(|i| b.chapter_text(i).1).collect();
                    (b.title, titles, bodies)
                })
            })
    };
    match loaded {
        Ok((title, titles, bodies)) => {
            report.push_str(&format!("title={}\nchapters={}\n", title, titles.len()));
            for (i, (t, b)) in titles.iter().zip(bodies.iter()).enumerate() {
                report.push_str(&format!("[{}] {} | chars={}\n", i, t, b.chars().count()));
            }
        }
        Err(e) => report.push_str(&format!("ERROR {}\n", e)),
    }
    report
}

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let arg = |idx: usize| args.get(idx).map(PathBuf::from);
    let first = args.first().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    match first.as_str() {
        "--version" | "-V" => {
            println!("Reader desktop {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        "--help" | "-h" => {
            println!("Reader desktop {}", env!("CARGO_PKG_VERSION"));
            println!("Usage: dsh-reader [book]                      open the GUI");
            println!("       dsh-reader --check <book.epub> <out>    inspect an EPUB");
            println!("       dsh-reader --flat <file> <out>          inspect TXT/MD/DOCX/DOC/PDF");
            println!("       dsh-reader --dump <file> <out>          list all chapters");
            println!("       dsh-reader --fonts <out>                list installed fonts");
            return;
        }
        mode @ ("--check" | "--flat" | "--fonts" | "--dump") => {
            let (report, out_path) = match mode {
                "--fonts" => {
                    let catalog = fonts::FontCatalog::discover();
                    let mut body = format!("bundled={}\n", fonts::BUNDLED_FAMILY);
                    let families = catalog.families();
                    body.push_str(&format!("count={}\n", families.len()));
                    for f in families {
                        body.push_str(&f);
                        body.push('\n');
                    }
                    (body, arg(1))
                }
                _ => {
                    let Some(input) = arg(1).filter(|p| p.exists()) else {
                        eprintln!("Reader: input file not found");
                        std::process::exit(2);
                    };
                    let body = match mode {
                        "--check" => check_mode(&input),
                        "--flat" => flat_mode(&input),
                        _ => dump_mode(&input),
                    };
                    (body, arg(2))
                }
            };
            let Some(out_path) = out_path else {
                eprintln!("Reader: missing report output path");
                std::process::exit(2);
            };
            let failed = report.starts_with("ERROR");
            if let Err(e) = write_report(&out_path, &report) {
                eprintln!("Reader: {e}");
                std::process::exit(2);
            }
            if failed {
                std::process::exit(1);
            }
            return;
        }
        _ => {}
    }
    let initial: Option<PathBuf> = arg(0).filter(|p| !p.to_string_lossy().starts_with("--"));
    std::process::exit(gui::run(initial));
}
