//! # Multi Select
//!
//! Multi-select list widget with checkboxes.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use ratatui::{
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, StatefulWidget},
};

use super::{border_style, padded_title, row_style};

/// Multi-select list with checkboxes.
#[derive(Debug, Clone)]
pub struct MultiSelect {
    items: Vec<(String, bool)>,
    state: ListState,
    title: String,
    /// Index of an "action" item (like "Create new...") that has no checkbox.
    action_item_index: Option<usize>,
}

impl MultiSelect {
    /// Create a new multi-select list.
    pub fn new<T: ToString>(items: Vec<T>) -> Self {
        let items: Vec<(String, bool)> =
            items.into_iter().map(|i| (i.to_string(), false)).collect();
        let mut state = ListState::default();
        if !items.is_empty() {
            state.select(Some(0));
        }
        Self {
            items,
            state,
            title: String::new(),
            action_item_index: None,
        }
    }

    /// Mark the last item as an action item (no checkbox).
    #[must_use]
    pub const fn with_action_item_last(mut self) -> Self {
        if !self.items.is_empty() {
            self.action_item_index = Some(self.items.len() - 1);
        }
        self
    }

    /// Check if an index is the action item.
    fn is_action_item(&self, index: usize) -> bool {
        self.action_item_index == Some(index)
    }

    /// Set the title.
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Change the title.
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.title = title.into();
    }

    /// Check the given items. Those that aren't in the list are added.
    #[must_use]
    pub fn with_checked(mut self, items: &[String]) -> Self {
        for item in items {
            self.add_item(item);
        }
        if !self.items.is_empty() {
            self.state.select(Some(0));
        }
        self
    }

    /// Get the checked items.
    pub fn checked_items(&self) -> Vec<&str> {
        self.items
            .iter()
            .filter(|(_, checked)| *checked)
            .map(|(item, _)| item.as_str())
            .collect()
    }

    /// Check if the cursor is on the action item.
    pub fn is_on_action_item(&self) -> bool {
        self.action_item_index.is_some() && self.state.selected() == self.action_item_index
    }

    /// Toggle the item at the cursor (unless it's an action item).
    pub fn toggle_current(&mut self) {
        if let Some(i) = self.state.selected() {
            if self.is_action_item(i) {
                return;
            }
            if let Some((_, checked)) = self.items.get_mut(i) {
                *checked = !*checked;
            }
        }
    }

    /// Move selection up.
    pub const fn select_previous(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => {
                if i == 0 {
                    self.items.len() - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.state.select(Some(i));
    }

    /// Move selection down.
    pub const fn select_next(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => {
                if i >= self.items.len() - 1 {
                    0
                } else {
                    i + 1
                }
            }
            None => 0,
        };
        self.state.select(Some(i));
    }

    /// Check an item and move the cursor to it.
    ///
    /// If it isn't in the list, it's inserted before the action item if present.
    pub fn add_item(&mut self, item: &str) {
        let position = (0..self.items.len())
            .find(|&i| !self.is_action_item(i) && self.items[i].0 == item)
            .unwrap_or_else(|| {
                let end = self.action_item_index.unwrap_or(self.items.len());
                self.items.insert(end, (item.to_string(), false));
                if let Some(index) = &mut self.action_item_index {
                    *index += 1;
                }
                end
            });

        self.items[position].1 = true;
        self.state.select(Some(position));
    }

    /// Handle a key event.
    pub fn handle_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.select_previous(),
            KeyCode::Down | KeyCode::Char('j') => self.select_next(),
            KeyCode::Char(' ') => self.toggle_current(),
            _ => {}
        }
    }

    /// Render the widget.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer, focused: bool) {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style(focused))
            .title(padded_title(&self.title));

        let items = self
            .items
            .iter()
            .enumerate()
            .map(|(i, (item, is_checked))| {
                let has_cursor = Some(i) == self.state.selected();
                let style = row_style(focused, has_cursor);

                let checkbox = if self.is_action_item(i) {
                    "    "
                } else if *is_checked {
                    "[x] "
                } else {
                    "[ ] "
                };
                let cursor = if has_cursor && focused { "> " } else { "  " };

                ListItem::new(Line::from(vec![
                    Span::styled(cursor, style),
                    Span::styled(checkbox, style),
                    Span::styled(item, style),
                ]))
            });

        let list = List::new(items)
            .block(block)
            .highlight_style(row_style(focused, true).add_modifier(Modifier::BOLD));

        StatefulWidget::render(list, area, buf, &mut self.state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn test_checked_items_missing_in_the_list_are_added() {
        let list = MultiSelect::new(labels(&["bug", "ui", "Create new..."]))
            .with_action_item_last()
            .with_checked(&labels(&["ui", "from-template"]));

        assert_eq!(list.checked_items(), ["ui", "from-template"]);
        assert!(!list.is_on_action_item());
    }

    #[test]
    fn test_adding_an_existing_item_checks_it() {
        let mut list = MultiSelect::new(labels(&["bug", "Create new..."])).with_action_item_last();
        list.add_item("bug");
        list.add_item("bug");
        assert_eq!(list.checked_items(), ["bug"]);
    }
}
