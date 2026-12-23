//! # Constants
//!
//! Centralized constants for magic values used throughout queuestack.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::time::Duration;

// =============================================================================
// UI Display
// =============================================================================

/// Maximum length for title display in lists (truncated with ellipsis).
pub const UI_TITLE_TRUNCATE_LEN: usize = 40;

/// Maximum length for labels display in lists (truncated with ellipsis).
pub const UI_LABELS_TRUNCATE_LEN: usize = 20;

/// Column width for ID in list display.
pub const UI_COL_ID_WIDTH: usize = 15;

/// Column width for status in list display.
pub const UI_COL_STATUS_WIDTH: usize = 6;

/// Column width for the relation to the remote in list display.
pub const UI_COL_REMOTE_WIDTH: usize = 6;

// =============================================================================
// Item Format
// =============================================================================

/// Maximum slug length in characters (not bytes).
pub const MAX_SLUG_LENGTH: usize = 50;

/// YAML frontmatter delimiter.
pub const FRONTMATTER_DELIMITER: &str = "---";

/// How items without a category are called in lists and filters.
pub const UNCATEGORIZED: &str = "Uncategorized";

/// Suffix for attachment directory (sibling to item file).
pub const ATTACHMENTS_DIR_SUFFIX: &str = ".attachments";

// =============================================================================
// Messages for Empty Results (matched by the Mac app and scripts)
// =============================================================================

/// Printed by `list` if there are no matching items.
pub const NO_ITEMS_MESSAGE: &str = "No items found.";

/// Printed by `list --labels` if there are no labels.
pub const NO_LABELS_MESSAGE: &str = "No labels found.";

/// Printed by `list --categories` if there are no items.
pub const NO_CATEGORIES_MESSAGE: &str = "No categories found.";

/// Printed by `list --attachments` if the item has none.
pub const NO_ATTACHMENTS_MESSAGE: &str = "No attachments.";

/// Printed by `list --templates` if there are no matching templates.
pub const NO_TEMPLATES_MESSAGE: &str = "No templates found.";

/// Start of the error of `search` if there are no matching items, followed by the query.
pub const NO_MATCHES_MESSAGE: &str = "No items found matching";

// =============================================================================
// File System
// =============================================================================

/// File extension for item files.
pub const ITEM_FILE_EXTENSION: &str = "md";

/// Default directory name for storing items.
pub const DEFAULT_STACK_DIR: &str = "queuestack";

/// Default subdirectory name for archived items (inside `stack_dir`).
pub const DEFAULT_ARCHIVE_DIR: &str = ".archive";

/// Default subdirectory name for templates (inside `stack_dir`).
pub const DEFAULT_TEMPLATE_DIR: &str = ".templates";

/// Global configuration directory (relative to home).
pub const GLOBAL_CONFIG_DIR: &str = ".config/queuestack";

/// Global configuration file name (inside `GLOBAL_CONFIG_DIR`).
pub const GLOBAL_CONFIG_FILENAME: &str = "config";

// =============================================================================
// Remote Items
// =============================================================================

/// Directory of the mirrors of the upstream (inside the git directory).
///
/// The Mac app parses the paths in it: `<mirrors>/<commit>/<name>/…`.
pub const MIRROR_DIR: &str = "queuestack/remote";

/// Timeout for fetching. Has to be shorter than the minute between automatic fetches.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(30);

/// Time between automatic fetches while a list is open.
pub const FETCH_INTERVAL: Duration = Duration::from_secs(60);

// =============================================================================
// Shell Completion Paths
// =============================================================================

/// Zsh custom completions directory (relative to home).
pub const ZSH_COMPLETIONS_DIR: &str = ".zfunc";

/// Zsh completion file name.
pub const ZSH_COMPLETION_FILE: &str = "_qs";

/// Bash completions directory (relative to home).
pub const BASH_COMPLETIONS_DIR: &str = ".local/share/bash-completion/completions";

/// Bash completion file name.
pub const BASH_COMPLETION_FILE: &str = "qs";

/// Fish completions directory (relative to home).
pub const FISH_COMPLETIONS_DIR: &str = ".config/fish/completions";

/// Fish completion file name.
pub const FISH_COMPLETION_FILE: &str = "qs.fish";

/// Elvish completions directory (relative to home).
pub const ELVISH_COMPLETIONS_DIR: &str = ".config/elvish/lib";

/// Elvish completion file name.
pub const ELVISH_COMPLETION_FILE: &str = "qs.elv";
