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
        FETCH_TIMEOUT, NO_ATTACHMENTS_MESSAGE, NO_CATEGORIES_MESSAGE, NO_ITEMS_MESSAGE,
        NO_LABELS_MESSAGE, NO_TEMPLATES_MESSAGE, UNCATEGORIZED,
    },
    item::{matches_filter, FilterCriteria, Item},
    storage::{
        self,
        remote::{self, ListedItem, RemoteItems},
        ItemRef, LoadedItem,
    },
    ui::{self, InteractiveArgs, ItemAction, StatusColumn},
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
    /// Show only templates
    Templates,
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

/// Loads the remote items for a list, after fetching them if that's wanted.
///
/// If the list has local items, the remote ones are only added in interactive mode. That they can't
/// be loaded is no reason to not show the local ones.
pub fn load_remote(
    config: &Config,
    source: Source,
    is_interactive: bool,
) -> Result<Option<RemoteItems>> {
    match source {
        Source::Remote { fetch } => {
            if fetch {
                remote::fetch(config, FETCH_TIMEOUT)?;
            }
            remote::load(config)
        }
        Source::Local if is_interactive => Ok(remote::load(config).unwrap_or_else(|error| {
            ui::print_warnings(&[format!("Failed to load remote items: {error:#}")]);
            None
        })),
        Source::Local => Ok(None),
    }
}

/// Loads the items with the given status that match the filter, together with the given remote ones.
pub fn collect_items(
    config: &Config,
    source: Source,
    status: StatusFilter,
    criteria: &FilterCriteria,
    remote: Option<&RemoteItems>,
) -> Vec<ListedItem> {
    let local = match (source, status) {
        (Source::Local, StatusFilter::Open) => storage::load_items(storage::walk_items(config)),
        (Source::Local, StatusFilter::Closed) => {
            storage::load_items(storage::walk_archived(config))
        }
        (Source::Local, StatusFilter::Templates) => {
            storage::load_items(storage::walk_templates(config))
        }
        (Source::Remote { .. }, _) => vec![],
    };
    let (remote_only, closed_on_remote): (Vec<Item>, &[Item]) = match (remote, status, source) {
        (None, ..) => (vec![], &[]),
        (Some(remote), StatusFilter::Open, _) => (remote.open.clone(), &remote.closed_on_remote),
        (Some(remote), StatusFilter::Closed, Source::Local) => (remote.closed.clone(), &[]),
        // Without the local items, those that are still open would be missing
        (Some(remote), StatusFilter::Closed, Source::Remote { .. }) => {
            ([&*remote.closed, &*remote.closed_on_remote].concat(), &[])
        }
        (Some(remote), StatusFilter::Templates, _) => (remote.templates.clone(), &[]),
    };

    let mut items = ListedItem::combine(local, remote_only, closed_on_remote);
    items.retain(|ListedItem { item, .. }| {
        let category = storage::item_category(config, item);
        matches_filter(item, criteria, category.as_deref())
    });
    items
}

/// Sorts items in place by the given sort order.
pub fn sort_items(items: &mut [ListedItem], sort: SortBy) {
    match sort {
        SortBy::Id => items.sort_by(|a, b| a.item.id().cmp(b.item.id())),
        SortBy::Date => items.sort_by_key(|listed| Reverse(listed.item.created_at())),
        SortBy::Title => items.sort_by_key(|listed| listed.item.title().to_lowercase()),
    }
}

/// Prints the paths of items, one per line.
///
/// Those of remote items are absolute, as the git directory can be outside of the project.
pub fn print_paths(items: &[ListedItem], source: Source, config: &Config) -> Result<()> {
    let paths = items.iter().filter_map(|listed| listed.item.path.as_ref());
    match source {
        Source::Local => {
            ui::print_lines(paths.map(|path| config.relative_path(path).display().to_string()))
        }
        Source::Remote { .. } => ui::print_lines(paths.map(|path| path.display())),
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
    let ListOptions { source, status, .. } = *options;
    let criteria = options.criteria();
    let collect = |remote: Option<RemoteItems>| {
        let mut items = collect_items(config, source, status, &criteria, remote.as_ref());
        sort_items(&mut items, options.sort);
        items
    };

    let is_interactive = options.interactive.should_run(config);
    let items = collect(load_remote(config, source, is_interactive)?);
    // Fetching while the list is open can bring some
    let can_change = is_interactive && remote::has_upstream(config);
    if items.is_empty() && !can_change {
        println!("{NO_ITEMS_MESSAGE}");
        return Ok(());
    }

    if !is_interactive {
        return print_paths(&items, source, config);
    }

    let reload = || match remote::load(config) {
        Ok(remote) => (collect(remote), None),
        Err(error) => (collect(None), Some(error)),
    };
    if let Some(action) = ui::select_item_with_actions("Select an item", items, config, reload)? {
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
            let LoadedItem { path, item } = ItemRef::File(path).resolve_for_change(config)?;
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
    let is_interactive = interactive.should_run(config);
    let remote = load_remote(config, Source::Local, is_interactive)?;
    let collect = |status| {
        let criteria = FilterCriteria::default();
        collect_items(config, Source::Local, status, &criteria, remote.as_ref())
    };
    let open_items = collect(StatusFilter::Open);
    let closed_items = collect(StatusFilter::Closed);

    let mut open_counts: HashMap<Option<String>, usize> = HashMap::new();
    for value in open_items
        .iter()
        .flat_map(|listed| (facet.values)(&listed.item, config))
    {
        *open_counts.entry(value).or_default() += 1;
    }
    for value in closed_items
        .iter()
        .flat_map(|listed| (facet.values)(&listed.item, config))
    {
        open_counts.entry(value).or_default();
    }

    if open_counts.is_empty() {
        println!("{}", facet.empty_message);
        return Ok(());
    }

    let mut values: Vec<(Option<String>, usize)> = open_counts.into_iter().collect();
    values.sort_by_cached_key(|(value, count)| (Reverse(*count), value.is_none(), value.clone()));

    if !is_interactive {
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
    let items: Vec<&ListedItem> = open_items
        .iter()
        .filter(|listed| (facet.values)(&listed.item, config).contains(selected_value))
        .collect();

    if let Some(selection) = ui::select_item(
        "Select an item to open",
        &items,
        config,
        StatusColumn::Shown,
    )? {
        ui::open_item_in_editor(&items[selection].item, config)?;
    }
    Ok(())
}

/// Lists attachments for a specific item.
fn execute_attachments(options: ListOptions, config: &Config) -> Result<()> {
    let LoadedItem { item, .. } =
        ItemRef::from_options(options.id, options.file)?.resolve(config)?;

    if item.attachments().is_empty() {
        println!("{NO_ATTACHMENTS_MESSAGE}");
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
    let is_interactive = options.interactive.should_run(config);
    let remote = load_remote(config, options.source, is_interactive)?;
    let mut templates = collect_items(
        config,
        options.source,
        StatusFilter::Templates,
        &options.criteria(),
        remote.as_ref(),
    );

    if templates.is_empty() {
        println!("{NO_TEMPLATES_MESSAGE}");
        return Ok(());
    }
    sort_items(&mut templates, options.sort);

    if !is_interactive {
        return print_paths(&templates, options.source, config);
    }

    if let Some(selection) = ui::select_item(
        "Select a template",
        &templates,
        config,
        StatusColumn::Hidden,
    )? {
        ui::open_item_in_editor(&templates[selection].item, config)?;
    }
    Ok(())
}
