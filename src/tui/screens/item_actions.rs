//! # Item Actions
//!
//! Interactive list of items with a popup menu for quick actions like View, Edit, Close/Reopen,
//! and Delete. Also supports filtering by search query, labels, and category. While it's open, the
//! items are updated from disk and from the remote.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{path::PathBuf, time::Instant};

use anyhow::{Error, Result};
use ratatui::{
    crossterm::event::KeyCode,
    layout::{Constraint, Layout},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use super::{bordered, fetch_schedule::FetchSchedule, prompt_box, select_help};
use crate::{
    config::Config,
    constants::{FETCH_TIMEOUT, NO_ITEMS_MESSAGE},
    item::{matches_filter, FilterCriteria, Status},
    storage::{
        self,
        remote::{BackgroundFetch, ListedItem, Origin},
        Vocabulary,
    },
    tui::{
        event::TuiEvent,
        run,
        widgets::{
            list_header, ActionMenu, ActionMenuResult, FilterOverlay, FilterOverlayResult,
            MenuItem, SelectAction, SelectList,
        },
        AppResult, TuiApp,
    },
    ui::{ItemColumns, StatusColumn},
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

/// Which actions the popup menu offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    Open,
    Archived,
    /// The file is a copy that must not be changed
    Remote,
}

/// An item in the list.
struct Entry {
    listed: ListedItem,
    category: Option<String>,
    row: String,
}

impl Entry {
    fn target(&self) -> Target {
        let ListedItem { item, origin } = &self.listed;
        Target {
            id: item.id().to_string(),
            path: item.path.clone().unwrap_or_default(),
            menu_kind: match (origin, item.status()) {
                (Origin::Remote, _) => MenuKind::Remote,
                (_, Status::Open) => MenuKind::Open,
                _ => MenuKind::Archived,
            },
        }
    }
}

/// Refers to an item, also after the entries were replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    id: String,
    path: PathBuf,
    menu_kind: MenuKind,
}

impl Target {
    /// Finds the entry that is still the same item with the same actions.
    ///
    /// The ID isn't enough for local files, as it can be in several of them. The path of a remote
    /// item changes with every commit, so its ID has to do if it's unique.
    fn find<'a>(&self, entries: &'a [Entry]) -> Option<&'a Entry> {
        if let Some(entry) = entries.iter().find(|entry| entry.target() == *self) {
            return Some(entry);
        }
        if self.menu_kind != MenuKind::Remote {
            return None;
        }

        let mut same_id = entries.iter().filter(|entry| {
            let current = entry.target();
            current.menu_kind == MenuKind::Remote && current.id == self.id
        });
        same_id.next().filter(|_| same_id.next().is_none())
    }
}

/// Screen state.
enum ScreenState {
    /// Browsing the item list.
    Browsing,
    /// Showing the action popup for an item.
    ShowingPopup {
        target: Target,
        menu: ActionMenu<MenuAction>,
    },
    /// Showing the filter overlay.
    ShowingFilter { overlay: Box<FilterOverlay> },
}

/// Item selection screen with action popup and filter support.
struct ItemActionScreen<'a, F> {
    config: &'a Config,
    /// Loads the items, and the error if the remote ones are missing
    load: F,
    entries: Vec<Entry>,
    columns: ItemColumns,
    /// Indices into `entries` that match the current filter
    filtered_indices: Vec<usize>,
    criteria: FilterCriteria,
    /// Available options for the filter overlay
    vocabulary: Vocabulary,
    /// The filtered entries
    list: SelectList,
    prompt: String,
    state: ScreenState,
    fetches: FetchSchedule<'a>,
    /// Message shown until the user refreshes or opens a popup, or a fetch succeeds
    notice: Option<String>,
}

