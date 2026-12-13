use super::{Filter, Kind, LEVEL_COLUMNS, Line};
use std::collections::VecDeque;

const CHUNK_LINES: usize = 4096;
pub const LINE_LIMIT: usize = 200_000;

#[derive(Clone, Copy)]
struct Entry {
    start: u32,
    function_length: u32,
    length: u32,
    characters: u32,
    kind: Kind,
    repeat: u32,
    millis: u32,
}

const NO_TIME: u32 = u32::MAX;
const HISTORY_TIME: char = '@';

fn time_width(millis: u32) -> usize {
    match millis / 1000 {
        36_000.. => 8,
        3_600.. => 7,
        600.. => 5,
        _ => 4,
    }
}

#[derive(Default)]
struct Chunk {
    text: String,
    entries: Vec<Entry>,
}

pub struct LineRef<'s> {
    pub kind: Kind,
    pub function: &'s str,
    pub message: &'s str,
    pub characters: usize,
    pub repeat: u32,
    pub millis: Option<u32>,
}

impl LineRef<'_> {
    pub fn copy_text(&self) -> String {
        let mut out = String::new();
        if !self.kind.level().is_empty() {
            out.push_str(&format!("[ {} ]", self.kind.level()));
            if !self.function.is_empty() {
                out.push_str(&format!("[ {} ]", self.function));
            }
            out.push_str(": ");
        }
        out.push_str(self.message);
        if self.repeat > 1 {
            out.push_str(&format!(" (x{})", self.repeat));
        }
        out
    }
}

pub struct LogStore {
    chunks: VecDeque<Chunk>,
    length: usize,
    limit: usize,
    pub dropped: u64,
    pub infos: usize,
    pub warnings: usize,
    pub errors: usize,
    hidden: [bool; 3],
    marks: VecDeque<(u64, Kind)>,
    pub provisional: Option<String>,
    pub revision: u64,
    function_columns: usize,
    time_columns: usize,
    wrap: Wrap,
}

const FUNCTION_LIMIT: usize = 30;

pub fn wrap_breaks(message: &str, characters: usize, width: usize) -> Vec<(usize, usize)> {
    if characters <= width {
        return vec![(0, characters)];
    }
    let chars: Vec<char> = message.chars().collect();
    let mut rows = Vec::new();
    let mut start = 0;
    while chars.len() - start > width {
        let end = start + width;
        let floor = start + width / 2;
        let cut = (floor..end)
            .rev()
            .find(|&i| chars[i] == ' ')
            .map_or(end, |index| index + 1);
        rows.push((start, cut));
        start = cut;
    }
    rows.push((start, chars.len()));
    rows
}

#[derive(Default)]
struct Wrap {
    columns: usize,
    ends: Vec<u32>,
}

impl Default for LogStore {
    fn default() -> LogStore {
        LogStore::with_limit(LINE_LIMIT)
    }
}

impl LogStore {
    pub fn with_limit(limit: usize) -> LogStore {
        LogStore {
            chunks: VecDeque::new(),
            length: 0,
            limit: limit.max(CHUNK_LINES * 2),
            dropped: 0,
            infos: 0,
            warnings: 0,
            errors: 0,
            hidden: [false; 3],
            marks: VecDeque::new(),
            provisional: None,
            revision: 0,
            function_columns: 0,
            time_columns: 0,
            wrap: Wrap::default(),
        }
    }

    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn clear(&mut self) {
        let revision = self.revision + 1;
        let hidden = self.hidden;
        *self = LogStore::with_limit(self.limit);
        self.revision = revision;
        self.hidden = hidden;
    }

    pub fn push(&mut self, line: Line) {
        self.revision += 1;
        if let Some(last) = self.last_entry_mut_if_same(&line) {
            last.repeat += 1;
            let keep = self.length.saturating_sub(1);
            self.wrap.ends.truncate(keep);
            return;
        }
        match line.kind {
            Kind::Plain | Kind::Info | Kind::Debug => self.infos += 1,
            Kind::Warning => self.warnings += 1,
            Kind::Error => self.errors += 1,
            _ => {}
        }
        if matches!(line.kind, Kind::Warning | Kind::Error) {
            self.marks
                .push_back((self.dropped + self.length as u64, line.kind));
        }
        if self
            .chunks
            .back()
            .is_none_or(|chunk| chunk.entries.len() >= CHUNK_LINES)
        {
            self.chunks.push_back(Chunk::default());
        }
        let chunk = self.chunks.back_mut().expect("chunk");
        let entry = Entry {
            start: chunk.text.len() as u32,
            function_length: line.function_length as u32,
            length: line.text.len() as u32,
            characters: line.message().chars().count() as u32,
            kind: line.kind,
            repeat: 1,
            millis: line.millis.unwrap_or(NO_TIME),
        };
        chunk.text.push_str(&line.text);
        chunk.entries.push(entry);
        let function = line.function().chars().count();
        if function > self.function_columns && function <= FUNCTION_LIMIT {
            self.function_columns = function;
            self.wrap.ends.clear();
        }
        if let Some(millis) = line.millis {
            let time = time_width(millis) + 2;
            if time > self.time_columns {
                self.time_columns = time;
                self.wrap.ends.clear();
            }
        }
        self.length += 1;
        if self.length > self.limit {
            let removed = self
                .chunks
                .pop_front()
                .map_or(0, |chunk| chunk.entries.len());
            self.length -= removed;
            self.dropped += removed as u64;
            while self
                .marks
                .front()
                .is_some_and(|(index, _)| *index < self.dropped)
            {
                self.marks.pop_front();
            }
            self.wrap.ends.clear();
        }
    }

