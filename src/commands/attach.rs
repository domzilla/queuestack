//! # Attach Command
//!
//! Add or remove attachments from items.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use owo_colors::OwoColorize;

use crate::{
    config::Config,
    item::{Item, Status},
    storage::{self, ItemRef, LoadedItem},
    ui,
};

/// Arguments for the attach add subcommand
#[derive(Debug)]
pub struct AttachAddArgs {
    pub id: Option<String>,
    pub file: Option<PathBuf>,
    pub sources: Vec<String>,
}

/// Arguments for the attach remove subcommand
#[derive(Debug)]
pub struct AttachRemoveArgs {
    pub id: Option<String>,
    pub file: Option<PathBuf>,
    /// Positions in the list of attachments (1-based)
    pub indices: Vec<usize>,
}

/// Executes the attach add command.
pub fn execute_add(args: AttachAddArgs) -> Result<()> {
    let config = Config::load()?;
    let LoadedItem { path, mut item } =
        ItemRef::from_options(args.id, args.file)?.resolve_for_change(&config)?;

    if item.status() == Status::Closed {
        bail!("Cannot attach to a closed item. Use 'qs reopen' first.");
    }

    let added_count = ui::process_and_save_attachments(&mut item, &path, &args.sources)?;
    if added_count == 0 {
        bail!("No attachments were added (all files not found)");
    }

    println!(
        "\n{} Added {} attachment(s) to {}",
        "✓".green(),
        added_count,
        config.relative_path(&path).display()
    );

    Ok(())
}

/// Executes the attach remove command.
pub fn execute_remove(args: AttachRemoveArgs) -> Result<()> {
    let config = Config::load()?;
    let LoadedItem { path, mut item } =
        ItemRef::from_options(args.id, args.file)?.resolve_for_change(&config)?;

    let attachment_count = item.attachments().len();
    if attachment_count == 0 {
        bail!("Item has no attachments");
    }

    let mut indices = args.indices;
    if let Some(idx) = indices
        .iter()
        .find(|idx| !(1..=attachment_count).contains(idx))
    {
        bail!(
            "Invalid attachment index: {idx}. Item has {attachment_count} attachment(s). Use 'qs list --attachments --id <ID>' to see the list."
        );
    }

    // From the end, as removing an attachment shifts the ones after it
    indices.sort_unstable_by(|a, b| b.cmp(a));
    indices.dedup();
    let removed: Vec<_> = indices
        .into_iter()
        .filter_map(|idx| Some((idx - 1, item.remove_attachment(idx - 1)?)))
        .collect();

    item.save(&path)?;
    delete_removed_attachments(&item, &path, &removed);

    println!(
        "\n{} Removed {} attachment(s) from {}",
        "✓".green(),
        removed.len(),
        config.relative_path(&path).display()
    );

    Ok(())
}

/// Deletes the files of attachments that were removed from a saved item, given with the positions
/// (0-based) they had.
pub(super) fn delete_removed_attachments(item: &Item, path: &Path, removed: &[(usize, String)]) {
    for (index, name) in removed {
        // The item can list the same file twice
        if !item.attachments().contains(name) {
            if let Err(e) = storage::delete_attachment(path, name) {
                eprintln!("  {} Failed to delete file {name}: {e}", "!".yellow());
            }
        }
        println!("  {} [{}] {}", "-".red(), index + 1, name);
    }
}
