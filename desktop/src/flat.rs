//! Books made of plain text: TXT, Markdown, Word (.docx/.doc) and PDF text.

use crate::pdftext;
use crate::xml;
use crate::zip::Zip;
use encoding_rs::{GB18030, UTF_16BE, UTF_16LE};
use std::path::Path;

pub enum ChapterBody {
    Range(usize, usize),
    Owned(String),
}

pub struct FlatChapter {
    pub title: String,
    pub body: ChapterBody,
}

pub struct FlatBook {
    pub title: String,
    pub chapters: Vec<FlatChapter>,
    text: Option<String>,
}

/// Decode plain text on every OS: UTF-8 (with or without BOM), UTF-16 with a
/// BOM, then GB18030 (a superset of GBK/GB2312) for legacy Chinese files.
pub fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).trim_start_matches('\u{feff}').to_string();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (text, _, _) = UTF_16LE.decode(&bytes[2..]);
        return text.trim_start_matches('\u{feff}').to_string();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (text, _, _) = UTF_16BE.decode(&bytes[2..]);
        return text.trim_start_matches('\u{feff}').to_string();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.trim_start_matches('\u{feff}').to_string();
    }
    // Not valid UTF-8: treat as GB18030 instead of emitting replacement characters.
    let (text, _, _) = GB18030.decode(bytes);
    text.trim_start_matches('\u{feff}').to_string()
}

fn stem(path: &Path) -> String {
    path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "未命名".to_string())
}

