//! # Edit
//!
//! Edits an existing item in the wizard. Started from the action menu of `qs list`.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::path::{Path, PathBuf};

use anyhow::Result;

use super::attach::delete_removed_attachments;
use crate::{
    config::Config,
    editor,
    item::Item,
    storage::{self, ItemRef, LoadedItem, Vocabulary},
    tui::{
        self,
        screens::{NewItemWizard, WizardOutput},
    },
    ui,
};

/// Shows the wizard for an item, applies the changes and opens the editor for the body.
pub fn execute(path: &Path, config: &Config) -> Result<()> {
    let LoadedItem { item, .. } = ItemRef::File(path.to_path_buf()).resolve_for_change(config)?;
    let items = storage::load_items(storage::walk_all(config));

    let wizard = NewItemWizard::new(Vocabulary::new(config, &items))
        .with_title(item.title())
        .with_attachments(item.attachments().to_vec())
        .with_category(storage::derive_category(config, path))
        .with_labels(item.labels())
        .for_editing(item.id());

    let Some(output) = tui::run(wizard)? else {
        ui::print_cancelled();
        return Ok(());
    };

    let new_path = apply(config, path, &item, &output)?;
    if !output.skip_editor {
        editor::open(&new_path, config)?;
    }
    Ok(())
}

/// Applies what was changed in the wizard to an item and returns its new path.
///
/// `original` is the item the wizard was opened with. The file is read again, as others can have
/// changed it in the meantime.
///
/// An attachment that can't be added doesn't prevent the other changes. Files are deleted last, so
/// that the item never lists a missing file if something else fails.
pub fn apply(
    config: &Config,
    path: &Path,
    original: &Item,
    output: &WizardOutput,
) -> Result<PathBuf> {
    let LoadedItem { mut item, .. } =
        ItemRef::File(path.to_path_buf()).resolve_for_change(config)?;

    let (removed, added) = attachment_changes(original.attachments(), &output.attachments);
    let attachments_result = if added.is_empty() {
        Ok(0)
    } else {
        ui::process_and_save_attachments(&mut item, path, &added)
    };
    let removed: Vec<_> = removed
        .iter()
        .filter_map(|name| {
            let index = item.attachments().iter().rposition(|a| a == name)?;
            Some((index, item.remove_attachment(index)?))
        })
        .collect();

    if output.title != original.title() {
        item.set_title(output.title.clone());
    }

    for label in original.labels() {
        if !output.labels.contains(label) {
            item.remove_label(label);
        }
    }
    for label in &output.labels {
        if !original.labels().contains(label) {
            item.add_label(label);
        }
    }

    let (new_path, warnings) =
        storage::update_item(config, path, &item, output.category.as_deref())?;

    delete_removed_attachments(&item, &new_path, &removed);
    ui::print_warnings(&warnings);
    ui::print_success("Updated", config, &new_path);
    attachments_result?;
    Ok(new_path)
}

/// Returns the attachments that were removed and those that were added, regardless of the order.
fn attachment_changes(old: &[String], new: &[String]) -> (Vec<String>, Vec<String>) {
    let mut added = new.to_vec();
    let mut removed = Vec::new();
    for value in old {
        if let Some(index) = added.iter().position(|a| a == value) {
            added.remove(index);
        } else {
            removed.push(value.clone());
        }
    }
    (removed, added)
}
