//! # Global Configuration
//!
//! Handles the global user configuration stored at `~/.config/queuestack/config`.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{
    cell::RefCell,
    fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use owo_colors::OwoColorize;
use serde::Deserialize;

use crate::{
    constants::{
        DEFAULT_ARCHIVE_DIR, DEFAULT_STACK_DIR, DEFAULT_TEMPLATE_DIR, GLOBAL_CONFIG_DIR,
        GLOBAL_CONFIG_FILENAME,
    },
    id::DEFAULT_PATTERN,
};

/// Optional personalization, which remains commented when not set.
const OPTIONAL_FIELDS: &[&str] = &["user_name", "editor"];

/// Fields that should be present with actual values (have meaningful defaults).
const REQUIRED_FIELDS: &[&str] = &[
    "use_git_user",
    "interactive",
    "id_pattern",
    "stack_dir",
    "archive_dir",
    "template_dir",
];

/// Legacy field names that should be migrated to their new names.
/// Format: (`old_name`, `new_name`)
const LEGACY_ALIASES: &[(&str, &str)] = &[("default_id_pattern", "id_pattern")];

/// Result of validating a config file.
#[derive(Debug, Default)]
pub struct ConfigValidation {
    /// Fields that were missing and have been added with defaults
    pub missing: Vec<String>,
    /// Fields that were unrecognized and have been removed
    pub invalid: Vec<String>,
    /// Fields that were migrated from old names (`old_name`, `new_name`)
    pub migrated: Vec<(String, String)>,
}

impl ConfigValidation {
    /// Returns true if any changes were made to the config.
    pub const fn has_changes(&self) -> bool {
        !self.missing.is_empty() || !self.invalid.is_empty() || !self.migrated.is_empty()
    }
}

thread_local! {
    /// Thread-local override for the home directory path.
    /// Used by integration tests to redirect config to a temp directory
    /// without modifying environment variables.
    static HOME_OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Sets a thread-local override for the home directory.
/// This is used by tests to redirect global config and shell completions without modifying env vars.
pub fn set_home_override(path: Option<PathBuf>) {
    HOME_OVERRIDE.with(|cell| {
        *cell.borrow_mut() = path;
    });
}

/// Returns the home directory, or the override if set.
pub fn home_dir() -> Result<PathBuf> {
    HOME_OVERRIDE
        .with(|cell| cell.borrow().clone())
        .or_else(std::env::home_dir)
        .context("Could not determine home directory")
}

/// Global configuration stored at ~/.config/queuestack/config
#[derive(Debug, Clone, Deserialize)]
pub struct GlobalConfig {
    /// User's display name
    #[serde(default)]
    pub user_name: Option<String>,

    /// Whether to use git config user.name as fallback
    #[serde(default = "default_true")]
    pub use_git_user: bool,

    /// Editor command (e.g., "nvim", "code --wait")
    #[serde(default)]
    pub editor: Option<String>,

    /// Whether to enable interactive mode (open editor, show selectors)
    #[serde(default = "default_true")]
    pub interactive: bool,

    /// ID pattern for generating unique identifiers
    #[serde(default = "default_id_pattern")]
    pub id_pattern: String,

    /// Directory name for storing items (default: "queuestack")
    #[serde(default)]
    pub stack_dir: Option<String>,

    /// Directory name for archived items (default: ".archive")
    #[serde(default)]
    pub archive_dir: Option<String>,

    /// Directory name for templates (default: ".templates")
    #[serde(default)]
    pub template_dir: Option<String>,
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            user_name: None,
            use_git_user: true,
            editor: None,
            interactive: true,
            id_pattern: DEFAULT_PATTERN.to_string(),
            stack_dir: None,
            archive_dir: None,
            template_dir: None,
        }
    }
}

const fn default_true() -> bool {
    true
}

fn default_id_pattern() -> String {
    DEFAULT_PATTERN.to_string()
}

impl GlobalConfig {
    /// Returns the path to the global config file (~/.config/queuestack/config).
    ///
    /// It's the same on all platforms, unlike the system's config directory.
    pub fn path() -> Result<PathBuf> {
        Ok(home_dir()?
            .join(GLOBAL_CONFIG_DIR)
            .join(GLOBAL_CONFIG_FILENAME))
    }

    /// Loads the global config from ~/.config/queuestack/config.
    /// Fails if the config doesn't exist — user must run `qs setup` first.
    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        if !path.exists() {
            anyhow::bail!("Global config not found. Run {} first.", "qs setup".green());
        }

