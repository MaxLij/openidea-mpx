use std::ops::Range;

use openidea_plugin::syntax::{Fold, FoldKind, Highlight, Symbol, SymbolKind, Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Template,
    Script,
    Style,
    Json,
}

impl BlockKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Template => "template",
            Self::Script => "script",
            Self::Style => "style",
            Self::Json => "json",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Block {
    pub kind: BlockKind,
    pub open_start: usize,
    pub open_end: usize,
    pub close_start: usize,
    pub close_end: usize,
    pub content_start: usize,
    pub content_end: usize,
    pub attrs: Vec<(String, Option<String>)>,
}

impl Block {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_deref())
    }

    fn lang(&self) -> Option<String> {
        self.attr("lang").map(|s| s.to_ascii_lowercase())
    }
}

pub fn blocks(text: &str) -> Vec<Block> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let Some(rel) = text[i..].find('<') else { break };
        let lt = i + rel;
        if text[lt..].starts_with("<!--") {
            i = match find_sub(text, lt + 4, bytes.len(), "-->") {
                Some(p) => p + 3,
                None => bytes.len(),
            };
            continue;
        }
        let Some((name_len, mut kind)) = block_open_name(text, lt) else {
            i = lt + 1;
            continue;
        };
        let Some(open_end) = find_tag_end(text, lt) else {
            i = lt + 1;
            continue;
        };
        let name = &text[lt + 1..lt + 1 + name_len];
        let attrs = parse_attrs(text, lt, open_end, name_len);
        if kind == BlockKind::Script && is_json_script(&attrs) {
            kind = BlockKind::Json;
        }
        let self_closing = text[lt..open_end].trim_end().trim_end_matches('>').trim_end().ends_with('/');
        if self_closing {
            out.push(Block {
                kind,
                open_start: lt,
                open_end,
                close_start: open_end,
                close_end: open_end,
                content_start: open_end,
                content_end: open_end,
                attrs,
            });
            i = open_end;
            continue;
        }
        match find_matching_close(text, open_end, name) {
            Some((close_start, close_end)) => {
                out.push(Block {
                    kind,
                    open_start: lt,
                    open_end,
                    close_start,
                    close_end,
                    content_start: open_end,
                    content_end: close_start,
                    attrs,
                });
                i = close_end;
            }
            None => {
                out.push(Block {
                    kind,
                    open_start: lt,
                    open_end,
                    close_start: bytes.len(),
                    close_end: bytes.len(),
                    content_start: open_end,
                    content_end: bytes.len(),
                    attrs,
                });
                i = bytes.len();
            }
        }
    }
    out
}

fn is_json_script(attrs: &[(String, Option<String>)]) -> bool {
    attrs.iter().any(|(k, v)| {
        let v = v.as_deref().unwrap_or_default().to_ascii_lowercase();
        (k == "type" && v.contains("json")) || (k == "name" && v == "json")
    })
}

fn block_open_name(text: &str, lt: usize) -> Option<(usize, BlockKind)> {
    let s = &text[lt + 1..];
    let bytes = s.as_bytes();
    for (name, kind) in [
        ("template", BlockKind::Template),
        ("script", BlockKind::Script),
        ("style", BlockKind::Style),
    ] {
        let n = name.len();
        if bytes.len() >= n && bytes[..n].eq_ignore_ascii_case(name.as_bytes()) {
            let next = bytes.get(n).copied();
            if matches!(next, None | Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')) {
                return Some((n, kind));
            }
        }
    }
    None
}

fn find_tag_end(text: &str, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = from + 1;
    let mut quote = 0u8;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

fn parse_attrs(text: &str, tag_start: usize, tag_end: usize, name_len: usize) -> Vec<(String, Option<String>)> {
    let bytes = text.as_bytes();
    let mut attrs = Vec::new();
    let mut i = (tag_start + 1 + name_len).min(tag_end);
    while i < tag_end {
        while i < tag_end && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b'/') {
            i += 1;
        }
        if i >= tag_end || bytes[i] == b'>' {
            break;
        }
        let ns = i;
        while i < tag_end && !matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b'=' | b'/' | b'>') {
            i += 1;
        }
        if i == ns {
            i += 1;
            continue;
        }
        let name = text[ns..i].to_ascii_lowercase();
        while i < tag_end && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }
        let mut value = None;
        if i < tag_end && bytes[i] == b'=' {
            i += 1;
            while i < tag_end && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            if i < tag_end && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let vs = i;
                while i < tag_end && bytes[i] != q {
                    i += 1;
                }
                value = Some(text[vs..i].to_string());
                if i < tag_end {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < tag_end && !matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b'>') {
                    i += 1;
                }
                value = Some(text[vs..i].to_string());
            }
        }
        attrs.push((name, value));
    }
    attrs
}

