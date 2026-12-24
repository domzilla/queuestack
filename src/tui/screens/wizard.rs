//! # Wizard
//!
//! Two-panel wizard for creating and editing items with Tab navigation.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::{
    item::normalize_identifier,
    storage::Vocabulary,
    tui::{
        event::TuiEvent,
        is_ctrl,
        widgets::{border_style, MultiSelect, SelectList, TextInput},
        AppResult, TuiApp,
    },
};

/// First row in the list of categories
const NO_CATEGORY: &str = "(none)";

/// Last row in the lists of categories and labels
const CREATE_NEW: &str = "Create new...";

/// Wizard panels for breadcrumb display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WizardPanel {
    Meta,
    Attachments,
}

impl WizardPanel {
    const fn name(self) -> &'static str {
        match self {
            Self::Meta => "Meta",
            Self::Attachments => "Attachments",
        }
    }
}

/// Currently focused widget for Tab navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusedWidget {
    Title,
    Category,
    Labels,
    Attachments,
}

impl FocusedWidget {
    /// Cycle to next widget (Tab).
    const fn next(self) -> Self {
        match self {
            Self::Title => Self::Category,
            Self::Category => Self::Labels,
            Self::Labels => Self::Attachments,
            Self::Attachments => Self::Title,
        }
    }

    /// Cycle to previous widget (Shift+Tab).
    const fn prev(self) -> Self {
        match self {
            Self::Title => Self::Attachments,
            Self::Category => Self::Title,
            Self::Labels => Self::Category,
            Self::Attachments => Self::Labels,
        }
    }

    /// Get the panel this widget belongs to.
    const fn panel(self) -> WizardPanel {
        match self {
            Self::Title | Self::Category | Self::Labels => WizardPanel::Meta,
            Self::Attachments => WizardPanel::Attachments,
        }
    }
}

/// Output from the wizard.
#[derive(Debug, Clone)]
pub struct WizardOutput {
    pub title: String,
    pub attachments: Vec<String>,
    pub category: Option<String>,
    pub labels: Vec<String>,
    /// If true, skip opening the editor after creating the item.
    pub skip_editor: bool,
}

/// New item wizard application.
#[derive(Debug)]
pub struct NewItemWizard {
    focused: FocusedWidget,
    title_input: TextInput,
    attachments: Vec<String>,
    attachment_input: TextInput,
    category: Option<String>,
    existing_categories: Vec<String>,
    category_list: SelectList,
    /// Input for the name of a new category while it's shown
    category_input: Option<TextInput>,
    labels_list: MultiSelect,
    /// Input for a new label while it's shown
    label_input: Option<TextInput>,
    /// The ID of the item if an existing one is edited
    editing_id: Option<String>,
}

impl NewItemWizard {
    /// Create a new wizard with existing categories and labels.
    pub fn new(vocabulary: Vocabulary) -> Self {
        let Vocabulary {
            mut labels,
            categories,
        } = vocabulary;
        labels.push(CREATE_NEW.to_string());

        let category_rows = std::iter::once(NO_CATEGORY)
            .chain(categories.iter().map(String::as_str))
            .chain([CREATE_NEW])
            .collect();

        Self {
            focused: FocusedWidget::Title,
            title_input: TextInput::new("Title"),
            attachments: Vec::new(),
            attachment_input: Self::new_attachment_input(),
            category: None,
            category_list: SelectList::new(category_rows),
            existing_categories: categories,
            category_input: None,
            labels_list: MultiSelect::new(labels).with_action_item_last(),
            label_input: None,
            editing_id: None,
        }
    }

    fn new_attachment_input() -> TextInput {
        TextInput::new("Add attachments (Space or Newline separated)")
    }

    /// Pre-populate the title field.
    #[must_use]
    pub fn with_title(mut self, title: &str) -> Self {
        self.title_input = self.title_input.with_initial(title);
        self
    }

    /// Pre-populate the attachments list.
    #[must_use]
    pub fn with_attachments(mut self, attachments: Vec<String>) -> Self {
        self.attachments = attachments;
        self
    }

    /// Pre-populate the category and select it in the list.
    #[must_use]
    pub fn with_category(mut self, category: Option<String>) -> Self {
        let position = self
            .existing_categories
            .iter()
            .position(|existing| Some(existing) == category.as_ref());
        self.category_list.select(position.map_or(0, |i| i + 1));
        self.category = category;
        self
    }

