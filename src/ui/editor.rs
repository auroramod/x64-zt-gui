use super::widgets::{Area, Tween};
use crate::syntax::{self, Language, Span};
use crate::text_file::TextFile;
use std::path::PathBuf;

pub const TAB_WIDTH: usize = 4;
const INDENT: &str = "    ";
const UNDO_STEPS: usize = 200;
const UNDO_BYTES: usize = 64 * 1024 * 1024;
const SIDEWAYS_ROOM: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Place {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Closing {
    Open,
    Asking,
    AfterSave,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    Typing,
    Deleting,
    Other,
}

struct Snapshot {
    lines: Vec<String>,
    caret: Place,
    anchor: Place,
    revision: u64,
    bytes: usize,
}

pub struct FileEditor {
    pub path: PathBuf,
    pub name: String,
    pub language: Language,
    pub lines: Vec<String>,
    pub caret: Place,
    pub anchor: Place,
    pub scroll: Tween,
    pub sideways: f32,
    pub frame: Area,
    pub view: Area,
    pub row: f32,
    pub advance: f32,
    pub follow: bool,
    pub closing: Closing,
    pub saving: bool,
    pub fault: Option<String>,
    crlf: bool,
    byte_order_mark: bool,
    goal: Option<usize>,
    revision: u64,
    saved: u64,
    last_revision: u64,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: Option<Edit>,
    comments: Vec<bool>,
    widest: Option<usize>,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn previous_boundary(text: &str, at: usize) -> usize {
    text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
}

fn next_boundary(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
}

fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

pub fn display_column(text: &str, column: usize) -> usize {
    text[..column.min(text.len())]
        .chars()
        .fold(0, |shown, c| match c {
            '\t' => (shown / TAB_WIDTH + 1) * TAB_WIDTH,
            _ => shown + 1,
        })
}

fn column_at(text: &str, wanted: usize) -> usize {
    let mut shown = 0;
    for (i, c) in text.char_indices() {
        let next = match c {
            '\t' => (shown / TAB_WIDTH + 1) * TAB_WIDTH,
            _ => shown + 1,
        };
        if wanted * 2 < shown + next {
            return i;
        }
        shown = next;
    }
    text.len()
}

impl FileEditor {
    pub fn new(path: PathBuf, file: TextFile) -> FileEditor {
        let lines: Vec<String> = file.text.split('\n').map(str::to_string).collect();
        FileEditor {
            name: crate::platform::file_name(&path),
            language: Language::of(&path),
            path,
            lines,
            caret: Place::default(),
            anchor: Place::default(),
            scroll: Tween::settled(0.0),
            sideways: 0.0,
            frame: Area::default(),
            view: Area::default(),
            row: 1.0,
            advance: 1.0,
            follow: false,
            closing: Closing::Open,
            saving: false,
            fault: None,
            crlf: file.crlf,
            byte_order_mark: file.byte_order_mark,
            goal: None,
            revision: 0,
            saved: 0,
            last_revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            comments: Vec::new(),
            widest: None,
        }
    }

    pub fn dirty(&self) -> bool {
        self.revision != self.saved
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn mark_saved(&mut self, revision: u64) {
        self.saved = revision;
    }

    pub fn discard(&mut self) {
        self.saved = self.revision;
    }

    pub fn file(&self) -> TextFile {
        TextFile {
            text: self.lines.join("\n"),
            crlf: self.crlf,
            byte_order_mark: self.byte_order_mark,
        }
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    pub fn selection(&self) -> (Place, Place) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn selected_text(&self) -> String {
        let (start, end) = self.selection();
        if start.line == end.line {
            return self.lines[start.line][start.column..end.column].to_string();
        }
        let mut text = self.lines[start.line][start.column..].to_string();
        for line in &self.lines[start.line + 1..end.line] {
            text.push('\n');
            text.push_str(line);
        }
        text.push('\n');
        text.push_str(&self.lines[end.line][..end.column]);
        text
    }

    pub fn selected_count(&self) -> usize {
        if self.has_selection() {
            self.selected_text().chars().count()
        } else {
            0
        }
    }

    pub fn select_all(&mut self) {
        self.anchor = Place::default();
        self.caret = self.end_of(self.lines.len() - 1);
        self.moved();
    }

    fn end_of(&self, line: usize) -> Place {
        Place {
            line,
            column: self.lines[line].len(),
        }
    }

    fn moved(&mut self) {
        self.last_edit = None;
        self.follow = true;
    }

    pub fn place(&mut self, place: Place, extend: bool) {
        self.caret = place;
        if !extend {
            self.anchor = place;
        }
        self.goal = None;
        self.moved();
    }

    pub fn place_at(&self, (x, y): (f32, f32)) -> Place {
        let line = ((y - self.view.y + self.scroll.value()) / self.row).floor();
        let line = (line.max(0.0) as usize).min(self.lines.len() - 1);
        let shown = ((x - self.view.x + self.sideways) / self.advance).round();
        let shown = shown.max(0.0) as usize;
        let text = &self.lines[line];
        Place {
            line,
            column: column_at(text, shown),
        }
    }

    pub fn select_word_at(&mut self, place: Place) {
        let text = &self.lines[place.line];
        let mut start = place.column;
        while start > 0 && text[..start].chars().next_back().is_some_and(is_word) {
            start = previous_boundary(text, start);
        }
        let mut end = place.column;
        while end < text.len() && text[end..].chars().next().is_some_and(is_word) {
            end = next_boundary(text, end);
        }
        if start == end {
            end = next_boundary(text, end);
        }
        self.anchor = Place {
            line: place.line,
            column: start,
        };
        self.caret = Place {
            line: place.line,
            column: end,
        };
        self.goal = None;
        self.moved();
    }

    fn step_back(&self, at: Place, word: bool) -> Place {
        if at.column == 0 {
            return match at.line {
                0 => at,
                line => self.end_of(line - 1),
            };
        }
        let text = &self.lines[at.line];
        let mut column = previous_boundary(text, at.column);
        if word {
            column = at.column;
            while column > 0 && !text[..column].chars().next_back().is_some_and(is_word) {
                column = previous_boundary(text, column);
            }
            while column > 0 && text[..column].chars().next_back().is_some_and(is_word) {
                column = previous_boundary(text, column);
            }
        }
        Place {
            line: at.line,
            column,
        }
    }

    fn step_forward(&self, at: Place, word: bool) -> Place {
        let text = &self.lines[at.line];
        if at.column >= text.len() {
            return match at.line + 1 < self.lines.len() {
                true => Place {
                    line: at.line + 1,
                    column: 0,
                },
                false => at,
            };
        }
        let mut column = next_boundary(text, at.column);
        if word {
            column = at.column;
            while column < text.len() && !text[column..].chars().next().is_some_and(is_word) {
                column = next_boundary(text, column);
            }
            while column < text.len() && text[column..].chars().next().is_some_and(is_word) {
                column = next_boundary(text, column);
            }
        }
        Place {
            line: at.line,
            column,
        }
    }

    pub fn move_sideways(&mut self, forward: bool, word: bool, extend: bool) {
        let place = if self.has_selection() && !extend {
            let (start, end) = self.selection();
            if forward { end } else { start }
        } else if forward {
            self.step_forward(self.caret, word)
        } else {
            self.step_back(self.caret, word)
        };
        self.place(place, extend);
    }

    pub fn move_lines(&mut self, by: isize, extend: bool) {
        let goal = self
            .goal
            .unwrap_or_else(|| display_column(&self.lines[self.caret.line], self.caret.column));
        let last = self.lines.len() as isize - 1;
        let line = (self.caret.line as isize + by).clamp(0, last) as usize;
        let column = if line == self.caret.line && by < 0 {
            0
        } else if line == self.caret.line && by > 0 {
            self.lines[line].len()
        } else {
            column_at(&self.lines[line], goal)
        };
        self.place(Place { line, column }, extend);
        self.goal = Some(goal);
    }

    pub fn home(&mut self, document: bool, extend: bool) {
        if document {
            return self.place(Place::default(), extend);
        }
        let text = &self.lines[self.caret.line];
        let indent = text.len() - text.trim_start().len();
        let column = if self.caret.column == indent {
            0
        } else {
            indent
        };
        self.place(
            Place {
                line: self.caret.line,
                column,
            },
            extend,
        );
    }

    pub fn end(&mut self, document: bool, extend: bool) {
        let line = if document {
            self.lines.len() - 1
        } else {
            self.caret.line
        };
        self.place(self.end_of(line), extend);
    }

    pub fn page_rows(&self) -> isize {
        ((self.view.h / self.row).floor() as isize - 1).max(1)
    }

    fn remember(&mut self, edit: Edit) {
        let joins = edit != Edit::Other && self.last_edit == Some(edit);
        if !joins {
            let bytes = self.lines.iter().map(String::len).sum::<usize>() + self.lines.len();
            self.undo.push(Snapshot {
                lines: self.lines.clone(),
                caret: self.caret,
                anchor: self.anchor,
                revision: self.revision,
                bytes,
            });
            let mut total: usize = self.undo.iter().map(|snapshot| snapshot.bytes).sum();
            while self.undo.len() > UNDO_STEPS || (total > UNDO_BYTES && self.undo.len() > 1) {
                total -= self.undo.remove(0).bytes;
            }
        }
        self.redo.clear();
        self.last_edit = Some(edit);
        self.last_revision += 1;
        self.revision = self.last_revision;
        self.closing = Closing::Open;
        self.fault = None;
    }

    fn changed_from(&mut self, line: usize) {
        self.comments.truncate(line + 1);
        self.widest = None;
        self.goal = None;
        self.follow = true;
    }

    fn splice(&mut self, from: Place, to: Place, text: &str) -> Place {
        let head = self.lines[from.line][..from.column].to_string();
        let tail = self.lines[to.line][to.column..].to_string();
        let mut written: Vec<String> = text.split('\n').map(str::to_string).collect();
        written[0].insert_str(0, &head);
        let last = written.len() - 1;
        let column = written[last].len();
        written[last].push_str(&tail);
        self.lines.splice(from.line..=to.line, written);
        self.changed_from(from.line);
        Place {
            line: from.line + last,
            column,
        }
    }

    fn write(&mut self, text: &str, edit: Edit) {
        self.remember(edit);
        let (start, end) = self.selection();
        let place = self.splice(start, end, text);
        self.caret = place;
        self.anchor = place;
    }

    pub fn insert(&mut self, text: &str) {
        let text = clean(text);
        if text.is_empty() && !self.has_selection() {
            return;
        }
        let edit = if text.chars().count() == 1 && text != "\n" {
            Edit::Typing
        } else {
            Edit::Other
        };
        self.write(&text, edit);
    }

    pub fn newline(&mut self) {
        let text = &self.lines[self.caret.line];
        let indent_end = text.len() - text.trim_start().len();
        let indent = text[..indent_end.min(self.selection().0.column)].to_string();
        self.write(&format!("\n{indent}"), Edit::Other);
    }

    pub fn indent(&mut self) {
        self.write(INDENT, Edit::Other);
    }

    pub fn erase(&mut self, forward: bool, word: bool) {
        if !self.has_selection() {
            let target = if forward {
                self.step_forward(self.caret, word)
            } else {
                self.step_back(self.caret, word)
            };
            if target == self.caret {
                return;
            }
            self.anchor = target;
        }
        self.write("", Edit::Deleting);
    }

    pub fn undo(&mut self) {
        let Some(snapshot) = self.undo.pop() else {
            return;
        };
        let current = self.take(snapshot);
        self.redo.push(current);
    }

    pub fn redo(&mut self) {
        let Some(snapshot) = self.redo.pop() else {
            return;
        };
        let current = self.take(snapshot);
        self.undo.push(current);
    }

    fn take(&mut self, snapshot: Snapshot) -> Snapshot {
        let bytes = self.lines.iter().map(String::len).sum::<usize>() + self.lines.len();
        let current = Snapshot {
            lines: std::mem::replace(&mut self.lines, snapshot.lines),
            caret: self.caret,
            anchor: self.anchor,
            revision: self.revision,
            bytes,
        };
        self.caret = snapshot.caret;
        self.anchor = snapshot.anchor;
        self.revision = snapshot.revision;
        self.last_edit = None;
        self.closing = Closing::Open;
        self.changed_from(0);
        current
    }

    pub fn spans(&mut self, line: usize) -> Vec<Span> {
        let opens_in_comment = self.opens_in_comment(line);
        syntax::spans(&self.lines[line], self.language, opens_in_comment).0
    }

    fn opens_in_comment(&mut self, line: usize) -> bool {
        if !self.language.has_block_comments() {
            return false;
        }
        if self.comments.is_empty() {
            self.comments.push(false);
        }
        while self.comments.len() <= line {
            let before = self.comments.len() - 1;
            let open = self.comments[before];
            let next = syntax::ends_in_comment(&self.lines[before], self.language, open);
            self.comments.push(next);
        }
        self.comments[line]
    }

    pub fn widest(&mut self) -> usize {
        if let Some(widest) = self.widest {
            return widest;
        }
        let widest = self
            .lines
            .iter()
            .map(|text| display_column(text, text.len()))
            .max()
            .unwrap_or(0);
        self.widest = Some(widest);
        widest
    }

    pub fn content_height(&self) -> f32 {
        self.lines.len() as f32 * self.row
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content_height() - self.view.h).max(0.0)
    }

    pub fn scroll_to(&mut self, goal: f32, ease: bool, milliseconds: u64) {
        let goal = goal.clamp(0.0, self.max_scroll()).round();
        if ease {
            self.scroll.toward(goal, milliseconds);
        } else {
            self.scroll = Tween::settled(goal);
        }
    }

    pub fn reveal_caret(&mut self) {
        let top = self.caret.line as f32 * self.row;
        let current = self.scroll.target();
        if top < current {
            self.scroll_to(top, false, 0);
        } else if top + self.row > current + self.view.h {
            self.scroll_to(top + self.row - self.view.h, false, 0);
        }
        let x =
            display_column(&self.lines[self.caret.line], self.caret.column) as f32 * self.advance;
        let room = self.advance * SIDEWAYS_ROOM;
        if x < self.sideways {
            self.sideways = (x - room).max(0.0);
        } else if x > self.sideways + self.view.w - self.advance {
            self.sideways = (x - self.view.w + room).max(0.0);
        }
    }
}
