//! # Commands
//!
//! CLI command implementations for queuestack.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

pub mod attach;
pub mod close;
pub mod completions;
pub mod edit;
pub mod init;
pub mod list;
pub mod new;
pub mod search;
pub mod setup;
pub mod update;

use anyhow::{bail, Result};

pub use self::{
    attach::{
        execute_add as attach_add, execute_remove as attach_remove, AttachAddArgs, AttachRemoveArgs,
    },
    close::{execute_close, execute_reopen},
    completions::execute as completions,
    init::execute as init,
    list::{execute as list, ListMode, ListOptions, SortBy, Source, StatusFilter},
    new::{execute as new, NewArgs},
    search::{execute as search, SearchArgs},
    setup::execute as setup,
    update::{execute as update, UpdateArgs},
};
pub use crate::ui::InteractiveArgs;

/// Fails if one of the values given for an argument is blank.
fn ensure_not_empty<'a>(name: &str, values: impl IntoIterator<Item = &'a String>) -> Result<()> {
    if values.into_iter().any(|value| value.trim().is_empty()) {
        bail!("{name} cannot be empty");
    }
    Ok(())
}
