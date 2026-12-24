//! # Confirm
//!
//! A simple yes/no modal dialog for confirming destructive actions.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use anyhow::Result;
use ratatui::{
    buffer::Buffer,
    crossterm::event::KeyCode,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Widget},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::tui::{event::TuiEvent, run, widgets::render_popup, AppResult, TuiApp};

/// Confirmation dialog state.
#[derive(Debug)]
pub struct ConfirmDialog {
    message: String,
    yes_selected: bool,
}

impl ConfirmDialog {
    /// Create a new confirmation dialog.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            yes_selected: false, // Default to "No" for safety
        }
    }

    /// Calculate the popup dimensions based on content.
    #[allow(clippy::cast_possible_truncation)]
    fn popup_size(&self) -> (u16, u16) {
        let msg_width = self.message.width() as u16;
        // Width: message + padding and borders, with a minimum for the buttons
        // Height: message + empty line + buttons + borders
        (msg_width.max(20) + 4, 5)
    }

    fn render_popup(&self, area: Rect, buf: &mut Buffer) {
        let inner = render_popup(area, buf, self.popup_size(), "Confirm", Color::Yellow);
        let [message_area, _, buttons_area] =
            Layout::vertical([Constraint::Length(1); 3]).areas(inner);

        Paragraph::new(self.message.as_str()).render(message_area, buf);

        let yes_style = if self.yes_selected {
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };

        let no_style = if self.yes_selected {
            Style::default().fg(Color::DarkGray)
        } else {
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
        };

        let buttons = Line::from(vec![
            Span::raw("  "),
            Span::styled(if self.yes_selected { "[Yes]" } else { " Yes " }, yes_style),
            Span::raw("   "),
            Span::styled(if self.yes_selected { " No " } else { "[No]" }, no_style),
        ]);

        Paragraph::new(buttons).render(buttons_area, buf);
    }
}

impl TuiApp for ConfirmDialog {
    type Output = bool;

    fn handle_event(&mut self, event: &TuiEvent) -> Option<AppResult<Self::Output>> {
        match event {
            TuiEvent::Key(key) => {
                match key.code {
                    KeyCode::Char('y' | 'Y') => Some(AppResult::Done(true)),
                    KeyCode::Char('n' | 'N') => Some(AppResult::Done(false)),

                    KeyCode::Left | KeyCode::Char('h') => {
                        self.yes_selected = true; // Yes is on left
                        None
                    }
                    KeyCode::Right | KeyCode::Char('l') => {
                        self.yes_selected = false; // No is on right
                        None
                    }
                    KeyCode::Tab => {
                        self.yes_selected = !self.yes_selected;
                        None
                    }

                    KeyCode::Enter => Some(AppResult::Done(self.yes_selected)),
                    KeyCode::Esc => Some(AppResult::Cancelled),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        self.render_popup(frame.area(), frame.buffer_mut());
    }
}

/// Show a confirmation dialog.
///
/// Returns `Ok(Some(true))` if confirmed, `Ok(Some(false))` if declined,
/// or `Ok(None)` if cancelled (Esc/Ctrl+C).
pub fn confirm(message: &str) -> Result<Option<bool>> {
    let dialog = ConfirmDialog::new(message);
    run(dialog)
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};

    use super::*;

    fn key_event(code: KeyCode) -> TuiEvent {
        TuiEvent::Key(KeyEvent::new(code, KeyModifiers::empty()))
    }

    #[test]
    fn test_default_is_no() {
        let mut dialog = ConfirmDialog::new("Test?");
        let result = dialog.handle_event(&key_event(KeyCode::Enter));
        assert_eq!(result, Some(AppResult::Done(false)));
    }

    #[test]
    fn test_quick_yes() {
        let mut dialog = ConfirmDialog::new("Test?");
        let result = dialog.handle_event(&key_event(KeyCode::Char('y')));
        assert_eq!(result, Some(AppResult::Done(true)));
    }

    #[test]
    fn test_quick_no() {
        let mut dialog = ConfirmDialog::new("Test?");
        let result = dialog.handle_event(&key_event(KeyCode::Char('n')));
        assert_eq!(result, Some(AppResult::Done(false)));
    }

    #[test]
    fn test_arrow_navigation() {
        let mut dialog = ConfirmDialog::new("Test?");
        assert!(!dialog.yes_selected); // Default No

        dialog.handle_event(&key_event(KeyCode::Left));
        assert!(dialog.yes_selected); // Now Yes

        dialog.handle_event(&key_event(KeyCode::Right));
        assert!(!dialog.yes_selected); // Back to No
    }

    #[test]
    fn test_tab_toggle() {
        let mut dialog = ConfirmDialog::new("Test?");
        assert!(!dialog.yes_selected);

        dialog.handle_event(&key_event(KeyCode::Tab));
        assert!(dialog.yes_selected);

        dialog.handle_event(&key_event(KeyCode::Tab));
        assert!(!dialog.yes_selected);
    }

    #[test]
    fn test_enter_confirms_selection() {
        let mut dialog = ConfirmDialog::new("Test?");
        dialog.yes_selected = true;
        let result = dialog.handle_event(&key_event(KeyCode::Enter));
        assert_eq!(result, Some(AppResult::Done(true)));
    }

    #[test]
    fn test_escape_cancels() {
        let mut dialog = ConfirmDialog::new("Test?");
        let result = dialog.handle_event(&key_event(KeyCode::Esc));
        assert_eq!(result, Some(AppResult::Cancelled));
    }
}
