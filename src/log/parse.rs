use super::Kind;

const TAG_OPEN: &str = "[ ";
const TAG_CLOSE: &str = " ]";
const TAG_END: &str = "]: ";
const FUNCTION_END: &str = " ]: ";
const PATH_SEPARATOR: &str = "::";
const SHORT_FUNCTION_PARTS: usize = 2;
const CRASH_PREFIX: &str = "crash:";

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
    pub function_length: usize,
    pub millis: Option<u32>,
}

impl Line {
    pub fn new(kind: Kind, message: impl Into<String>) -> Line {
        Line {
            kind,
            text: message.into(),
            function_length: 0,
            millis: None,
        }
    }

    pub fn with_function(kind: Kind, function: &str, message: &str) -> Line {
        Line {
            kind,
            text: format!("{function}{message}"),
            function_length: function.len(),
            millis: None,
        }
    }

    pub fn at(mut self, millis: u32) -> Line {
        self.millis = Some(millis);
        self
    }

    pub fn function(&self) -> &str {
        &self.text[..self.function_length]
    }

    pub fn message(&self) -> &str {
        &self.text[self.function_length..]
    }
}

#[derive(Default)]
pub struct Parser {
    in_crash_report: bool,
    pub reported_failure: bool,
}

impl Parser {
    pub fn parse(&mut self, raw: &str) -> (Line, Option<Line>) {
        let (kind, function, message) = split_tags(raw);
        let continues_crash =
            kind == Kind::Plain && (raw.starts_with(' ') || raw.starts_with("0x"));
        if self.in_crash_report && continues_crash {
            return (Line::new(Kind::Error, raw), None);
        }
        self.in_crash_report = starts_with_ignore_case(message.trim_start(), CRASH_PREFIX);
        let failure = Failure::detect(without_tag(raw).trim());
        self.reported_failure |= failure.is_some();
        let kind = if failure.is_some() { Kind::Error } else { kind };
        let line = Line::with_function(kind, &short_function(function), message);
        let hint = failure
            .and_then(Failure::hint)
            .map(|hint| Line::new(Kind::Hint, hint));
        (line, hint)
    }
}

enum Failure<'a> {
    ZoneNotFound,
    GameNotBuilt(&'a str),
    NoConverter { from: &'a str, to: &'a str },
    BadUsage,
    UnsupportedCommand,
    Unexplained,
}

impl<'a> Failure<'a> {
    fn detect(text: &'a str) -> Option<Failure<'a>> {
        let lower = text.to_ascii_lowercase();
        let mut words = text.split_whitespace();
        if lower.starts_with("zone \"") && lower.contains("not found") {
            Some(Failure::ZoneNotFound)
        } else if lower.starts_with("game ") && lower.contains("not in this build") {
            let game = words.nth(1).unwrap_or_default().trim_matches('"');
            Some(Failure::GameNotBuilt(game))
        } else if lower.starts_with("no converter from") {
            let from = words.nth(3).unwrap_or_default();
            let to = words.nth(1).unwrap_or_default();
            Some(Failure::NoConverter { from, to })
        } else if lower.starts_with("usage:") {
            Some(Failure::BadUsage)
        } else if lower.contains("is not supported for") {
            Some(Failure::UnsupportedCommand)
        } else if lower.starts_with("error:") || lower.starts_with(CRASH_PREFIX) {
            Some(Failure::Unexplained)
        } else {
            None
        }
    }

    fn hint(self) -> Option<String> {
        match self {
            Failure::ZoneNotFound => Some("Check the game folder in Settings".into()),
            Failure::GameNotBuilt(game) => {
                Some(format!("This zonetool.exe was built without {game}"))
            }
            Failure::NoConverter { from, to } => {
                Some(format!("This zonetool.exe has no {from} to {to} converter"))
            }
            Failure::BadUsage => Some("zonetool did not accept the command".into()),
            Failure::UnsupportedCommand => Some("This game does not have that command".into()),
            Failure::Unexplained => None,
        }
    }
}

pub fn unfinished_message(raw: &str) -> Option<&str> {
    if !raw.starts_with(TAG_OPEN) {
        return Some(raw);
    }
    let (_, message) = raw.split_once(TAG_END)?;
    (!message.is_empty()).then_some(message)
}

fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

fn without_tag(raw: &str) -> &str {
    if !raw.starts_with(TAG_OPEN) {
        return raw;
    }
    raw.split_once(TAG_END).map_or(raw, |(_, message)| message)
}

fn split_tags(raw: &str) -> (Kind, &str, &str) {
    let untagged = (Kind::Plain, "", raw);
    let Some(rest) = raw.strip_prefix(TAG_OPEN) else {
        return untagged;
    };
    let Some((level, rest)) = rest.split_once(TAG_CLOSE) else {
        return untagged;
    };
    let Some(kind) = Kind::from_level(level) else {
        return untagged;
    };
    let function_and_message = rest
        .strip_prefix(TAG_OPEN)
        .and_then(|rest| rest.split_once(FUNCTION_END));
    match function_and_message {
        Some((function, message)) => (kind, function, message),
        None => (kind, "", rest.trim_start_matches(':').trim_start()),
    }
}

fn short_function(function: &str) -> String {
    let parts: Vec<&str> = function
        .split(PATH_SEPARATOR)
        .filter(|part| !part.is_empty() && !part.starts_with(['`', '<']))
        .collect();
    parts[parts.len().saturating_sub(SHORT_FUNCTION_PARTS)..].join(PATH_SEPARATOR)
}
