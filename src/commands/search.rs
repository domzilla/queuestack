//! # Search Command
//!
//! Search for items and interactively select one to open.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use anyhow::{anyhow, bail, Result};

use super::list::{
    collect_items, load_remote, print_paths, sort_items, SortBy, Source, StatusFilter,
};
use crate::{
    config::Config,
    constants::NO_MATCHES_MESSAGE,
    item::{matches_query, FilterCriteria},
    ui::{self, InteractiveArgs, StatusColumn},
};

/// Arguments for the search command
#[derive(Debug, Default)]
pub struct SearchArgs {
    pub query: String,
    /// Also search the body
    pub full_text: bool,
    pub interactive: InteractiveArgs,
    /// Search closed items instead of open ones
    pub closed: bool,
    pub source: Source,
}

/// Executes the search command.
pub fn execute(args: &SearchArgs) -> Result<()> {
    let no_items_error = || anyhow!("{NO_MATCHES_MESSAGE} \"{}\"", args.query);

    if args.query.trim().is_empty() {
        return Err(no_items_error());
    }

    let config = Config::load()?;
    let status = if args.closed {
        StatusFilter::Closed
    } else {
        StatusFilter::Open
    };
    let should_run = args.interactive.should_run(&config);
    let remote = load_remote(&config, args.source, should_run)?;
    let criteria = FilterCriteria::default();
    let mut items = collect_items(&config, args.source, status, &criteria, remote.as_ref());
    items.retain(|listed| matches_query(&listed.item, &args.query, args.full_text));
    sort_items(&mut items, SortBy::Id);

    if items.is_empty() {
        return Err(no_items_error());
    }

    if !args.interactive.is_enabled(&config) {
        return print_paths(&items, args.source, &config);
    }

    if let [listed] = items.as_slice() {
        return ui::open_item_in_editor(&listed.item, &config);
    }

    if !should_run {
        bail!(
            "Multiple items found ({}) but not running in a terminal. Use --no-interactive to list them.",
            items.len()
        );
    }

    let Some(selection) = ui::select_item("Select an item", &items, &config, StatusColumn::Shown)?
    else {
        return Ok(());
    };
    ui::open_item_in_editor(&items[selection].item, &config)
}
