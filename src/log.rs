mod lines;
mod parse;
mod store;

pub use lines::LineSplitter;
pub use parse::{Line, Parser, unfinished_message};
pub use store::{LineRef, LogStore};

pub const LEVEL_COLUMNS: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Plain,
    Info,
    Warning,
    Error,
    Debug,
    Step,
    Done,
    Failed,
    Hint,
}

impl Kind {
    const ALL: [Kind; 9] = [
        Kind::Plain,
        Kind::Info,
        Kind::Warning,
        Kind::Error,
        Kind::Debug,
        Kind::Step,
        Kind::Done,
        Kind::Failed,
        Kind::Hint,
    ];

    fn history_code(self) -> char {
        char::from(b'0' + self as u8)
    }

    fn from_history_code(code: u8) -> Option<Kind> {
        Kind::ALL.get(usize::from(code.wrapping_sub(b'0'))).copied()
    }

    fn from_level(level: &str) -> Option<Kind> {
        [Kind::Info, Kind::Warning, Kind::Error, Kind::Debug]
            .into_iter()
            .find(|kind| kind.level() == level)
    }

    pub fn level(self) -> &'static str {
        match self {
            Kind::Info => "INFO",
            Kind::Warning => "WARNING",
            Kind::Error => "ERROR",
            Kind::Debug => "DEBUG",
            _ => "",
        }
    }

    pub fn filter(self) -> Option<Filter> {
        match self {
            Kind::Plain | Kind::Info | Kind::Debug => Some(Filter::Info),
            Kind::Warning => Some(Filter::Warning),
            Kind::Error | Kind::Hint => Some(Filter::Error),
            Kind::Step | Kind::Done | Kind::Failed => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    Info,
    Warning,
    Error,
}
