//! # Setup Command
//!
//! One-time setup for queuestack: creates global config and installs shell completions.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use clap::Command;
use clap_complete::Shell;
use owo_colors::OwoColorize;

use super::completions::generate_to_string;
use crate::{
    config::{home_dir, GlobalConfig},
    constants::{
        BASH_COMPLETIONS_DIR, BASH_COMPLETION_FILE, ELVISH_COMPLETIONS_DIR, ELVISH_COMPLETION_FILE,
        FISH_COMPLETIONS_DIR, FISH_COMPLETION_FILE, ZSH_COMPLETIONS_DIR, ZSH_COMPLETION_FILE,
    },
    ui::select_from_list,
};

/// Executes the setup command.
///
/// The `cmd` parameter should be a clone of the CLI command for generating completions.
/// The `shell_override` parameter allows explicit shell specification, bypassing detection.
pub fn execute(cmd: &mut Command, shell_override: Option<Shell>) -> Result<()> {
    eprintln!("{}\n", "Setting up queuestack...".bold());

    setup_global_config()?;
    setup_completions(cmd, shell_override)?;

    eprintln!("\n{} Setup complete!", "✓".green().bold());

    Ok(())
}

/// Creates or updates the global config file
fn setup_global_config() -> Result<()> {
    let path = GlobalConfig::path()?;

    if GlobalConfig::create_default_if_missing()? {
        eprintln!("{} Created global config: {}", "✓".green(), path.display());
        return Ok(());
    }

    eprintln!("Checking global config: {}", path.display());
    let validation = GlobalConfig::update_if_needed()?;

    if validation.has_changes() {
        for field in &validation.missing {
            eprintln!("  {} Added: {}", "✓".green(), field);
        }
        for field in &validation.invalid {
            eprintln!("  {} Removed unknown: {}", "✓".green(), field);
        }
        for (old, new) in &validation.migrated {
            eprintln!("  {} Migrated: {} → {}", "✓".green(), old, new);
        }
        eprintln!("  {} Config updated", "↳".cyan());
    } else {
        eprintln!("  {} Config is up-to-date", "✓".green());
    }

    Ok(())
}

/// Detects the user's shell or prompts them to select one.
///
/// Detection uses `$SHELL` (the user's configured login shell). If detection
/// fails or the shell is unrecognized, prompts the user interactively.
/// Returns `None` if the user cancels the selection.
fn detect_or_prompt_shell() -> Result<Option<Shell>> {
    let shell_path = env::var("SHELL").unwrap_or_default();
    let name = shell_path.rsplit('/').next().unwrap_or_default();

    // A login shell can have a prefix (e.g., "-zsh")
    match name.strip_prefix('-').unwrap_or(name) {
        "zsh" => Ok(Some(Shell::Zsh)),
        "bash" => Ok(Some(Shell::Bash)),
        "fish" => Ok(Some(Shell::Fish)),
        "elvish" => Ok(Some(Shell::Elvish)),
        "powershell" | "pwsh" => Ok(Some(Shell::PowerShell)),
        _ => prompt_shell_selection(),
    }
}

/// Prompts the user to select their shell interactively.
/// Returns `None` if the user cancels the selection.
fn prompt_shell_selection() -> Result<Option<Shell>> {
    let shells = [
        Shell::Zsh,
        Shell::Bash,
        Shell::Fish,
        Shell::Elvish,
        Shell::PowerShell,
    ];
    let selection = select_from_list("Which shell do you use?", &shells)?;
    Ok(selection.map(|index| shells[index]))
}

/// Returns the completion file path for shells that have a directory for them
fn get_completion_path(shell: Shell) -> Result<Option<PathBuf>> {
    let (dir, file) = match shell {
        Shell::Zsh => (ZSH_COMPLETIONS_DIR, ZSH_COMPLETION_FILE),
        Shell::Bash => (BASH_COMPLETIONS_DIR, BASH_COMPLETION_FILE),
        Shell::Fish => (FISH_COMPLETIONS_DIR, FISH_COMPLETION_FILE),
        Shell::Elvish => (ELVISH_COMPLETIONS_DIR, ELVISH_COMPLETION_FILE),
        _ => return Ok(None),
    };
    Ok(Some(home_dir()?.join(dir).join(file)))
}

/// Sets up shell completions for the specified or detected shell.
fn setup_completions(cmd: &mut Command, shell_override: Option<Shell>) -> Result<()> {
    let shell = match shell_override {
        Some(shell) => shell,
        None => match detect_or_prompt_shell()? {
            Some(shell) => shell,
            None => return Ok(()),
        },
    };

    let Some(install_path) = get_completion_path(shell)? else {
        print_manual_instructions(shell);
        return Ok(());
    };

    if let Some(parent) = install_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory: {}", parent.display()))?;
    }
    fs::write(&install_path, generate_to_string(shell, cmd))
        .with_context(|| format!("Failed to write completions: {}", install_path.display()))?;

    eprintln!(
        "{} Installed {shell} completions: {}",
        "✓".green(),
        install_path.display()
    );
    print_activation_instructions(shell, &install_path);

    Ok(())
}

/// Prints instructions for activating completions
fn print_activation_instructions(shell: Shell, install_path: &Path) {
    match shell {
        Shell::Zsh => {
            eprintln!("\n  {} To enable completions, add to ~/.zshrc:", "→".cyan());
            eprintln!(
                "    {}",
                r"fpath=(~/.zfunc $fpath) && autoload -Uz compinit && compinit".dimmed()
            );
            eprintln!(
                "    {}",
                "Then restart your shell or run: source ~/.zshrc".dimmed()
            );
        }
        Shell::Bash => {
            eprintln!(
                "\n  {} Completions installed. If not auto-loaded, add to ~/.bashrc:",
                "→".cyan(),
            );
            eprintln!(
                "    {}",
                format!("source {}", install_path.display()).dimmed()
            );
        }
        Shell::Fish => {
            eprintln!(
                "\n  {} Completions will be loaded automatically on next shell start.",
                "→".cyan(),
            );
        }
        Shell::Elvish => {
            eprintln!("\n  {} Add to ~/.config/elvish/rc.elv:", "→".cyan(),);
            eprintln!("    {}", "use qs".dimmed());
        }
        _ => {}
    }
}

/// Prints instructions for shells without auto-install
fn print_manual_instructions(shell: Shell) {
    eprintln!("\n  {} Manual setup required for {shell}", "→".cyan());

    match shell {
        Shell::PowerShell => {
            eprintln!("    Add to your PowerShell profile ($PROFILE):");
            eprintln!(
                "    {}",
                "Invoke-Expression (& qs completions powershell | Out-String)".dimmed()
            );
        }
        _ => {
            eprintln!(
                "    Run: {} {} > <completions-file>",
                "qs completions".green(),
                shell.cyan()
            );
        }
    }
}
