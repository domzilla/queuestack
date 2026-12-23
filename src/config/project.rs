//! # Project Configuration
//!
//! Handles the project-level configuration stored at `.queuestack` in the project root.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::Deserialize;

/// Project configuration file name
pub const PROJECT_CONFIG_FILE: &str = ".queuestack";

/// Project configuration stored at .queuestack in project root
///
/// All fields are optional. When not set, values fall back to global config.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProjectConfig {
    /// User's display name (overrides global)
    pub user_name: Option<String>,

    /// Whether to use git config user.name as fallback (overrides global)
    pub use_git_user: Option<bool>,

    /// Editor command (overrides global)
    pub editor: Option<String>,

    /// Whether to enable interactive mode (overrides global)
    pub interactive: Option<bool>,

    /// ID pattern override (overrides global)
    pub id_pattern: Option<String>,

    /// Directory name for storing items (overrides global)
    pub stack_dir: Option<String>,

    /// Directory name for archived items (overrides global)
    pub archive_dir: Option<String>,

    /// Directory name for templates (overrides global)
    pub template_dir: Option<String>,
}

impl ProjectConfig {
    /// Finds the project root by searching for .queuestack file upward
    pub fn find_project_root() -> Option<PathBuf> {
        let mut current = env::current_dir().ok()?;

        loop {
            if current.join(PROJECT_CONFIG_FILE).exists() {
                return Some(current);
            }

            if !current.pop() {
                return None;
            }
        }
    }

    /// Returns the path to the project config file
    pub fn path(project_root: &Path) -> PathBuf {
        project_root.join(PROJECT_CONFIG_FILE)
    }

    /// Loads the project config from .queuestack in the given directory
    pub fn load(project_root: &Path) -> Result<Self> {
        let path = Self::path(project_root);
        let content = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read project config: {}", path.display()))?;

        toml::from_str(&content)
            .with_context(|| format!("Failed to parse project config: {}", path.display()))
    }

    /// Saves project config with detailed comments for all options.
    ///
    /// All options are commented out by default, falling back to global config.
    /// This allows users to selectively override only what they need.
    pub fn save_with_comments(project_root: &Path) -> Result<()> {
        let path = Self::path(project_root);

        let content = r#"# queuestack Project Configuration
# This file configures queuestack for this specific project.
# All settings here override the global config (~/.config/queuestack/config).
# Location: <project-root>/.queuestack

# User's display name for item authorship.
# If not set, falls back to global config.
# user_name = "Your Name"

# Whether to use `git config user.name` as a fallback.
# If not set, falls back to global config.
# use_git_user = true

# Editor command to open when creating new items.
# If not set, falls back to global config.
# editor = "nvim"

# Whether to enable interactive mode (opens editor, shows selection dialogs).
# If not set, falls back to global config.
# interactive = true

# Pattern for generating unique item IDs.
# If not set, falls back to global config.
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
# id_pattern = "%y%m%d-%T%RRR"

# Directory name for storing items (relative to project root).
# If not set, falls back to global config (default: "queuestack").
# stack_dir = "queuestack"

# Subdirectory name for archived (closed) items within the queuestack directory.
# If not set, falls back to global config (default: ".archive").
# archive_dir = ".archive"

# Subdirectory name for templates within the queuestack directory.
# If not set, falls back to global config (default: ".templates").
# template_dir = ".templates"
"#;

        fs::write(&path, content)
            .with_context(|| format!("Failed to write project config: {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_config() {
        let toml = r#"
stack_dir = "issues"
archive_dir = "done"
id_pattern = "%y%j-%RRR"
user_name = "Test User"
interactive = false
"#;
        let config: ProjectConfig = toml::from_str(toml).unwrap();
        assert_eq!(config.stack_dir, Some("issues".to_string()));
        assert_eq!(config.archive_dir, Some("done".to_string()));
        assert_eq!(config.id_pattern, Some("%y%j-%RRR".to_string()));
        assert_eq!(config.user_name, Some("Test User".to_string()));
        assert_eq!(config.interactive, Some(false));
    }

    #[test]
    fn test_parse_minimal_config() {
        // Empty config should work - all fields are optional
        let toml = "";
        let config: ProjectConfig = toml::from_str(toml).unwrap();
        assert!(config.stack_dir.is_none());
        assert!(config.archive_dir.is_none());
    }
}
