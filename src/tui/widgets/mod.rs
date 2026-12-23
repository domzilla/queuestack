//! # Widgets
//!
//! TUI widgets for interactive components.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod action_menu;
mod filter_overlay;
mod multi_select;
mod popup;
mod select_list;
mod text_input;

use ratatui::style::{Color, Modifier, Style};

pub use action_menu::{ActionMenu, ActionMenuResult, MenuItem};
pub use filter_overlay::{FilterOverlay, FilterOverlayResult};
pub use multi_select::MultiSelect;
pub use popup::render_popup;
pub use select_list::{list_header, SelectAction, SelectList};
pub use text_input::TextInput;

/// Border style of a widget, highlighted if it has the focus.
pub(super) fn border_style(focused: bool) -> Style {
    Style::default().fg(if focused {
        Color::Cyan
    } else {
        Color::DarkGray
    })
}

/// Style of a list row, highlighted if the cursor is on it. Everything is muted without focus.
fn row_style(focused: bool, has_cursor: bool) -> Style {
    match (focused, has_cursor) {
        (false, _) => Style::default().fg(Color::DarkGray),
        (true, false) => Style::default(),
        (true, true) => Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    }
}

/// Title of a list's border, with padding.
fn padded_title(title: &str) -> String {
    if title.is_empty() {
        String::new()
    } else {
        format!(" {title} ")
    }
}
