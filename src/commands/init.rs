//! # Init Command
//!
//! Initializes a new queuestack project in the current directory.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{fs, path::Path};

use anyhow::{Context, Result};

use crate::{
    color::Colorize,
    config::{project::PROJECT_CONFIG_FILE, Config, ProjectConfig},
};

/// Executes the init command.
pub fn execute() -> Result<()> {
    let config = Config::for_init()?;

    let config_path = config.project_root().join(PROJECT_CONFIG_FILE);
    if config_path.exists() {
        anyhow::bail!(
            "Project already initialized (found {})",
            config_path.display()
        );
    }

    ProjectConfig::save_with_comments(config.project_root())?;

    let stack_path = config.stack_path();
    create_directory("queuestack", &stack_path)?;
    create_directory("archive", &config.archive_path())?;
    create_directory("template", &config.template_path())?;

    println!("{} Initialized queuestack project", "✓".green());
    println!("  {} {}", "Config:".dimmed(), config_path.display());
    println!("  {} {}", "Items:".dimmed(), stack_path.display());

    Ok(())
}

fn create_directory(name: &str, path: &Path) -> Result<()> {
    fs::create_dir_all(path)
        .with_context(|| format!("Failed to create {name} directory: {}", path.display()))
}