impl<'a, F: Fn() -> (Vec<ListedItem>, Option<Error>)> ItemActionScreen<'a, F> {
    fn new(
        prompt: &str,
        items: Vec<ListedItem>,
        config: &'a Config,
        load: F,
        start_fetch: impl Fn() -> Option<BackgroundFetch> + 'a,
    ) -> Self {
        let mut screen = Self {
            config,
            load,
            entries: Vec::new(),
            columns: ItemColumns::new(&items, StatusColumn::Shown),
            filtered_indices: Vec::new(),
            criteria: FilterCriteria::default(),
            vocabulary: Vocabulary::default(),
            list: SelectList::new(Vec::<String>::new()),
            prompt: prompt.to_string(),
            state: ScreenState::Browsing,
            fetches: FetchSchedule::new(Instant::now(), start_fetch),
            notice: None,
        };
        screen.set_items(items);
        screen
    }

    /// Replace the items, keeping the selection and the filter.
    fn set_items(&mut self, items: Vec<ListedItem>) {
        let old_index = self.list.selected_index().unwrap_or_default();
        let old_target = self.selected_entry().map(Entry::target);

        self.vocabulary = Vocabulary::new(self.config, &items);
        self.columns = ItemColumns::new(&items, StatusColumn::Shown);
        self.entries = items
            .into_iter()
            .map(|listed| {
                let category = storage::item_category(self.config, &listed.item);
                let row = self.columns.row(&listed, category.as_deref());
                Entry {
                    listed,
                    category,
                    row,
                }
            })
            .collect();
        let rows = self.filter_entries();

        let position = |is_match: &dyn Fn(&Target, &Target) -> bool| {
            let old = old_target.as_ref()?;
            self.filtered_indices
                .iter()
                .position(|&i| is_match(&self.entries[i].target(), old))
        };
        let selected = position(&|new, old| new.id == old.id && new.path == old.path)
            .or_else(|| position(&|new, old| new.id == old.id))
            .or_else(|| Some(old_index.min(rows.len().checked_sub(1)?)));
        self.list.set_items(rows, selected);
    }

    /// Update `filtered_indices` and return the rows of these entries.
    fn filter_entries(&mut self) -> Vec<String> {
        self.filtered_indices = (0..self.entries.len())
            .filter(|&i| {
                let Entry {
                    listed, category, ..
                } = &self.entries[i];
                matches_filter(&listed.item, &self.criteria, category.as_deref())
            })
            .collect();

        self.filtered_indices
            .iter()
            .map(|&i| self.entries[i].row.clone())
            .collect()
    }

    /// Change the filter and go back to the top of the list.
    fn set_criteria(&mut self, criteria: FilterCriteria) {
        self.criteria = criteria;
        self.list = SelectList::new(self.filter_entries());
    }

    fn selected_entry(&self) -> Option<&Entry> {
        let index = *self.filtered_indices.get(self.list.selected_index()?)?;
        self.entries.get(index)
    }

    /// Load the items again, without fetching. Returns `false` if the remote ones are missing.
    fn reload(&mut self) -> bool {
        let (items, error) = (self.load)();
        self.set_items(items);
        let is_complete = error.is_none();
        if let Some(error) = error {
            self.notice = Some(format!("Failed to load remote items: {error:#}"));
        }
        is_complete
    }

    /// Load the items again and fetch in the background, unless a fetch is running.
    fn refresh(&mut self, is_manual: bool) {
        if is_manual {
            self.notice = None;
        }
        self.reload();
        self.fetches.request(Instant::now(), is_manual);
    }

    /// Pick up the result of a fetch, or start the next one if it's time.
    fn handle_tick(&mut self) {
        if let Some((result, is_manual)) = self.fetches.take_result() {
            self.finish_fetch(result, is_manual);
        } else if self.fetches.is_due(Instant::now()) {
            self.refresh(false);
        }
    }

    fn finish_fetch(&mut self, result: Result<()>, is_manual: bool) {
        match result {
            Ok(()) => {
                self.notice = None;
                self.reload();
            }
            Err(error) if is_manual => self.notice = Some(format!("Fetch failed: {error:#}")),
            // Without a network, this would come up every minute
            Err(_) => {}
        }
    }

