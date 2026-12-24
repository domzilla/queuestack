//! # Filter Overlay
//!
//! Filter overlay widget for interactive list filtering.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use ratatui::{
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent},
    layout::{Constraint, Layout, Margin, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, Widget},
};
use unicode_width::UnicodeWidthStr;

use super::{render_popup, MultiSelect, SelectList, TextInput};
use crate::{item::FilterCriteria, storage::Vocabulary};

/// The first row in the list of categories
const ALL_CATEGORIES: &str = "(all)";

/// Result of filter overlay interaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterOverlayResult {
    /// User applied the filter
    Applied(FilterCriteria),
    /// User cancelled (keeps previous filter)
    Cancelled,
}

/// Which section of the filter overlay has focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum FilterFocus {
    #[default]
    Search,
    Labels,
    Category,
}

impl FilterFocus {
    const fn next(self) -> Self {
        match self {
            Self::Search => Self::Labels,
            Self::Labels => Self::Category,
            Self::Category => Self::Search,
        }
    }

    const fn prev(self) -> Self {
        match self {
            Self::Search => Self::Category,
            Self::Labels => Self::Search,
            Self::Category => Self::Labels,
        }
    }
}

/// Filter overlay widget combining search, labels, and category filters.
#[derive(Debug)]
pub struct FilterOverlay {
    search_input: TextInput,
    labels_select: MultiSelect,
    category_select: SelectList,
    focus: FilterFocus,
    vocabulary: Vocabulary,
}

impl FilterOverlay {
    /// Create a new filter overlay with available options.
    ///
    /// Those selected in the criteria are added if they don't exist anymore.
    pub fn new(mut vocabulary: Vocabulary, criteria: &FilterCriteria) -> Self {
        if let Some(category) = &criteria.category {
            if !vocabulary.categories.contains(category) {
                vocabulary.categories.push(category.clone());
            }
        }

        let categories = std::iter::once(ALL_CATEGORIES.to_string())
            .chain(vocabulary.categories.iter().cloned())
            .collect();
        let mut category_select = SelectList::new(categories);
        category_select.select(
            vocabulary
                .categories
                .iter()
                .position(|c| Some(c) == criteria.category.as_ref())
                .map_or(0, |i| i + 1),
        );

        Self {
            search_input: TextInput::new("Search").with_initial(&criteria.search),
            labels_select: MultiSelect::new(vocabulary.labels.clone())
                .with_title("Labels")
                .with_checked(&criteria.labels),
            category_select,
            focus: FilterFocus::Search,
            vocabulary,
        }
    }

    /// Get the current filter criteria from the overlay.
    fn criteria(&self) -> FilterCriteria {
        FilterCriteria {
            search: self.search_input.content().to_string(),
            labels: self
                .labels_select
                .checked_items()
                .into_iter()
                .map(String::from)
                .collect(),
            category: self.selected_category().cloned(),
            author: None,
        }
    }

    fn selected_category(&self) -> Option<&String> {
        let index = self.category_select.selected_index()?.checked_sub(1)?;
        self.vocabulary.categories.get(index)
    }

    /// Insert text into the search input (for paste support).
    pub fn insert_search_text(&mut self, text: &str) {
        self.search_input.insert_text(text);
    }

    /// Handle a key event.
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<FilterOverlayResult> {
        match key.code {
            KeyCode::Tab => {
                self.focus = self.focus.next();
                None
            }
            KeyCode::BackTab => {
                self.focus = self.focus.prev();
                None
            }
            KeyCode::Enter => Some(FilterOverlayResult::Applied(self.criteria())),
            KeyCode::Esc => Some(FilterOverlayResult::Cancelled),
            _ => {
                match self.focus {
                    FilterFocus::Search => self.search_input.handle_key(key),
                    FilterFocus::Labels => self.labels_select.handle_key(key),
                    FilterFocus::Category => {
                        self.category_select.handle_key(key);
                    }
                }
                None
            }
        }
    }

    /// Calculate the overlay dimensions.
    #[allow(clippy::cast_possible_truncation)]
    fn overlay_size(&self) -> (u16, u16) {
        const MIN_WIDTH: usize = 50;
        const MAX_WIDTH: usize = 100;
        const MAX_LIST_ROWS: usize = 8;
        // Cursor (2), checkbox (4), borders (2) and padding (4) of a list
        const LIST_DECORATION: usize = 12;
        // Search (3), borders of the lists (2), help (1) and borders of the overlay (2)
        const OTHER_ROWS: usize = 8;

        let list_width = |items: &[String]| {
            let width = items.iter().map(|item| item.width()).max();
            width.unwrap_or_default() + LIST_DECORATION
        };
        let Vocabulary { labels, categories } = &self.vocabulary;

        // Both lists are half as wide as the overlay
        let width = 2 * list_width(labels).max(list_width(categories)) + 2;
        let list_rows = labels.len().max(categories.len() + 1).min(MAX_LIST_ROWS);

        (
            width.clamp(MIN_WIDTH, MAX_WIDTH) as u16,
            (list_rows + OTHER_ROWS) as u16,
        )
    }

