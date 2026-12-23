//! # Popup
//!
//! Frame of centered modal popups.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Clear, Widget},
};

/// Renders the frame of a popup in the center of the area, with a dimmed background.
///
/// Returns the area inside the border.
pub fn render_popup(
    area: Rect,
    buf: &mut Buffer,
    (width, height): (u16, u16),
    title: &str,
    color: Color,
) -> Rect {
    buf.set_style(
        area,
        Style::default()
            .fg(Color::DarkGray)
            .add_modifier(Modifier::DIM),
    );

    let popup_area = centered_rect(width, height, area);
    Clear.render(popup_area, buf);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(color))
        .title(format!(" {title} "));
    let inner = block.inner(popup_area);
    block.render(popup_area, buf);
    inner
}

/// Calculate a centered rectangle within the given area.
fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    Rect::new(x, y, width.min(area.width), height.min(area.height))
}
