//! # Text Input
//!
//! Single-line text input widget. Fully supports UTF-8 input including multi-byte characters.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Widget},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::border_style;

/// Single-line text input with cursor.
///
/// The cursor position is tracked as a character index (not byte index)
/// to properly handle UTF-8 multi-byte characters.
#[derive(Debug, Clone)]
pub struct TextInput {
    content: String,
    /// Cursor position as character index (0 = before first char)
    cursor: usize,
    label: String,
    /// Optional warning text shown after label in yellow.
    warning: Option<String>,
}

impl TextInput {
    /// Create a new text input with the given label.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            content: String::new(),
            cursor: 0,
            label: label.into(),
            warning: None,
        }
    }

    /// Set initial content.
    #[must_use]
    pub fn with_initial(mut self, value: impl Into<String>) -> Self {
        self.content = value.into();
        self.cursor = self.content.chars().count();
        self
    }

    /// Set a warning message shown after the label in yellow.
    #[must_use]
    pub fn with_warning(mut self, warning: impl Into<String>) -> Self {
        self.warning = Some(warning.into());
        self
    }

    /// Get the current content.
    pub fn content(&self) -> &str {
        &self.content
    }

    /// Check if the input is empty.
    pub const fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    /// Returns the byte index for the current character cursor position.
    fn cursor_byte_index(&self) -> usize {
        self.content
            .char_indices()
            .nth(self.cursor)
            .map_or(self.content.len(), |(i, _)| i)
    }

    /// Returns the character count of the content.
    fn char_count(&self) -> usize {
        self.content.chars().count()
    }

    /// Insert text at the current cursor position.
    ///
    /// Used for paste operations. Multi-line content is flattened
    /// (newlines replaced with spaces) since this is a single-line input.
    pub fn insert_text(&mut self, text: &str) {
        let flattened: String = text
            .chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
            .collect();

        let byte_idx = self.cursor_byte_index();
        self.content.insert_str(byte_idx, &flattened);
        self.cursor += flattened.chars().count();
    }

    /// Handle a key event.
    pub fn handle_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char(c) if key.modifiers.contains(KeyModifiers::CONTROL) => match c {
                'u' => {
                    self.content.clear();
                    self.cursor = 0;
                }
                'w' => self.delete_word_before_cursor(),
                _ => {}
            },
            KeyCode::Char(c) => {
                let byte_idx = self.cursor_byte_index();
                self.content.insert(byte_idx, c);
                self.cursor += 1;
            }
            KeyCode::Backspace => self.delete_char_before_cursor(),
            KeyCode::Delete => {
                if self.cursor < self.char_count() {
                    let byte_idx = self.cursor_byte_index();
                    self.content.remove(byte_idx);
                }
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.char_count()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.char_count(),
            _ => {}
        }
    }

    /// Deletes spaces before the cursor, then the word before them.
    fn delete_word_before_cursor(&mut self) {
        while self.cursor > 0 && self.char_at(self.cursor - 1) == Some(' ') {
            self.delete_char_before_cursor();
        }
        while self.cursor > 0 && self.char_at(self.cursor - 1) != Some(' ') {
            self.delete_char_before_cursor();
        }
    }

    /// Returns the character at the given character index.
    fn char_at(&self, char_idx: usize) -> Option<char> {
        self.content.chars().nth(char_idx)
    }

    /// Deletes the character before the cursor and moves cursor back.
    fn delete_char_before_cursor(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            let byte_idx = self.cursor_byte_index();
            self.content.remove(byte_idx);
        }
    }

    /// Render the widget.
    pub fn render(&self, area: Rect, buf: &mut Buffer, focused: bool) {
        let title = self.warning.as_ref().map_or_else(
            || Line::from(format!(" {} ", self.label)),
            |warning| {
                Line::from(vec![
                    Span::raw(format!(" {} (", self.label)),
                    Span::styled(warning.as_str(), Style::default().fg(Color::Yellow)),
                    Span::raw(") "),
                ])
            },
        );

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style(focused))
            .title(title);

        let inner = block.inner(area);
        block.render(area, buf);

        if focused {
            let byte_idx = self.cursor_byte_index();
            let (before, after) = self.content.split_at(byte_idx);
            let cursor_char = after.chars().next().unwrap_or(' ');
            let after_cursor: String = after.chars().skip(1).collect();

            let line = Line::from(vec![
                Span::raw(before),
                Span::styled(
                    cursor_char.to_string(),
                    Style::default()
                        .bg(Color::White)
                        .fg(Color::Black)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(after_cursor),
            ]);

            // Scroll as far as needed to show the cursor, which can be a wide character
            let cursor_end = before.width() + cursor_char.width().unwrap_or(1).max(1);
            let scroll = cursor_end.saturating_sub(usize::from(inner.width));
            Paragraph::new(line)
                .scroll((0, u16::try_from(scroll).unwrap_or(u16::MAX)))
                .render(inner, buf);
        } else {
            Paragraph::new(self.content.as_str()).render(inner, buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn test_utf8_initial_content() {
        let input = TextInput::new("Test").with_initial("日本語");
        assert_eq!(input.content(), "日本語");
        assert_eq!(input.cursor, 3); // 3 characters, not 9 bytes
    }

    #[test]
    fn test_utf8_cursor_movement() {
        let mut input = TextInput::new("Test").with_initial("über");
        assert_eq!(input.cursor, 4); // 4 characters

        // Move left
        input.handle_key(key(KeyCode::Left));
        assert_eq!(input.cursor, 3);

        // Move to start
        input.handle_key(key(KeyCode::Home));
        assert_eq!(input.cursor, 0);

        // Move right through multi-byte char 'ü'
        input.handle_key(key(KeyCode::Right));
        assert_eq!(input.cursor, 1);
        assert_eq!(input.content(), "über"); // Content unchanged
    }

    #[test]
    fn test_utf8_insert() {
        let mut input = TextInput::new("Test").with_initial("ab");
        input.handle_key(key(KeyCode::Home));
        input.handle_key(key(KeyCode::Right)); // After 'a'
        input.handle_key(key(KeyCode::Char('ü')));
        assert_eq!(input.content(), "aüb");
    }

    #[test]
    fn test_utf8_backspace() {
        let mut input = TextInput::new("Test").with_initial("日本語");
        // Cursor at end (position 3)
        input.handle_key(key(KeyCode::Backspace));
        assert_eq!(input.content(), "日本"); // Removed '語'
        assert_eq!(input.cursor, 2);
    }

    #[test]
    fn test_utf8_delete() {
        let mut input = TextInput::new("Test").with_initial("日本語");
        input.handle_key(key(KeyCode::Home)); // Move to start
        input.handle_key(key(KeyCode::Delete));
        assert_eq!(input.content(), "本語"); // Removed '日'
        assert_eq!(input.cursor, 0);
    }

    #[test]
    fn test_mixed_ascii_utf8() {
        let mut input = TextInput::new("Test").with_initial("a日b");
        assert_eq!(input.cursor, 3); // 3 characters

        input.handle_key(key(KeyCode::Home));
        input.handle_key(key(KeyCode::Right)); // After 'a'
        input.handle_key(key(KeyCode::Delete)); // Delete '日'
        assert_eq!(input.content(), "ab");
    }

    #[test]
    fn test_ctrl_w_deletes_word() {
        let mut input = TextInput::new("Test").with_initial("one zwei  ");
        input.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(input.content(), "one ");
    }

    #[test]
    fn test_long_content_scrolls_to_cursor() {
        let area = Rect::new(0, 0, 7, 3);
        let visible = |input: &TextInput| {
            let mut buf = Buffer::empty(area);
            input.render(area, &mut buf, true);
            (1..6)
                .map(|x| buf[(x, 1)].symbol().to_string())
                .collect::<String>()
        };

        let mut input = TextInput::new("").with_initial("abcdefgh");
        assert_eq!(visible(&input), "efgh ");
        input.handle_key(key(KeyCode::Home));
        assert_eq!(visible(&input), "abcde");
    }
}
