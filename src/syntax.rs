use std::path::Path;

const SCRIPT_KEYWORDS: [&str; 28] = [
    "if",
    "else",
    "for",
    "foreach",
    "in",
    "while",
    "do",
    "switch",
    "case",
    "default",
    "break",
    "continue",
    "return",
    "thread",
    "childthread",
    "wait",
    "waittill",
    "waittillframeend",
    "endon",
    "notify",
    "self",
    "level",
    "game",
    "anim",
    "undefined",
    "true",
    "false",
    "isdefined",
];

const JSON_KEYWORDS: [&str; 3] = ["true", "false", "null"];

const CONFIG_KEYWORDS: [&str; 6] = ["set", "seta", "sets", "bind", "exec", "vstr"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    ZoneSource,
    Script,
    Json,
    Config,
    Plain,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Token {
    Text,
    Kind,
    Keyword,
    String,
    Number,
    Comment,
    Punctuation,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub token: Token,
}

impl Language {
    pub fn of(path: &Path) -> Language {
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match extension.as_str() {
            "csv" => Language::ZoneSource,
            "gsc" | "csc" | "gsh" | "c" | "h" | "cpp" | "hpp" | "js" | "lua" => Language::Script,
            "json" => Language::Json,
            "cfg" | "str" | "arena" | "txt" | "ini" => Language::Config,
            _ => Language::Plain,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Language::ZoneSource => "CSV",
            Language::Script => "Script",
            Language::Json => "JSON",
            Language::Config => "Config",
            Language::Plain => "Text",
        }
    }

    pub fn has_block_comments(self) -> bool {
        self == Language::Script
    }
}

pub fn ends_in_comment(line: &str, language: Language, in_comment: bool) -> bool {
    spans(line, language, in_comment).1
}

pub fn spans(line: &str, language: Language, in_comment: bool) -> (Vec<Span>, bool) {
    match language {
        Language::ZoneSource => (zone_source(line), false),
        Language::Plain => (whole(line, Token::Text), false),
        Language::Script => code(line, in_comment, &SCRIPT_KEYWORDS, true),
        Language::Json => (json(line), false),
        Language::Config => code(line, false, &CONFIG_KEYWORDS, false),
    }
}

fn whole(line: &str, token: Token) -> Vec<Span> {
    if line.is_empty() {
        return Vec::new();
    }
    vec![Span {
        start: 0,
        end: line.len(),
        token,
    }]
}

fn is_comment_start(text: &str) -> bool {
    text.starts_with("//") || text.starts_with('#')
}

fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty()
        && digits.chars().any(|c| c.is_ascii_digit())
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
}

fn zone_source(line: &str) -> Vec<Span> {
    let indent = line.len() - line.trim_start().len();
    if is_comment_start(&line[indent..]) {
        return whole(line, Token::Comment);
    }
    let mut spans = Vec::new();
    let mut start = 0;
    for (field, part) in line.split(',').enumerate() {
        let end = start + part.len();
        let trimmed = part.trim();
        let token = if field == 0 {
            Token::Kind
        } else if trimmed.starts_with('"') {
            Token::String
        } else if is_number(trimmed) {
            Token::Number
        } else {
            Token::Text
        };
        if end > start {
            spans.push(Span { start, end, token });
        }
        if end < line.len() {
            spans.push(Span {
                start: end,
                end: end + 1,
                token: Token::Punctuation,
            });
        }
        start = end + 1;
    }
    spans
}

fn quoted_end(bytes: &[u8], open: usize) -> usize {
    let quote = bytes[open];
    let mut at = open + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            found if found == quote => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
}

fn word_end(bytes: &[u8], start: usize) -> usize {
    let mut at = start;
    while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
        at += 1;
    }
    at
}

fn number_end(bytes: &[u8], start: usize) -> usize {
    let mut at = start;
    while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'.') {
        at += 1;
    }
    at
}

fn push(spans: &mut Vec<Span>, start: usize, end: usize, token: Token) {
    if end <= start {
        return;
    }
    match spans.last_mut() {
        Some(last) if last.token == token && last.end == start => last.end = end,
        _ => spans.push(Span { start, end, token }),
    }
}

fn code(line: &str, in_comment: bool, keywords: &[&str], blocks: bool) -> (Vec<Span>, bool) {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    let mut in_comment = in_comment;
    while at < bytes.len() {
        if in_comment {
            let closed = line[at..].find("*/").map(|found| at + found + 2);
            let end = closed.unwrap_or(bytes.len());
            push(&mut spans, at, end, Token::Comment);
            in_comment = closed.is_none();
            at = end;
            continue;
        }
        let rest = &line[at..];
        let byte = bytes[at];
        if rest.starts_with("//") {
            push(&mut spans, at, bytes.len(), Token::Comment);
            break;
        }
        if blocks && rest.starts_with("/*") {
            in_comment = true;
            push(&mut spans, at, at + 2, Token::Comment);
            at += 2;
            continue;
        }
        if byte == b'"' || (byte == b'\'' && blocks) {
            let end = quoted_end(bytes, at);
            push(&mut spans, at, end, Token::String);
            at = end;
        } else if byte == b'#' && line[..at].trim().is_empty() {
            let end = word_end(bytes, at + 1);
            push(&mut spans, at, end, Token::Keyword);
            at = end;
        } else if byte.is_ascii_digit() {
            let end = number_end(bytes, at);
            push(&mut spans, at, end, Token::Number);
            at = end;
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            let end = word_end(bytes, at);
            let word = &line[at..end];
            let token = if keywords
                .iter()
                .any(|keyword| keyword.eq_ignore_ascii_case(word))
            {
                Token::Keyword
            } else {
                Token::Text
            };
            push(&mut spans, at, end, token);
            at = end;
        } else if byte.is_ascii_punctuation() {
            push(&mut spans, at, at + 1, Token::Punctuation);
            at += 1;
        } else {
            let end = at + rest.chars().next().map_or(1, char::len_utf8);
            push(&mut spans, at, end, Token::Text);
            at = end;
        }
    }
    (spans, in_comment)
}

fn json(line: &str) -> Vec<Span> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if byte == b'"' {
            let end = quoted_end(bytes, at);
            let names_key = line[end..].trim_start().starts_with(':');
            let token = if names_key {
                Token::Kind
            } else {
                Token::String
            };
            push(&mut spans, at, end, token);
            at = end;
        } else if byte.is_ascii_digit() || byte == b'-' {
            let end = number_end(bytes, at + 1);
            push(&mut spans, at, end, Token::Number);
            at = end;
        } else if byte.is_ascii_alphabetic() {
            let end = word_end(bytes, at);
            let token = if JSON_KEYWORDS.contains(&&line[at..end]) {
                Token::Keyword
            } else {
                Token::Text
            };
            push(&mut spans, at, end, token);
            at = end;
        } else if byte.is_ascii_punctuation() {
            push(&mut spans, at, at + 1, Token::Punctuation);
            at += 1;
        } else {
            let end = at + line[at..].chars().next().map_or(1, char::len_utf8);
            push(&mut spans, at, end, Token::Text);
            at = end;
        }
    }
    spans
}
