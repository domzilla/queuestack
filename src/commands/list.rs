//! # List Command
//!
//! Lists queuestack items with filtering and sorting options.
//! Also supports listing labels, categories, attachments, and item metadata.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{cmp::Reverse, collections::HashMap, path::PathBuf};

use anyhow::Result;
use owo_colors::OwoColorize;

use super::{edit, execute_close, execute_reopen};
use crate::{
    config::Config,
    constants::{
        FETCH_TIMEOUT, NO_CATEGORIES_MESSAGE, NO_ITEMS_MESSAGE, NO_LABELS_MESSAGE, UNCATEGORIZED,
    },
    item::{matches_filter, FilterCriteria, Item},
    storage::{
        self,
        remote::{self, RemoteItems},
        ItemRef, LoadedItem, Vocabulary,
    },
    ui::{self, InteractiveArgs, ItemAction},
};

/// Sort order for listing
#[derive(Debug, Clone, Copy, Default, clap::ValueEnum)]
pub enum SortBy {
    #[default]
    Id,
    Date,
    Title,
}

/// Status filter for item listing
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    /// Show only open/active items (default)
    #[default]
    Open,
    /// Show only closed/archived items
    Closed,
}

/// Where the listed items come from
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    /// The project (default)
    #[default]
    Local,
    /// The upstream of the current branch, as far as its items differ from the local ones
    Remote {
        /// Fetch first instead of using the last fetched state
        fetch: bool,
    },
}

/// Special list modes
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListMode {
    /// Standard item listing (default)
    #[default]
    Items,
    /// List unique labels across all items
    Labels,
    /// List unique categories across all items
    Categories,
    /// List attachments for a specific item
    Attachments,
    /// Show metadata/frontmatter for a specific item
    Meta,
    /// List templates
    Templates,
}

/// Filter options for listing
#[derive(Debug, Default)]
pub struct ListOptions {
    pub mode: ListMode,
    pub status: StatusFilter,
    pub source: Source,
    pub labels: Vec<String>,
    pub author: Option<String>,
    pub category: Option<String>,
    pub sort: SortBy,
    pub interactive: InteractiveArgs,
    /// Item ID (required for --attachments and --meta modes)
    pub id: Option<String>,
    /// Item file path (alternative to id)
    pub file: Option<PathBuf>,
}

impl ListOptions {
    fn criteria(&self) -> FilterCriteria {
        FilterCriteria {
            labels: self.labels.clone(),
            author: self.author.clone(),
            category: self.category.clone(),
            ..FilterCriteria::default()
        }
    }
}

/// Loads the open or closed items that match the filter.
///
/// The closed items of the remote include those that are still open locally.
pub fn collect_items(
    config: &Config,
    source: Source,
    status: StatusFilter,
    criteria: &FilterCriteria,
) -> Result<Vec<Item>> {
    let mut items = match source {
        Source::Local => match status {
            StatusFilter::Open => storage::load_items(storage::walk_items(config)),
            StatusFilter::Closed => storage::load_items(storage::walk_archived(config)),
        },
        Source::Remote { fetch } => load_remote(config, fetch, |remote| match status {
            StatusFilter::Open => remote.open,
            StatusFilter::Closed => [remote.closed, remote.closed_on_remote].concat(),
        })?,
    };
    retain_matching(&mut items, config, criteria);
    Ok(items)
}

/// Loads some of the remote items, after fetching them if that's wanted.
fn load_remote(
    config: &Config,
    fetch: bool,
    select: impl FnOnce(RemoteItems) -> Vec<Item>,
) -> Result<Vec<Item>> {
    if fetch {
        remote::fetch(config, FETCH_TIMEOUT)?;
    }
    Ok(remote::load(config)?.map(select).unwrap_or_default())
}

fn retain_matching(items: &mut Vec<Item>, config: &Config, criteria: &FilterCriteria) {
    items.retain(|item| {
        let category = storage::item_category(config, item);
        matches_filter(item, criteria, category.as_deref())
    });
}