fn find_matching_close(text: &str, from: usize, name: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let n = name.len();
    let mut depth = 1usize;
    let mut i = from;
    while i < bytes.len() {
        let Some(rel) = text[i..].find('<') else { break };
        let lt = i + rel;
        if text[lt..].starts_with("<!--") {
            i = match find_sub(text, lt + 4, bytes.len(), "-->") {
                Some(p) => p + 3,
                None => bytes.len(),
            };
            continue;
        }
        let rest = &text[lt + 1..];
        let rb = rest.as_bytes();
        if rb.first() == Some(&b'/') {
            if rb.len() > n && rb[1..1 + n].eq_ignore_ascii_case(name.as_bytes()) {
                let next = rb.get(1 + n).copied();
                if matches!(next, None | Some(b' ' | b'\t' | b'\r' | b'\n' | b'>')) {
                    depth -= 1;
                    if depth == 0 {
                        let end = find_tag_end(text, lt)?;
                        return Some((lt, end));
                    }
                    i = find_tag_end(text, lt).unwrap_or(lt + 2);
                    continue;
                }
            }
        } else if rb.len() >= n && rb[..n].eq_ignore_ascii_case(name.as_bytes()) {
            let next = rb.get(n).copied();
            if matches!(next, None | Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')) {
                if let Some(end) = find_tag_end(text, lt) {
                    let self_closing = text[lt..end].trim_end().trim_end_matches('>').trim_end().ends_with('/');
                    if !self_closing {
                        depth += 1;
                    }
                    i = end;
                    continue;
                }
            }
        }
        i = lt + 1;
    }
    None
}

pub fn highlight_tokens(text: &str) -> Vec<Token> {
    tokenize(text, false)
}

fn tokenize(text: &str, include_injected: bool) -> Vec<Token> {
    let blocks = blocks(text);
    let mut out = Vec::new();
    let mut pos = 0;
    for block in &blocks {
        lex_top_level(text, pos, block.open_start, &mut out);
        lex_tag(text, block.open_start, block.open_end, &mut out);
        match block.kind {
            BlockKind::Template => lex_template(text, block.content_start, block.content_end, &mut out),
            _ if include_injected => match block.kind {
                BlockKind::Script => lex_js(text, block.content_start, block.content_end, &mut out),
                BlockKind::Json => lex_json(text, block.content_start, block.content_end, &mut out),
                BlockKind::Style => lex_css(text, block.content_start, block.content_end, &mut out),
                BlockKind::Template => {}
            },
            _ => {}
        }
        if block.close_start < block.close_end {
            lex_tag(text, block.close_start, block.close_end, &mut out);
        }
        pos = block.close_end.max(block.open_end);
    }
    lex_top_level(text, pos, text.len(), &mut out);
    out
}

fn push(out: &mut Vec<Token>, start: usize, end: usize, kind: Highlight) {
    if start < end {
        out.push(Token {
            range: start..end,
            kind,
        });
    }
}

fn find_sub(text: &str, start: usize, end: usize, needle: &str) -> Option<usize> {
    if start >= end {
        return None;
    }
    text.get(start..end)?.find(needle).map(|p| start + p)
}

fn lex_top_level(text: &str, start: usize, end: usize, out: &mut Vec<Token>) {
    let bytes = text.as_bytes();
    let mut i = start;
    while i < end {
        if bytes[i] == b'<' && i + 3 < end && &bytes[i..i + 4] == b"<!--" {
            let cs = i;
            i = match find_sub(text, i + 4, end, "-->") {
                Some(p) => (p + 3).min(end),
                None => end,
            };
            push(out, cs, i, Highlight::Comment);
            continue;
        }
        i += 1;
    }
}

fn lex_tag(text: &str, start: usize, end: usize, out: &mut Vec<Token>) {
    if start >= end {
        return;
    }
    let bytes = text.as_bytes();
    if start + 1 < end && bytes[start] == b'<' && bytes[start + 1] == b'/' {
        lex_close_tag(text, start, end, out);
    } else {
        lex_open_tag(text, start, end, out);
    }
}

fn lex_close_tag(text: &str, start: usize, end: usize, out: &mut Vec<Token>) {
    let bytes = text.as_bytes();
    push(out, start, (start + 2).min(end), Highlight::Punctuation);
    let mut i = (start + 2).min(end);
    while i < end && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    let ns = i;
    while i < end && !matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b'>') {
        i += 1;
    }
    push(out, ns, i, Highlight::Tag);
    while i < end && bytes[i] != b'>' {
        i += 1;
    }
    if i < end {
        push(out, i, i + 1, Highlight::Punctuation);
    }
}

