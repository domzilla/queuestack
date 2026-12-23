//! # UI Utilities
//!
//! Shared user interface utilities for interactive dialogs, list formatting,
//! and common UI patterns used across commands.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{
    borrow::Borrow,
    fmt::Display,
    io::{BufWriter, IsTerminal, Write},
    path::Path,
};

use anyhow::{bail, Context, Result};
use owo_colors::OwoColorize;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub use crate::tui::screens::{
    confirm, select_from_list, select_from_list_filtered, select_from_list_with_header,
    select_item_with_actions, ItemAction,
};
use crate::{
    config::Config,
    constants::{
        UI_COL_ID_WIDTH, UI_COL_REMOTE_WIDTH, UI_COL_STATUS_WIDTH, UI_LABELS_TRUNCATE_LEN,
        UI_TITLE_TRUNCATE_LEN,
    },
    editor,
    item::Item,
    storage::{
        self,
        remote::{ListedItem, Origin},
        AttachmentResult,
    },
};

// =============================================================================
// Interactive Mode Resolution
// =============================================================================

/// Common interactive mode flags used across commands.
///
/// Consolidates the `--interactive` / `--no-interactive` flag pattern.
#[derive(Debug, Clone, Copy, Default)]
pub struct InteractiveArgs {
    /// Force interactive mode
    pub interactive: bool,
    /// Force non-interactive mode
    pub no_interactive: bool,
}

impl InteractiveArgs {
    /// Resolves interactive mode: the flags take precedence over the config.
    const fn resolve(self, config_default: bool) -> bool {
        self.interactive || (!self.no_interactive && config_default)
    }

    /// Returns whether interactive mode is enabled based on flags and config.
    ///
    /// Use this when you only need the resolved boolean without a terminal check.
    pub fn is_enabled(self, config: &Config) -> bool {
        self.resolve(config.interactive())
    }

    /// Checks if interactive mode should run (enabled AND in a terminal).
    ///
    /// Use this for TUI/interactive features that require a terminal.
    pub fn should_run(self, config: &Config) -> bool {
        self.is_enabled(config) && std::io::stdout().is_terminal()
    }

    /// Checks if screens may be shown that the user asked for by leaving out an argument.
    ///
    /// The config doesn't matter, as there is no other way to go on.
    pub fn allows_wizard(self) -> bool {
        !self.no_interactive && std::io::stdout().is_terminal()
    }
}

// =============================================================================
// Item Table
// =============================================================================

/// The columns of a list: ID | Status (optional) | Remote (optional) | Title | Labels | Category
#[derive(Debug, Clone, Copy)]
pub struct ItemColumns {
    shows_status: bool,
    shows_remote: bool,
}

impl ItemColumns {
    /// Creates the columns for the given items. `Remote` is left out if it would be empty.
    pub fn new<T: Borrow<ListedItem>>(items: &[T], shows_status: bool) -> Self {
        Self {
            shows_status,
            shows_remote: items
                .iter()
                .any(|item| item.borrow().origin != Origin::Local),
        }
    }

    /// Returns the header row.
    pub fn header(self) -> String {
        self.format("ID", "Status", "Remote", "Title", "Labels", "Category")
    }

    /// Formats an item as a row.
    pub fn row(self, ListedItem { item, origin }: &ListedItem, category: Option<&str>) -> String {
        let remote = match origin {
            Origin::Local => "",
            Origin::ClosedOnRemote => "closed",
            Origin::Remote => "remote",
        };
        self.format(
            item.id(),
            &item.status().to_string(),
            remote,
            item.title(),
            &item.labels().join(", "),
            category.unwrap_or_default(),
        )
    }

    fn format(
        self,
        id: &str,
        status: &str,
        remote: &str,
        title: &str,
        labels: &str,
        category: &str,
    ) -> String {
        let status = if self.shows_status {
            format!(" {status:>UI_COL_STATUS_WIDTH$}")
        } else {
            String::new()
        };
        let remote = if self.shows_remote {
            format!("  {remote:<UI_COL_REMOTE_WIDTH$}")
        } else {
            String::new()
        };
        // Not with a format width, which counts characters: CJK and emoji take two columns
        let title = pad_to_width(
            &truncate(title, UI_TITLE_TRUNCATE_LEN),
            UI_TITLE_TRUNCATE_LEN,
        );
        let labels = pad_to_width(
            &truncate(labels, UI_LABELS_TRUNCATE_LEN),
            UI_LABELS_TRUNCATE_LEN,
        );
        format!("{id:<UI_COL_ID_WIDTH$}{status}{remote}  {title}  {labels}  {category}")
    }
}

