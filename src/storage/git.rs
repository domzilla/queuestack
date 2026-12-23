//! # Git Integration
//!
//! Detects git repositories and provides git-aware file operations.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{
    ffi::OsStr,
    path::Path,
    process::{Command, Stdio},
};

use anyhow::{bail, Context, Result};

/// Gets the user name from git config (`git config user.name`).
pub fn user_name() -> Option<String> {
    Command::new("git")
        .args(["config", "user.name"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|name| !name.is_empty())
}

/// Runs a git command on files, without any output, and returns whether it succeeded.
///
/// The paths are literal: git would treat characters like `*` and `[` as patterns otherwise.
fn run(args: &[&str], paths: &[&Path]) -> bool {
    Command::new("git")
        .arg("--literal-pathspecs")
        .args(args)
        .arg("--")
        .args(paths.iter().map(AsRef::<OsStr>::as_ref))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Checks if a file is tracked by git.
///
/// Returns `false` if the file is untracked, ignored (via .gitignore or global gitignore),
/// or if we're not in a git repository.
fn is_tracked(path: &Path) -> bool {
    run(&["ls-files", "--error-unmatch"], &[path])
}

/// Moves a file, using `git mv` if tracked, otherwise standard rename.
///
/// Fails if the destination exists, as renaming would replace it.
pub fn move_file(from: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        bail!("File already exists: {}", to.display());
    }

    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory: {}", parent.display()))?;
    }

    if is_tracked(from) && run(&["mv"], &[from, to]) {
        return Ok(());
    }

    std::fs::rename(from, to)
        .with_context(|| format!("Failed to move {} to {}", from.display(), to.display()))
}

/// Removes a file, using `git rm` if tracked, otherwise standard remove.
pub fn remove_file(path: &Path) -> Result<()> {
    if is_tracked(path) && run(&["rm", "-f"], &[path]) {
        return Ok(());
    }

    std::fs::remove_file(path).with_context(|| format!("Failed to remove {}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn test_move_untracked_file_creates_parent_dirs() {
        let dir = tempdir().unwrap();
        let from = dir.path().join("source.txt");
        let to = dir.path().join("subdir/nested/dest.txt");
        fs::write(&from, "content").unwrap();

        move_file(&from, &to).unwrap();

        assert!(!from.exists());
        assert_eq!(fs::read_to_string(&to).unwrap(), "content");
    }

    #[test]
    fn test_move_does_not_overwrite() {
        let dir = tempdir().unwrap();
        let from = dir.path().join("source.txt");
        let to = dir.path().join("dest.txt");
        fs::write(&from, "new").unwrap();
        fs::write(&to, "existing").unwrap();

        assert!(move_file(&from, &to).is_err());

        assert_eq!(fs::read_to_string(&from).unwrap(), "new");
        assert_eq!(fs::read_to_string(&to).unwrap(), "existing");
    }
}