fn lex_open_tag(text: &str, start: usize, end: usize, out: &mut Vec<Token>) {
    let bytes = text.as_bytes();
    if start >= end {
        return;
    }
    let mut i = (start + 1).min(end);
    push(out, start, i, Highlight::Punctuation);
    let ns = i;
    while i < end && !matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/') {
        i += 1;
    }
    push(out, ns, i, Highlight::Tag);
    while i < end {
        while i < end && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }
        if i >= end {
            return;
        }
        let b = bytes[i];
        if b == b'>' {
            push(out, i, i + 1, Highlight::Punctuation);
            return;
        }
        if b == b'/' && i + 1 < end && bytes[i + 1] == b'>' {
            push(out, i, i + 2, Highlight::Punctuation);
            return;
        }
        let as_ = i;
        while i < end && !matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b'=' | b'>' | b'/') {
            i += 1;
        }
        if i == as_ {
            i += 1;
            continue;
        }
        let kind = if is_directive(&text[as_..i]) {
            Highlight::Keyword
        } else {
            Highlight::Attribute
        };
        push(out, as_, i, kind);
        while i < end && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }
        if i < end && bytes[i] == b'=' {
            push(out, i, i + 1, Highlight::Operator);
            i += 1;
            while i < end && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            if i < end && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                push(out, i, i + 1, Highlight::Punctuation);
                let vs = i + 1;
                let mut j = vs;
                while j < end && bytes[j] != q {
                    j += 1;
                }
                lex_attr_value(text, vs, j, out);
                if j < end {
                    push(out, j, j + 1, Highlight::Punctuation);
                    i = j + 1;
                } else {
                    i = end;
                }
            } else {
                let vs = i;
                while i < end && !matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/') {
                    i += 1;
                }
                push(out, vs, i, Highlight::String);
            }
        }
    }
}

fn is_directive(attr: &str) -> bool {
    let lower = attr.to_ascii_lowercase();
    lower.starts_with("wx:")
        || lower.starts_with("mpx:")
        || lower.starts_with("bind")
        || lower.starts_with("catch")
        || lower.starts_with(':')
        || lower.starts_with('@')
        || lower.starts_with("v-")
        || lower.starts_with("i18n")
}

fn lex_attr_value(text: &str, start: usize, end: usize, out: &mut Vec<Token>) {
    if start >= end {
        return;
    }
    let bytes = text.as_bytes();
    let mut chunk = start;
    let mut i = start;
    while i + 1 < end {
        if bytes[i] == b'{' && bytes[i + 1] == b'{' {
            if let Some(close) = find_mustache_close(text, i + 2, end) {
                push(out, chunk, i, Highlight::String);
                push(out, i, i + 2, Highlight::Punctuation);
                lex_js(text, i + 2, close, out);
                push(out, close, close + 2, Highlight::Punctuation);
                i = close + 2;
                chunk = i;
                continue;
            }
        }
        i += 1;
    }
    push(out, chunk, end, Highlight::String);
}

