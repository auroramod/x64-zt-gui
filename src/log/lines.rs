use crate::platform;

const ESCAPE: char = '\u{1b}';
const TAB_SPACES: &str = "    ";

#[derive(Default)]
pub struct LineSplitter {
    current: Vec<u8>,
    after_carriage_return: bool,
}

impl LineSplitter {
    pub fn feed(&mut self, bytes: &[u8], mut emit: impl FnMut(String)) {
        for &byte in bytes {
            if std::mem::take(&mut self.after_carriage_return) && byte != b'\n' {
                self.current.clear();
            }
            match byte {
                b'\n' => {
                    emit(clean(&self.current));
                    self.current.clear();
                }
                b'\r' => self.after_carriage_return = true,
                _ => self.current.push(byte),
            }
        }
    }

    pub fn pending(&self) -> Option<String> {
        (!self.current.is_empty()).then(|| clean(&self.current))
    }

    pub fn finish(&mut self, mut emit: impl FnMut(String)) {
        if let Some(line) = self.pending() {
            emit(line);
        }
        self.current.clear();
        self.after_carriage_return = false;
    }
}

fn clean(bytes: &[u8]) -> String {
    let text = platform::decode(bytes);
    let mut cleaned = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        match character {
            ESCAPE => skip_escape_sequence(&mut characters),
            '\t' => cleaned.push_str(TAB_SPACES),
            character if character.is_control() => {}
            character => cleaned.push(character),
        }
    }
    cleaned
}

fn skip_escape_sequence(characters: &mut std::str::Chars) {
    if characters.next() == Some('[') {
        characters.find(|character| ('@'..='~').contains(character));
    }
}