    /// Pre-select labels, including those no item uses yet.
    #[must_use]
    pub fn with_labels(mut self, labels: &[String]) -> Self {
        self.labels_list = self.labels_list.with_checked(labels);
        self
    }

    /// Edit the item with the given ID instead of creating a new one.
    #[must_use]
    pub fn for_editing(mut self, id: &str) -> Self {
        self.editing_id = Some(id.to_string());
        self
    }

    /// Check if saving is allowed (title must not be empty).
    fn can_save(&self) -> bool {
        !self.title_input.content().trim().is_empty()
    }

    /// Check if we're in any input mode (category or label creation).
    const fn is_input_mode(&self) -> bool {
        self.category_input.is_some() || self.label_input.is_some()
    }

    fn complete(&self, skip_editor: bool) -> WizardOutput {
        // Including the ones that were typed, but not confirmed
        let mut attachments = self.attachments.clone();
        attachments.extend(parse_shell_escaped_paths(self.attachment_input.content()));

        WizardOutput {
            title: self.title_input.content().trim().to_string(),
            attachments,
            category: self.category.clone(),
            labels: self
                .labels_list
                .checked_items()
                .into_iter()
                .map(String::from)
                .collect(),
            skip_editor,
        }
    }

    /// Handle keys that work the same in all widgets, except in input mode.
    fn handle_key(&mut self, key: KeyEvent) -> Option<AppResult<WizardOutput>> {
        match key.code {
            KeyCode::Tab => self.focused = self.focused.next(),
            KeyCode::BackTab => self.focused = self.focused.prev(),
            KeyCode::Esc => return Some(AppResult::Cancelled),
            _ if is_ctrl(key, 's') => {
                let skip_editor = key.modifiers.contains(KeyModifiers::ALT);
                return self
                    .can_save()
                    .then(|| AppResult::Done(self.complete(skip_editor)));
            }
            _ => match self.focused {
                FocusedWidget::Title => self.title_input.handle_key(key),
                FocusedWidget::Attachments => self.handle_attachments_key(key),
                FocusedWidget::Category => self.handle_category_key(key),
                FocusedWidget::Labels => self.handle_labels_key(key),
            },
        }
        None
    }

    fn handle_attachments_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => {
                self.attachments
                    .extend(parse_shell_escaped_paths(self.attachment_input.content()));
                self.attachment_input = Self::new_attachment_input();
            }
            KeyCode::Backspace if self.attachment_input.is_empty() => {
                self.attachments.pop();
            }
            _ => self.attachment_input.handle_key(key),
        }
    }

    fn handle_category_key(&mut self, key: KeyEvent) {
        if key.code != KeyCode::Enter {
            self.category_list.handle_key(key);
            return;
        }

        match self.category_list.selected_index() {
            None | Some(0) => self.category = None,
            Some(row) => match self.existing_categories.get(row - 1) {
                Some(category) => self.category = Some(category.clone()),
                None => self.category_input = Some(TextInput::new("New category name")),
            },
        }
    }

    fn handle_labels_key(&mut self, key: KeyEvent) {
        if key.code != KeyCode::Enter {
            self.labels_list.handle_key(key);
        } else if self.labels_list.is_on_action_item() {
            self.label_input = Some(TextInput::new("New label"));
        } else {
            self.labels_list.toggle_current();
        }
    }

    /// Handle keys while the name of a new category or label is entered.
    fn handle_input_mode_key(&mut self, key: KeyEvent) {
        let Some(input) = self.category_input.as_mut().or(self.label_input.as_mut()) else {
            return;
        };

        match key.code {
            KeyCode::Enter => {
                let name = normalize_identifier(input.content().trim());
                if !name.is_empty() {
                    if self.category_input.is_some() {
                        self.category = Some(name);
                    } else {
                        self.labels_list.add_item(&name);
                    }
                }
                self.category_input = None;
                self.label_input = None;
            }
            KeyCode::Esc => {
                self.category_input = None;
                self.label_input = None;
            }
            _ => input.handle_key(key),
        }
    }
}

impl TuiApp for NewItemWizard {
    type Output = WizardOutput;

