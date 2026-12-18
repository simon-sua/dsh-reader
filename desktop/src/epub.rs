//! EPUB parsing: container -> OPF -> spine -> TOC.

use crate::html;
use crate::xml::{self, Node};
use crate::zip::Zip;
use std::path::Path;

pub struct Chapter {
    pub title: String,
    /// Path inside the ZIP.
    pub href: String,
}

pub struct Book {
    pub title: String,
    pub author: String,
    pub chapters: Vec<Chapter>,
    zip: Zip,
}

fn join_path(base_dir: &str, rel: &str) -> String {
    let rel = rel.split('#').next().unwrap_or(rel);
    let rel = rel.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    if !rel.starts_with('/') && !base_dir.is_empty() {
        for p in base_dir.split('/') {
            if p.is_empty() || p == "." {
                continue;
            }
            parts.push(p);
        }
    }
    for p in rel.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn dir_of(path: &str) -> String {
    match path.rfind('/') {
        Some(i) => path[..i].to_string(),
        None => String::new(),
    }
}

fn local_title(node: &Node) -> String {
    node.deep_text_clean()
}

impl Book {
    pub fn open(path: impl AsRef<Path>) -> Result<Book, String> {
        let zip = Zip::open(path).map_err(|e| format!("打开 EPUB 失败: {}", e))?;

        let container = zip
            .read_by_name("META-INF/container.xml")
            .map_err(|e| format!("读取 container.xml 失败: {}", e))?;
        let croot = xml::parse(&container);
        let rootfile = croot
            .first("rootfile")
            .ok_or_else(|| "container.xml 中缺少 rootfile".to_string())?;
        let opf_path = rootfile
            .attr("full-path")
            .ok_or_else(|| "container.xml 中缺少 full-path".to_string())?
            .to_string();
        let opf_dir = dir_of(&opf_path);

        let opf_bytes = zip
            .read_by_name(&opf_path)
            .map_err(|e| format!("读取 OPF 失败: {}", e))?;
        let opf = xml::parse(&opf_bytes);

        let title = opf
            .first("title")
            .map(|n| local_title(n))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "未知书名".to_string());
        let author = opf
            .first("creator")
            .map(|n| local_title(n))
            .unwrap_or_default();

        // manifest: id -> (href, media-type, properties)
        struct Item {
            href: String,
            media_type: String,
            properties: String,
        }
        let mut manifest: Vec<(String, Item)> = Vec::new();
        for item in opf.all("item") {
            let id = item.attr("id").unwrap_or("").to_string();
            let href = item.attr("href").unwrap_or("").to_string();
            if id.is_empty() || href.is_empty() {
                continue;
            }
            manifest.push((
                id,
                Item {
                    href: join_path(&opf_dir, &href),
                    media_type: item.attr("media-type").unwrap_or("").to_string(),
                    properties: item.attr("properties").unwrap_or("").to_string(),
                },
            ));
        }
        let find_item = |id: &str| manifest.iter().find(|(k, _)| k == id).map(|(_, v)| v);

        // spine
        let mut chapters: Vec<Chapter> = Vec::new();
        for itemref in opf.all("itemref") {
            let idref = match itemref.attr("idref") {
                Some(v) => v,
                None => continue,
            };
            if let Some(item) = find_item(idref) {
                chapters.push(Chapter {
                    title: String::new(),
                    href: item.href.clone(),
                });
            }
        }
        if chapters.is_empty() {
            return Err("EPUB 中没有可阅读的章节（spine 为空）".to_string());
        }

        // TOC: prefer NCX, then nav.xhtml
        let mut toc_filled = false;
        if let Some((_, ncx)) = manifest
            .iter()
            .find(|(_, it)| it.media_type == "application/x-dtbncx+xml")
        {
            if let Ok(bytes) = zip.read_by_name(&ncx.href) {
                toc_filled = Self::apply_ncx(&bytes, &ncx.href, &mut chapters);
            }
        }
        if !toc_filled {
            if let Some((_, nav)) = manifest
                .iter()
                .find(|(_, it)| it.properties.split_whitespace().any(|p| p == "nav"))
            {
                if let Ok(bytes) = zip.read_by_name(&nav.href) {
                    toc_filled = Self::apply_nav(&bytes, &nav.href, &mut chapters);
                }
            }
        }
        let _ = toc_filled;

        // fallback titles
        for (i, ch) in chapters.iter_mut().enumerate() {
            if ch.title.trim().is_empty() {
                ch.title = format!("第 {} 节", i + 1);
            }
        }

        Ok(Book {
            title,
            author,
            chapters,
            zip,
        })
    }

    fn apply_ncx(bytes: &[u8], ncx_path: &str, chapters: &mut [Chapter]) -> bool {
        let root = xml::parse(bytes);
        let base = dir_of(ncx_path);
        let mut filled = false;
        for nav in root.all("navPoint") {
            let label = nav
                .first("navLabel")
                .map(|n| n.deep_text_clean())
                .unwrap_or_default();
            let src = nav
                .first("content")
                .and_then(|c| c.attr("src"))
                .unwrap_or("");
            if label.is_empty() || src.is_empty() {
                continue;
            }
            let full = join_path(&base, src);
            if let Some(pos) = chapters.iter().position(|c| c.href == full) {
                if chapters[pos].title.trim().is_empty() {
                    chapters[pos].title = label;
                    filled = true;
                }
            }
        }
        filled
    }

    fn apply_nav(bytes: &[u8], nav_path: &str, chapters: &mut [Chapter]) -> bool {
        let root = xml::parse(bytes);
        let base = dir_of(nav_path);
        let mut filled = false;
        for a in root.all("a") {
            let label = a.deep_text_clean();
            let href = match a.attr("href") {
                Some(h) => h,
                None => continue,
            };
            if label.is_empty() || href.is_empty() {
                continue;
            }
            let full = join_path(&base, href);
            if let Some(pos) = chapters.iter().position(|c| c.href == full) {
                if chapters[pos].title.trim().is_empty() {
                    chapters[pos].title = label;
                    filled = true;
                }
            }
        }
        filled
    }

    /// Plain text of chapter `idx` (paragraphs separated by CRLF) plus its heading.
    pub fn chapter_text(&self, idx: usize) -> Result<html::ChapterText, String> {
        let ch = self
            .chapters
            .get(idx)
            .ok_or_else(|| "章节索引越界".to_string())?;
        let bytes = self
            .zip
            .read_by_name(&ch.href)
            .map_err(|e| format!("读取章节失败: {}", e))?;
        let mut text = html::to_text(&bytes);
        if text.heading.trim().is_empty() {
            text.heading = ch.title.clone();
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_book_and_reads_first_chapter() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.epub");
        let book = Book::open(&path).expect("打开 epub");
        assert_eq!(book.chapters.len(), 2, "章节数量异常: {}", book.chapters.len());
        assert!(book.title.contains("样章"), "title={}", book.title);
        assert!(book.author.contains("Reader"));
        println!("title={} chapters={}", book.title, book.chapters.len());
        assert_eq!(book.chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["第一章 初见", "第二章 回声"]);
        let first = book.chapter_text(0).expect("读章节");
        assert_eq!(first.heading, "第一章 初见");
        assert!(first.body.contains("第一段正文"), "body={:?}", first.body);
        assert!(first.body.contains("Reader & 朋友"), "entity decoding failed: {:?}", first.body);
        assert!(first.body.contains("第二段正文"), "paragraph breaks lost: {:?}", first.body);
        let second = book.chapter_text(1).expect("读第二章");
        assert!(second.body.contains("第二章的正文"), "body={:?}", second.body);
        assert!(book.chapter_text(2).is_err(), "out-of-range chapter must fail");
    }

    #[test]
    fn rejects_non_epub_input() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/not-a-book.epub");
        assert!(Book::open(&path).is_err());
    }
}
