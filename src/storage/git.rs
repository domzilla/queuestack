//! # Git Integration
//!
//! Detects git repositories and provides git-aware file operations.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{
    ffi::OsStr,
    io::{BufRead, BufReader, Write},
    iter,
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use anyhow::{bail, Context, Error, Result};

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

/// Creates a git command that runs in a directory and never uses the network.
pub(super) fn offline(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("--literal-pathspecs")
        .current_dir(dir)
        // Files in Git LFS are written as pointers instead of being downloaded
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        // Allows no protocol at all, so that objects missing in a partial clone aren't downloaded
        .env("GIT_ALLOW_PROTOCOL", "");
    command
}

/// Runs a git command and returns its output. Fails with git's message.
pub(super) fn output(command: &mut Command, input: &[u8]) -> Result<Vec<u8>> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Failed to run git")?;

    let stdin = child.stdin.take();
    let output = thread::scope(|scope| {
        // Git can print before it has read everything, so writing first could block forever
        scope.spawn(move || stdin.map(|mut stdin| stdin.write_all(input)));
        child.wait_with_output()
    })
    .context("Failed to run git")?;

    if !output.status.success() {
        bail!(error_message(&output.stderr));
    }
    Ok(output.stdout)
}

fn error_message(stderr: &[u8]) -> String {
    let message = String::from_utf8_lossy(stderr).trim().to_string();
    if message.is_empty() {
        "git failed without a message".to_string()
    } else {
        message
    }
}

/// Runs `git fetch` in its own process group, which is ended if stdin is closed before a line
/// was written to it. This also covers the end of this process, no matter how it ends.
///
/// `SIGTERM` lets git remove its lock files.
const FETCH_SCRIPT: &str = r#"
exec 3<&0 </dev/null
{ trap '' TERM; read -r _ <&3 || { kill -TERM 0; sleep 1; kill -KILL 0; }; } >/dev/null 2>&1 &
exec git -c credential.interactive=false fetch --quiet --no-tags --no-write-fetch-head \
    --no-auto-maintenance --no-recurse-submodules -- "$1" 3<&-
"#;

/// How long to wait for the rest of the error message after git has ended.
const MESSAGE_TIMEOUT: Duration = Duration::from_secs(1);

/// Fetches from a remote without ever asking for credentials. Fails with git's message.
///
/// After the timeout, git and its child processes like `ssh` are ended.
pub(super) fn fetch(dir: &Path, remote: &OsStr, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    let result = try_fetch(dir, remote, deadline);

    // Happens if another process fetches at the same time. It has updated the branch by now.
    let is_conflict = |error: &Error| error.to_string().contains("cannot lock ref");
    if result.as_ref().is_err_and(is_conflict) {
        return try_fetch(dir, remote, deadline);
    }
    result
}

fn try_fetch(dir: &Path, remote: &OsStr, deadline: Instant) -> Result<()> {
    let mut child = Command::new("sh")
        .args(["-c", FETCH_SCRIPT, "sh"])
        .arg(remote)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        // The command `false` answers every question with a failure
        .env("GIT_ASKPASS", "false")
        .env("SSH_ASKPASS", "false")
        .env("SSH_ASKPASS_REQUIRE", "force")
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("Failed to run git fetch")?;
    let stdin = child.stdin.take();
    let stderr = child.stderr.take();

    let (line_sender, lines) = mpsc::channel();
    thread::spawn(move || {
        stderr
            .into_iter()
            .flat_map(|stderr| BufReader::new(stderr).split(b'\n'))
            .map_while(Result::ok)
            .try_for_each(|line| line_sender.send(line))
    });
    let (exit_sender, exit) = mpsc::channel();
    thread::spawn(move || exit_sender.send(child.wait()));

    let Ok(status) = exit.recv_timeout(deadline.saturating_duration_since(Instant::now())) else {
        drop(stdin);
        let _ = exit.recv();
        bail!("git fetch timed out");
    };
    if let Some(mut stdin) = stdin {
        let _ = stdin.write_all(b"\n");
    }

    if !status.context("Failed to run git fetch")?.success() {
        // Not until the end of stderr, as a daemon started by git or ssh can keep it open
        let message: Vec<_> = iter::from_fn(|| lines.recv_timeout(MESSAGE_TIMEOUT).ok()).collect();
        bail!(error_message(&message.join(&b'\n')));
    }
    Ok(())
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
