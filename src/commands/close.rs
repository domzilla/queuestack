//! # Close/Reopen Commands
//!
//! Closes or reopens queuestack items, moving them to/from the archive.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::path::PathBuf;

use anyhow::{bail, Result};

use crate::{
    config::Config,
    item::Status,
    storage::{self, ItemRef, LoadedItem},
    ui,
};

/// Executes the close command.
pub fn execute_close(id: Option<String>, file: Option<PathBuf>) -> Result<()> {
    change_status(id, file, Status::Closed)
}

/// Executes the reopen command.
pub fn execute_reopen(id: Option<String>, file: Option<PathBuf>) -> Result<()> {
    change_status(id, file, Status::Open)
}

fn change_status(id: Option<String>, file: Option<PathBuf>, status: Status) -> Result<()> {
    let config = Config::load()?;
    let LoadedItem { path, mut item } =
        ItemRef::from_options(id, file)?.resolve_for_change(&config)?;

    if item.status() == status {
        bail!("Item '{}' is already {status}", item.id());
    }
    if item.status() == Status::Template {
        bail!("Item '{}' is a template", item.id());
    }

    item.set_status(status);
    let (verb, (new_path, warnings)) = if status == Status::Closed {
        ("Closed", storage::archive_item(&config, &path, &item)?)
    } else {
        ("Reopened", storage::unarchive_item(&config, &path, &item)?)
    };

    ui::print_warnings(&warnings);
    ui::print_success(verb, &config, &new_path);

    Ok(())
}
