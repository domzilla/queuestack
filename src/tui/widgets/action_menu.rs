//! # Action Menu
//!
//! Centered modal popup menu widget.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use ratatui::{
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use super::render_popup;

/// Result of an action menu interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionMenuResult<A> {
    /// User selected an option
    Selected(A),
    /// User cancelled (Esc)
    Cancelled,
}

/// A menu item entry.
#[derive(Debug, Clone)]
pub enum MenuItem<A> {
    /// A selectable action with label, description, and optional color.
    Action {
        /// Name of the action
        label: String,
        /// Shown on the right side
        description: String,
        /// Color of the label
        color: Option<Color>,
        /// What to return if the item is selected
        action: A,
    },
    /// A visual separator line.
    Separator,
}

impl<A: Copy> MenuItem<A> {
    /// Create a new action item.
    pub fn action(label: impl Into<String>, description: impl Into<String>, action: A) -> Self {
        Self::Action {
            label: label.into(),
            description: description.into(),
            color: None,
            action,
        }
    }

    /// Create an action item with a custom color.
    pub fn action_colored(
        label: impl Into<String>,
        description: impl Into<String>,
        color: Color,
        action: A,
    ) -> Self {
        Self::Action {
            label: label.into(),
            description: description.into(),
            color: Some(color),
            action,
        }
    }

    /// Create a separator.
    pub const fn separator() -> Self {
        Self::Separator
    }

    /// Check if this item is selectable.
    const fn is_selectable(&self) -> bool {
        matches!(self, Self::Action { .. })
    }

    /// Get the display width of this item.
    fn width(&self) -> usize {
        match self {
            Self::Action {
                label, description, ..
            } => {
                if description.is_empty() {
                    label.width()
                } else {
                    label.width() + 3 + description.width() // "label - description"
                }
            }
            Self::Separator => 3, // "───"
        }
    }
}

/// A centered modal popup menu.
///
/// Renders as an overlay with a dimmed background and a bordered
/// menu box in the center of the screen.
#[derive(Debug)]
pub struct ActionMenu<A> {
    items: Vec<MenuItem<A>>,
    /// Index into `selectable_indices`
    selected: usize,
    /// Indices of selectable items
    selectable_indices: Vec<usize>,
    title: String,
}

impl<A: Copy> ActionMenu<A> {
    /// Create a new action menu with the given items.
    pub fn new(title: impl Into<String>, items: Vec<MenuItem<A>>) -> Self {
        let selectable_indices: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.is_selectable())
            .map(|(i, _)| i)
            .collect();