    /// Build the popup menu for an item.
    fn build_menu(kind: MenuKind) -> ActionMenu<MenuAction> {
        let mut items = vec![MenuItem::action(
            "View...",
            "open in editor",
            MenuAction::Item(ItemAction::View),
        )];
        if kind == MenuKind::Open {
            items.push(MenuItem::action(
                "Edit...",
                "modify via wizard",
                MenuAction::Item(ItemAction::Edit),
            ));
        }

        if kind != MenuKind::Remote {
            items.push(MenuItem::separator());
            items.push(if kind == MenuKind::Open {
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
        }

        items.push(MenuItem::separator());
        items.push(MenuItem::action("Cancel", "ESC", MenuAction::Cancel));

        let title = match kind {
            MenuKind::Open => "Actions",
            MenuKind::Archived => "Actions (Archived)",
            MenuKind::Remote => "Actions (Remote)",
        };
        ActionMenu::new(title, items)
    }

    /// Open the popup for the currently selected item.
    fn open_popup(&mut self) {
        if let Some(target) = self.selected_entry().map(Entry::target) {
            self.notice = None;
            self.state = ScreenState::ShowingPopup {
                menu: Self::build_menu(target.menu_kind),
                target,
            };
        }
    }

    /// Complete with an action, unless the item was changed while the popup was open.
    fn complete(
        &mut self,
        action: fn(PathBuf) -> ItemAction,
        target: &Target,
    ) -> Option<AppResult<ItemAction>> {
        let is_complete = self.reload();
        if let Some(entry) = target.find(&self.entries) {
            return Some(AppResult::Done(action(entry.target().path)));
        }
        // Otherwise, the notice already tells why the item is missing
        if is_complete || target.menu_kind != MenuKind::Remote {
            self.notice = Some(format!(
                "Item {} was moved or deleted in the meantime.",
                target.id
            ));
        }
        None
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
                self.set_criteria(FilterCriteria::default());
                None
            }
            KeyCode::Char('r') => {
                self.refresh(true);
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
        let area = frame.area();
        let notice = self.notice.as_deref().unwrap_or_default();
        let [prompt_area, header_area, list_area, notice_area, help_area] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(notice_height(notice, area.width)),
            Constraint::Length(3),
        ])
        .areas(area);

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
        if self.fetches.is_fetching() {
            let fetching = Paragraph::new("Fetching… ").right_aligned();
            let inner = bordered(prompt_color).inner(prompt_area);
            frame.render_widget(fetching.style(Color::DarkGray), inner);
        }
        frame.render_widget(list_header(&self.columns.header()), header_area);

        if self.filtered_indices.is_empty() {
            let message = if filter_active {
                "No matching items."
            } else {
                NO_ITEMS_MESSAGE
            };
            let empty = Paragraph::new(message)
                .style(Style::default().fg(Color::DarkGray))
                .block(bordered(Color::Reset));
            frame.render_widget(empty, list_area);
        } else {
            self.list.render(list_area, frame.buffer_mut(), true);
        }

        let notice = Paragraph::new(notice)
            .wrap(Wrap { trim: true })
            .style(Color::Red);
        frame.render_widget(notice, notice_area);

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
            Span::raw(" Filter  "),
            Span::styled("r", key),
            Span::raw(" Refresh"),
        ]);
        frame.render_widget(Paragraph::new(filter_help).right_aligned(), help_inner);
    }
}

/// Returns the rows a notice needs. Messages of git can have several lines.
fn notice_height(notice: &str, width: u16) -> u16 {
    const MAX_ROWS: u16 = 5;

    let rows: usize = notice
        .lines()
        .map(|line| line.width().div_ceil(width.max(1).into()).max(1))
        .sum();
    u16::try_from(rows).map_or(MAX_ROWS, |rows| rows.min(MAX_ROWS))
}