fn is_md_heading(line: &str) -> Option<String> {
    let t = line.trim_start();
    if !t.starts_with('#') {
        return None;
    }
    let hashes = t.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = t[hashes..].trim();
    if rest.is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

fn is_chapter_line(line: &str) -> bool {
    let t = line.trim();
    if t.chars().count() > 60 {
        return false;
    }
    // Prose can start with "第二章的正文……"; real headings are short standalone
    // lines without sentence punctuation.
    if t.chars().any(|c| matches!(c, '。' | '！' | '？' | '；' | '，' | '、' | '.' | '!' | '?' | ';' | ',')) {
        return false;
    }
    let mut chars = t.chars();
    if chars.next() != Some('第') {
        return false;
    }
    let mut digits = 0;
    for c in t.chars().skip(1) {
        if c.is_ascii_digit() || "零一二三四五六七八九十百千两".contains(c) {
            digits += 1;
        } else {
            break;
        }
    }
    digits > 0 && (t.contains('章') || t.contains('节') || t.contains('回') || t.contains('卷') || t.contains('篇'))
}

fn split_text(text: &str, markdown: bool) -> Vec<(String, usize, usize)> {
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut offset = 0usize;
    for line in text.split('\n') {
        lines.push((offset, line));
        offset += line.len() + 1;
    }
    let total = text.len();
    let mut heads: Vec<(usize, String)> = Vec::new();
    if markdown {
        for (idx, (_, line)) in lines.iter().enumerate() {
            if let Some(title) = is_md_heading(line) {
                heads.push((idx, title));
            }
        }
    }
    if heads.len() < 2 {
        heads.clear();
        for (idx, (_, line)) in lines.iter().enumerate() {
            if is_chapter_line(line) {
                heads.push((idx, line.trim().to_string()));
            }
        }
    }
    if heads.len() >= 2 {
        let mut out = Vec::new();
        if heads[0].0 > 0 {
            let start = lines[heads[0].0].0;
            if start > 0 {
                out.push(("前言".to_string(), 0, start));
            }
        }
        for (k, (idx, title)) in heads.iter().enumerate() {
            let body_idx = idx + 1;
            let start = lines.get(body_idx).map(|(o, _)| *o).unwrap_or(total);
            let end = heads
                .get(k + 1)
                .and_then(|(next, _)| lines.get(*next))
                .map(|(o, _)| *o)
                .unwrap_or(total);
            if end > start {
                out.push((title.clone(), start, end));
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    // No headings: split into readable chunks at line boundaries.
    let mut out = Vec::new();
    let mut chunk_start_idx = 0usize;
    let mut chars = 0usize;
    for (i, (offset, line)) in lines.iter().enumerate() {
        chars += line.chars().count() + 1;
        if chars > 7000 && i > chunk_start_idx {
            let start = lines[chunk_start_idx].0;
            let end = *offset;
            out.push((String::new(), start, end));
            chunk_start_idx = i;
            chars = 0;
        }
    }
    let start = lines.get(chunk_start_idx).map(|(o, _)| *o).unwrap_or(total);
    if total > start {
        out.push((String::new(), start, total));
    }
    for (i, entry) in out.iter_mut().enumerate() {
        if entry.0.is_empty() {
            entry.0 = format!("第 {} 节", i + 1);
        }
    }
    out
}

fn docx_book(path: &Path) -> Result<FlatBook, String> {
    let zip = Zip::open(path).map_err(|e| format!("打开 DOCX 失败: {}", e))?;
    let xml_bytes = zip
        .read_by_name("word/document.xml")
        .map_err(|e| format!("读取 word/document.xml 失败: {}", e))?;
    let root = xml::parse(&xml_bytes);
    let mut paras_all: Vec<&xml::Node> = Vec::new();
    root.find_all("p", &mut paras_all);
    let mut paras: Vec<(String, String, String)> = Vec::new(); // text, style, indent
    for p in paras_all {
        let mut text = String::new();
        collect_word_text(p, &mut text);
        let clean = text
            .replace(' ', " ")
            .replace("\r", "")
            .lines()
            .map(|l| l.trim_end())
            .collect::<Vec<_>>()
            .join("\n");
        let mut style = String::new();
        if let Some(style_node) = descendant(p, "pStyle", 0) {
            if let Some(v) = style_node.attr("val") {
                style = v.to_string();
            }
        }
        let mut indent = String::new();
        if let Some(ind) = descendant(p, "ind", 0) {
            let first_raw = ind.attr("firstLineChars").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
            let first_tw = ind.attr("firstLine").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
            let left_raw = ind.attr("leftChars").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
            let left_tw = ind.attr("left").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
            let first = if first_raw > 0 { first_raw / 100 } else { first_tw / 240 };
            let left = if left_raw > 0 { left_raw / 100 } else { left_tw / 240 };
            let total = (first.clamp(0, 12) + left.clamp(0, 12)) as usize;
            indent = "\u{3000}".repeat(total);
        }
        paras.push((clean, style, indent));
    }
    if !paras.iter().any(|(t, _, _)| !t.is_empty()) {
        return Err("这个 DOCX 没有可提取的正文".into());
    }
    let heading_style = paras.iter().any(|(_, s, _)| s.starts_with("Heading"));
    let mut chapters: Vec<FlatChapter> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut heading = String::new();
    let flush = |heading: &str, lines: &mut Vec<String>, chapters: &mut Vec<FlatChapter>| {
        if lines.iter().any(|l| !l.trim().is_empty()) {
            chapters.push(FlatChapter {
                title: if heading.is_empty() {
                    format!("第 {} 节", chapters.len() + 1)
                } else {
                    heading.to_string()
                },
                body: ChapterBody::Owned(lines.join("\n\n")),
            });
        }
        lines.clear();
    };
    for (text, style, indent) in paras {
        if text.trim().is_empty() {
            if lines.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
                continue;
            }
            lines.push(String::new());
            continue;
        }
        let is_heading = if heading_style {
            style.starts_with("Heading")
        } else {
            is_chapter_line(&text)
        };
        if is_heading {
            flush(&heading, &mut lines, &mut chapters);
            heading = text.trim().to_string();
        } else {
            lines.push(format!("{}{}", indent, text));
        }
    }
    flush(&heading, &mut lines, &mut chapters);
    Ok(FlatBook {
        title: stem(path),
        chapters,
        text: None,
    })
}

fn collect_word_text(node: &xml::Node, out: &mut String) {
    out.push_str(&node.text);
    for child in &node.children {
        match child.name.as_str() {
            "t" => out.push_str(&child.text),
            "tab" => out.push('\t'),
            "br" | "cr" => out.push('\n'),
            _ => collect_word_text(child, out),
        }
    }
}

fn descendant<'a>(node: &'a xml::Node, name: &str, depth: usize) -> Option<&'a xml::Node> {
    if depth > 4 {
        return None;
    }
    for child in &node.children {
        if child.name == name {
            return Some(child);
        }
        if let Some(found) = descendant(child, name, depth + 1) {
            return Some(found);
        }
    }
    None
}

fn legacy_doc_text(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() < 4 || &bytes[0..4] != [0xd0, 0xcf, 0x11, 0xe0] {
        return Err("不是有效的 WORD 97-2003 文档".into());
    }
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut units = bytes.chunks_exact(2);
    let flush = |current: &mut String, paragraphs: &mut Vec<String>| {
        let clean = current.trim_end().to_string();
        if clean.trim().chars().count() >= 2 {
            paragraphs.push(clean);
        }
        current.clear();
    };
    for chunk in &mut units {
        let code = chunk[0] as u32 | ((chunk[1] as u32) << 8);
        let readable = code == 9
            || code == 32
            || (33..127).contains(&code)
            || (0x3000..=0x303f).contains(&code)
            || (0x4900..=0x9fff).contains(&code)
            || (0xff00..=0xffef).contains(&code);
        if code == 13 || code == 7 {
            flush(&mut current, &mut paragraphs);
        } else if code == 10 {
            current.push(' ');
        } else if readable {
            if let Some(c) = char::from_u32(code) {
                current.push(c);
            }
        } else if current.chars().count() >= 8 {
            flush(&mut current, &mut paragraphs);
        } else {
            current.clear();
        }
    }
    flush(&mut current, &mut paragraphs);
    let mut seen = std::collections::HashSet::new();
    let mut blocks: Vec<String> = Vec::new();
    for p in paragraphs {
        let key = p.trim().to_string();
        if seen.contains(&key) {
            continue;
        }
        seen.insert(key);
        blocks.push(p);
    }
    let text = blocks.join("\n\n");
    if text.chars().filter(|c| !c.is_whitespace()).count() < 40 {
        return Err("这个 .doc 无法提取正文，请用 Word 另存为 .docx 后再打开".into());
    }
    Ok(text)
}

impl FlatBook {
    pub fn open(path: &Path, bytes: &[u8], ext: &str) -> Result<FlatBook, String> {
        let ext = ext.to_ascii_lowercase();
        match ext.as_str() {
            "docx" => docx_book(path),
            "doc" => {
                let text = legacy_doc_text(bytes)?;
                Ok(Self::from_text(path, text, false))
            }
            "pdf" => {
                let pages = pdftext::extract(bytes)?;
                let chapters = pages
                    .into_iter()
                    .map(|(title, body)| FlatChapter {
                        title,
                        body: ChapterBody::Owned(body),
                    })
                    .collect();
                Ok(FlatBook {
                    title: stem(path),
                    chapters,
                    text: None,
                })
            }
            "md" | "markdown" => Ok(Self::from_text(path, decode_text(bytes), true)),
            _ => Ok(Self::from_text(path, decode_text(bytes), false)),
        }
    }

    fn from_text(path: &Path, text: String, markdown: bool) -> FlatBook {
        let split = split_text(&text, markdown);
        let chapters = split
            .into_iter()
            .map(|(title, start, end)| FlatChapter {
                title,
                body: ChapterBody::Range(start, end),
            })
            .collect();
        FlatBook {
            title: stem(path),
            chapters,
            text: Some(text),
        }
    }

    pub fn chapter_count(&self) -> usize {
        self.chapters.len()
    }

    pub fn title_of(&self, idx: usize) -> String {
        self.chapters
            .get(idx)
            .map(|c| c.title.clone())
            .unwrap_or_default()
    }

    pub fn chapter_text(&self, idx: usize) -> (String, String) {
        let Some(chapter) = self.chapters.get(idx) else {
            return (String::new(), String::new());
        };
        let body = match &chapter.body {
            ChapterBody::Owned(s) => s.clone(),
            ChapterBody::Range(start, end) => self
                .text
                .as_ref()
                .map(|t| {
                    let start = (*start).min(t.len());
                    let end = (*end).min(t.len());
                    t[start..end].to_string()
                })
                .unwrap_or_default(),
        };
        (chapter.title.clone(), body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8_with_and_without_bom() {
        assert_eq!(decode_text("第一章 开始".as_bytes()), "第一章 开始");
        assert_eq!(decode_text(&[0xEF, 0xBB, 0xBF, b'R', b'e', b'a', b'd', b'e', b'r']), "Reader");
    }

    #[test]
    fn decodes_utf16_bom() {
        let mut le = vec![0xFF, 0xFE];
        for u in "中文Reader".encode_utf16() {
            le.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode_text(&le), "中文Reader");
        let mut be = vec![0xFE, 0xFF];
        for u in "中文Reader".encode_utf16() {
            be.extend_from_slice(&u.to_be_bytes());
        }
        assert_eq!(decode_text(&be), "中文Reader");
    }

    #[test]
    fn decodes_gbk_and_gb18030_legacy_text_without_windows_apis() {
        // GBK encodings of "第一章 开始\n这是旧版中文文本。"
        let gbk: &[u8] = &[
            0xb5, 0xda, 0xd2, 0xbb, 0xd5, 0xc2, 0x20, 0xbf, 0xaa, 0xca, 0xbc, 0x0a, 0xd5, 0xe2,
            0xca, 0xc7, 0xbe, 0xc9, 0xb0, 0xe6, 0xd6, 0xd0, 0xce, 0xc4, 0xce, 0xc4, 0xb1, 0xbe,
            0xa1, 0xa3,
        ];
        assert_eq!(decode_text(gbk), "第一章 开始\n这是旧版中文文本。");
        // UTF-8 bytes passed through GB18030 would be mojibake, so valid UTF-8 must win first.
        assert_eq!(decode_text("第一章 开始".as_bytes()), "第一章 开始");
    }

    #[test]
    fn splits_plain_text_and_markdown() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let txt = std::fs::read(dir.join("sample.txt")).unwrap();
        let book = FlatBook::open(&dir.join("sample.txt"), &txt, "txt").unwrap();
        assert_eq!(book.chapter_count(), 2);
        assert!(book.title_of(0).contains("第一章"));
        assert!(book.chapter_text(1).1.contains("第二章正文"));

        let md = std::fs::read(dir.join("sample.md")).unwrap();
        let book = FlatBook::open(&dir.join("sample.md"), &md, "md").unwrap();
        assert_eq!(book.chapter_count(), 3, "preface + two headings: {:?}", (0..book.chapter_count()).map(|i| book.title_of(i)).collect::<Vec<_>>());
        assert_eq!(book.title_of(1), "第一章");
    }

    #[test]
    fn chapter_heading_heuristic_ignores_prose_sentences() {
        assert!(is_chapter_line("第一章 初见"));
        assert!(is_chapter_line("第十二回 风起"));
        assert!(!is_chapter_line("第二章的正文，用于验证目录跳转与章节读取。"));
        assert!(!is_chapter_line("第一章的正文在这里。"));
        assert!(!is_chapter_line("第二章的正文。"));
        // A TXT file whose prose starts with a chapter marker must not be split at that sentence.
        let text = "第一章 初见\n这是正文。\n第二章的正文，仍然属于第一章。\n\n第二章 回声\n新的正文。\n";
        let parts = split_text(text, false);
        assert_eq!(parts.len(), 2, "parts={parts:?}");
        assert_eq!(parts[0].0, "第一章 初见");
        assert_eq!(parts[1].0, "第二章 回声");
        assert!(text[parts[0].1..parts[0].2].contains("仍然属于第一章"));
    }

    #[test]
    fn bad_inputs_return_errors_instead_of_panicking() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        assert!(FlatBook::open(&dir.join("not-a-book.epub"), b"not a pdf", "pdf").is_err());
        assert!(FlatBook::open(&dir.join("not-a-book.epub"), &[0xd0, 0xcf, 0x11, 0xe0, 0, 0], "doc").is_err());
    }
}
