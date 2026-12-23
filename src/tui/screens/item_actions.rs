//! # Item Actions
//!
//! Interactive list of items with a popup menu for quick actions like View, Edit, Close/Reopen,
//! and Delete. Also supports filtering by search query, labels, and category.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::path::PathBuf;

use anyhow::Result;
use crossterm::event::KeyCode;
use ratatui::{
    layout::{Constraint, Layout},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use super::{bordered, prompt_box, select_help};
use crate::{
    config::Config,
    item::{matches_filter, FilterCriteria, Item, Status},
    storage::{self, Vocabulary},
    tui::{
        event::TuiEvent,
        run,
        widgets::{
            list_header, ActionMenu, ActionMenuResult, FilterOverlay, FilterOverlayResult,
            MenuItem, SelectAction, SelectList,
        },
        AppResult, TuiApp,
    },
    ui::{item_header, item_row},
};

/// Actions that can be performed on an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemAction {
    /// Open item in editor
    View(PathBuf),
    /// Edit item via wizard
    Edit(PathBuf),
    /// Close an open item
    Close(PathBuf),
    /// Reopen a closed item
    Reopen(PathBuf),
    /// Delete item (move to trash)
    Delete(PathBuf),
}

/// Choices in the popup menu.
#[derive(Debug, Clone, Copy)]
enum MenuAction {
    /// Creates the action for the path of the item
    Item(fn(PathBuf) -> ItemAction),
    Cancel,
}

/// An item in the list.
struct Entry {
    item: Item,
    category: Option<String>,
    row: String,
}

/// Screen state.
enum ScreenState {
    /// Browsing the item list.
    Browsing,
    /// Showing the action popup for an item.
    ShowingPopup {
        path: PathBuf,
        menu: ActionMenu<MenuAction>,
    },
    /// Showing the filter overlay.
    ShowingFilter { overlay: Box<FilterOverlay> },
}

/// Item selection screen with action popup and filter support.
struct ItemActionScreen {
    entries: Vec<Entry>,
    /// Indices into `entries` that match the current filter
    filtered_indices: Vec<usize>,
    criteria: FilterCriteria,
    /// Available options for the filter overlay
    vocabulary: Vocabulary,
    /// The filtered entries
    list: SelectList,
    prompt: String,
    state: ScreenState,
}

impl ItemActionScreen {
    fn new(prompt: &str, items: Vec<Item>, config: &Config, vocabulary: Vocabulary) -> Self {
        let entries = items
            .into_iter()
            .map(|item| {
                let category = storage::item_category(config, &item);
                let row = item_row(&item, category.as_deref(), true);
                Entry {
                    item,
                    category,
                    row,
                }
            })
            .collect();

        let mut screen = Self {
            entries,
            filtered_indices: Vec::new(),
            criteria: FilterCriteria::default(),
            vocabulary,
            list: SelectList::new(Vec::<String>::new()),
            prompt: prompt.to_string(),
            state: ScreenState::Browsing,
        };
        screen.apply_filter();
        screen
    }

    /// Update `filtered_indices` and rebuild the list.
    fn apply_filter(&mut self) {
        self.filtered_indices = (0..self.entries.len())
            .filter(|&i| {
                let Entry { item, category, .. } = &self.entries[i];
                matches_filter(item, &self.criteria, category.as_deref())
            })
            .collect();

        let rows = self
            .filtered_indices
            .iter()
            .map(|&i| self.entries[i].row.clone())
            .collect();
        self.list = SelectList::new(rows);
    }

    /// Build popup menu items based on item status.
    fn build_menu(status: Status) -> ActionMenu<MenuAction> {
        let is_open = status == Status::Open;

        let mut items = vec![MenuItem::action(
            "View...",
            "open in editor",
            MenuAction::Item(ItemAction::View),
        )];
        if is_open {
            items.push(MenuItem::action(
                "Edit...",
                "modify via wizard",
                MenuAction::Item(ItemAction::Edit),
            ));
        }

        items.push(MenuItem::separator());
        items.push(if is_open {
            MenuItem::action_colored(
                "Close",
                "archive item",
                Color::Yellow,
                MenuAction::Item(ItemAction::Close),
            )
        } else {
            MenuItem::action_colored(
                "Reopen",
                "restore to active",
                Color::Green,
                MenuAction::Item(ItemAction::Reopen),
            )
        });
        items.push(MenuItem::action_colored(
            "Delete",
            "move to trash",
            Color::Red,
            MenuAction::Item(ItemAction::Delete),
        ));

        items.push(MenuItem::separator());
        items.push(MenuItem::action("Cancel", "ESC", MenuAction::Cancel));

        let title = if is_open {
            "Actions"
        } else {
            "Actions (Archived)"
        };
        ActionMenu::new(title, items)
    }