/// Sorts items in place by the given sort order.
pub fn sort_items(items: &mut [Item], sort: SortBy) {
    match sort {
        SortBy::Id => items.sort_by(|a, b| a.id().cmp(b.id())),
        SortBy::Date => items.sort_by_key(|item| Reverse(item.created_at())),
        SortBy::Title => items.sort_by_key(|item| item.title().to_lowercase()),
    }
}

/// Prints the paths of items, one per line.
///
/// Those of remote items are absolute, as the git directory can be outside of the project.
pub fn print_paths(items: &[Item], source: Source, config: &Config) -> Result<()> {
    match source {
        Source::Local => ui::print_paths(items, config),
        Source::Remote { .. } => {
            let paths = items.iter().filter_map(|item| item.path.as_ref());
            ui::print_lines(paths.map(|path| path.display()))
        }
    }
}

/// Executes the list command.
pub fn execute(options: ListOptions) -> Result<()> {
    let config = Config::load()?;

    match options.mode {
        ListMode::Items => execute_items(&options, &config),
        ListMode::Labels => execute_facet(&LABELS, options.interactive, &config),
        ListMode::Categories => execute_facet(&CATEGORIES, options.interactive, &config),
        ListMode::Attachments => execute_attachments(options, &config),
        ListMode::Meta => execute_meta(options, &config),
        ListMode::Templates => execute_templates(&options, &config),
    }
}

/// Lists items (default mode).
fn execute_items(options: &ListOptions, config: &Config) -> Result<()> {
    let mut items = collect_items(config, options.source, options.status, &options.criteria())?;
    if items.is_empty() {
        println!("{NO_ITEMS_MESSAGE}");
        return Ok(());
    }
    sort_items(&mut items, options.sort);

    if !options.interactive.should_run(config) {
        return print_paths(&items, options.source, config);
    }

    // The action menu would offer to change them
    if options.source != Source::Local {
        if let Some(selection) = ui::select_item("Select an item to open", &items, config, true)? {
            ui::open_item_in_editor(&items[selection], config)?;
        }
        return Ok(());
    }

    let vocabulary = Vocabulary::new(config, &items);
    if let Some(action) = ui::select_item_with_actions("Select an item", items, config, vocabulary)?
    {
        handle_item_action(action, config)?;
    }
    Ok(())
}

/// Handle an action selected from the item action popup.
fn handle_item_action(action: ItemAction, config: &Config) -> Result<()> {
    match action {
        ItemAction::View(path) => ui::open_item_in_editor(&Item::load(&path)?, config),
        ItemAction::Edit(path) => edit::execute(&path, config),
        ItemAction::Close(path) => execute_close(None, Some(path)),
        ItemAction::Reopen(path) => execute_reopen(None, Some(path)),
        ItemAction::Delete(path) => {
            let item = Item::load(&path)?;
            if ui::confirm(&format!("Delete '{}'?", item.title()))? == Some(true) {
                storage::delete_item(&path)?;
                println!(
                    "{} Deleted: {}",
                    "✓".green(),
                    config.relative_path(&path).display()
                );
            }
            Ok(())
        }
    }
}

/// A property of items whose values can be listed
struct Facet {
    /// The values of an item, with `None` for items without one that are listed nevertheless
    values: fn(&Item, &Config) -> Vec<Option<String>>,
    empty_message: &'static str,
    prompt: &'static str,
}

const LABELS: Facet = Facet {
    values: |item, _| item.labels().iter().cloned().map(Some).collect(),
    empty_message: NO_LABELS_MESSAGE,
    prompt: "Select a label to filter by",
};

const CATEGORIES: Facet = Facet {
    values: |item, config| vec![storage::item_category(config, item)],
    empty_message: NO_CATEGORIES_MESSAGE,
    prompt: "Select a category to filter by",
};

