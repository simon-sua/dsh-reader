//! Extract readable plain text from an XHTML chapter, preserving paragraph breaks.

use crate::xml::decode_entities;

const BLOCK_TAGS: &[&str] = &[
    "p",
    "div",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "li",
    "tr",
    "section",
    "article",
    "blockquote",
    "td",
    "th",
    "dt",
    "dd",
    "pre",
    "hr",
    "body",
];

fn is_block(tag: &str) -> bool {
    BLOCK_TAGS.contains(&tag)
}

pub struct ChapterText {
    pub heading: String,
    pub body: String,
}

/// Convert chapter HTML into plain text with paragraphs separated by CRLF.
pub fn to_text(html: &[u8]) -> ChapterText {
    let src = String::from_utf8_lossy(html);
    let chars: Vec<char> = src.chars().collect();
    let n = chars.len();

    let mut paragraphs: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut headings: Vec<String> = Vec::new();
    let mut heading_buf = String::new();
    let mut heading_tag_depth: i32 = 0;
    let mut skip_depth: i32 = 0; // inside <script>/<style>
    let mut i = 0usize;

    macro_rules! flush {
        () => {
            let t = normalize(&cur);
            if !t.is_empty() {
                paragraphs.push(t);
            }
            cur.clear();
        };
    }

    while i < n {
        let c = chars[i];
        if c == '<' {
            // comments / declarations inside HTML
            if i + 3 < n && chars[i + 1] == '!' {
                if chars[i + 2] == '-' && chars[i + 3] == '-' {
                    // comment: search -->
                    let mut j = i + 4;
                    while j + 2 < n {
                        if chars[j] == '-' && chars[j + 1] == '-' && chars[j + 2] == '>' {
                            break;
                        }
                        j += 1;
                    }
                    i = (j + 3).min(n);
                    continue;
                }
                let mut j = i + 2;
                while j < n && chars[j] != '>' {
                    j += 1;
                }
                i = (j + 1).min(n);
                continue;
            }
            if i + 1 < n && chars[i + 1] == '?' {
                let mut j = i + 2;
                while j + 1 < n {
                    if chars[j] == '?' && chars[j + 1] == '>' {
                        break;
                    }
                    j += 1;
                }
                i = (j + 2).min(n);
                continue;
            }
            // parse tag
            let closing = i + 1 < n && chars[i + 1] == '/';
            let mut j = if closing { i + 2 } else { i + 1 };
            let mut name = String::new();
            while j < n {
                let ch = chars[j];
                if ch.is_whitespace() || ch == '>' || ch == '/' {
                    break;
                }
                name.push(ch);
                j += 1;
            }
            let tag = name.to_ascii_lowercase();
            // consume attributes (respect quotes)
            let mut quote: Option<char> = None;
            while j < n {
                let ch = chars[j];
                match quote {
                    Some(q) => {
                        if ch == q {
                            quote = None;
                        }
                    }
                    None => {
                        if ch == '"' || ch == '\'' {
                            quote = Some(ch);
                        } else if ch == '>' {
                            break;
                        }
                    }
                }
                j += 1;
            }
            let self_closing = j > 0 && chars.get(j.wrapping_sub(1)).copied() == Some('/');
            i = (j + 1).min(n);

            if tag == "script" || tag == "style" || tag == "head" {
                if closing {
                    if skip_depth > 0 {
                        skip_depth -= 1;
                    }
                } else if !self_closing {
                    skip_depth += 1;
                }
                continue;
            }
            if skip_depth > 0 {
                continue;
            }

            match tag.as_str() {
                "br" => {
                    if heading_tag_depth > 0 {
                        heading_buf.push(' ');
                    } else {
                        flush!();
                    }
                }
                "h1" | "h2" | "h3" => {
                    if closing {
                        if heading_tag_depth > 0 {
                            heading_tag_depth -= 1;
                        }
                        if heading_tag_depth == 0 {
                            let t = normalize(&heading_buf);
                            if !t.is_empty() {
                                headings.push(t);
                            }
                            heading_buf.clear();
                            flush!();
                        }
                    } else {
                        flush!();
                        heading_tag_depth += 1;
                    }
                }
                t if is_block(t) => {
                    flush!();
                }
                _ => {}
            }
            continue;
        }

        // text content
        let start = i;
        while i < n && chars[i] != '<' {
            i += 1;
        }
        let raw: String = chars[start..i].iter().collect();
        let text = decode_entities(&raw);
        if skip_depth > 0 {
            continue;
        }
        if heading_tag_depth > 0 {
            heading_buf.push_str(&text);
        } else {
            cur.push_str(&text);
        }
    }
    flush!();

    // drop duplicated leading heading paragraph
    let heading = headings.first().cloned().unwrap_or_default();
    if !heading.is_empty() {
        if let Some(first) = paragraphs.first() {
            if normalize(first) == normalize(&heading) {
                paragraphs.remove(0);
            }
        }
    }

    let body = paragraphs.join("\r\n");
    ChapterText { heading, body }
}

fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending_space = false;
    for ch in s.chars() {
        if ch == '\u{3000}' || ch == '\u{a0}' || ch.is_whitespace() {
            pending_space = true;
        } else {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        }
    }
    out.trim().to_string()
}