impl<F: Fn() -> (Vec<ListedItem>, Option<Error>)> TuiApp for ItemActionScreen<'_, F> {
    type Output = ItemAction;

    fn handle_event(&mut self, event: &TuiEvent) -> Option<AppResult<Self::Output>> {
        match (&mut self.state, event) {
            (_, TuiEvent::Tick) => {
                self.handle_tick();
                None
            }
            (ScreenState::Browsing, _) => self.handle_browsing(event),
            (ScreenState::ShowingPopup { target, menu }, TuiEvent::Key(key)) => {
                match menu.handle_key(*key)? {
                    ActionMenuResult::Selected(MenuAction::Item(action)) => {
                        let target = target.clone();
                        self.state = ScreenState::Browsing;
                        self.complete(action, &target)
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
                    self.set_criteria(criteria);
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
/// `load` is called to update the items. It returns them, and the error if the remote ones are
/// missing. Returns the selected action, or `Ok(None)` if cancelled.
pub fn select_item_with_actions(
    prompt: &str,
    items: Vec<ListedItem>,
    config: &Config,
    load: impl Fn() -> (Vec<ListedItem>, Option<Error>),
) -> Result<Option<ItemAction>> {
    let start_fetch = || BackgroundFetch::start(config, FETCH_TIMEOUT);
    run(ItemActionScreen::new(
        prompt,
        items,
        config,
        load,
        start_fetch,
    ))
}

#[cfg(test)]
mod tests {
    use std::{
        cell::{Cell, RefCell},
        fs,
        sync::mpsc::{self, Sender},
    };

    use anyhow::anyhow;
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
    use tempfile::{tempdir, TempDir};

    use super::*;
    use crate::{
        config::set_home_override,
        constants::{GLOBAL_CONFIG_DIR, GLOBAL_CONFIG_FILENAME},
        item::{Frontmatter, Item},
        timestamp::Timestamp,
    };

    /// Items that a screen loads, which can be changed while it's open
    struct Project {
        /// Deleted at the end
        _dir: TempDir,
        config: Config,
        items: RefCell<Vec<ListedItem>>,
        /// Why the remote items can't be loaded
        error: Cell<Option<&'static str>>,
        /// To end the fetches that were started
        fetches: RefCell<Vec<Sender<Result<()>>>>,
    }

    impl Project {
        fn new(items: Vec<ListedItem>) -> Self {
            let dir = tempdir().unwrap();
            let config_dir = dir.path().join(GLOBAL_CONFIG_DIR);
            fs::create_dir_all(&config_dir).unwrap();
            fs::write(config_dir.join(GLOBAL_CONFIG_FILENAME), "").unwrap();
            set_home_override(Some(dir.path().to_path_buf()));
            let config = Config::for_init();
            set_home_override(None);

            let stack_dir = "queuestack".to_string();
            let config = config
                .unwrap()
                .with_stack(dir.path().to_path_buf(), stack_dir);
            Self {
                _dir: dir,
                config,
                items: RefCell::new(items),
                error: Cell::new(None),
                fetches: RefCell::default(),
            }
        }

        fn screen(
            &self,
        ) -> ItemActionScreen<'_, impl Fn() -> (Vec<ListedItem>, Option<Error>) + '_> {
            let items = self.items.borrow().clone();
            let load = || {
                let error = self.error.get().map(Error::msg);
                (self.items.borrow().clone(), error)
            };
            let start_fetch = || {
                let (sender, receiver) = mpsc::channel();
                self.fetches.borrow_mut().push(sender);
                Some(BackgroundFetch(receiver))
            };
            ItemActionScreen::new("", items, &self.config, load, start_fetch)
        }
    }

    fn listed(id: &str, path: &str, origin: Origin, label: &str) -> ListedItem {
        let mut item = Item::new(Frontmatter {
            id: id.to_string(),
            title: "Title".to_string(),
            author: "Test".to_string(),
            created_at: Timestamp::now(),
            status: Status::Open,
            labels: vec![label.to_string()],
            attachments: vec![],
            extra: String::new(),
        });
        item.path = Some(PathBuf::from(path));
        ListedItem { item, origin }
    }

    fn local(id: &str, label: &str) -> ListedItem {
        listed(id, &format!("{id}.md"), Origin::Local, label)
    }

    fn press(screen: &mut impl TuiApp<Output = ItemAction>, code: KeyCode) -> Option<ItemAction> {
        let event = TuiEvent::Key(KeyEvent::new(code, KeyModifiers::NONE));
        match screen.handle_event(&event) {
            Some(AppResult::Done(action)) => Some(action),
            _ => None,
        }
    }

    /// Returns what the popup of an item offers, except for cancelling
    fn offered_actions(item: ListedItem) -> Vec<ItemAction> {
        let project = Project::new(vec![item]);
        let mut actions = Vec::new();
        for index in 0.. {
            let mut screen = project.screen();
            press(&mut screen, KeyCode::Enter);
            for _ in 0..index {
                press(&mut screen, KeyCode::Down);
            }
            let Some(action) = press(&mut screen, KeyCode::Enter) else {
                break;
            };
            actions.push(action);
        }
        actions
    }

    #[test]
    fn test_popup_actions() {
        let path = || PathBuf::from("a.md");
        let all = [
            ItemAction::View(path()),
            ItemAction::Edit(path()),
            ItemAction::Close(path()),
            ItemAction::Delete(path()),
        ];
        for origin in [Origin::Local, Origin::ClosedOnRemote] {
            assert_eq!(offered_actions(listed("a", "a.md", origin, "bug")), all);
        }

        let mut archived = local("a", "bug");
        archived.item.set_status(Status::Closed);
        assert_eq!(
            offered_actions(archived),
            [
                ItemAction::View(path()),
                ItemAction::Reopen(path()),
                ItemAction::Delete(path())
            ]
        );

        for status in [Status::Open, Status::Closed] {
            let mut remote = listed("a", "a.md", Origin::Remote, "bug");
            remote.item.set_status(status);
            assert_eq!(offered_actions(remote), [ItemAction::View(path())]);
        }
    }

    #[test]
    fn test_update_keeps_selection_and_filter() {
        let project = Project::new(vec![local("b", "bug"), local("c", "ui"), local("d", "bug")]);
        let mut screen = project.screen();
        screen.set_criteria(FilterCriteria {
            labels: vec!["bug".to_string()],
            ..FilterCriteria::default()
        });
        press(&mut screen, KeyCode::Down);
        let selected_id = |screen: &ItemActionScreen<'_, _>| {
            let entry = screen.selected_entry();
            entry.map(|entry| entry.listed.item.id().to_string())
        };
        assert_eq!(selected_id(&screen).as_deref(), Some("d"));

        let remote = listed("a", "mirror/a.md", Origin::Remote, "bug");
        project.items.borrow_mut().insert(0, remote);
        project.items.borrow_mut().push(local("e", "new"));
        screen.reload();
        assert_eq!(selected_id(&screen).as_deref(), Some("d"));
        assert_eq!(screen.filtered_indices, [0, 1, 3]);
        assert_eq!(screen.vocabulary.labels, ["bug", "new", "ui"]);

        // The selection stays in place if the item is gone
        project.items.borrow_mut().remove(3);
        screen.reload();
        assert_eq!(selected_id(&screen).as_deref(), Some("b"));

        project.items.borrow_mut().clear();
        screen.reload();
        assert_eq!(selected_id(&screen), None);

        project.items.borrow_mut().push(local("f", "bug"));
        screen.reload();
        assert_eq!(selected_id(&screen).as_deref(), Some("f"));
    }

    #[test]
    fn test_popup_action_after_update() {
        let action_after = |item: ListedItem, updated: Vec<ListedItem>| {
            let project = Project::new(vec![item]);
            let mut screen = project.screen();
            press(&mut screen, KeyCode::Enter);
            project.items.replace(updated);
            screen.reload();
            press(&mut screen, KeyCode::Enter)
        };
        let remote = |path| listed("b", path, Origin::Remote, "bug");

        let action = action_after(local("b", "bug"), vec![local("a", "bug"), local("b", "ui")]);
        assert_eq!(action, Some(ItemAction::View(PathBuf::from("b.md"))));
        // The mirror of another commit
        let action = action_after(remote("1/b.md"), vec![remote("2/b.md")]);
        assert_eq!(action, Some(ItemAction::View(PathBuf::from("2/b.md"))));

        assert_eq!(
            action_after(local("b", "bug"), vec![local("a", "bug")]),
            None
        );
        // Another file with the same ID
        let copy = listed("b", "copy.md", Origin::Local, "bug");
        assert_eq!(action_after(local("b", "bug"), vec![copy]), None);
        let mut closed = local("b", "bug");
        closed.item.set_status(Status::Closed);
        assert_eq!(action_after(local("b", "bug"), vec![closed]), None);
    }

    #[test]
    fn test_popup_action_with_ambiguous_remote_id() {
        let remote = |path| listed("a", path, Origin::Remote, "bug");
        let project = Project::new(vec![remote("1/x.md"), remote("1/y.md")]);
        let open_second = || {
            let mut screen = project.screen();
            press(&mut screen, KeyCode::Down);
            press(&mut screen, KeyCode::Enter);
            screen
        };

        let action = press(&mut open_second(), KeyCode::Enter);
        assert_eq!(action, Some(ItemAction::View(PathBuf::from("1/y.md"))));

        let mut screen = open_second();
        project
            .items
            .replace(vec![remote("2/x.md"), remote("2/y.md")]);
        assert_eq!(press(&mut screen, KeyCode::Enter), None);
    }

    #[test]
    fn test_popup_action_if_remote_items_cannot_be_loaded() {
        let notice_after = |item: ListedItem| {
            let project = Project::new(vec![item]);
            let mut screen = project.screen();
            press(&mut screen, KeyCode::Enter);
            project.items.borrow_mut().clear();
            project.error.set(Some("broken repo"));
            assert_eq!(press(&mut screen, KeyCode::Enter), None);
            screen.notice.unwrap()
        };

        let remote = listed("a", "a.md", Origin::Remote, "bug");
        assert!(notice_after(remote).contains("broken repo"));
        // Local items are complete nevertheless
        assert!(!notice_after(local("a", "bug")).contains("broken repo"));
    }

    #[test]
    fn test_clear_filter() {
        let project = Project::new(vec![local("a", "bug"), local("b", "ui")]);
        let mut screen = project.screen();
        screen.set_criteria(FilterCriteria {
            labels: vec!["bug".to_string()],
            ..FilterCriteria::default()
        });
        assert_eq!(screen.filtered_indices, [0]);

        press(&mut screen, KeyCode::Char('c'));
        assert_eq!(screen.filtered_indices, [0, 1]);
        assert_eq!(screen.criteria, FilterCriteria::default());
    }

    #[test]
    fn test_updates_the_items_while_open() {
        let project = Project::new(vec![local("a", "bug")]);
        let mut screen = project.screen();
        screen.handle_event(&TuiEvent::Tick);
        press(&mut screen, KeyCode::Char('r'));
        assert_eq!(project.fetches.borrow().len(), 1);

        let remote = listed("b", "mirror/b.md", Origin::Remote, "bug");
        project.items.borrow_mut().push(remote);
        screen.handle_event(&TuiEvent::Tick);
        assert_eq!(screen.entries.len(), 1);
        project.fetches.borrow()[0].send(Ok(())).unwrap();
        screen.handle_event(&TuiEvent::Tick);
        assert_eq!(screen.entries.len(), 2);

        // The next automatic one is only due after the interval
        screen.handle_event(&TuiEvent::Tick);
        assert_eq!(project.fetches.borrow().len(), 1);
        press(&mut screen, KeyCode::Char('r'));
        assert_eq!(project.fetches.borrow().len(), 2);
    }

    #[test]
    fn test_only_manual_fetch_shows_error() {
        let project = Project::new(vec![local("a", "bug")]);
        let mut screen = project.screen();
        screen.finish_fetch(Err(anyhow!("offline")), false);
        assert_eq!(screen.notice, None);
        screen.finish_fetch(Err(anyhow!("offline")), true);
        assert!(screen.notice.is_some());
        screen.finish_fetch(Ok(()), false);
        assert_eq!(screen.notice, None);
    }
}
