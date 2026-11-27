#[derive(Clone, Default)]
pub struct TextEdit {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
}

pub enum EditKey {
    Left,
    Right,
    Home,
    End,
    Backspace,
    Delete,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl TextEdit {
    pub fn new(text: String) -> TextEdit {
        let end = text.len();
        TextEdit {
            text,
            caret: end,
            anchor: end,
        }
    }

    pub fn set(&mut self, text: String) {
        self.caret = text.len();
        self.anchor = self.caret;
        self.text = text;
    }

    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    pub fn selected_text(&self) -> &str {
        let (start, end) = self.selection();
        &self.text[start..end]
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    fn previous_boundary(&self, at: usize) -> usize {
        self.text[..at]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_boundary(&self, at: usize) -> usize {
        self.text[at..]
            .chars()
            .next()
            .map(|character| at + character.len_utf8())
            .unwrap_or(at)
    }

    fn previous_word(&self, at: usize) -> usize {
        let mut position = at;
        while position > 0
            && !self.text[..position]
                .chars()
                .next_back()
                .is_some_and(is_word)
        {
            position = self.previous_boundary(position);
        }
        while position > 0
            && self.text[..position]
                .chars()
                .next_back()
                .is_some_and(is_word)
        {
            position = self.previous_boundary(position);
        }
        position
    }

    fn next_word(&self, at: usize) -> usize {
        let mut position = at;
        while position < self.text.len()
            && !self.text[position..].chars().next().is_some_and(is_word)
        {
            position = self.next_boundary(position);
        }
        while position < self.text.len()
            && self.text[position..].chars().next().is_some_and(is_word)
        {
            position = self.next_boundary(position);
        }
        position
    }

    pub fn select_word_at(&mut self, at: usize) {
        let at = at.min(self.text.len());
        let mut start = at;
        while start > 0 && self.text[..start].chars().next_back().is_some_and(is_word) {
            start = self.previous_boundary(start);
        }
        let mut end = at;
        while end < self.text.len() && self.text[end..].chars().next().is_some_and(is_word) {
            end = self.next_boundary(end);
        }
        self.anchor = start;
        self.caret = end;
    }

    pub fn delete_selection(&mut self) -> bool {
        if !self.has_selection() {
            return false;
        }
        let (start, end) = self.selection();
        self.text.replace_range(start..end, "");
        self.caret = start;
        self.anchor = start;
        true
    }

    pub fn insert(&mut self, text: &str) {
        self.delete_selection();
        let clean: String = text
            .chars()
            .filter(|character| !character.is_control())
            .collect();
        self.text.insert_str(self.caret, &clean);
        self.caret += clean.len();
        self.anchor = self.caret;
    }

    pub fn key(&mut self, key: EditKey, word: bool, extend: bool) {
        let moved = match key {
            EditKey::Left if !extend && self.has_selection() => Some(self.selection().0),
            EditKey::Right if !extend && self.has_selection() => Some(self.selection().1),
            EditKey::Left => Some(if word {
                self.previous_word(self.caret)
            } else {
                self.previous_boundary(self.caret)
            }),
            EditKey::Right => Some(if word {
                self.next_word(self.caret)
            } else {
                self.next_boundary(self.caret)
            }),
            EditKey::Home => Some(0),
            EditKey::End => Some(self.text.len()),
            EditKey::Backspace => {
                if !self.delete_selection() {
                    let start = if word {
                        self.previous_word(self.caret)
                    } else {
                        self.previous_boundary(self.caret)
                    };
                    self.text.replace_range(start..self.caret, "");
                    self.caret = start;
                    self.anchor = start;
                }
                None
            }
            EditKey::Delete => {
                if !self.delete_selection() {
                    let end = if word {
                        self.next_word(self.caret)
                    } else {
                        self.next_boundary(self.caret)
                    };
                    self.text.replace_range(self.caret..end, "");
                }
                None
            }
        };
        if let Some(position) = moved {
            self.caret = position;
            if !extend {
                self.anchor = position;
            }
        }
    }

    pub fn place(&mut self, position: usize, extend: bool) {
        self.caret = position.min(self.text.len());
        if !extend {
            self.anchor = self.caret;
        }
    }
}