fn find_mustache_close(text: &str, start: usize, end: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = start;
    let mut quote = 0u8;
    while i + 1 < end {
        let b = bytes[i];
        if quote != 0 {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == quote {
                quote = 0;
            }
            i += 1;
            continue;
        }
        if b == b'\'' || b == b'"' {
            quote = b;
            i += 1;
            continue;
        }
        if b == b'}' && bytes[i + 1] == b'}' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn lex_template(text: &str, start: usize, end: usize, out: &mut Vec<Token>) {
    let bytes = text.as_bytes();
    let mut i = start;
    while i < end {
        if bytes[i] == b'<' {
            if i + 3 < end && &bytes[i..i + 4] == b"<!--" {
                let cs = i;
                i = match find_sub(text, i + 4, end, "-->") {
                    Some(p) => (p + 3).min(end),
                    None => end,
                };
                push(out, cs, i, Highlight::Comment);
                continue;
            }
            if i + 1 < end && bytes[i + 1] == b'!' {
                let cs = i;
                i = match find_sub(text, i, end, ">") {
                    Some(p) => p + 1,
                    None => end,
                };
                push(out, cs, i, Highlight::Comment);
                continue;
            }
            if i + 1 < end && bytes[i + 1] == b'/' {
                lex_close_tag(text, i, end.min(find_tag_end(text, i).unwrap_or(end)), out);
                i = find_tag_end(text, i).unwrap_or(end).min(end);
                continue;
            }
            if i + 1 < end && is_tag_start(bytes[i + 1]) {
                let tag_end = find_tag_end(text, i).unwrap_or(end).min(end);
                lex_open_tag(text, i, tag_end, out);
                i = tag_end;
                continue;
            }
            push(out, i, i + 1, Highlight::Punctuation);
            i += 1;
            continue;
        }
        if bytes[i] == b'{' && i + 1 < end && bytes[i + 1] == b'{' {
            if let Some(close) = find_mustache_close(text, i + 2, end) {
                push(out, i, i + 2, Highlight::Punctuation);
                lex_js(text, i + 2, close, out);
                push(out, close, close + 2, Highlight::Punctuation);
                i = close + 2;
                continue;
            }
        }
        i += 1;
    }
}

fn is_tag_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

#[derive(Clone, Copy, PartialEq)]
enum Prev {
    None,
    FunctionKeyword,
    Punct(u8),
    Other,
}

fn lex_js(text: &str, start: usize, end: usize, out: &mut Vec<Token>) {
    let bytes = text.as_bytes();
    let mut i = start;
    let mut prev = Prev::None;
    while i < end {
        let b = bytes[i];
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < end && bytes[i + 1] == b'/' {
            let s = i;
            i = match find_sub(text, i + 2, end, "\n") {
                Some(p) => p,
                None => end,
            };
            push(out, s, i, Highlight::Comment);
            prev = Prev::Other;
            continue;
        }
        if b == b'/' && i + 1 < end && bytes[i + 1] == b'*' {
            let s = i;
            i = match find_sub(text, i + 2, end, "*/") {
                Some(p) => (p + 2).min(end),
                None => end,
            };
            let doc = text[s..i.min(text.len())].starts_with("/**") && !text[s..i.min(text.len())].starts_with("/**/");
            push(out, s, i, if doc { Highlight::DocComment } else { Highlight::Comment });
            prev = Prev::Other;
            continue;
        }
        if matches!(b, b'\'' | b'"' | b'`') {
            let s = i;
            let q = b;
            i += 1;
            while i < end {
                let c = bytes[i];
                if c == b'\\' {
                    i += 1;
                    if i < end {
                        i = next_boundary(bytes, i, end);
                    }
                } else if c == q {
                    i += 1;
                    break;
                } else if c == b'\n' && q != b'`' {
                    break;
                } else {
                    i = next_boundary(bytes, i, end);
                }
            }
            push(out, s, i, Highlight::String);
            prev = Prev::Other;
            continue;
        }
        if b.is_ascii_digit() || (b == b'.' && i + 1 < end && bytes[i + 1].is_ascii_digit()) {
            let s = i;
            if b == b'.' {
                i += 1;
            }
            while i < end {
                let c = bytes[i];
                if c.is_ascii_hexdigit()
                    || matches!(c, b'_' | b'.' | b'x' | b'X' | b'b' | b'B' | b'o' | b'O' | b'e' | b'E' | b'n')
                {
                    i += 1;
                } else if matches!(c, b'+' | b'-') && matches!(bytes[i.saturating_sub(1)], b'e' | b'E') {
                    i += 1;
                } else {
                    break;
                }
            }
            push(out, s, i, Highlight::Number);
            prev = Prev::Other;
            continue;
        }
        if is_ident_start(b) {
            let s = i;
            i += 1;
            while i < end && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let word = &text[s..i];
            if is_js_keyword(word) {
                push(out, s, i, Highlight::Keyword);
                prev = if word == "function" {
                    Prev::FunctionKeyword
                } else {
                    Prev::Other
                };
            } else if is_js_constant(word) {
                push(out, s, i, Highlight::Constant);
                prev = Prev::Other;
            } else if word == "this" || word == "super" {
                push(out, s, i, Highlight::SelfVariable);
                prev = Prev::Other;
            } else if is_type_word(word) {
                push(out, s, i, Highlight::Type);
                prev = Prev::Other;
            } else {
                let mut j = i;
                while j < end && matches!(bytes[j], b' ' | b'\t' | b'\r' | b'\n') {
                    j += 1;
                }
                if j < end && bytes[j] == b'(' {
                    let kind = match prev {
                        Prev::FunctionKeyword | Prev::Punct(b'{') | Prev::Punct(b',') | Prev::Punct(b';') => {
                            Highlight::Function
                        }
                        _ => Highlight::FunctionCall,
                    };
                    push(out, s, i, kind);
                }
                prev = Prev::Other;
            }
            continue;
        }
        if is_operator(b) {
            let s = i;
            while i < end && is_operator(bytes[i]) {
                i += 1;
            }
            push(out, s, i, Highlight::Operator);
            prev = Prev::Other;
            continue;
        }
        if is_punct(b) {
            push(out, i, i + 1, Highlight::Punctuation);
            prev = Prev::Punct(b);
            i += 1;
            continue;
        }
        i = next_boundary(bytes, i, end);
        prev = Prev::Other;
    }
}

fn lex_json(text: &str, start: usize, end: usize, out: &mut Vec<Token>) {
    let bytes = text.as_bytes();
    let mut i = start;
    while i < end {
        let b = bytes[i];
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < end && bytes[i + 1] == b'/' {
            let s = i;
            i = find_sub(text, i + 2, end, "\n").unwrap_or(end);
            push(out, s, i, Highlight::Comment);
            continue;
        }
        if b == b'/' && i + 1 < end && bytes[i + 1] == b'*' {
            let s = i;
            i = match find_sub(text, i + 2, end, "*/") {
                Some(p) => (p + 2).min(end),
                None => end,
            };
            push(out, s, i, Highlight::Comment);
            continue;
        }
        if b == b'"' {
            let s = i;
            i += 1;
            while i < end {
                let c = bytes[i];
                if c == b'\\' {
                    i += 1;
                    if i < end {
                        i = next_boundary(bytes, i, end);
                    }
                } else if c == b'"' {
                    i += 1;
                    break;
                } else {
                    i = next_boundary(bytes, i, end);
                }
            }
            let mut j = i;
            while j < end && matches!(bytes[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            let kind = if j < end && bytes[j] == b':' {
                Highlight::Property
            } else {
                Highlight::String
            };
            push(out, s, i, kind);
            continue;
        }
        if b.is_ascii_digit() || (b == b'-' && i + 1 < end && bytes[i + 1].is_ascii_digit()) {
            let s = i;
            i += 1;
            while i < end
                && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'.' | b'e' | b'E' | b'+' | b'-'))
            {
                i += 1;
            }
            push(out, s, i, Highlight::Number);
            continue;
        }
        if b.is_ascii_alphabetic() {
            let s = i;
            while i < end && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            if matches!(&text[s..i], "true" | "false" | "null") {
                push(out, s, i, Highlight::Constant);
            }
            continue;
        }
        if matches!(b, b'{' | b'}' | b'[' | b']' | b',' | b':') {
            push(out, i, i + 1, Highlight::Punctuation);
        }
        i = next_boundary(bytes, i, end);
    }
}

fn lex_css(text: &str, start: usize, end: usize, out: &mut Vec<Token>) {
    let bytes = text.as_bytes();
    let mut i = start;
    let mut depth = 0i32;
    while i < end {
        let b = bytes[i];
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < end && bytes[i + 1] == b'*' {
            let s = i;
            i = match find_sub(text, i + 2, end, "*/") {
                Some(p) => (p + 2).min(end),
                None => end,
            };
            push(out, s, i, Highlight::Comment);
            continue;
        }
        if b == b'/' && i + 1 < end && bytes[i + 1] == b'/' {
            let s = i;
            i = find_sub(text, i + 2, end, "\n").unwrap_or(end);
            push(out, s, i, Highlight::Comment);
            continue;
        }
        if matches!(b, b'\'' | b'"') {
            let s = i;
            let q = b;
            i += 1;
            while i < end {
                let c = bytes[i];
                if c == b'\\' {
                    i += 1;
                    if i < end {
                        i = next_boundary(bytes, i, end);
                    }
                } else if c == q {
                    i += 1;
                    break;
                } else {
                    i = next_boundary(bytes, i, end);
                }
            }
            push(out, s, i, Highlight::String);
            continue;
        }
        if b == b'@' {
            let s = i;
            i += 1;
            while i < end && is_css_ident(bytes[i]) {
                i += 1;
            }
            push(out, s, i, Highlight::Keyword);
            continue;
        }
        if b == b'#' {
            let s = i;
            let mut j = i + 1;
            while j < end && bytes[j].is_ascii_hexdigit() {
                j += 1;
            }
            let hex_len = j - s - 1;
            let boundary = j >= end || !is_css_ident(bytes[j]);
            if matches!(hex_len, 3 | 4 | 6 | 8) && boundary {
                push(out, s, j, Highlight::Constant);
                i = j;
                continue;
            }
            push(out, i, i + 1, Highlight::Punctuation);
            i += 1;
            continue;
        }
        if b.is_ascii_digit() || (b == b'.' && i + 1 < end && bytes[i + 1].is_ascii_digit()) {
            let s = i;
            i += 1;
            while i < end && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'.' | b'%')) {
                i += 1;
            }
            while i < end && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            push(out, s, i, Highlight::Number);
            continue;
        }
        if b == b'!' {
            let s = i;
            i += 1;
            while i < end && is_css_ident(bytes[i]) {
                i += 1;
            }
            if &text[s..i] == "!important" {
                push(out, s, i, Highlight::Keyword);
            } else {
                push(out, s, s + 1, Highlight::Punctuation);
            }
            continue;
        }
        if is_css_ident(b) {
            let s = i;
            i += 1;
            while i < end && is_css_ident(bytes[i]) {
                i += 1;
            }
            let mut j = i;
            while j < end && matches!(bytes[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            if depth > 0 && j < end && bytes[j] == b':' && !(j + 1 < end && bytes[j + 1] == b':') {
                push(out, s, i, Highlight::Property);
            } else if j < end && bytes[j] == b'(' {
                push(out, s, i, Highlight::FunctionCall);
            } else if depth == 0 {
                push(out, s, i, Highlight::Tag);
            }
            continue;
        }
        if b == b'{' {
            depth += 1;
            push(out, i, i + 1, Highlight::Punctuation);
            i += 1;
            continue;
        }
        if b == b'}' {
            depth = (depth - 1).max(0);
            push(out, i, i + 1, Highlight::Punctuation);
            i += 1;
            continue;
        }
        if matches!(b, b'(' | b')' | b'[' | b']' | b',' | b';' | b':' | b'&') {
            push(out, i, i + 1, Highlight::Punctuation);
            i += 1;
            continue;
        }
        if matches!(b, b'>' | b'+' | b'~' | b'*' | b'=' | b'|' | b'^' | b'$') {
            push(out, i, i + 1, Highlight::Operator);
            i += 1;
            continue;
        }
        i = next_boundary(bytes, i, end);
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

fn is_css_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')
}

fn is_operator(b: u8) -> bool {
    matches!(b, b'+' | b'-' | b'*' | b'/' | b'%' | b'=' | b'<' | b'>' | b'!' | b'&' | b'|' | b'^' | b'~' | b'?')
}

fn is_punct(b: u8) -> bool {
    matches!(b, b'(' | b')' | b'[' | b']' | b'{' | b'}' | b',' | b';' | b'.' | b':')
}

fn is_js_keyword(w: &str) -> bool {
    matches!(
        w,
        "as" | "async"
            | "await"
            | "break"
            | "case"
            | "catch"
            | "class"
            | "const"
            | "continue"
            | "debugger"
            | "declare"
            | "default"
            | "delete"
            | "do"
            | "else"
            | "enum"
            | "export"
            | "extends"
            | "finally"
            | "for"
            | "from"
            | "function"
            | "get"
            | "if"
            | "implements"
            | "import"
            | "in"
            | "instanceof"
            | "interface"
            | "is"
            | "keyof"
            | "let"
            | "namespace"
            | "new"
            | "of"
            | "package"
            | "private"
            | "protected"
            | "public"
            | "readonly"
            | "return"
            | "satisfies"
            | "set"
            | "static"
            | "switch"
            | "throw"
            | "try"
            | "type"
            | "typeof"
            | "var"
            | "while"
            | "with"
            | "yield"
    )
}

fn is_js_constant(w: &str) -> bool {
    matches!(w, "true" | "false" | "null" | "undefined" | "NaN" | "Infinity")
}

fn is_type_word(w: &str) -> bool {
    matches!(
        w,
        "string" | "number" | "boolean" | "any" | "unknown" | "never" | "void" | "object" | "bigint" | "symbol"
    )
}

fn next_boundary(bytes: &[u8], i: usize, end: usize) -> usize {
    let mut j = i + 1;
    while j < end && (bytes[j] & 0xC0) == 0x80 {
        j += 1;
    }
    j
}

// ---------------------------------------------------------------- injection

pub fn injection_ranges(text: &str) -> Vec<(Range<usize>, &'static str)> {
    let mut out = Vec::new();
    for block in blocks(text) {
        if block.content_start >= block.content_end {
            continue;
        }
        if text[block.content_start..block.content_end].trim().is_empty() {
            continue;
        }
        let language = match block.kind {
            BlockKind::Template => None,
            BlockKind::Json => Some("json"),
            BlockKind::Script => Some(match block.lang().as_deref() {
                Some("ts" | "typescript") => "typescript",
                _ => "javascript",
            }),
            BlockKind::Style => Some(match block.lang().as_deref() {
                Some("scss") => "scss",
                Some("less") => "less",
                Some("sass") => "sass",
                _ => "css",
            }),
        };
        if let Some(language) = language {
            out.push((block.content_start..block.content_end, language));
        }
    }
    out
}

// ---------------------------------------------------------------- outline / folding

struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    fn new(text: &str) -> Self {
        let mut starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        Self { starts }
    }

    fn line_of(&self, byte: usize) -> usize {
        self.starts.partition_point(|&s| s <= byte).saturating_sub(1)
    }
}

pub fn outline(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    for block in blocks(text) {
        let label = block.kind.label();
        let block_idx = out.len();
        let range_end = if block.close_end > block.open_start {
            block.close_end
        } else {
            block.open_end
        };
        let name_start = (block.open_start + 1).min(text.len());
        let name_end = (name_start + label.len()).min(text.len());
        out.push(Symbol {
            name: label.to_string(),
            detail: None,
            kind: SymbolKind::Module,
            range: block.open_start..range_end,
            name_range: name_start..name_end,
            parent: None,
        });
        if block.kind == BlockKind::Script {
            collect_script_symbols(text, block.content_start, block.content_end, block_idx, &mut out);
        }
    }
    out
}

fn collect_script_symbols(text: &str, start: usize, end: usize, parent: usize, out: &mut Vec<Symbol>) {
    let bytes = text.as_bytes();
    let mut i = start;
    while i < end {
        let b = bytes[i];
        if is_ident_start(b) || (b == b'-' && i + 1 < end && is_ident_start(bytes[i + 1])) {
            let s = i;
            i += 1;
            while i < end && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let word = &text[s..i];
            let mut j = i;
            while j < end && matches!(bytes[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            if word == "function" {
                let mut k = j;
                if k < end && bytes[k] == b'*' {
                    k += 1;
                    while k < end && matches!(bytes[k], b' ' | b'\t' | b'\r' | b'\n') {
                        k += 1;
                    }
                }
                let ns = k;
                if ns < end && is_ident_start(bytes[ns]) {
                    k += 1;
                    while k < end && is_ident_continue(bytes[k]) {
                        k += 1;
                    }
                    out.push(Symbol {
                        name: text[ns..k].to_string(),
                        detail: Some("function".into()),
                        kind: SymbolKind::Function,
                        range: s..k,
                        name_range: ns..k,
                        parent: Some(parent),
                    });
                    i = k;
                }
            } else if word == "methods" && j < end && bytes[j] == b':' {
                let mut k = j + 1;
                while k < end && matches!(bytes[k], b' ' | b'\t' | b'\r' | b'\n') {
                    k += 1;
                }
                if k < end && bytes[k] == b'{' {
                    collect_method_symbols(text, k + 1, end, parent, out);
                }
            }
            continue;
        }
        i += 1;
    }
}

fn collect_method_symbols(text: &str, start: usize, end: usize, parent: usize, out: &mut Vec<Symbol>) {
    let bytes = text.as_bytes();
    let mut i = start;
    let mut depth = 1i32;
    while i < end {
        let b = bytes[i];
        if b == b'{' {
            depth += 1;
            i += 1;
            continue;
        }
        if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return;
            }
            i += 1;
            continue;
        }
        if depth == 1 && (is_ident_start(b) || (b == b'-' && i + 1 < end && is_ident_start(bytes[i + 1]))) {
            let s = i;
            i += 1;
            while i < end && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let mut j = i;
            while j < end && matches!(bytes[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            if j < end && bytes[j] == b'(' {
                out.push(Symbol {
                    name: text[s..i].to_string(),
                    detail: Some("method".into()),
                    kind: SymbolKind::Method,
                    range: s..i,
                    name_range: s..i,
                    parent: Some(parent),
                });
            }
            continue;
        }
        i += 1;
    }
}

pub fn folding(text: &str) -> Vec<Fold> {
    let lines = LineIndex::new(text);
    let mut folds = Vec::new();
    for block in blocks(text) {
        let start_line = lines.line_of(block.open_start);
        let end_byte = if block.close_end > block.close_start {
            block.close_end.saturating_sub(1)
        } else {
            block.content_end.saturating_sub(1)
        };
        let end_line = lines.line_of(end_byte.max(block.open_start));
        if end_line > start_line {
            folds.push(Fold {
                start_line: start_line as u32,
                end_line: end_line as u32,
                kind: FoldKind::Region,
            });
        }
    }
    let tokens = tokenize(text, true);
    let bytes = text.as_bytes();
    let mut braces: Vec<usize> = Vec::new();
    for token in &tokens {
        if token.kind == Highlight::Punctuation && token.range.end == token.range.start + 1 {
            match bytes[token.range.start] {
                b'{' => braces.push(token.range.start),
                b'}' => {
                    if let Some(start) = braces.pop() {
                        let sl = lines.line_of(start);
                        let el = lines.line_of(token.range.start);
                        if el > sl {
                            folds.push(Fold {
                                start_line: sl as u32,
                                end_line: el as u32,
                                kind: FoldKind::Region,
                            });
                        }
                    }
                }
                _ => {}
            }
        } else if matches!(token.kind, Highlight::Comment | Highlight::DocComment) && token.range.end > token.range.start {
            let sl = lines.line_of(token.range.start);
            let el = lines.line_of(token.range.end - 1);
            if el > sl {
                folds.push(Fold {
                    start_line: sl as u32,
                    end_line: el as u32,
                    kind: FoldKind::Comment,
                });
            }
        }
    }
    folds.sort_by_key(|f| (f.start_line, f.end_line));
    folds.dedup_by_key(|f| (f.start_line, f.end_line, matches!(f.kind, FoldKind::Region)));
    folds
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts<'a>(source: &'a str, tokens: &[Token], kinds: &[Highlight]) -> Vec<&'a str> {
        tokens
            .iter()
            .filter(|t| kinds.contains(&t.kind))
            .map(|t| &source[t.range.clone()])
            .collect()
    }

    #[test]
    fn template_highlights_tags_directives_and_expressions() {
        let src = r#"<template>
  <view wx:if="{{ok}}" class="page" bindtap="onTap">
    <text>{{ title || 'fallback' }}</text>
  </view>
</template>
<script>
  export default {}
</script>
"#;
        let tokens = highlight_tokens(src);
        assert!(texts(src, &tokens, &[Highlight::Tag]).contains(&"view"));
        assert!(texts(src, &tokens, &[Highlight::Keyword]).contains(&"wx:if"));
        assert!(texts(src, &tokens, &[Highlight::Keyword]).contains(&"bindtap"));
        assert!(texts(src, &tokens, &[Highlight::Attribute]).contains(&"class"));
        assert!(texts(src, &tokens, &[Highlight::String]).contains(&"page"));
        assert!(texts(src, &tokens, &[Highlight::String]).contains(&"'fallback'"));
        assert!(texts(src, &tokens, &[Highlight::Operator]).contains(&"||"));
        assert!(!texts(src, &tokens, &[Highlight::Keyword]).contains(&"export"));
    }

    #[test]
    fn injections_cover_script_style_and_json_blocks() {
        let src = r#"<template><view /></template>
<script lang="ts">
  const a: string = 'x'
</script>
<style lang="scss">
  .a { color: #fff; }
</style>
<script type="application/json">
  { "pages": [] }
</script>
"#;
        let ranges = injection_ranges(src);
        let langs: Vec<&str> = ranges.iter().map(|(_, l)| *l).collect();
        assert_eq!(langs, ["typescript", "scss", "json"]);
        let first = &src[ranges[0].0.clone()];
        assert!(first.contains("const a"));
        assert!(!first.contains("<script"));
    }

    #[test]
    fn outline_lists_blocks_functions_and_methods() {
        let src = r#"<template><view /></template>
<script>
  function helper () {}
  createPage({
    methods: {
      onLoad () {}
    }
  })
</script>
<style>.a { color: red; }</style>
"#;
        let syms = outline(src);
        let names: Vec<&str> = syms.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["template", "script", "helper", "onLoad", "style"]);
        assert_eq!(syms[2].parent, Some(1));
        assert_eq!(syms[3].parent, Some(1));
    }

    #[test]
    fn folding_has_blocks_braces_and_comments() {
        let src = r#"<!--
  comment
-->
<template>
  <view>
    <text>hi</text>
  </view>
</template>
<script>
  const a = {
    b: 1
  }
</script>
"#;
        let folds = folding(src);
        assert!(folds.iter().any(|f| f.start_line == 0 && f.end_line == 2 && f.kind == FoldKind::Comment));
        assert!(folds.iter().any(|f| f.start_line == 3 && f.end_line == 7 && f.kind == FoldKind::Region));
        assert!(folds.iter().any(|f| f.start_line == 9 && f.end_line == 11 && f.kind == FoldKind::Region));
    }

    #[test]
    fn all_tokens_are_within_bounds_and_sorted() {
        let src = r#"<template>
  <view wx:for="{{[1,2,3]}}" wx:key="*this">{{ item }}</view>
</template>
<script lang="ts">
  export default { data: { n: 1 } }
</script>
"#;
        let tokens = tokenize(src, true);
        let mut prev_end = 0;
        for t in &tokens {
            assert!(t.range.start < t.range.end, "{t:?}");
            assert!(t.range.end <= src.len());
            assert!(t.range.start >= prev_end, "overlap at {t:?}");
            assert!(src.is_char_boundary(t.range.start) && src.is_char_boundary(t.range.end));
            prev_end = t.range.end;
        }
    }
}