/// Lists all unique values of a facet across items, those with the most open items first.
fn execute_facet(facet: &Facet, interactive: InteractiveArgs, config: &Config) -> Result<()> {
    let open_items = storage::load_items(storage::walk_items(config));
    let closed_items = storage::load_items(storage::walk_archived(config));

    let mut open_counts: HashMap<Option<String>, usize> = HashMap::new();
    for value in open_items
        .iter()
        .flat_map(|item| (facet.values)(item, config))
    {
        *open_counts.entry(value).or_default() += 1;
    }
    for value in closed_items
        .iter()
        .flat_map(|item| (facet.values)(item, config))
    {
        open_counts.entry(value).or_default();
    }

    if open_counts.is_empty() {
        println!("{}", facet.empty_message);
        return Ok(());
    }

    let mut values: Vec<(Option<String>, usize)> = open_counts.into_iter().collect();
    values.sort_by_cached_key(|(value, count)| (Reverse(*count), value.is_none(), value.clone()));

    if !interactive.should_run(config) {
        return ui::print_lines(values.iter().filter_map(|(value, _)| value.as_ref()));
    }

    let options: Vec<String> = values
        .iter()
        .map(|(value, count)| format!("{} ({count})", value.as_deref().unwrap_or(UNCATEGORIZED)))
        .collect();
    let selectable_indices: Vec<usize> = (0..values.len()).filter(|&i| values[i].1 > 0).collect();

    // Show TUI even if all values are disabled (user can view and ESC to exit)
    let Some(selection) =
        ui::select_from_list_filtered(facet.prompt, &options, &selectable_indices)?
    else {
        return Ok(());
    };

    let selected_value = &values[selection].0;
    let items: Vec<&Item> = open_items
        .iter()
        .filter(|item| (facet.values)(item, config).contains(selected_value))
        .collect();

    if let Some(selection) = ui::select_item("Select an item to open", &items, config, true)? {
        ui::open_item_in_editor(items[selection], config)?;
    }
    Ok(())
}

/// Lists attachments for a specific item.
fn execute_attachments(options: ListOptions, config: &Config) -> Result<()> {
    let LoadedItem { item, .. } =
        ItemRef::from_options(options.id, options.file)?.resolve(config)?;

    if item.attachments().is_empty() {
        println!("No attachments.");
        return Ok(());
    }

    ui::print_lines(item.attachments())
}

/// Shows metadata/frontmatter for a specific item.
fn execute_meta(options: ListOptions, config: &Config) -> Result<()> {
    let LoadedItem { path, item } =
        ItemRef::from_options(options.id, options.file)?.resolve(config)?;

    let mut lines = vec![
        format!("id: {}", item.id()),
        format!("title: {}", item.title()),
        format!("author: {}", item.author()),
        format!("created_at: {}", item.created_at()),
        format!("status: {}", item.status()),
    ];
    if !item.labels().is_empty() {
        lines.push(format!("labels: {}", item.labels().join(", ")));
    }
    if let Some(category) = storage::derive_category(config, &path) {
        lines.push(format!("category: {category}"));
    }
    if !item.attachments().is_empty() {
        lines.push("attachments:".to_string());
        lines.extend(item.attachments().iter().map(|a| format!("  - {a}")));
    }

    ui::print_lines(lines)
}

/// Lists all templates.
fn execute_templates(options: &ListOptions, config: &Config) -> Result<()> {
    let mut templates = match options.source {
        Source::Local => storage::load_items(storage::walk_templates(config)),
        Source::Remote { fetch } => load_remote(config, fetch, |remote| remote.templates)?,
    };
    retain_matching(&mut templates, config, &options.criteria());

    if templates.is_empty() {
        println!("No templates found.");
        return Ok(());
    }
    sort_items(&mut templates, options.sort);

    if !options.interactive.should_run(config) {
        return print_paths(&templates, options.source, config);
    }

    if let Some(selection) = ui::select_item("Select a template", &templates, config, false)? {
        ui::open_item_in_editor(&templates[selection], config)?;
    }
    Ok(())
}
