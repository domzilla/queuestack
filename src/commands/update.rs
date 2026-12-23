//! # Update Command
//!
//! Updates an existing queuestack item.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::path::PathBuf;

use anyhow::Result;
use owo_colors::OwoColorize;

use super::ensure_not_empty;
use crate::{
    config::Config,
    item::normalize_identifier,
    storage::{self, ItemRef, LoadedItem},
    ui,
};

/// Arguments for the update command
#[derive(Debug, Default)]
pub struct UpdateArgs {
    pub id: Option<String>,
    pub file: Option<PathBuf>,
    pub title: Option<String>,
    pub labels: Vec<String>,
    pub remove_labels: Vec<String>,
    pub category: Option<String>,
    pub remove_category: bool,
}

/// Executes the update command.
pub fn execute(args: UpdateArgs) -> Result<()> {
    ensure_not_empty("Title", &args.title)?;
    ensure_not_empty("Label", &args.labels)?;
    ensure_not_empty("Label", &args.remove_labels)?;
    ensure_not_empty("Category", &args.category)?;

    let config = Config::load()?;
    let LoadedItem { path, mut item } =
        ItemRef::from_options(args.id, args.file)?.resolve_for_change(&config)?;

    let mut changed = false;

    if let Some(title) = args.title {
        changed |= title != item.title();
        item.set_title(title);
    }

    for label in &args.labels {
        item.add_label(label);
        changed = true;
    }
    for label in &args.remove_labels {
        changed |= item.remove_label(label);
    }

    let current_category = storage::derive_category(&config, &path);
    let category = if args.remove_category {
        None
    } else {
        args.category
            .as_deref()
            .map(normalize_identifier)
            .or_else(|| current_category.clone())
    };
    changed |= category != current_category;

    if !changed {
        println!("{}", "No changes to apply.".dimmed());
        return Ok(());
    }

    let (new_path, warnings) = storage::update_item(&config, &path, &item, category.as_deref())?;
    ui::print_warnings(&warnings);
    ui::print_success("Updated", &config, &new_path);

    Ok(())
}
