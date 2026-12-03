//! Pure YAML front-matter fence splitting and field parsing (`BLK-04`).
//!
//! Leaf module with zero dependencies on other crate modules, shared by `md`, `blocks`, `map`,
//! and `board`.

pub struct Split {
    pub raw: String,
    /// Lines the front matter takes, through its closing fence or blank line.
    pub end: usize,
    /// The source with those lines blanked.
    pub body: String,
}

pub struct RawField {
    pub key: String,
    pub value: String,
    pub items: Option<Vec<String>>,
}

/// Extracts only the raw front-matter text without allocating or scanning the note body.
pub fn raw(src: &str) -> Option<String> {
    let mut lines = src.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let first = lines.next()?;
    let first = first.strip_prefix('\u{feff}').unwrap_or(first);
    if first == "---" {
        let mut out = Vec::new();
        for l in lines {
            if l == "---" || l == "..." {
                return Some(out.join("\n"));
            }
            out.push(l);
        }
        return None;
    }
    if !bare_key(first) {
        return None;
    }
    let mut head = vec![first];
    for l in lines {
        if l.trim().is_empty() {
            break;
        }
        head.push(l);
    }
    let n = bare_len(&head)?;
    Some(head[..n].join("\n"))
}

pub fn split(src: &str) -> Option<Split> {
    let mut lines: Vec<&str> = src.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    if let Some(f) = lines.first_mut() {
        *f = f.strip_prefix('\u{feff}').unwrap_or(f);
    }
    fenced(&lines).or_else(|| bare(&lines))
}

fn cut(lines: &[&str], from: usize, to: usize, end: usize) -> Split {
    let body = std::iter::repeat_n("", end).chain(lines[end..].iter().copied()).collect::<Vec<_>>().join("\n");
    Split { raw: lines[from..to].join("\n"), end, body }
}

fn fenced(lines: &[&str]) -> Option<Split> {
    if lines.first() != Some(&"---") {
        return None;
    }
    let i = lines.iter().skip(1).position(|l| *l == "---" || *l == "...")? + 1;
    Some(cut(lines, 1, i, i + 1))
}

fn bare_key(l: &str) -> bool {
    let b = l.as_bytes();
    if b.is_empty() || !(b[0].is_ascii_alphabetic() || b[0] == b'_') {
        return false;
    }
    let n = b.iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_' || **c == b'-').count();
    b.get(n) == Some(&b':') && matches!(b.get(n + 1), None | Some(b' '))
}

/// How many lines bare front matter takes at the top of `lines`, up to the blank line
/// that ends it.
pub fn bare_len(lines: &[&str]) -> Option<usize> {
    let mut keys = 0;
    let mut i = 0;
    while i < lines.len() && !lines[i].trim().is_empty() {
        if bare_key(lines[i]) {
            keys += 1;
        } else if !(keys > 0 && lines[i].starts_with(char::is_whitespace)) {
            return None;
        }
        i += 1;
    }
    (keys >= 2).then_some(i)
}

fn bare(lines: &[&str]) -> Option<Split> {
    let i = bare_len(lines)?;
    Some(cut(lines, 0, i, (i + 1).min(lines.len())))
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    let b = v.as_bytes();
    if b.len() >= 2 && ((b[0] == b'"' && b[b.len() - 1] == b'"') || (b[0] == b'\'' && b[b.len() - 1] == b'\'')) {
        return v[1..v.len() - 1].to_string();
    }
    // ` # comment` at the end goes.
    match v.char_indices().find(|&(k, c)| c == '#' && k > 0 && v[..k].ends_with(char::is_whitespace)) {
        Some((k, _)) => v[..k].trim_end().to_string(),
        None => v.to_string(),
    }
}

fn flow_list(v: &str) -> Vec<String> {
    let inner = &v.trim()[1..v.trim().len() - 1];
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in inner.chars() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
                cur.push(c);
            }
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                cur.push(c);
            }
            None if c == ',' => out.push(unquote(&std::mem::take(&mut cur))),
            None => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(unquote(&cur));
    }
    out.into_iter().filter(|s| !s.is_empty()).collect()
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}

/// `key:` and the rest of a line: `^([A-Za-z0-9_][A-Za-z0-9_ .-]*?)\s*:(?:\s+(.*))?$`.
fn key_line(l: &str) -> Option<(String, String)> {
    let b = l.as_bytes();
    if b.is_empty() || !(b[0].is_ascii_alphanumeric() || b[0] == b'_') {
        return None;
    }
    for (k, c) in l.char_indices() {
        if c == ':' {
            let after = &l[k + 1..];
            if after.is_empty() || after.starts_with(char::is_whitespace) {
                return Some((l[..k].trim_end().to_string(), after.trim().to_string()));
            }
        }
        if !(c.is_ascii_alphanumeric() || matches!(c, '_' | ' ' | '.' | '-' | '\t')) {
            return None;
        }
    }
    None
}

pub fn parse(raw: &str) -> Vec<RawField> {
    let lines: Vec<&str> = raw.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let Some((key, rest)) = key_line(line).filter(|_| indent(line) == 0) else {
            i += 1;
            continue;
        };
        i += 1;
        let mut body: Vec<&str> = Vec::new();
        while i < lines.len() && (lines[i].trim().is_empty() || indent(lines[i]) > 0 || lines[i].starts_with("- ")) {
            if lines[i].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                break;
            }
            body.push(lines[i]);
            i += 1;
        }
        while body.last().is_some_and(|l| l.trim().is_empty()) {
            body.pop();
        }
        let trimmed: Vec<&str> = body.iter().map(|l| l.trim()).collect();
        if matches!(rest.as_str(), ">" | "|" | ">+" | ">-" | "|+" | "|-") {
            let text = trimmed.join("\n");
            let value = if rest.starts_with('|') { text } else { fold(&text) };
            out.push(RawField { key, value, items: None });
        } else if rest.is_empty() && !body.is_empty() && body.iter().all(|l| l.trim().is_empty() || l.trim_start().starts_with("- ")) {
            let items = body.iter().filter(|l| !l.trim().is_empty()).map(|l| unquote(l.trim_start().strip_prefix("- ").unwrap_or(l))).collect();
            out.push(RawField { key, value: String::new(), items: Some(items) });
        } else if rest.is_empty() {
            out.push(RawField { key, value: trimmed.join(", "), items: None });
        } else if rest.starts_with('[') && rest.ends_with(']') {
            out.push(RawField { key, value: String::new(), items: Some(flow_list(&rest)) });
        } else {
            let mut v = unquote(&rest);
            if !body.is_empty() {
                v = format!("{v} {}", trimmed.join(" "));
            }
            out.push(RawField { key, value: v, items: None });
        }
    }
    out
}

/// A folded scalar: single newlines become spaces, blank lines one newline.
fn fold(t: &str) -> String {
    let mut out = String::new();
    for (k, para) in t.split("\n\n").enumerate() {
        if k > 0 {
            out.push('\n');
        }
        out.push_str(&para.split('\n').collect::<Vec<_>>().join(" "));
    }
    out
}