    fn handle_event(&mut self, event: &TuiEvent) -> Option<AppResult<Self::Output>> {
        match event {
            TuiEvent::Paste(content) => {
                match self.focused {
                    FocusedWidget::Title => self.title_input.insert_text(content),
                    FocusedWidget::Attachments => {
                        self.attachments.extend(parse_shell_escaped_paths(content));
                    }
                    FocusedWidget::Category | FocusedWidget::Labels => {
                        let inputs = [&mut self.category_input, &mut self.label_input];
                        for input in inputs.into_iter().flatten() {
                            input.insert_text(content);
                        }
                    }
                }
                None
            }
            TuiEvent::Key(key) if self.is_input_mode() => {
                self.handle_input_mode_key(*key);
                None
            }
            TuiEvent::Key(key) => self.handle_key(*key),
            _ => None,
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();

        let chunks = Layout::vertical([
            Constraint::Length(3), // Header
            Constraint::Min(10),   // Content (one panel at a time)
            Constraint::Length(3), // Help
        ])
        .split(area);

        self.render_header(frame, chunks[0]);

        match self.focused.panel() {
            WizardPanel::Meta => self.render_meta_panel(frame, chunks[1]),
            WizardPanel::Attachments => self.render_attachments_panel(frame, chunks[1]),
        }

        self.render_help(frame, chunks[2]);
    }
}

impl NewItemWizard {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let current_panel = self.focused.panel();

        let panels = [WizardPanel::Meta, WizardPanel::Attachments];
        let indicators: Vec<Span> = panels
            .iter()
            .enumerate()
            .flat_map(|(i, panel)| {
                let style = if *panel == current_panel {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::DarkGray)
                };
                let sep = if i < panels.len() - 1 { " > " } else { "" };
                vec![Span::styled(panel.name(), style), Span::raw(sep)]
            })
            .collect();

