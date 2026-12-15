use ratatui::crossterm::event::KeyCode;
use unicode_width::UnicodeWidthStr;

#[derive(Default, Clone, Debug)]
pub struct Edit {
    pub text: String,
    cursor: usize,
}
impl Edit {
    pub fn new(text: String) -> Self {
        Self {
            cursor: text.len(),
            text,
        }
    }
    pub fn split(&self) -> (&str, &str) {
        self.text.split_at(self.cursor)
    }
    pub fn width(&self) -> usize {
        self.text[..self.cursor].width()
    }
    pub fn key(&mut self, k: KeyCode) {
        let prev = self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        match k {
            KeyCode::Char(c) if !c.is_control() => {
                self.text.insert(self.cursor, c);
                self.cursor += c.len_utf8()
            }
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.text.len(),
            KeyCode::Left => self.cursor = prev,
            KeyCode::Right => {
                self.cursor += self.text[self.cursor..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8)
            }
            KeyCode::Backspace => {
                self.text.drain(prev..self.cursor);
                self.cursor = prev
            }
            _ => {}
        }
    }
}
#[test]
fn unicode() {
    use KeyCode::*;
    let mut e = Edit::new("한글".into());
    e.key(Left);
    e.key(Char('a'));
    assert_eq!(e.width(), 3);
    assert_eq!(e.split(), ("한a", "글"));
    e.key(Backspace);
    e.key(Backspace);
    assert_eq!(e.text, "글");
    e.key(Right);
    assert_eq!(e.width(), 2)
}