        Self {
            items,
            selected: 0,
            selectable_indices,
            title: title.into(),
        }
    }

    /// Get the action of the currently selected item.
    pub fn selected_action(&self) -> Option<A> {
        match self.items[*self.selectable_indices.get(self.selected)?] {
            MenuItem::Action { action, .. } => Some(action),
            MenuItem::Separator => None,
        }
    }

    /// Move selection up (wraps around).
    pub const fn select_previous(&mut self) {
        if self.selectable_indices.is_empty() {
            return;
        }
        let len = self.selectable_indices.len();
        self.selected = (self.selected + len - 1) % len;
    }

    /// Move selection down (wraps around).
    pub const fn select_next(&mut self) {
        if self.selectable_indices.is_empty() {
            return;
        }
        let len = self.selectable_indices.len();
        self.selected = (self.selected + 1) % len;
    }

    /// Handle a key event, returning a result if the interaction is complete.
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<ActionMenuResult<A>> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.select_previous();
                None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.select_next();
                None
            }
            KeyCode::Enter => self.selected_action().map(ActionMenuResult::Selected),
            KeyCode::Esc => Some(ActionMenuResult::Cancelled),
            _ => None,
        }
    }

    /// Calculate the popup dimensions based on content.
    #[allow(clippy::cast_possible_truncation)]
    fn popup_size(&self) -> (u16, u16) {
        // Width: max item width + borders + padding + prefix
        let max_item_width = self.items.iter().map(MenuItem::width).max().unwrap_or(10);
        let title_width = self.title.width() + 4; // " title " with padding
        let content_width = max_item_width + 4; // "> " prefix + padding
        let width = content_width.max(title_width) as u16 + 2; // +2 for borders

        // Height: items + borders
        let height = self.items.len() as u16 + 2; // +2 for borders

        (width.max(24), height.max(4)) // Minimum size
    }

    /// Render the popup as a centered modal overlay.
    #[allow(clippy::cast_possible_truncation)]
    pub fn render(&mut self, area: Rect, buf: &mut Buffer) {
        let size = self.popup_size();
        let inner = render_popup(area, buf, size, &self.title, Color::Cyan);

        let selected_item_idx = self.selectable_indices.get(self.selected).copied();

        for (i, item) in self.items.iter().enumerate() {
            let y = inner.y + i as u16;
            if y >= inner.y + inner.height {
                break;
            }

            match item {
                MenuItem::Action {
                    label,
                    description,
                    color,
                    ..
                } => {
                    let is_selected = selected_item_idx == Some(i);

                    let (prefix, label_style) = if is_selected {
                        let style = Style::default().fg(color.unwrap_or(Color::Cyan));
                        ("> ", style.add_modifier(Modifier::BOLD))
                    } else {
                        (
                            "  ",
                            color.map_or_else(Style::default, |c| Style::default().fg(c)),
                        )
                    };
                    let desc_style = Style::default().fg(Color::DarkGray);

                    let prefix_width = prefix.width();
                    let label_width = label.width();
                    let desc_width = description.width();

                    let mut spans = vec![
                        Span::styled(prefix, label_style),
                        Span::styled(label, label_style),
                    ];

                    if !description.is_empty() {
                        let used = prefix_width + label_width + desc_width;
                        let padding = (inner.width as usize).saturating_sub(used);
                        spans.push(Span::raw(" ".repeat(padding)));
                        spans.push(Span::styled(description, desc_style));
                    }

                    let line = Line::from(spans);
                    buf.set_line(inner.x, y, &line, inner.width);
                }
                MenuItem::Separator => {
                    let sep = "─".repeat(inner.width as usize);
                    let line = Line::from(Span::styled(sep, Style::default().fg(Color::DarkGray)));
                    buf.set_line(inner.x, y, &line, inner.width);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyModifiers;

    use super::*;

    fn key_event(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::empty())
    }

    fn test_items() -> Vec<MenuItem<usize>> {
        vec![
            MenuItem::action("A", "desc a", 0),
            MenuItem::action("B", "desc b", 1),
            MenuItem::action("C", "desc c", 2),
        ]
    }

    #[test]
    fn test_navigation_down() {
        let mut menu = ActionMenu::new("Test", test_items());
        assert_eq!(menu.selected_action(), Some(0));

        menu.handle_key(key_event(KeyCode::Down));
        assert_eq!(menu.selected_action(), Some(1));

        menu.handle_key(key_event(KeyCode::Down));
        assert_eq!(menu.selected_action(), Some(2));

        // Wrap around
        menu.handle_key(key_event(KeyCode::Down));
        assert_eq!(menu.selected_action(), Some(0));
    }

    #[test]
    fn test_navigation_up() {
        let mut menu = ActionMenu::new("Test", test_items());

        // Wrap around from first item
        menu.handle_key(key_event(KeyCode::Up));
        assert_eq!(menu.selected_action(), Some(2));

        menu.handle_key(key_event(KeyCode::Up));
        assert_eq!(menu.selected_action(), Some(1));
    }

    #[test]
    fn test_separator_skipped() {
        let items = vec![
            MenuItem::action("A", "", 0),
            MenuItem::separator(),
            MenuItem::action("B", "", 1),
        ];
        let mut menu = ActionMenu::new("Test", items);

        assert_eq!(menu.selected_action(), Some(0));
        menu.handle_key(key_event(KeyCode::Down));
        // Should skip separator and go to B
        assert_eq!(menu.selected_action(), Some(1));
    }

    #[test]
    fn test_confirm() {
        let mut menu = ActionMenu::new("Test", test_items());
        menu.handle_key(key_event(KeyCode::Down));

        let result = menu.handle_key(key_event(KeyCode::Enter));
        assert_eq!(result, Some(ActionMenuResult::Selected(1)));
    }

    #[test]
    fn test_cancel() {
        let menu_items = vec![MenuItem::action("A", "", 0)];
        let mut menu = ActionMenu::new("Test", menu_items);
        let result = menu.handle_key(key_event(KeyCode::Esc));
        assert_eq!(result, Some(ActionMenuResult::Cancelled));
    }
}
