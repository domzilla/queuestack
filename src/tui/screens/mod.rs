//! # Screens
//!
//! TUI screens for interactive workflows.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod confirm;
mod fetch_schedule;
mod item_actions;
mod select;
mod wizard;

use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

pub use confirm::confirm;
pub use item_actions::{select_item_with_actions, ItemAction};
pub use select::{select_from_list, select_from_list_filtered, select_from_list_with_header};
pub use wizard::{NewItemWizard, WizardOutput};

/// Prompt at the top of a screen.
fn prompt_box(prompt: &str, color: Color) -> Paragraph<'_> {
    Paragraph::new(prompt).block(bordered(color))
}

/// Help text that all selection screens have in common.
fn select_help() -> Paragraph<'static> {
    let key = Style::default().fg(Color::Cyan);
    Paragraph::new(Line::from(vec![
        Span::styled("Enter", key),
        Span::raw(" Select  "),
        Span::styled("Esc", key),
        Span::raw(" Cancel"),
    ]))
}

fn bordered(color: Color) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(color))
}
