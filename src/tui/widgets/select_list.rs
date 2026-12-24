//! # Select List
//!
//! Single-select scrollable list widget.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::collections::HashSet;

use ratatui::{
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, StatefulWidget},
};

use super::{border_style, padded_title, row_style};

/// Actions from list interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectAction {
    /// No action, continue
    None,
    /// User confirmed selection
    Confirm,
    /// User cancelled
    Cancel,
}

/// Single-select scrollable list.
#[derive(Debug, Clone)]
pub struct SelectList {
    items: Vec<String>,
    state: ListState,
    title: String,
    /// Indices of items that are disabled (shown but not selectable)
    disabled: HashSet<usize>,
}

impl SelectList {
    /// Create a new select list.
    pub fn new<T: ToString>(items: Vec<T>) -> Self {
        let items: Vec<String> = items.into_iter().map(|i| i.to_string()).collect();
        let mut state = ListState::default();
        if !items.is_empty() {
            state.select(Some(0));
        }
        Self {
            items,
            state,
            title: String::new(),
            disabled: HashSet::new(),
        }
    }

    /// Set the title/prompt.
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Change the title/prompt.
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.title = title.into();
    }

    /// Select an item.
    pub const fn select(&mut self, index: usize) {
        self.state.select(Some(index));
    }

    /// Replace the items, keeping the scroll position.
    pub fn set_items(&mut self, items: Vec<String>, selected: Option<usize>) {
        self.items = items;
        self.state.select(selected);
    }

    /// Set which indices are disabled (visible but not selectable).
    #[must_use]
    pub fn with_disabled(mut self, disabled: HashSet<usize>) -> Self {
        self.disabled = disabled;
        // If current selection is disabled, move to first enabled item
        if let Some(selected) = self.state.selected() {
            if self.disabled.contains(&selected) {
                self.select_first_enabled();
            }
        }
        self
    }

    /// Select the first enabled item.
    fn select_first_enabled(&mut self) {
        for i in 0..self.items.len() {
            if !self.disabled.contains(&i) {
                self.state.select(Some(i));
                return;
            }
        }
        // All items disabled - select nothing
        self.state.select(None);
    }

    /// Check if an index is enabled (not disabled).
    fn is_enabled(&self, index: usize) -> bool {
        !self.disabled.contains(&index)
    }

    /// Get the currently selected index.
    pub const fn selected_index(&self) -> Option<usize> {
        self.state.selected()
    }

    /// Move selection up, skipping disabled items.
    pub fn select_previous(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let current = self.state.selected().unwrap_or(0);
        let len = self.items.len();

        for offset in 1..=len {
            let i = (current + len - offset) % len;
            if self.is_enabled(i) {
                self.state.select(Some(i));
                return;
            }
        }
        // No enabled items found, keep current
    }

    /// Move selection down, skipping disabled items.
    pub fn select_next(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let current = self.state.selected().unwrap_or(0);
        let len = self.items.len();

        for offset in 1..=len {
            let i = (current + offset) % len;
            if self.is_enabled(i) {
                self.state.select(Some(i));
                return;
            }
        }
        // No enabled items found, keep current
    }

    /// Handle a key event.
    pub fn handle_key(&mut self, key: KeyEvent) -> SelectAction {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.select_previous();
                SelectAction::None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.select_next();
                SelectAction::None
            }
            KeyCode::Enter => {
                if let Some(idx) = self.state.selected() {
                    if self.is_enabled(idx) {
                        return SelectAction::Confirm;
                    }
                }
                SelectAction::None
            }
            KeyCode::Esc => SelectAction::Cancel,
            _ => SelectAction::None,
        }
    }

    /// Render the widget.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer, focused: bool) {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style(focused))
            .title(padded_title(&self.title));

        let items = self.items.iter().enumerate().map(|(i, item)| {
            let is_enabled = self.is_enabled(i);
            let has_cursor = Some(i) == self.state.selected() && is_enabled;
            let style = row_style(focused && is_enabled, has_cursor);

            let prefix = if has_cursor && focused { "> " } else { "  " };
            ListItem::new(Line::from(vec![
                Span::styled(prefix, style),
                Span::styled(item, style),
            ]))
        });

        let list = List::new(items)
            .block(block)
            .highlight_style(row_style(focused, true).add_modifier(Modifier::BOLD));

        StatefulWidget::render(list, area, buf, &mut self.state);
    }
}

/// Header row above a list, aligned with its text.
pub fn list_header(header: &str) -> Paragraph<'_> {
    // The list's border and the prefix of its rows
    const INDENTATION: &str = "   ";

    Paragraph::new(format!("{INDENTATION}{header}")).style(
        Style::default()
            .fg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )
}
