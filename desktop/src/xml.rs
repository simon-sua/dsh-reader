//! A tiny, forgiving XML reader — enough for container.xml / OPF / NCX / nav.xhtml.

pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn find_all<'a>(&'a self, name: &str, out: &mut Vec<&'a Node>) {
        if self.name == name {
            out.push(self);
        }
        for c in &self.children {
            c.find_all(name, out);
        }
    }

    pub fn all(&self, name: &str) -> Vec<&Node> {
        let mut v = Vec::new();
        self.find_all(name, &mut v);
        v
    }

    pub fn first(&self, name: &str) -> Option<&Node> {
        if self.name == name {
            return Some(self);
        }
        for c in &self.children {
            if let Some(n) = c.first(name) {
                return Some(n);
            }
        }
        None
    }

    pub fn child<'a>(&'a self, name: &str) -> Option<&'a Node> {
        self.children.iter().find(|c| c.name == name)
    }

    /// Text of this node including all descendants.
    pub fn deep_text(&self) -> String {
        let mut s = self.text.clone();
        for c in &self.children {
            s.push_str(&c.deep_text());
        }
        s
    }

    /// Trimmed, whitespace-collapsed text of this node and descendants.
    pub fn deep_text_clean(&self) -> String {
        let raw = self.deep_text();
        let mut out = String::with_capacity(raw.len());
        let mut last_space = true;
        for ch in raw.chars() {
            if ch.is_whitespace() {
                if !last_space {
                    out.push(' ');
                    last_space = true;
                }
            } else {
                out.push(ch);
                last_space = false;
            }
        }
        out.trim().to_string()
    }
}

fn local_name(name: &str) -> String {
    match name.rfind(':') {
        Some(i) => name[i + 1..].to_string(),
        None => name.to_string(),
    }
}

fn starts_with(hay: &[char], needle: &str) -> bool {
    let n: Vec<char> = needle.chars().collect();
    hay.len() >= n.len() && hay[..n.len()] == n[..]
}