        let mode = self
            .editing_id
            .as_ref()
            .map_or_else(|| "New Item".to_string(), |id| format!("Edit {id}"));
        let header = Paragraph::new(Line::from(indicators)).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan))
                .title(format!(" {mode} ")),
        );

        frame.render_widget(header, area);
    }

    fn render_meta_panel(&mut self, frame: &mut Frame, area: Rect) {
        // Meta panel layout:
        // - Title input (full width, 3 rows)
        // - Category (left 50%) | Labels (right 50%)
        let chunks = Layout::vertical([
            Constraint::Length(3), // Title input
            Constraint::Min(4),    // Category/Labels split
        ])
        .split(area);

        let title_focused = self.focused == FocusedWidget::Title;
        self.render_title_widget(frame, chunks[0], title_focused);

        let split_chunks =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(chunks[1]);

        let category_focused = self.focused == FocusedWidget::Category;
        self.render_category_widget(frame, split_chunks[0], category_focused);

        let labels_focused = self.focused == FocusedWidget::Labels;
        self.render_labels_widget(frame, split_chunks[1], labels_focused);
    }

    fn render_title_widget(&self, frame: &mut Frame, area: Rect, focused: bool) {
        let input = if self.title_input.content().trim().is_empty() {
            self.title_input.clone().with_warning("required")
        } else {
            self.title_input.clone()
        };
        input.render(area, frame.buffer_mut(), focused);
    }

    fn render_category_widget(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        let current = self.category.as_deref().unwrap_or(NO_CATEGORY);
        self.category_list.set_title(format!("Category: {current}"));

        let (list_area, input_area) = split_for_input(area, self.category_input.is_some());
        self.category_list.render(
            list_area,
            frame.buffer_mut(),
            focused && input_area.is_none(),
        );
        if let (Some(input), Some(area)) = (&self.category_input, input_area) {
            input.render(area, frame.buffer_mut(), true);
        }
    }

    fn render_labels_widget(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        let checked = self.labels_list.checked_items().join(", ");
        self.labels_list.set_title(if checked.is_empty() {
            "Labels: (none)".to_string()
        } else {
            format!("Labels: {checked}")
        });

        let (list_area, input_area) = split_for_input(area, self.label_input.is_some());
        self.labels_list.render(
            list_area,
            frame.buffer_mut(),
            focused && input_area.is_none(),
        );
        if let (Some(input), Some(area)) = (&self.label_input, input_area) {
            input.render(area, frame.buffer_mut(), true);
        }
    }

    fn render_attachments_panel(&self, frame: &mut Frame, area: Rect) {
        let focused = self.focused == FocusedWidget::Attachments;
        let text_style = if focused {
            Style::default()
        } else {
            Style::default().fg(Color::DarkGray)
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style(focused))
            .title(" Attachments ");

        let inner = block.inner(area);
        frame.render_widget(block, area);

        let chunks = Layout::vertical([
            Constraint::Min(2),    // List
            Constraint::Length(3), // Input
        ])
        .split(inner);

        let items: Vec<ListItem> = self
            .attachments
            .iter()
            .enumerate()
            .map(|(i, a)| ListItem::new(format!("{}. {}", i + 1, a)).style(text_style))
            .collect();

        // Scroll to the last one, which is the one that Backspace removes
        let mut state = ListState::default();
        state.select_last();
        frame.render_stateful_widget(List::new(items), chunks[0], &mut state);

        self.attachment_input
            .render(chunks[1], frame.buffer_mut(), focused);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        let key_on = Style::default().fg(Color::Cyan);
        let key_off = Style::default().fg(Color::DarkGray);
        let txt_on = Style::default();
        let txt_off = Style::default().fg(Color::DarkGray);

        let can_save = self.can_save();
        let is_input = self.is_input_mode();

        let context_spans: Vec<Span> = if is_input {
            vec![
                Span::styled("Enter", key_on),
                Span::styled(" Confirm  ", txt_on),
                Span::styled("Esc", key_on),
                Span::styled(" Cancel", txt_on),
            ]
        } else {
            match self.focused {
                FocusedWidget::Title => vec![],
                FocusedWidget::Category => vec![
                    Span::styled("Enter", key_on),
                    Span::styled(" Select", txt_on),
                ],
                FocusedWidget::Labels => vec![
                    Span::styled("Enter", key_on),
                    Span::styled(" Toggle", txt_on),
                ],
                FocusedWidget::Attachments => vec![
                    Span::styled("Enter", key_on),
                    Span::styled(" Add  ", txt_on),
                    Span::styled("Backspace", key_on),
                    Span::styled(" Remove", txt_on),
                ],
            }
        };

        let nav_spans: Vec<Span> = vec![
            Span::styled("Tab", if is_input { key_off } else { key_on }),
            Span::styled(" Next  ", if is_input { txt_off } else { txt_on }),
            Span::styled(
                "Ctrl+S",
                if can_save && !is_input {
                    key_on
                } else {
                    key_off
                },
            ),
            Span::styled(
                " Save  ",
                if can_save && !is_input {
                    txt_on
                } else {
                    txt_off
                },
            ),
            Span::styled("Esc", key_on),
            Span::styled(" Cancel", txt_on),
        ];

        let nav_width: usize = nav_spans.iter().map(|s| s.content.len()).sum();
        let context_width: usize = context_spans.iter().map(|s| s.content.len()).sum();
        let inner_width = area.width.saturating_sub(2) as usize;

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray));

        let needs_stacking = nav_width + context_width + 2 > inner_width;

        if needs_stacking && !context_spans.is_empty() {
            let lines = vec![Line::from(nav_spans), Line::from(context_spans)];
            let help = Paragraph::new(lines).block(block);
            frame.render_widget(help, area);
        } else {
            let mut spans = nav_spans;
            if !context_spans.is_empty() {
                let padding = inner_width.saturating_sub(nav_width + context_width);
                spans.push(Span::raw(" ".repeat(padding)));
                spans.extend(context_spans);
            }
            let help = Paragraph::new(Line::from(spans)).block(block);
            frame.render_widget(help, area);
        }
    }
}

/// Splits off an area at the bottom for the input of a new name, if there is one
fn split_for_input(area: Rect, has_input: bool) -> (Rect, Option<Rect>) {
    if !has_input {
        return (area, None);
    }
    let [list_area, input_area] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(3)]).areas(area);
    (list_area, Some(input_area))
}