    /// Render the overlay.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer) {
        let inner = render_popup(area, buf, self.overlay_size(), "Filter", Color::Cyan);

        let chunks = Layout::vertical([
            Constraint::Length(3), // Search input
            Constraint::Min(3),    // Labels and categories
            Constraint::Length(1), // Help text
        ])
        .split(inner);

        self.search_input
            .render(chunks[0], buf, self.focus == FilterFocus::Search);

        let list_chunks =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(chunks[1]);

        self.render_labels(list_chunks[0], buf);

        let category = self.selected_category().map_or(ALL_CATEGORIES, |c| c);
        self.category_select
            .set_title(format!("Category: {category}"));
        self.category_select
            .render(list_chunks[1], buf, self.focus == FilterFocus::Category);

        render_help(chunks[2], buf);
    }

    fn render_labels(&mut self, area: Rect, buf: &mut Buffer) {
        let focused = self.focus == FilterFocus::Labels;
        self.labels_select.render(area, buf, focused);

        if self.vocabulary.labels.is_empty() {
            Paragraph::new("(no labels)")
                .style(Style::default().fg(Color::DarkGray))
                .render(area.inner(Margin::new(1, 1)), buf);
        }
    }
}

fn render_help(area: Rect, buf: &mut Buffer) {
    let key = Style::default().fg(Color::Cyan);

    Paragraph::new(Line::from(vec![
        Span::styled("Enter", key),
        Span::raw(" Apply  "),
        Span::styled("Esc", key),
        Span::raw(" Cancel"),
    ]))
    .render(area, buf);

    Paragraph::new(Line::from(vec![
        Span::styled("Tab", key),
        Span::raw(" Switch  "),
        Span::styled("Space", key),
        Span::raw(" Toggle"),
    ]))
    .right_aligned()
    .render(area, buf);
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyModifiers;

    use super::*;

    fn press(overlay: &mut FilterOverlay, code: KeyCode) -> Option<FilterOverlayResult> {
        overlay.handle_key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn sample_vocabulary(count: usize) -> Vocabulary {
        Vocabulary {
            labels: (0..count).map(|i| format!("label-{i}")).collect(),
            categories: (0..count).map(|i| format!("category-{i}")).collect(),
        }
    }

    #[test]
    fn test_applies_the_selection_and_restores_it() {
        let mut overlay = FilterOverlay::new(sample_vocabulary(3), &FilterCriteria::default());
        press(&mut overlay, KeyCode::Char('x'));
        press(&mut overlay, KeyCode::Tab);
        press(&mut overlay, KeyCode::Down);
        press(&mut overlay, KeyCode::Char(' '));
        press(&mut overlay, KeyCode::Tab);
        press(&mut overlay, KeyCode::Down);
        press(&mut overlay, KeyCode::Down);

        let criteria = FilterCriteria {
            search: "x".to_string(),
            labels: vec!["label-1".to_string()],
            category: Some("category-1".to_string()),
            author: None,
        };
        let applied = Some(FilterOverlayResult::Applied(criteria.clone()));
        assert_eq!(press(&mut overlay, KeyCode::Enter), applied);

        // Also if there are no such items anymore
        for vocabulary in [sample_vocabulary(3), Vocabulary::default()] {
            let mut overlay = FilterOverlay::new(vocabulary, &criteria);
            assert_eq!(press(&mut overlay, KeyCode::Enter), applied);
        }
    }

    #[test]
    fn test_backward_navigation() {
        let mut overlay = FilterOverlay::new(sample_vocabulary(3), &FilterCriteria::default());
        press(&mut overlay, KeyCode::BackTab);
        press(&mut overlay, KeyCode::Down);
        press(&mut overlay, KeyCode::BackTab);
        press(&mut overlay, KeyCode::Char(' '));
        press(&mut overlay, KeyCode::BackTab);
        press(&mut overlay, KeyCode::Char('x'));

        let criteria = FilterCriteria {
            search: "x".to_string(),
            labels: vec!["label-0".to_string()],
            category: Some("category-0".to_string()),
            author: None,
        };
        assert_eq!(
            press(&mut overlay, KeyCode::Enter),
            Some(FilterOverlayResult::Applied(criteria))
        );
    }

    #[test]
    fn test_lists_scroll_to_the_cursor() {
        let area = Rect::new(0, 0, 100, 40);
        let mut overlay = FilterOverlay::new(sample_vocabulary(30), &FilterCriteria::default());
        press(&mut overlay, KeyCode::Tab);
        for _ in 0..20 {
            press(&mut overlay, KeyCode::Down);
        }

        let mut buf = Buffer::empty(area);
        overlay.render(area, &mut buf);
        let text: String = buf.content().iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains("> [ ] label-20"));
    }

    #[test]
    fn test_renders_in_a_tiny_terminal() {
        for height in 0..12 {
            let area = Rect::new(0, 0, 10, height);
            let mut overlay = FilterOverlay::new(sample_vocabulary(3), &FilterCriteria::default());
            overlay.render(area, &mut Buffer::empty(area));
        }
    }
}