/// Find `needle` in `hay`, returning its absolute char index.
fn find_seq(hay: &[char], from: usize, needle: &str) -> Option<usize> {
    let n: Vec<char> = needle.chars().collect();
    if n.is_empty() || hay.len() < n.len() {
        return None;
    }
    let mut i = from;
    while i + n.len() <= hay.len() {
        if hay[i..i + n.len()] == n[..] {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub fn parse(bytes: &[u8]) -> Node {
    let src = String::from_utf8_lossy(bytes);
    let chars: Vec<char> = src.chars().collect();
    let mut root = Node {
        name: "#document".into(),
        attrs: Vec::new(),
        children: Vec::new(),
        text: String::new(),
    };
    // stack of indices into a flat tree by walking `children` recursively via pointer chain
    let mut stack: Vec<*mut Node> = vec![&mut root as *mut Node];
    let mut i = 0usize;
    let n = chars.len();

    while i < n {
        let c = chars[i];
        if c == '<' {
            if i + 1 < n && chars[i + 1] == '!' {
                // comment / doctype / CDATA
                if starts_with(&chars[i..], "<!--") {
                    if let Some(end) = find_seq(&chars, i + 4, "-->") {
                        i = end + 3;
                        continue;
                    }
                    break;
                }
                if starts_with(&chars[i..], "<![CDATA[") {
                    if let Some(end) = find_seq(&chars, i + 9, "]]>") {
                        let txt: String = chars[i + 9..end].iter().collect();
                        unsafe {
                            (**stack.last().unwrap()).text.push_str(&txt);
                        }
                        i = end + 3;
                        continue;
                    }
                    break;
                }
                let mut j = i + 2;
                let mut depth = 0i32;
                while j < n {
                    if chars[j] == '[' {
                        depth += 1;
                    } else if chars[j] == ']' {
                        depth -= 1;
                    } else if chars[j] == '>' && depth <= 0 {
                        break;
                    }
                    j += 1;
                }
                i = (j + 1).min(n);
                continue;
            }
            if i + 1 < n && chars[i + 1] == '?' {
                if let Some(end) = find_seq(&chars, i + 2, "?>") {
                    i = end + 2;
                    continue;
                }
                break;
            }
            if i + 1 < n && chars[i + 1] == '/' {
                // end tag
                let mut j = i + 2;
                let mut name = String::new();
                while j < n && !chars[j].is_whitespace() && chars[j] != '>' {
                    name.push(chars[j]);
                    j += 1;
                }
                while j < n && chars[j] != '>' {
                    j += 1;
                }
                let local = local_name(name.trim());
                if stack.len() > 1 {
                    // pop until matching name (tolerant to mismatch)
                    let mut k = stack.len() - 1;
                    while k > 0 {
                        let cur_name = unsafe { (*stack[k]).name.clone() };
                        if cur_name == local {
                            stack.truncate(k);
                            break;
                        }
                        k -= 1;
                    }
                }
                i = (j + 1).min(n);
                continue;
            }
            // start tag
            let mut j = i + 1;
            let mut name = String::new();
            while j < n && !chars[j].is_whitespace() && chars[j] != '>' && chars[j] != '/' {
                name.push(chars[j]);
                j += 1;
            }
            let local = local_name(name.trim());
            let mut attrs: Vec<(String, String)> = Vec::new();
            let mut self_close = false;
            while j < n {
                while j < n && chars[j].is_whitespace() {
                    j += 1;
                }
                if j >= n {
                    break;
                }
                if chars[j] == '>' {
                    j += 1;
                    break;
                }
                if chars[j] == '/' {
                    self_close = true;
                    j += 1;
                    continue;
                }
                // attribute name
                let mut an = String::new();
                while j < n && chars[j] != '=' && !chars[j].is_whitespace() && chars[j] != '>' {
                    an.push(chars[j]);
                    j += 1;
                }
                while j < n && chars[j].is_whitespace() {
                    j += 1;
                }
                let mut av = String::new();
                if j < n && chars[j] == '=' {
                    j += 1;
                    while j < n && chars[j].is_whitespace() {
                        j += 1;
                    }
                    if j < n && (chars[j] == '"' || chars[j] == '\'') {
                        let quote = chars[j];
                        j += 1;
                        while j < n && chars[j] != quote {
                            av.push(chars[j]);
                            j += 1;
                        }
                        j += 1;
                    }
                }
                if !an.is_empty() {
                    attrs.push((local_name(an.trim()), decode_entities(&av)));
                }
            }
            let node = Node {
                name: local,
                attrs,
                children: Vec::new(),
                text: String::new(),
            };
            let parent = unsafe { &mut **stack.last().unwrap() };
            parent.children.push(node);
            if !self_close {
                let child_ptr = unsafe { &mut **stack.last().unwrap() }
                    .children
                    .last_mut()
                    .unwrap() as *mut Node;
                stack.push(child_ptr);
            }
            i = j.min(n);
            continue;
        }

        // text run
        let start = i;
        while i < n && chars[i] != '<' {
            i += 1;
        }
        let txt: String = chars[start..i].iter().collect();
        let decoded = decode_entities(&txt);
        unsafe {
            (**stack.last().unwrap()).text.push_str(&decoded);
        }
    }

    root
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '&' {
            if chars[i..].starts_with(&['&', '#']) {
                // numeric
                let mut j = i + 2;
                let mut hex = false;
                if j < chars.len() && (chars[j] == 'x' || chars[j] == 'X') {
                    hex = true;
                    j += 1;
                }
                let mut num = 0u32;
                let mut digits = 0;
                while j < chars.len() && chars[j] != ';' && digits < 8 {
                    let c = chars[j];
                    let d = if hex {
                        c.to_digit(16)
                    } else {
                        c.to_digit(10)
                    };
                    match d {
                        Some(v) => {
                            num = num * if hex { 16 } else { 10 } + v;
                            j += 1;
                            digits += 1;
                        }
                        None => break,
                    }
                }
                if j < chars.len() && chars[j] == ';' && digits > 0 {
                    if let Some(ch) = char::from_u32(num) {
                        out.push(ch);
                    }
                    i = j + 1;
                    continue;
                }
            } else {
                // look for ";" within a short window (char based)
                let mut semi = 0usize;
                let mut found = false;
                let mut j = i + 1;
                while j < chars.len() && j <= i + 10 {
                    if chars[j] == ';' {
                        semi = j;
                        found = true;
                        break;
                    }
                    j += 1;
                }
                if found {
                    let ent: String = chars[i + 1..semi].iter().collect();
                    let ent = ent.as_str();
                    let rep = match ent {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        "nbsp" => Some(' '),
                        "ndash" => Some('–'),
                        "mdash" => Some('—'),
                        "hellip" => Some('…'),
                        "ldquo" => Some('“'),
                        "rdquo" => Some('”'),
                        "lsquo" => Some('‘'),
                        "rsquo" => Some('’'),
                        "middot" => Some('·'),
                        "times" => Some('×'),
                        "copy" => Some('©'),
                        "reg" => Some('®'),
                        _ => None,
                    };
                    if let Some(ch) = rep {
                        out.push(ch);
                        i = semi + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
