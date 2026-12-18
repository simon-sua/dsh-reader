//! Compact PDF text extraction for the desktop reader (FlateDecode + ToUnicode CMaps).

use crate::inflate;
use std::collections::HashMap;

struct Obj {
    dict: String,
    stream: Option<(usize, usize)>,
}

fn is_ws(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn find(hay: &[u8], needle: &[u8], from: usize, end: usize) -> Option<usize> {
    if needle.is_empty() || from >= hay.len() {
        return None;
    }
    let limit = end.min(hay.len());
    let mut i = from;
    while i + needle.len() <= limit {
        if hay[i] == needle[0] && &hay[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn latin(bytes: &[u8], start: usize, end: usize) -> String {
    let end = end.min(bytes.len());
    bytes[start.min(end)..end].iter().map(|&b| b as char).collect()
}

fn strip_zlib(data: &[u8]) -> &[u8] {
    if data.len() > 2 {
        let cmf = data[0];
        let flg = data[1];
        if cmf & 0x0f == 8 && (((cmf as u16) << 8) | flg as u16) % 31 == 0 {
            let skip = if flg & 0x20 != 0 { 6 } else { 2 };
            return &data[skip.min(data.len())..];
        }
    }
    data
}

fn hex_to_string(hex: &str) -> String {
    let mut out = String::new();
    let bytes: Vec<u8> = (0..hex.len() / 2)
        .filter_map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok())
        .collect();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let code = ((bytes[i] as u16) << 8) | bytes[i + 1] as u16;
        if let Some(c) = char::from_u32(code as u32) {
            out.push(c);
        }
        i += 2;
    }
    out
}

struct CMap {
    map: HashMap<String, String>,
    two_byte: bool,
}

fn hex_tokens(block: &str) -> Vec<String> {
    let bytes = block.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if let Some(rel) = bytes[i + 1..].iter().position(|&b| b == b'>') {
                let inner: String = block[i + 1..i + 1 + rel]
                    .chars()
                    .filter(|c| c.is_ascii_hexdigit())
                    .collect();
                if !inner.is_empty() {
                    out.push(inner);
                }
                i = i + rel + 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn parse_cmap(bytes: &[u8]) -> CMap {
    let s = latin(bytes, 0, bytes.len());
    let mut map = HashMap::new();
    let mut two_byte = false;
    let mut rest = s.as_str();
    while let Some(start) = rest.find("beginbfchar") {
        let after = &rest[start + 11..];
        let Some(end) = after.find("endbfchar") else { break };
        let tokens = hex_tokens(&after[..end]);
        for pair in tokens.chunks(2) {
            if pair.len() < 2 {
                continue;
            }
            let src = pair[0].trim().to_lowercase();
            if src.len() >= 4 {
                two_byte = true;
            }
            map.insert(src, hex_to_string(&pair[1]));
        }
        rest = &after[end + 9..];
    }
    let mut rest = s.as_str();
    while let Some(start) = rest.find("beginbfrange") {
        let after = &rest[start + 12..];
        let Some(end) = after.find("endbfrange") else { break };
        let tokens = hex_tokens(&after[..end]);
        let mut idx = 0;
        while idx + 2 < tokens.len() {
            let lo_hex = tokens[idx].trim().to_string();
            let hi_hex = tokens[idx + 1].trim().to_string();
            let dst_hex = tokens[idx + 2].trim().to_string();
            if let (Ok(lo), Ok(hi), Ok(dst_base)) = (
                u32::from_str_radix(&lo_hex, 16),
                u32::from_str_radix(&hi_hex, 16),
                u32::from_str_radix(&dst_hex, 16),
            ) {
                if lo_hex.len() >= 4 {
                    two_byte = true;
                }
                let digits = lo_hex.len();
                for (k, code) in (lo..=hi.min(lo + 2048)).enumerate() {
                    if let Some(c) = char::from_u32(dst_base + k as u32) {
                        map.insert(format!("{:0width$x}", code, width = digits), c.to_string());
                    }
                }
                idx += 3;
                continue;
            }
            idx += 1;
        }
        rest = &after[end + 10..];
    }
    CMap { map, two_byte }
}

fn decode_pdf_string(bytes: &[u8], cmap: Option<&CMap>) -> String {
    match cmap {
        None => bytes.iter().map(|&b| b as char).collect(),
        Some(c) => {
            let score = |text: &str| -> usize {
                text.chars()
                    .filter(|ch| {
                        let code = *ch as u32;
                        (0x4e00..=0x9fff).contains(&code)
                            || (0x3000..=0x303f).contains(&code)
                            || (0xff00..=0xffef).contains(&code)
                            || (32..127).contains(&code)
                    })
                    .count()
            };
            let decode = |step: usize| -> String {
                let mut out = String::new();
                let mut i = 0;
                while i < bytes.len() {
                    let mut key = String::new();
                    for k in 0..step {
                        if i + k < bytes.len() {
                            key.push_str(&format!("{:02x}", bytes[i + k]));
                        }
                    }
                    if let Some(text) = c.map.get(&key) {
                        out.push_str(text);
                    } else if step == 1 {
                        out.push(bytes[i] as char);
                    }
                    i += step;
                }
                out
            };
            // Some CMaps omit codespace hints; try both widths and keep the more readable text.
            let primary = decode(if c.two_byte { 2 } else { 1 });
            if bytes.len() >= 2 {
                let secondary = decode(if c.two_byte { 1 } else { 2 });
                if score(&secondary) > score(&primary) {
                    return secondary;
                }
            }
            primary
        }
    }
}

fn read_paren(s: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    let mut depth = 1i32;
    let mut i = start + 1;
    while i < s.len() && depth > 0 {
        match s[i] {
            b'\\' => {
                if i + 1 < s.len() {
                    let esc = match s[i + 1] {
                        b'n' => Some(b'\n'),
                        b'r' => Some(b'\r'),
                        b't' => Some(b'\t'),
                        b'b' => Some(8),
                        b'f' => Some(12),
                        b'(' | b')' | b'\\' => Some(s[i + 1]),
                        _ => None,
                    };
                    if let Some(v) = esc {
                        out.push(v);
                        i += 2;
                        continue;
                    }
                    if (b'0'..=b'7').contains(&s[i + 1]) {
                        let mut oct = String::new();
                        let mut j = i + 1;
                        while j < s.len() && oct.len() < 3 && (b'0'..=b'7').contains(&s[j]) {
                            oct.push(s[j] as char);
                            j += 1;
                        }
                        out.push(u8::from_str_radix(&oct, 8).unwrap_or(0));
                        i = j;
                        continue;
                    }
                    i += 2;
                    continue;
                }
                i += 1;
            }
            b'(' => {
                depth += 1;
                out.push(b'(');
                i += 1;
            }
            b')' => {
                depth -= 1;
                i += 1;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    (out, i)
}

fn content_text(content: &[u8], fonts: &HashMap<String, CMap>) -> String {
    let s = latin(content, 0, content.len());
    let bytes = s.as_bytes();
    let mut out = String::new();
    let mut font: Option<&CMap> = None;
    let mut pending = String::new();
    let mut last_y: Option<f64> = None;
    let mut nums: Vec<f64> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => {
                let (raw, next) = read_paren(bytes, i);
                out.push_str(&decode_pdf_string(&raw, font));
                i = next;
            }
            b'<' if bytes.get(i + 1) != Some(&b'<') => {
                let Some(end) = bytes[i..].iter().position(|&b| b == b'>') else { break };
                let hex: String = latin(bytes, i + 1, i + end)
                    .chars()
                    .filter(|c| c.is_ascii_hexdigit())
                    .collect();
                let raw: Vec<u8> = (0..hex.len() / 2)
                    .filter_map(|k| u8::from_str_radix(&hex[k * 2..k * 2 + 2], 16).ok())
                    .collect();
                out.push_str(&decode_pdf_string(&raw, font));
                i += end + 1;
            }
            b'/' => {
                let mut j = i + 1;
                while j < bytes.len() && !matches!(bytes[j], b' ' | b'\n' | b'\r' | b'\t' | b'/' | b'[' | b']' | b'(' | b')' | b'<' | b'>') {
                    j += 1;
                }
                pending = latin(bytes, i + 1, j);
                i = j;
            }
            b'-' | b'0'..=b'9' | b'.' => {
                let mut j = i + 1;
                while j < bytes.len() && matches!(bytes[j], b'-' | b'0'..=b'9' | b'.') {
                    j += 1;
                }
                if let Ok(v) = latin(bytes, i, j).parse::<f64>() {
                    nums.push(v);
                    if nums.len() > 16 {
                        nums.remove(0);
                    }
                }
                i = j;
            }
            b'T' if bytes.get(i + 1) == Some(&b'm') => {
                if nums.len() >= 6 {
                    let y = nums[nums.len() - 1];
                    if last_y.map(|prev| (prev - y).abs() > 2.0).unwrap_or(false) {
                        out.push('\n');
                    }
                    last_y = Some(y);
                }
                nums.clear();
                i += 2;
            }
            b'T' if matches!(bytes.get(i + 1), Some(b'd') | Some(b'D')) => {
                if nums.len() >= 2 {
                    let dy = nums[nums.len() - 1];
                    let y = last_y.unwrap_or(0.0) + dy;
                    if last_y.map(|prev| (prev - y).abs() > 2.0).unwrap_or(false) {
                        out.push('\n');
                    }
                    last_y = Some(y);
                }
                nums.clear();
                i += 2;
            }
            b'T' if bytes.get(i + 1) == Some(&b'f') => {
                font = fonts.get(&pending);
                nums.clear();
                i += 2;
            }
            b'T' if matches!(bytes.get(i + 1), Some(b'j') | Some(b'J')) => {
                nums.clear();
                i += 2;
            }
            b'\'' | b'"' => {
                out.push('\n');
                last_y = None;
                nums.clear();
                i += 1;
            }
            b'B' if bytes.get(i + 1) == Some(&b'T') => {
                last_y = None;
                nums.clear();
                i += 2;
            }
            b'E' if bytes.get(i + 1) == Some(&b'T') => {
                out.push('\n');
                last_y = None;
                nums.clear();
                i += 2;
            }
            b'T' if bytes.get(i + 1) == Some(&b'*') => {
                out.push('\n');
                last_y = None;
                nums.clear();
                i += 2;
            }
            b if b.is_ascii_alphabetic() => {
                let mut j = i + 1;
                while j < bytes.len() && (bytes[j].is_ascii_alphabetic() || bytes[j] == b'*') {
                    j += 1;
                }
                nums.clear();
                i = j;
            }
            _ => i += 1,
        }
    }
    let raw_lines: Vec<&str> = out.split('\n').map(|l| l.trim()).collect();
    let mut merged: Vec<String> = Vec::new();
    for line in raw_lines {
        if line.is_empty() {
            continue;
        }
        if let Some(prev) = merged.last_mut() {
            let chars = line.chars().count();
            let prev_chars = prev.chars().count();
            if (chars <= 2 || prev_chars <= 2) && chars + prev_chars <= 12 {
                prev.push_str(line);
                continue;
            }
        }
        merged.push(line.to_string());
    }
    merged.join("\n")
}

/// Extract per-page text from a PDF. Images/scans are not rendered here.
pub fn extract(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
    if find(bytes, b"/Encrypt", 0, bytes.len()).is_some() {
        return Err("加密 PDF 暂不支持".into());
    }
    let mut objs: HashMap<u32, Obj> = HashMap::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(idx) = find(bytes, b"obj", pos, bytes.len()) else { break };
        if idx > 4 {
            let mut j = idx;
            while j > 0 && is_ws(bytes[j - 1]) {
                j -= 1;
            }
            let gen_end = j;
            while j > 0 && bytes[j - 1].is_ascii_digit() {
                j -= 1;
            }
            let gen_start = j;
            let mut k = j;
            while k > 0 && is_ws(bytes[k - 1]) {
                k -= 1;
            }
            let num_end = k;
            while k > 0 && bytes[k - 1].is_ascii_digit() {
                k -= 1;
            }
            let num_start = k;
            let Some(end_obj) = find(bytes, b"endobj", idx + 3, bytes.len()) else { break };
            if num_start < num_end && gen_start < gen_end {
                if let Ok(num) = latin(bytes, num_start, num_end).parse::<u32>() {
                    if !objs.contains_key(&num) {
                        let stream_start = find(bytes, b"stream", idx + 3, end_obj);
                        let dict_end = stream_start.unwrap_or(end_obj);
                        let dict = latin(bytes, idx + 3, dict_end);
                        let stream = stream_start.and_then(|sp| {
                            let mut ds = sp + 6;
                            if bytes.get(ds) == Some(&13) {
                                ds += 1;
                            }
                            if bytes.get(ds) == Some(&10) {
                                ds += 1;
                            }
                            let es = find(bytes, b"endstream", ds, end_obj)?;
                            if es > ds {
                                Some((ds, es))
                            } else {
                                None
                            }
                        });
                        objs.insert(num, Obj { dict, stream });
                    }
                    pos = end_obj + 6;
                    continue;
                }
            }
        }
        pos = idx + 3;
    }
    if objs.is_empty() {
        return Err("无法解析 PDF 结构".into());
    }
    let mut decoded: HashMap<u32, Option<Vec<u8>>> = HashMap::new();
    let decode = |num: u32, objs: &HashMap<u32, Obj>, decoded: &mut HashMap<u32, Option<Vec<u8>>>| -> Option<Vec<u8>> {
        if let Some(cached) = decoded.get(&num) {
            return cached.clone();
        }
        let result = objs.get(&num).and_then(|o| {
            let (s, e) = o.stream?;
            let data = &bytes[s..e];
            if o.dict.contains("/FlateDecode") {
                inflate::inflate(strip_zlib(data)).ok()
            } else {
                Some(data.to_vec())
            }
        });
        decoded.insert(num, result.clone());
        result
    };

    // Expand object streams.
    let objstm: Vec<u32> = objs
        .iter()
        .filter(|(_, o)| o.dict.contains("/Type /ObjStm"))
        .map(|(n, _)| *n)
        .collect();
    for num in objstm {
        let Some(data) = decode(num, &objs, &mut decoded) else { continue };
        let s = latin(&data, 0, data.len());
        let n: usize = s
            .split("/N ")
            .nth(1)
            .and_then(|r| r.split_whitespace().next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let first: usize = s
            .split("/First ")
            .nth(1)
            .and_then(|r| r.split_whitespace().next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if n == 0 || first == 0 || first > s.len() {
            continue;
        }
        let head = &s[..first];
        let mut pairs: Vec<(u32, usize)> = Vec::new();
        let mut it = head.split_whitespace();
        while let (Some(a), Some(b)) = (it.next(), it.next()) {
            if let (Ok(on), Ok(off)) = (a.parse::<u32>(), b.parse::<usize>()) {
                pairs.push((on, off));
            }
        }
        for (idx, (on, off)) in pairs.iter().enumerate() {
            if objs.contains_key(on) {
                continue;
            }
            let start = first + off;
            let end = pairs.get(idx + 1).map(|(_, o)| first + o).unwrap_or(s.len());
            if start >= s.len() {
                continue;
            }
            objs.insert(
                *on,
                Obj {
                    dict: s[start..end.min(s.len())].to_string(),
                    stream: None,
                },
            );
        }
    }

    // Fonts with ToUnicode maps.
    let mut fonts: HashMap<String, CMap> = HashMap::new();
    for obj in objs.values() {
        let Some(font_pos) = obj.dict.find("/Font") else { continue };
        let rest = &obj.dict[font_pos..];
        let Some(open) = rest.find("<<") else { continue };
        let body = &rest[open + 2..];
        let mut cursor = body;
        while let Some(slash) = cursor.find('/') {
            let tail = &cursor[slash + 1..];
            let name_end = tail
                .find(|c: char| c.is_whitespace() || "/[]()<>".contains(c))
                .unwrap_or(tail.len());
            let name = tail[..name_end].to_string();
            let after_name = &tail[name_end..];
            let nums: Vec<&str> = after_name.split_whitespace().take(3).collect();
            if nums.len() == 3 && nums[1] == "0" && nums[2] == "R" {
                if let Ok(font_num) = nums[0].parse::<u32>() {
                    if let Some(font_obj) = objs.get(&font_num) {
                        if let Some(idx) = font_obj.dict.find("/ToUnicode") {
                            let seg = &font_obj.dict[idx + 10..];
                            let to_num = seg
                                .split_whitespace()
                                .next()
                                .and_then(|v| v.parse::<u32>().ok());
                            if let Some(to_num) = to_num {
                                if let Some(cmap_bytes) = decode(to_num, &objs, &mut decoded) {
                                    fonts.insert(name, parse_cmap(&cmap_bytes));
                                }
                            }
                        }
                    }
                }
            }
            cursor = after_name;
        }
    }

    let mut pages: Vec<u32> = objs
        .iter()
        .filter(|(_, o)| o.dict.contains("/Type /Page") && !o.dict.contains("/Type /Pages"))
        .map(|(n, _)| *n)
        .collect();
    pages.sort_unstable();

    let mut out: Vec<(String, String)> = Vec::new();
    for (index, page_num) in pages.iter().enumerate() {
        let Some(page) = objs.get(page_num) else { continue };
        let mut chunks: Vec<String> = Vec::new();
        if let Some(cpos) = page.dict.find("/Contents") {
            let seg = &page.dict[cpos + 9..];
            let refs: Vec<u32> = seg
                .split(|c: char| c.is_whitespace() || c == '[' || c == ']')
                .collect::<Vec<_>>()
                .windows(3)
                .filter(|w| w[1] == "0" && w[2] == "R")
                .filter_map(|w| w[0].parse::<u32>().ok())
                .take(8)
                .collect();
            for r in refs {
                if let Some(data) = decode(r, &objs, &mut decoded) {
                    chunks.push(content_text(&data, &fonts));
                }
            }
        }
        out.push((format!("第 {} 页", index + 1), chunks.join("\n")));
    }
    if out.is_empty() {
        return Err("未能提取 PDF 文字".into());
    }
    // Fallback: content-bearing streams anywhere.
    if out.iter().all(|(_, body)| body.trim().is_empty()) {
        let mut merged = String::new();
        let nums: Vec<u32> = objs.keys().copied().collect();
        for n in nums {
            if let Some(o) = objs.get(&n) {
                if o.stream.is_none()
                    || o.dict.contains("/Type /XRef")
                    || o.dict.contains("/Type /ObjStm")
                    || o.dict.contains("/Type /Image")
                {
                    continue;
                }
            }
            if let Some(data) = decode(n, &objs, &mut decoded) {
                let text = content_text(&data, &fonts);
                if !text.trim().is_empty() {
                    merged.push_str(&text);
                    merged.push('\n');
                }
            }
        }
        if merged.trim().is_empty() {
            return Err("未能从这个 PDF 提取到文字（可能是扫描图片版）。".into());
        }
        out.clear();
        out.push(("全文".to_string(), merged));
    }
    Ok(out)
}