        let mut table = Self::read(&path)?;
        for &(old, new) in LEGACY_ALIASES {
            if let Some(value) = table.remove(old) {
                table.entry(new).or_insert(value);
            }
        }
        table
            .try_into()
            .with_context(|| format!("Failed to parse global config: {}", path.display()))
    }

    /// Reads the fields in a global config file.
    fn read(path: &Path) -> Result<toml::Table> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read global config: {}", path.display()))?;

        toml::from_str(&content)
            .with_context(|| format!("Failed to parse global config: {}", path.display()))
    }

    /// Creates the global config with default values and comments.
    /// Used by `qs setup`. Returns true if created, false if already exists.
    pub fn create_default_if_missing() -> Result<bool> {
        let path = Self::path()?;
        if path.exists() {
            return Ok(false);
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create config directory: {}", parent.display())
            })?;
        }

        Self::default().save()?;
        Ok(true)
    }

    /// Saves the global config with detailed comments for all options.
    ///
    /// Required fields are always written with actual values.
    /// Optional personalization fields (`user_name`, `editor`) are shown as
    /// commented examples when not set.
    fn save(&self) -> Result<()> {
        let path = Self::path()?;

        // Values can contain quotes, e.g. an editor command with quoted arguments
        let line = |key: &str, value: &str| format!("{key} = {}", toml::Value::from(value));
        let optional_line = |key: &str, value: Option<&str>, example: &str| {
            value.map_or_else(
                || format!("# {}", line(key, example)),
                |value| line(key, value),
            )
        };

        let user_name_line = optional_line("user_name", self.user_name.as_deref(), "Your Name");
        let editor_line = optional_line("editor", self.editor.as_deref(), "nvim");
        let id_pattern_line = line("id_pattern", &self.id_pattern);
        let stack_dir_line = line("stack_dir", self.stack_dir());
        let archive_dir_line = line("archive_dir", self.archive_dir());
        let template_dir_line = line("template_dir", self.template_dir());

        let content = format!(
            r#"# queuestack Global Configuration
# This file configures queuestack behavior across all projects.
# Location: ~/.config/queuestack/config

# Your display name used as the author when creating new items.
# If not set, falls back to git user.name (if use_git_user is true).
{user_name_line}

# Whether to use `git config user.name` as a fallback when user_name is not set.
# Default: true
use_git_user = {use_git_user}

# Editor command to open when creating new items.
# Supports commands with arguments (e.g., "code --wait", "nvim").
# If not set, falls back to $VISUAL, then $EDITOR, then "vi".
{editor_line}

# Whether to enable interactive mode (opens editor, shows selection dialogs).
# Set to false for scripting or if you prefer to edit files manually.
# Default: true
interactive = {interactive}

# Pattern for generating unique item IDs.
# Default: "%y%m%d-%T%RRR" (e.g., "260109-0A2BK4M")
#
# Available tokens:
#   %y  - Year (2 digits, e.g., "26" for 2026)
#   %m  - Month (2 digits, 01-12)
#   %d  - Day of month (2 digits, 01-31)
#   %j  - Day of year (3 digits, 001-366)
#   %T  - Time as Base32 (4 chars) - seconds since midnight UTC
#   %R  - Random Base32 character (repeat for more: %RRR = 3 chars)
#   %%  - Literal percent sign
#
# Base32 uses Crockford's alphabet: 0-9, A-Z excluding I, L, O, U
# This ensures IDs are human-readable and avoid ambiguous characters.
#
# Examples:
#   "%y%m%d-%T%RRR"  -> "260109-0A2BK4M" (default, 14 chars)
#   "%y%j-%T%RR"     -> "26009-0A2BK4"   (day-of-year variant, 12 chars)
#   "%T%RRRR"        -> "0A2BK4MN"       (compact, 8 chars)
{id_pattern_line}

# Default directory name for storing items (relative to project root).
# Used when initializing new projects. Can be overridden per-project.
# Default: "queuestack"
{stack_dir_line}

# Default subdirectory name for archived (closed) items within the queuestack directory.
# Used when initializing new projects. Can be overridden per-project.
# Default: ".archive"
{archive_dir_line}

# Default subdirectory name for templates within the queuestack directory.
# Used when initializing new projects. Can be overridden per-project.
# Default: ".templates"
{template_dir_line}
"#,
            use_git_user = self.use_git_user,
            interactive = self.interactive,
        );

        fs::write(&path, content)
            .with_context(|| format!("Failed to write global config: {}", path.display()))
    }

    /// Returns the effective queuestack directory name
    pub fn stack_dir(&self) -> &str {
        self.stack_dir.as_deref().unwrap_or(DEFAULT_STACK_DIR)
    }

    /// Returns the effective archive directory name
    pub fn archive_dir(&self) -> &str {
        self.archive_dir.as_deref().unwrap_or(DEFAULT_ARCHIVE_DIR)
    }

    /// Returns the effective template directory name
    pub fn template_dir(&self) -> &str {
        self.template_dir.as_deref().unwrap_or(DEFAULT_TEMPLATE_DIR)
    }

    /// Validates the global config file and returns any issues found.
    ///
    /// This parses the raw TOML to detect:
    /// - Unknown fields that should be removed
    /// - Legacy field names that should be migrated
    /// - Missing required fields
    pub fn validate() -> Result<ConfigValidation> {
        let table = Self::read(&Self::path()?)?;
        let mut validation = ConfigValidation::default();

        for key in table.keys() {
            if let Some((old, new)) = LEGACY_ALIASES.iter().find(|(old, _)| old == key) {
                validation
                    .migrated
                    .push(((*old).to_string(), (*new).to_string()));
            } else if !OPTIONAL_FIELDS.contains(&key.as_str())
                && !REQUIRED_FIELDS.contains(&key.as_str())
            {
                validation.invalid.push(key.clone());
            }
        }

        for &field in REQUIRED_FIELDS {
            let is_migrated = validation.migrated.iter().any(|(_, new)| new == field);
            if !table.contains_key(field) && !is_migrated {
                validation.missing.push(field.to_string());
            }
        }

        Ok(validation)
    }

    /// Validates and updates the global config file if needed.
    ///
    /// Loading fills in defaults, reads legacy fields and ignores unknown ones, so saving writes
    /// exactly the valid fields. Returns a report of what changed.
    pub fn update_if_needed() -> Result<ConfigValidation> {
        let validation = Self::validate()?;
        if validation.has_changes() {
            Self::load()?.save()?;
        }
        Ok(validation)
    }

    /// Prompts the user for their name and saves it to the config.
    /// Only prompts if running in a terminal.
    pub fn prompt_and_save_user_name(&mut self) -> Result<Option<String>> {
        if !io::stdin().is_terminal() {
            return Ok(None);
        }

        eprint!("{}", "Enter your name for item authorship: ".bold());
        io::stderr().flush()?;

        let mut input = String::new();
        io::stdin().read_line(&mut input)?;

        let name = input.trim().to_string();
        if name.is_empty() {
            return Ok(None);
        }

        self.user_name = Some(name.clone());
        self.save()?;

        eprintln!(
            "{} Saved user name to {}",
            "✓".green(),
            Self::path()?.display()
        );

        Ok(Some(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_directories() {
        // The Mac app relies on these
        let config = GlobalConfig::default();
        assert_eq!(config.stack_dir(), "queuestack");
        assert_eq!(config.archive_dir(), ".archive");
        assert_eq!(config.template_dir(), ".templates");
    }

    #[test]
    fn test_parse_minimal_config() {
        let toml = r#"
user_name = "Test User"
"#;
        let config: GlobalConfig = toml::from_str(toml).unwrap();
        assert_eq!(config.user_name, Some("Test User".to_string()));
        assert!(config.use_git_user); // default
    }

    #[test]
    fn test_home_override() {
        let temp = tempfile::tempdir().unwrap();
        let expected_path = temp.path().join(".config/queuestack/config");

        set_home_override(Some(temp.path().to_path_buf()));
        assert_eq!(GlobalConfig::path().unwrap(), expected_path);

        set_home_override(None);
        assert_ne!(GlobalConfig::path().unwrap(), expected_path);
    }

    #[test]
    fn test_save_escapes_values() {
        let temp = tempfile::tempdir().unwrap();
        set_home_override(Some(temp.path().to_path_buf()));
        GlobalConfig::create_default_if_missing().unwrap();

        let config = GlobalConfig {
            user_name: Some(r#"Jane "JD" Doe"#.to_string()),
            editor: Some(r#"nvim -c ":normal G" C:\dir"#.to_string()),
            ..GlobalConfig::default()
        };
        config.save().unwrap();
        let loaded = GlobalConfig::load().unwrap();
        set_home_override(None);

        assert_eq!(loaded.user_name, config.user_name);
        assert_eq!(loaded.editor, config.editor);
        assert_eq!(loaded.id_pattern, config.id_pattern);
    }
}