/// Interactive selection of an item, shown as columns.
///
/// Returns `Some(index)` if an item was selected, `None` if cancelled.
pub fn select_item<T: Borrow<ListedItem>>(
    prompt: &str,
    items: &[T],
    config: &Config,
    shows_status: bool,
) -> Result<Option<usize>> {
    let columns = ItemColumns::new(items, shows_status);
    let options: Vec<String> = items
        .iter()
        .map(|item| {
            let item = item.borrow();
            let category = storage::item_category(config, &item.item);
            columns.row(item, category.as_deref())
        })
        .collect();

    select_from_list_with_header(prompt, &columns.header(), &options)
}

/// Opens an item in the editor and prints its relative path.
pub fn open_item_in_editor(item: &Item, config: &Config) -> Result<()> {
    let path = item.path.as_ref().context("Item has no path")?;
    // The editor would create it
    if !path.exists() {
        bail!("Item doesn't exist anymore: {}", path.display());
    }
    println!("{}", config.relative_path(path).display());
    editor::open(path, config)
}

// =============================================================================
// Output
// =============================================================================

/// Prints lines of data.
///
/// Fails if the output is closed early, like by `head`, where `println!` would panic.
pub fn print_lines<T: Display>(lines: impl IntoIterator<Item = T>) -> Result<()> {
    let mut stdout = BufWriter::new(std::io::stdout().lock());
    for line in lines {
        writeln!(stdout, "{line}")?;
    }
    stdout.flush()?;
    Ok(())
}

/// Prints the relative paths of items, one per line.
pub fn print_paths<T: AsRef<Item>>(items: &[T], config: &Config) -> Result<()> {
    print_lines(
        items
            .iter()
            .filter_map(|item| item.as_ref().path.as_ref())
            .map(|path| config.relative_path(path).display().to_string()),
    )
}

/// Prints a success message with an item path.
///
/// Format: `✓ {verb} item: {relative_path}`
pub fn print_success(verb: &str, config: &Config, path: &Path) {
    println!(
        "{} {} item: {}",
        "✓".green(),
        verb,
        config.relative_path(path).display()
    );
}

/// Prints that the user left a screen without completing it.
pub fn print_cancelled() {
    println!("{}", "Cancelled.".dimmed());
}

/// Prints warnings with yellow prefix.
pub fn print_warnings(warnings: &[String]) {
    for warning in warnings {
        eprintln!("{} {}", "warning:".yellow(), warning);
    }
}

// =============================================================================
// Attachment Processing
// =============================================================================

/// Adds attachments to an item, prints the result of each one and saves the item.
///
/// Returns the number of successfully added attachments.
pub fn process_and_save_attachments(
    item: &mut Item,
    path: &Path,
    sources: &[String],
) -> Result<usize> {
    let count = item.attachments().len();

    // If the item can't be saved, no files may be copied
    item.save(path)?;

    let result = sources.iter().try_for_each(|source| {
        match storage::process_attachment(source, item, path)? {
            AttachmentResult::UrlAdded(url) => print_added_attachment(&url, None),
            AttachmentResult::FileCopied { original, new_name } => {
                print_added_attachment(&original, Some(&new_name));
            }
            AttachmentResult::FileNotFound(p) => {
                eprintln!("  {} File not found: {}", "!".yellow(), p);
            }
        }
        anyhow::Ok(())
    });

    // Also if one of them failed: the files of the previous ones are already copied
    item.save(path)?;
    result?;

    Ok(item.attachments().len() - count)
}

/// Prints an attachment that was added, with its new name if it's a file.
pub fn print_added_attachment(source: &str, new_name: Option<&str>) {
    match new_name {
        Some(new_name) => println!("  {} {} -> {}", "+".green(), source, new_name),
        None => println!("  {} {}", "+".green(), source),
    }
}

// =============================================================================
// String Utilities
// =============================================================================