/// Parse a string containing shell-escaped paths separated by unescaped spaces or newlines.
///
/// Paths can contain escaped spaces (e.g., `/path/to\ file.png`) and multiple
/// paths are separated by unescaped spaces or newlines (\n, \r, \r\n).
/// Returns individual paths with escape sequences removed.
fn parse_shell_escaped_paths(input: &str) -> Vec<String> {
    let mut paths = vec![String::new()];
    let mut chars = input.chars();

    while let Some(c) = chars.next() {
        match c {
            ' ' | '\n' | '\r' => paths.push(String::new()),
            _ => {
                // A backslash escapes the next character, unless it's the last one
                let literal = if c == '\\' { chars.next() } else { None };
                if let Some(path) = paths.last_mut() {
                    path.push(literal.unwrap_or(c));
                }
            }
        }
    }

    paths.retain(|path| !path.trim().is_empty());
    paths
}

#[cfg(test)]
mod tests {
    use ratatui::{backend::TestBackend, Terminal};

    use super::*;

    #[test]
    fn test_parse_shell_escaped_paths_single() {
        let input = "/path/to/file.png";
        let result = parse_shell_escaped_paths(input);
        assert_eq!(result, vec!["/path/to/file.png"]);
    }

    #[test]
    fn test_parse_shell_escaped_paths_with_escaped_spaces() {
        let input = r"/path/to\ file.png";
        let result = parse_shell_escaped_paths(input);
        assert_eq!(result, vec!["/path/to file.png"]);
    }

    #[test]
    fn test_parse_shell_escaped_paths_multiple() {
        let input = "/path/one.png /path/two.png";
        let result = parse_shell_escaped_paths(input);
        assert_eq!(result, vec!["/path/one.png", "/path/two.png"]);
    }

    #[test]
    fn test_parse_shell_escaped_paths_multiple_with_escaped_spaces() {
        let input = r"/Users/dom/Desktop/Screenshot\ 2026-01-11\ at\ 11.58.43.png /Users/dom/Desktop/Screenshot\ 2026-01-11\ at\ 11.58.52.png";
        let result = parse_shell_escaped_paths(input);
        assert_eq!(
            result,
            vec![
                "/Users/dom/Desktop/Screenshot 2026-01-11 at 11.58.43.png",
                "/Users/dom/Desktop/Screenshot 2026-01-11 at 11.58.52.png"
            ]
        );
    }

