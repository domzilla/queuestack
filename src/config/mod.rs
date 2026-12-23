//! # Configuration
//!
//! Merged configuration system combining global (~/.config/queuestack/config) and project
//! (.queuestack) settings. Project settings override global settings when specified.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

pub mod global;
pub mod project;

use std::path::{Path, PathBuf};

use anyhow::Result;

pub use self::{
    global::{home_dir, set_home_override, ConfigValidation, GlobalConfig},
    project::ProjectConfig,
};
use crate::storage::git;

/// Merged configuration with project settings overriding global
#[derive(Debug, Clone)]
pub struct Config {
    /// Global configuration (private - use resolution methods)
    global: GlobalConfig,

    /// Project configuration (private - use resolution methods)
    project: ProjectConfig,

    /// Resolved project root path
    project_root: PathBuf,
}

impl Config {
    /// Loads configuration from both global and project sources
    pub fn load() -> Result<Self> {
        let global = GlobalConfig::load()?;

        let project_root = ProjectConfig::find_project_root().ok_or_else(|| {
            anyhow::anyhow!("Not in a queuestack project (no .queuestack file found)")
        })?;

        let project = ProjectConfig::load(&project_root)?;

        Ok(Self {
            global,
            project,
            project_root,
        })
    }

    /// Creates a config for initialization (no existing project required)
    pub fn for_init() -> Result<Self> {
        let global = GlobalConfig::load()?;
        let project_root = std::env::current_dir()
            .map_err(|e| anyhow::anyhow!("Cannot get current directory: {e}"))?;
        let project = ProjectConfig::default();

        Ok(Self {
            global,
            project,
            project_root,
        })
    }

    /// Returns the same configuration for a copy of the stack in another place
    #[must_use]
    pub fn with_stack(&self, project_root: PathBuf, stack_dir: String) -> Self {
        let mut config = self.clone();
        config.project_root = project_root;
        config.project.stack_dir = Some(stack_dir);
        config
    }

    // -------------------------------------------------------------------------
    // Resolution methods: project overrides global
    // -------------------------------------------------------------------------

    /// Returns the effective ID pattern (project overrides global)
    pub fn id_pattern(&self) -> &str {
        self.project
            .id_pattern
            .as_deref()
            .unwrap_or(&self.global.id_pattern)
    }

    /// Returns the effective queuestack directory name (project overrides global)
    pub fn stack_dir(&self) -> &str {
        self.project
            .stack_dir
            .as_deref()
            .unwrap_or_else(|| self.global.stack_dir())
    }

    /// Returns the effective archive directory name (project overrides global)
    pub fn archive_dir(&self) -> &str {
        self.project
            .archive_dir
            .as_deref()
            .unwrap_or_else(|| self.global.archive_dir())
    }

    /// Returns the effective template directory name (project overrides global)
    pub fn template_dir(&self) -> &str {
        self.project
            .template_dir
            .as_deref()
            .unwrap_or_else(|| self.global.template_dir())
    }

    /// Returns the effective `use_git_user` setting (project overrides global)
    pub fn use_git_user(&self) -> bool {
        self.project
            .use_git_user
            .unwrap_or(self.global.use_git_user)
    }

    /// Whether interactive mode is enabled (project overrides global)
    pub fn interactive(&self) -> bool {
        self.project.interactive.unwrap_or(self.global.interactive)
    }

    /// Returns the effective user name (project overrides global)
    pub fn user_name(&self) -> Option<String> {
        self.project
            .user_name
            .clone()
            .or_else(|| self.global.user_name.clone())
            .or_else(|| self.use_git_user().then(git::user_name).flatten())
    }

    /// Returns the effective user name, prompting for it if that's allowed.
    /// Falls back to: config `user_name` -> git `user.name` -> prompt -> error
    pub fn user_name_or_prompt(&mut self, can_prompt: bool) -> Result<String> {
        if let Some(name) = self.user_name() {
            return Ok(name);
        }

        if can_prompt {
            if let Some(name) = self.global.prompt_and_save_user_name()? {
                return Ok(name);
            }
        }

        anyhow::bail!(
            "No user name available. Set user_name in ~/.config/queuestack/config or configure git user.name"
        )
    }

    /// Returns the effective editor command (project overrides global)
    pub fn editor(&self) -> Option<String> {
        first_command([
            self.project.editor.clone(),
            self.global.editor.clone(),
            std::env::var("VISUAL").ok(),
            std::env::var("EDITOR").ok(),
        ])
    }

    // -------------------------------------------------------------------------
    // Path helpers
    // -------------------------------------------------------------------------

    /// Returns the project root path
    pub fn project_root(&self) -> &Path {
        &self.project_root
    }

    /// Returns the queuestack directory path
    pub fn stack_path(&self) -> PathBuf {
        self.project_root.join(self.stack_dir())
    }

    /// Returns the archive directory path
    pub fn archive_path(&self) -> PathBuf {
        self.stack_path().join(self.archive_dir())
    }

    /// Returns the template directory path
    pub fn template_path(&self) -> PathBuf {
        self.stack_path().join(self.template_dir())
    }

    /// Returns path relative to project root
    pub fn relative_path(&self, path: &Path) -> PathBuf {
        path.strip_prefix(&self.project_root)
            .map_or_else(|_| path.to_path_buf(), Path::to_path_buf)
    }
}

/// Returns the first command that is set. Environment variables can be set, but empty.
fn first_command(commands: [Option<String>; 4]) -> Option<String> {
    commands
        .into_iter()
        .flatten()
        .find(|command| !command.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blank_commands_are_skipped() {
        let command = |command: &str| Some(command.to_string());
        assert_eq!(
            first_command([None, command(""), command(" "), command("nvim")]),
            command("nvim")
        );
        assert_eq!(first_command([None, command(""), None, None]), None);
    }
}
