//! # Select
//!
//! Generic selection screen.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::collections::HashSet;

use anyhow::Result;
use ratatui::{
    layout::{Constraint, Layout},
    style::Color,
    Frame,
};

use super::{bordered, prompt_box, select_help};
use crate::tui::{
    event::TuiEvent,
    run,
    widgets::{list_header, SelectAction, SelectList},
    AppResult, TuiApp,
};

/// Selection screen application.
struct SelectScreen {
    list: SelectList,
    prompt: String,
    header: Option<String>,
}

impl SelectScreen {
    fn new(prompt: impl Into<String>, items: Vec<String>) -> Self {
        let list = SelectList::new(items).with_title("Select");
        Self {
            list,
            prompt: prompt.into(),
            header: None,
        }
    }

    fn with_header(mut self, header: impl Into<String>) -> Self {
        self.header = Some(header.into());
        self
    }

    fn with_disabled(mut self, disabled: HashSet<usize>) -> Self {
        self.list = self.list.with_disabled(disabled);
        self
    }
}

impl TuiApp for SelectScreen {
    type Output = usize;

    fn handle_event(&mut self, event: &TuiEvent) -> Option<AppResult<Self::Output>> {
        match event {
            TuiEvent::Key(key) => match self.list.handle_key(*key) {
                SelectAction::Confirm => self.list.selected_index().map(AppResult::Done),
                SelectAction::Cancel => Some(AppResult::Cancelled),
                SelectAction::None => None,
            },
            _ => None,
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let [prompt_area, header_area, list_area, help_area] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(self.header.is_some().into()),
            Constraint::Min(5),
            Constraint::Length(3),
        ])
        .areas(frame.area());

        frame.render_widget(prompt_box(&self.prompt, Color::Cyan), prompt_area);
        if let Some(header) = &self.header {
            frame.render_widget(list_header(header), header_area);
        }
        self.list.render(list_area, frame.buffer_mut(), true);
        frame.render_widget(select_help().block(bordered(Color::DarkGray)), help_area);
    }
}

fn to_strings<T: ToString>(options: &[T]) -> Vec<String> {
    options.iter().map(ToString::to_string).collect()
}

/// Select from a list of options.
///
/// Returns `Some(index)` if an item was selected, `None` if cancelled.
pub fn select_from_list<T: ToString>(prompt: &str, options: &[T]) -> Result<Option<usize>> {
    run(SelectScreen::new(prompt, to_strings(options)))
}

/// Select from a list of options with a header row.
///
/// The header is displayed above the list items to label columns.
/// Returns `Some(index)` if an item was selected, `None` if cancelled.
pub fn select_from_list_with_header<T: ToString>(
    prompt: &str,
    header: &str,
    options: &[T],
) -> Result<Option<usize>> {
    run(SelectScreen::new(prompt, to_strings(options)).with_header(header))
}

/// Select from a list with some items disabled (visible but not selectable).
///
/// `selectable_indices` contains the indices that CAN be selected.
/// Items not in this list are shown dimmed and cannot be navigated to.
/// Returns `Some(index)` if an item was selected, `None` if cancelled.
pub fn select_from_list_filtered<T: ToString>(
    prompt: &str,
    options: &[T],
    selectable_indices: &[usize],
) -> Result<Option<usize>> {
    let disabled = (0..options.len())
        .filter(|i| !selectable_indices.contains(i))
        .collect();
    run(SelectScreen::new(prompt, to_strings(options)).with_disabled(disabled))
}