/// Truncates a string to the specified maximum display width, adding ellipsis if truncated.
///
/// Uses Unicode display width (accounts for wide CJK characters and emojis)
/// rather than character count for proper terminal column alignment.
pub fn truncate(s: &str, max_width: usize) -> String {
    let display_width = s.width();
    if display_width <= max_width {
        s.to_string()
    } else {
        let target_width = max_width.saturating_sub(1); // Reserve 1 column for '…'
        let mut current_width = 0;
        let mut byte_index = 0;

        for (i, c) in s.char_indices() {
            let char_width = c.width().unwrap_or(0);
            if current_width + char_width > target_width {
                byte_index = i;
                break;
            }
            current_width += char_width;
            byte_index = i + c.len_utf8();
        }

        format!("{}…", &s[..byte_index])
    }
}

/// Pads a string to the specified display width using spaces.
///
/// Uses Unicode display width (accounts for wide CJK characters and emojis)
/// rather than character count for proper terminal column alignment.
pub fn pad_to_width(s: &str, width: usize) -> String {
    let display_width = s.width();
    if display_width >= width {
        s.to_string()
    } else {
        format!("{}{}", s, " ".repeat(width - display_width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interactive_flags_override_config() {
        let resolve = |interactive, no_interactive, config| {
            InteractiveArgs {
                interactive,
                no_interactive,
            }
            .resolve(config)
        };
        assert!(resolve(false, false, true));
        assert!(!resolve(false, false, false));
        assert!(resolve(true, false, false));
        assert!(!resolve(false, true, true));
    }

    // ==========================================================================
    // Truncate Tests (display width based)
    // ==========================================================================

    #[test]
    fn test_truncate_ascii() {
        // ASCII chars are 1 display column each
        assert_eq!(truncate("hello", 10), "hello"); // 5 cols ≤ 10
        assert_eq!(truncate("hello world", 5), "hell…"); // 4 cols + ellipsis
        assert_eq!(truncate("abc", 3), "abc"); // 3 cols ≤ 3
        assert_eq!(truncate("abcd", 3), "ab…"); // 2 cols + ellipsis
    }

    #[test]
    fn test_truncate_cjk() {
        // CJK characters are 2 display columns each
        // "日本語" = 6 columns, "日本語中文" = 10 columns
        assert_eq!(truncate("日本語", 6), "日本語"); // 6 cols ≤ 6
        assert_eq!(truncate("日本語", 5), "日本…"); // 4 cols + ellipsis = 5
        assert_eq!(truncate("日本語中文", 5), "日本…"); // 4 cols + ellipsis = 5
        assert_eq!(truncate("日本語中文", 4), "日…"); // 2 cols + ellipsis = 3 (can't fit 4)
    }

    #[test]
    fn test_truncate_mixed_width() {
        // "Test: 日本語" = 6 (ASCII) + 6 (CJK) = 12 display columns
        assert_eq!(truncate("Test: 日本語", 12), "Test: 日本語"); // Exact fit
        assert_eq!(truncate("Test: 日本語", 11), "Test: 日本…"); // 10 cols + ellipsis
        assert_eq!(truncate("Test: 日本語", 9), "Test: 日…"); // 8 cols + ellipsis

        // "über" = 4 columns (ü is 1 column)
        assert_eq!(truncate("über", 4), "über");
        assert_eq!(truncate("über", 3), "üb…");
    }

    #[test]
    fn test_truncate_edge_cases() {
        assert_eq!(truncate("", 5), "");
        assert_eq!(truncate("a", 1), "a");
        // CJK char is 2 cols, can't fit in 1 col, so truncate to just ellipsis
        assert_eq!(truncate("日", 1), "…");
        assert_eq!(truncate("日", 2), "日"); // Exact fit
        assert_eq!(truncate("日", 3), "日"); // 2 cols ≤ 3
    }

    // ==========================================================================
    // Pad to Width Tests
    // ==========================================================================

    #[test]
    fn test_pad_to_width_ascii() {
        assert_eq!(pad_to_width("hello", 10), "hello     ");
        assert_eq!(pad_to_width("hello", 5), "hello");
        assert_eq!(pad_to_width("hello", 3), "hello"); // No truncation, just returns as-is
    }

    #[test]
    fn test_pad_to_width_cjk() {
        // "日本" = 4 display columns
        assert_eq!(pad_to_width("日本", 6), "日本  "); // 4 cols + 2 spaces = 6
        assert_eq!(pad_to_width("日本", 4), "日本"); // Exact fit
    }

    #[test]
    fn test_pad_to_width_mixed() {
        // "a日b" = 1 + 2 + 1 = 4 display columns
        assert_eq!(pad_to_width("a日b", 6), "a日b  ");
    }
}