    /// Open the popup for the currently selected item.
    fn open_popup(&mut self) {
        let selected = self.list.selected_index();
        if let Some(&index) = selected.and_then(|i| self.filtered_indices.get(i)) {
            let item = &self.entries[index].item;
            self.state = ScreenState::ShowingPopup {
                path: item.path.clone().unwrap_or_default(),
                menu: Self::build_menu(item.status()),
            };
        }
    }

    /// Handle events while browsing the list.
    fn handle_browsing(&mut self, event: &TuiEvent) -> Option<AppResult<ItemAction>> {
        let TuiEvent::Key(key) = event else {
            return None;
        };

        match key.code {
            KeyCode::Char('f') => {
                let overlay = FilterOverlay::new(self.vocabulary.clone(), &self.criteria);
                self.state = ScreenState::ShowingFilter {
                    overlay: Box::new(overlay),
                };
                None
            }
            KeyCode::Char('c') if !self.criteria.is_empty() => {
                self.criteria = FilterCriteria::default();
                self.apply_filter();
                None
            }
            _ => match self.list.handle_key(*key) {
                SelectAction::Confirm => {
                    self.open_popup();
                    None
                }
                SelectAction::Cancel => Some(AppResult::Cancelled),
                SelectAction::None => None,
            },
        }
    }

    fn render_list(&mut self, frame: &mut Frame) {
        let [prompt_area, header_area, list_area, help_area] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(3),
        ])
        .areas(frame.area());

        let filter_active = !self.criteria.is_empty();
        let (prompt, prompt_color) = if filter_active {
            let count = self.filtered_indices.len();
            let total = self.entries.len();
            (
                format!("{} ({count} of {total} items)", self.prompt),
                Color::Yellow,
            )
        } else {
            (self.prompt.clone(), Color::Cyan)
        };
        frame.render_widget(prompt_box(&prompt, prompt_color), prompt_area);
        frame.render_widget(list_header(&item_header(true)), header_area);

        if self.filtered_indices.is_empty() {
            let empty = Paragraph::new("No matching items.")
                .style(Style::default().fg(Color::DarkGray))
                .block(bordered(Color::Reset));
            frame.render_widget(empty, list_area);
        } else {
            self.list.render(list_area, frame.buffer_mut(), true);
        }

        let help_block = bordered(Color::DarkGray);
        let help_inner = help_block.inner(help_area);
        frame.render_widget(help_block, help_area);
        frame.render_widget(select_help(), help_inner);

        let key = Style::default().fg(Color::Cyan);
        let (clear_key, clear_text) = if filter_active {
            (key, Style::default())
        } else {
            let disabled = Style::default().fg(Color::DarkGray);
            (disabled, disabled)
        };
        let filter_help = Line::from(vec![
            Span::styled("c", clear_key),
            Span::styled(" Clear  ", clear_text),
            Span::styled("f", key),
            Span::raw(" Filter"),
        ]);
        frame.render_widget(Paragraph::new(filter_help).right_aligned(), help_inner);
    }
}

impl TuiApp for ItemActionScreen {
    type Output = ItemAction;

    fn handle_event(&mut self, event: &TuiEvent) -> Option<AppResult<Self::Output>> {
        match (&mut self.state, event) {
            (ScreenState::Browsing, _) => self.handle_browsing(event),
            (ScreenState::ShowingPopup { path, menu }, TuiEvent::Key(key)) => {
                match menu.handle_key(*key)? {
                    ActionMenuResult::Selected(MenuAction::Item(action)) => {
                        Some(AppResult::Done(action(std::mem::take(path))))
                    }
                    ActionMenuResult::Selected(MenuAction::Cancel)
                    | ActionMenuResult::Cancelled => {
                        self.state = ScreenState::Browsing;
                        None
                    }
                }
            }
            (ScreenState::ShowingFilter { overlay }, TuiEvent::Paste(content)) => {
                overlay.insert_search_text(content);
                None
            }
            (ScreenState::ShowingFilter { overlay }, TuiEvent::Key(key)) => {
                if let FilterOverlayResult::Applied(criteria) = overlay.handle_key(*key)? {
                    self.criteria = criteria;
                    self.apply_filter();
                }
                self.state = ScreenState::Browsing;
                None
            }
            _ => None,
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        self.render_list(frame);

        match &mut self.state {
            ScreenState::Browsing => {}
            ScreenState::ShowingPopup { menu, .. } => {
                menu.render(frame.area(), frame.buffer_mut());
            }
            ScreenState::ShowingFilter { overlay } => {
                overlay.render(frame.area(), frame.buffer_mut());
            }
        }
    }
}

/// Run the item selection screen with action popup and filter support.
///
/// Returns the selected action, or `Ok(None)` if cancelled.
pub fn select_item_with_actions(
    prompt: &str,
    items: Vec<Item>,
    config: &Config,
    vocabulary: Vocabulary,
) -> Result<Option<ItemAction>> {
    run(ItemActionScreen::new(prompt, items, config, vocabulary))
}