    fn last_entry_mut_if_same(&mut self, line: &Line) -> Option<&mut Entry> {
        let chunk = self.chunks.back_mut()?;
        let entry = chunk.entries.last_mut()?;
        let text = &chunk.text[entry.start as usize..(entry.start + entry.length) as usize];
        (entry.kind == line.kind
            && entry.function_length as usize == line.function_length
            && text == line.text
            && line.kind != Kind::Step)
            .then_some(entry)
    }

    pub fn line(&self, index: usize) -> LineRef<'_> {
        let chunk = &self.chunks[index / CHUNK_LINES];
        let entry = chunk.entries[index % CHUNK_LINES];
        let start = entry.start as usize;
        let split = start + entry.function_length as usize;
        let end = start + entry.length as usize;
        LineRef {
            kind: entry.kind,
            function: &chunk.text[start..split],
            message: &chunk.text[split..end],
            characters: entry.characters as usize,
            repeat: entry.repeat,
            millis: (entry.millis != NO_TIME).then_some(entry.millis),
        }
    }

    pub fn time_columns(&self) -> usize {
        self.time_columns
    }

    pub fn message_column(&self, line: &LineRef, columns: usize) -> usize {
        if matches!(line.kind, Kind::Step | Kind::Done | Kind::Failed) {
            return self.time_columns.min(columns / 2);
        }
        let mut column = self.time_columns + LEVEL_COLUMNS;
        if self.function_columns > 0 {
            column += self.function_columns + 2;
        }
        column.min(columns / 2)
    }

    pub fn function_room(&self, line: &LineRef, columns: usize) -> usize {
        self.message_column(line, columns)
            .saturating_sub(self.time_columns + LEVEL_COLUMNS + 2)
    }

    fn rows_of(&self, line: &LineRef, columns: usize) -> u32 {
        let width = columns
            .saturating_sub(self.message_column(line, columns))
            .max(1);
        let breaks = wrap_breaks(line.message, line.characters, width);
        let mut rows = breaks.len();
        if line.repeat > 1 {
            let last = breaks.last().map_or(0, |(from, to)| to - from);
            if last + 3 + line.repeat.to_string().len() > width {
                rows += 1;
            }
        }
        rows.max(1) as u32
    }

    pub fn row_range(&self, line: &LineRef, columns: usize, sub: usize) -> (usize, usize) {
        if columns == 0 {
            return (0, line.characters);
        }
        let width = columns
            .saturating_sub(self.message_column(line, columns))
            .max(1);
        wrap_breaks(line.message, line.characters, width)
            .get(sub)
            .copied()
            .unwrap_or((line.characters, line.characters))
    }

    pub fn layout(&mut self, columns: usize) {
        if columns != self.wrap.columns {
            self.wrap.columns = columns;
            self.wrap.ends.clear();
        }
        let mut total = self.wrap.ends.last().copied().unwrap_or(0);
        for index in self.wrap.ends.len()..self.length {
            let line = self.line(index);
            let rows = if !self.visible(line.kind) {
                0
            } else if columns == 0 {
                1
            } else {
                self.rows_of(&line, columns)
            };
            total += rows;
            self.wrap.ends.push(total);
        }
    }

    pub fn visible(&self, kind: Kind) -> bool {
        kind.filter()
            .is_none_or(|filter| !self.hidden[filter as usize])
    }

    pub fn shown(&self, filter: Filter) -> bool {
        !self.hidden[filter as usize]
    }

    pub fn set_shown(&mut self, filter: Filter, shown: bool) {
        if self.hidden[filter as usize] != !shown {
            self.hidden[filter as usize] = !shown;
            self.wrap.ends.clear();
            self.revision += 1;
        }
    }

    pub fn count(&self, filter: Filter) -> usize {
        match filter {
            Filter::Info => self.infos,
            Filter::Warning => self.warnings,
            Filter::Error => self.errors,
        }
    }

    pub fn total_rows(&self) -> usize {
        self.wrap.ends.last().copied().unwrap_or(0) as usize
    }

    pub fn first_row(&self, line: usize) -> usize {
        if line == 0 {
            0
        } else {
            self.wrap.ends.get(line - 1).copied().unwrap_or(0) as usize
        }
    }

    pub fn line_at_row(&self, row: usize) -> (usize, usize) {
        let row = row as u32;
        let line = self.wrap.ends.partition_point(|&end| end <= row);
        let first = self.first_row(line) as u32;
        (
            line.min(self.length.saturating_sub(1)),
            (row.saturating_sub(first)) as usize,
        )
    }

    pub fn find(&self, needle: &str, from: Option<usize>, backwards: bool) -> Option<usize> {
        if needle.is_empty() || self.length == 0 {
            return None;
        }
        let needle = needle.to_lowercase();
        let hit = |i: usize| {
            let line = self.line(i);
            self.visible(line.kind)
                && (contains_lowercase(line.message, &needle)
                    || contains_lowercase(line.function, &needle))
        };
        let n = self.length;
        let start = from.unwrap_or(if backwards { 0 } else { n - 1 });
        (1..=n)
            .map(|step| {
                if backwards {
                    (start + n - step % n) % n
                } else {
                    (start + step) % n
                }
            })
            .find(|&i| hit(i))
    }

    pub fn next_mark(&self, kind: Kind, from: Option<usize>) -> Option<usize> {
        let locals: Vec<usize> = self
            .marks
            .iter()
            .filter(|(_, k)| *k == kind)
            .map(|(g, _)| (g - self.dropped) as usize)
            .collect();
        let from = from.map_or(-1, |start| start as i64);
        locals
            .iter()
            .copied()
            .find(|&i| i as i64 > from)
            .or(locals.first().copied())
    }

    pub fn history_text(&self, keep: usize) -> String {
        let mut out = String::new();
        for i in self.length.saturating_sub(keep)..self.length {
            let chunk = &self.chunks[i / CHUNK_LINES];
            let entry = chunk.entries[i % CHUNK_LINES];
            let text = &chunk.text[entry.start as usize..(entry.start + entry.length) as usize];
            out.push(entry.kind.history_code());
            out.push_str(&format!("{} {} ", entry.function_length, entry.repeat));
            if entry.millis != NO_TIME {
                out.push_str(&format!("{HISTORY_TIME}{} ", entry.millis));
            }
            out.extend(
                text.chars()
                    .map(|character| if character == '\n' { ' ' } else { character }),
            );
            out.push('\n');
        }
        out
    }

    pub fn load_history(&mut self, history: &str) {
        for line in history.lines() {
            let Some(kind) = line.bytes().next().and_then(Kind::from_history_code) else {
                continue;
            };
            let mut parts = line[1..].splitn(3, ' ');
            let (Some(function), Some(repeat), Some(text)) =
                (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let (Ok(function_length), Ok(repeat)) =
                (function.parse::<usize>(), repeat.parse::<u32>())
            else {
                continue;
            };
            let (millis, text) = text
                .strip_prefix(HISTORY_TIME)
                .and_then(|rest| rest.split_once(' '))
                .and_then(|(millis, rest)| Some((Some(millis.parse::<u32>().ok()?), rest)))
                .unwrap_or((None, text));
            if !text.is_char_boundary(function_length.min(text.len()))
                || function_length > text.len()
            {
                continue;
            }
            self.push(Line {
                kind,
                text: text.to_string(),
                function_length,
                millis,
            });
            if let Some(entry) = self
                .chunks
                .back_mut()
                .and_then(|chunk| chunk.entries.last_mut())
            {
                entry.repeat = entry.repeat.max(repeat.max(1));
            }
        }
        self.wrap.ends.clear();
    }

    pub fn all_text(&self) -> String {
        let mut out = String::new();
        for i in 0..self.length {
            let line = self.line(i);
            if !self.visible(line.kind) {
                continue;
            }
            out.push_str(&line.copy_text());
            out.push('\n');
        }
        out
    }
}

fn contains_lowercase(haystack: &str, needle_lower: &str) -> bool {
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let bytes = haystack.as_bytes();
        let needle = needle_lower.as_bytes();
        return needle.len() <= bytes.len()
            && bytes
                .windows(needle.len())
                .any(|word| word.eq_ignore_ascii_case(needle));
    }
    haystack.to_lowercase().contains(needle_lower)
}