    #[test]
    fn test_parse_shell_escaped_paths_empty() {
        let input = "";
        let result = parse_shell_escaped_paths(input);
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_shell_escaped_paths_only_spaces() {
        let input = "   ";
        let result = parse_shell_escaped_paths(input);
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_shell_escaped_paths_newline_separated() {
        let input = "/path/one.png\n/path/two.png";
        let result = parse_shell_escaped_paths(input);
        assert_eq!(result, vec!["/path/one.png", "/path/two.png"]);
    }

    #[test]
    fn test_parse_shell_escaped_paths_crlf_separated() {
        let input = "/path/one.png\r\n/path/two.png";
        let result = parse_shell_escaped_paths(input);
        assert_eq!(result, vec!["/path/one.png", "/path/two.png"]);
    }

    #[test]
    fn test_parse_shell_escaped_paths_mixed_separators() {
        let input = "/path/one.png /path/two.png\n/path/three.png";
        let result = parse_shell_escaped_paths(input);
        assert_eq!(
            result,
            vec!["/path/one.png", "/path/two.png", "/path/three.png"]
        );
    }

    fn press(wizard: &mut NewItemWizard, code: KeyCode) -> Option<AppResult<WizardOutput>> {
        press_with(wizard, code, KeyModifiers::NONE)
    }

    fn press_with(
        wizard: &mut NewItemWizard,
        code: KeyCode,
        modifiers: KeyModifiers,
    ) -> Option<AppResult<WizardOutput>> {
        wizard.handle_event(&TuiEvent::Key(KeyEvent::new(code, modifiers)))
    }

    fn save(wizard: &mut NewItemWizard) -> WizardOutput {
        match press_with(wizard, KeyCode::Char('s'), KeyModifiers::CONTROL) {
            Some(AppResult::Done(output)) => output,
            other => panic!("expected output, got {other:?}"),
        }
    }

    fn sample_wizard() -> NewItemWizard {
        NewItemWizard::new(Vocabulary {
            labels: vec!["bug".to_string()],
            categories: vec!["bugs".to_string(), "By Hand".to_string()],
        })
        .with_title("Title")
    }

    #[test]
    fn test_prefilled_values_are_kept() {
        let mut wizard = sample_wizard()
            .with_category(Some("unused".to_string()))
            .with_labels(&["bug".to_string(), "from-template".to_string()]);

        let output = save(&mut wizard);
        assert_eq!(output.category.as_deref(), Some("unused"));
        assert_eq!(output.labels, ["bug", "from-template"]);
    }

    #[test]
    fn test_new_names_are_normalized() {
        let mut wizard = sample_wizard();
        press(&mut wizard, KeyCode::Tab);
        press(&mut wizard, KeyCode::Up);
        press(&mut wizard, KeyCode::Enter);
        wizard.handle_event(&TuiEvent::Paste("../My Bugs".to_string()));
        press(&mut wizard, KeyCode::Enter);

        press(&mut wizard, KeyCode::Tab);
        press(&mut wizard, KeyCode::Up);
        press(&mut wizard, KeyCode::Enter);
        wizard.handle_event(&TuiEvent::Paste("My Label".to_string()));
        press(&mut wizard, KeyCode::Enter);

        let output = save(&mut wizard);
        assert_eq!(output.category.as_deref(), Some("---my-bugs"));
        assert_eq!(output.labels, ["my-label"]);
    }

    #[test]
    fn test_existing_category_is_taken_as_is() {
        let mut wizard = sample_wizard();
        press(&mut wizard, KeyCode::Tab);
        press(&mut wizard, KeyCode::Down);
        press(&mut wizard, KeyCode::Down);
        press(&mut wizard, KeyCode::Enter);
        assert_eq!(save(&mut wizard).category.as_deref(), Some("By Hand"));

        press(&mut wizard, KeyCode::Down);
        press(&mut wizard, KeyCode::Down);
        press(&mut wizard, KeyCode::Enter);
        assert_eq!(save(&mut wizard).category, None);
    }

    #[test]
    fn test_unconfirmed_attachments_are_saved() {
        let mut wizard = sample_wizard().with_attachments(vec!["1-a.png".to_string()]);
        press(&mut wizard, KeyCode::BackTab);
        for c in "b.png".chars() {
            press(&mut wizard, KeyCode::Char(c));
        }
        assert_eq!(save(&mut wizard).attachments, ["1-a.png", "b.png"]);
    }

    #[test]
    fn test_last_attachment_is_visible() {
        let attachments = (1..=40).map(|i| format!("{i}-a.png")).collect();
        let mut wizard = sample_wizard().with_attachments(attachments);
        press(&mut wizard, KeyCode::BackTab);

        let mut terminal = Terminal::new(TestBackend::new(60, 24)).unwrap();
        terminal.draw(|frame| wizard.render(frame)).unwrap();
        let buffer = terminal.backend().buffer();
        let text: String = buffer.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("40-a.png"));
    }

    #[test]
    fn test_escape_leaves_input_mode_first() {
        let mut wizard = sample_wizard();
        press(&mut wizard, KeyCode::Tab);
        press(&mut wizard, KeyCode::Up);
        press(&mut wizard, KeyCode::Enter);
        assert!(press(&mut wizard, KeyCode::Esc).is_none());
        assert!(matches!(
            press(&mut wizard, KeyCode::Esc),
            Some(AppResult::Cancelled)
        ));
    }

    #[test]
    fn test_focused_widget_navigation() {
        assert_eq!(FocusedWidget::Title.next(), FocusedWidget::Category);
        assert_eq!(FocusedWidget::Category.next(), FocusedWidget::Labels);
        assert_eq!(FocusedWidget::Labels.next(), FocusedWidget::Attachments);
        assert_eq!(FocusedWidget::Attachments.next(), FocusedWidget::Title);

        assert_eq!(FocusedWidget::Title.prev(), FocusedWidget::Attachments);
        assert_eq!(FocusedWidget::Category.prev(), FocusedWidget::Title);
        assert_eq!(FocusedWidget::Labels.prev(), FocusedWidget::Category);
        assert_eq!(FocusedWidget::Attachments.prev(), FocusedWidget::Labels);
    }

    #[test]
    fn test_focused_widget_panel() {
        assert_eq!(FocusedWidget::Title.panel(), WizardPanel::Meta);
        assert_eq!(FocusedWidget::Category.panel(), WizardPanel::Meta);
        assert_eq!(FocusedWidget::Labels.panel(), WizardPanel::Meta);
        assert_eq!(FocusedWidget::Attachments.panel(), WizardPanel::Attachments);
    }
}
