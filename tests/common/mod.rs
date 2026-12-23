//! # Test Harness
//!
//! Provides utilities for integration testing queuestack without affecting user configuration.
//! Uses thread-local storage instead of environment variables to avoid any interference
//! with the user's shell environment.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

// Every test file includes this module, but only uses a part of it
#![allow(dead_code)]

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use assert_cmd::Command;
use queuestack::{commands::InteractiveArgs, set_home_override};
use tempfile::TempDir;

/// Global lock to ensure tests run sequentially.
/// This prevents races when tests change the current directory.
static TEST_LOCK: Mutex<()> = Mutex::new(());

/// Test environment that manages temporary directories for both
/// the "home" directory (for global config) and the project directory.
pub struct TestEnv {
    /// Temporary directory simulating user's home (for ~/.config/queuestack/config)
    pub home_dir: TempDir,
    /// Temporary directory for the project
    pub project_dir: TempDir,
    /// Original current directory to restore on drop
    original_cwd: PathBuf,
    /// Guard for the test lock
    test_guard: std::sync::MutexGuard<'static, ()>,
}

impl TestEnv {
    /// Creates a new test environment with temporary directories.
    ///
    /// Uses thread-local storage to redirect global config (no env var modification).
    /// Changes to the project directory for the duration of the test.
    pub fn new() -> Self {
        // Recover from poisoned mutex (if a previous test panicked while holding the lock)
        let test_guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        let home_dir = TempDir::new().expect("Failed to create temp home dir");
        let project_dir = TempDir::new().expect("Failed to create temp project dir");

        // Save original cwd
        let original_cwd = env::current_dir().expect("Failed to get current dir");

        // Set up test environment using thread-local (NOT env vars)
        set_home_override(Some(home_dir.path().to_path_buf()));
        env::set_current_dir(project_dir.path()).expect("Failed to change to project dir");

        Self {
            home_dir,
            project_dir,
            original_cwd,
            test_guard,
        }
    }

    /// Returns the path to the project directory.
    pub fn project_path(&self) -> &Path {
        self.project_dir.path()
    }

    /// Returns the path where global config would be stored.
    pub fn global_config_path(&self) -> PathBuf {
        self.home_dir
            .path()
            .join(".config")
            .join("queuestack")
            .join("config")
    }

    /// Returns the path where project config would be stored.
    pub fn project_config_path(&self) -> PathBuf {
        self.project_dir.path().join(".queuestack")
    }

    /// Returns the path to the stack directory.
    pub fn stack_path(&self) -> PathBuf {
        self.project_dir.path().join("queuestack")
    }

    /// Returns the path to the archive directory.
    pub fn archive_path(&self) -> PathBuf {
        self.stack_path().join(".archive")
    }

    /// Returns the path to the template directory.
    pub fn template_path(&self) -> PathBuf {
        self.stack_path().join(".templates")
    }

    /// Creates a global config file with the given content.
    pub fn write_global_config(&self, content: &str) {
        let path = self.global_config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("Failed to create global config directory");
        }
        fs::write(path, content).expect("Failed to write global config");
    }

    /// Creates a project config file with the given content.
    pub fn write_project_config(&self, content: &str) {
        fs::write(self.project_config_path(), content).expect("Failed to write project config");
    }

    /// Reads the global config file content.
    pub fn read_global_config(&self) -> String {
        fs::read_to_string(self.global_config_path()).unwrap_or_default()
    }

    /// Lists all files in the stack directory (non-recursive).
    pub fn list_stack_files(&self) -> Vec<PathBuf> {
        self.list_files_in(&self.stack_path())
    }

    /// Lists all files in the archive directory (recursive, including categories).
    pub fn list_archive_files(&self) -> Vec<PathBuf> {
        self.list_files_recursive(&self.archive_path())
    }

    /// Lists all files in the template directory (recursive, including categories).
    pub fn list_template_files(&self) -> Vec<PathBuf> {
        self.list_files_recursive(&self.template_path())
    }

    /// Lists all .md files in a directory recursively.
    fn list_files_recursive(&self, dir: &Path) -> Vec<PathBuf> {
        if !dir.exists() {
            return Vec::new();
        }
        walkdir::WalkDir::new(dir)
            .min_depth(1)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "md"))
            .map(|e| e.into_path())
            .collect()
    }

    /// Lists all .md files in a directory (non-recursive).
    fn list_files_in(&self, dir: &Path) -> Vec<PathBuf> {
        if !dir.exists() {
            return Vec::new();
        }
        fs::read_dir(dir)
            .expect("Failed to read directory")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "md"))
            .collect()
    }

    /// Lists all .md files in a category subdirectory.
    pub fn list_category_files(&self, category: &str) -> Vec<PathBuf> {
        self.list_files_in(&self.stack_path().join(category))
    }

    /// Counts total items across all locations.
    pub fn count_all_items(&self) -> usize {
        let stack_count = self.count_items_recursive(&self.stack_path());
        stack_count
    }

    /// Counts .md files recursively in a directory.
    fn count_items_recursive(&self, dir: &Path) -> usize {
        if !dir.exists() {
            return 0;
        }
        walkdir::WalkDir::new(dir)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "md"))
            .count()
    }

    /// Reads an item file by its path and returns the content.
    pub fn read_item(&self, path: &Path) -> String {
        fs::read_to_string(path).expect("Failed to read item file")
    }

    /// Finds an item file by partial ID match.
    pub fn find_item_by_id(&self, partial_id: &str) -> Option<PathBuf> {
        walkdir::WalkDir::new(self.stack_path())
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "md"))
            .map(|e| e.into_path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.to_lowercase().contains(&partial_id.to_lowercase()))
            })
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        // Restore original working directory first
        let _ = env::set_current_dir(&self.original_cwd);

        // Clear the thread-local home override
        set_home_override(None);
    }
}

// =============================================================================
// Test Setup Helpers
// =============================================================================

/// Interactive flags as given by `--no-interactive`.
pub const NO_INTERACTIVE: InteractiveArgs = InteractiveArgs {
    interactive: false,
    no_interactive: true,
};

/// Creates a command that runs the binary in the test environment.
pub fn qs_cmd(env: &TestEnv) -> Command {
    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("qs"));
    cmd.current_dir(env.project_dir.path());
    cmd.env("HOME", env.home_dir.path());
    // Set by git in the pre-commit hook, where they refer to the repo of queuestack itself
    for variable in ["GIT_INDEX_FILE", "GIT_DIR", "GIT_WORK_TREE"] {
        cmd.env_remove(variable);
    }
    // Git reads its global ignore file from there
    cmd.env("XDG_CONFIG_HOME", env.home_dir.path().join(".config"));
    cmd
}

/// Runs the binary and returns what it prints. Fails if it doesn't succeed.
pub fn qs_stdout(env: &TestEnv, args: &[&str]) -> String {
    let output = qs_cmd(env).args(args).assert().success();
    String::from_utf8(output.get_output().stdout.clone()).unwrap()
}

/// Creates a fully initialized test environment with default global config.
pub fn setup_test_env() -> TestEnv {
    let env = TestEnv::new();
    env.write_global_config(&GlobalConfigBuilder::new().build());
    queuestack::commands::init().expect("init should succeed");
    env
}

/// Creates a fully initialized test environment with non-interactive mode.
///
/// Useful for tests that need to avoid interactive prompts.
pub fn setup_test_env_non_interactive() -> TestEnv {
    let env = TestEnv::new();
    env.write_global_config(&GlobalConfigBuilder::new().interactive(false).build());
    queuestack::commands::init().expect("init should succeed");
    env
}

// =============================================================================
// Git Remote Helpers
// =============================================================================

/// A project that is a clone of a bare remote, and a second clone to push changes from.
pub struct RemoteEnv {
    /// The project
    pub env: TestEnv,
    /// Contains the remote and the clone of the teammate
    dir: TempDir,
}

impl RemoteEnv {
    /// Creates the remote with a project and the given items, and clones it.
    ///
    /// `add_items` gets the stack directory of the teammate.
    pub fn new(add_items: impl FnOnce(&Path)) -> Self {
        let env = TestEnv::new();
        env.write_global_config(&GlobalConfigBuilder::new().interactive(false).build());
        isolate_git(&env);

        let dir = TempDir::new().expect("Failed to create temp remote dir");
        let remote = Self { env, dir };
        git(
            remote.dir.path(),
            &["init", "--quiet", "--bare", "-b", "main", "remote.git"],
        );
        remote.clone_to(&remote.teammate());
        fs::write(remote.teammate().join(".queuestack"), "").expect("Failed to write config");
        fs::write(remote.teammate().join("other.txt"), "other").expect("Failed to write file");
        add_items(&remote.teammate().join("queuestack"));
        remote.push();
        remote.clone_to(remote.env.project_path());
        remote
    }

    fn clone_to(&self, path: &Path) {
        let path = path.to_str().unwrap();
        git(self.dir.path(), &["clone", "--quiet", "remote.git", path]);
        git(Path::new(path), &["config", "user.name", "Test User"]);
        git(
            Path::new(path),
            &["config", "user.email", "test@example.com"],
        );
    }

    /// Returns the path to the bare remote.
    pub fn bare_repo(&self) -> PathBuf {
        self.dir.path().join("remote.git")
    }

    /// Returns the path to the teammate's clone.
    pub fn teammate(&self) -> PathBuf {
        self.dir.path().join("teammate")
    }

    /// Runs the binary in the teammate's clone.
    pub fn teammate_qs(&self, args: &[&str]) {
        qs_cmd(&self.env)
            .current_dir(self.teammate())
            .args(args)
            .assert()
            .success();
    }

    /// Commits and pushes all changes of the teammate.
    pub fn push(&self) {
        commit_all(&self.teammate());
        git(&self.teammate(), &["push", "--quiet", "origin", "main"]);
    }

    /// Updates the project's remote-tracking branch, without using the code under test.
    pub fn plain_fetch(&self) {
        git(self.env.project_path(), &["fetch", "--quiet"]);
    }
}

/// Keeps git in this process away from the user's config and the repo a pre-commit hook runs in.
///
/// Needs a `TestEnv`, so that no other test runs at the same time.
pub fn isolate_git(env: &TestEnv) {
    env::set_var("XDG_CONFIG_HOME", env.home_dir.path().join(".config"));
    env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
    env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    for variable in ["GIT_INDEX_FILE", "GIT_DIR", "GIT_WORK_TREE"] {
        env::remove_var(variable);
    }
}

/// Commits all changes in a repo.
pub fn commit_all(repo: &Path) {
    git(repo, &["add", "--all"]);
    git(repo, &["commit", "--quiet", "-m", "Change items"]);
}

/// Runs a git command and returns what it prints. Fails if it doesn't succeed.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("Failed to run git");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

// =============================================================================
// Config Builder Helpers
// =============================================================================

/// Helper to build TOML config lines from optional values.
struct ConfigLines(Vec<String>);

impl ConfigLines {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn add_string(&mut self, key: &str, value: Option<&str>) {
        if let Some(v) = value {
            self.0.push(format!("{key} = \"{v}\""));
        }
    }

    fn add_bool(&mut self, key: &str, value: Option<bool>) {
        if let Some(v) = value {
            self.0.push(format!("{key} = {v}"));
        }
    }

    fn build(self) -> String {
        self.0.join("\n")
    }
}

/// Builder for creating test configurations.
pub struct GlobalConfigBuilder {
    user_name: Option<String>,
    use_git_user: bool,
    editor: Option<String>,
    interactive: bool,
    id_pattern: String,
    stack_dir: Option<String>,
    archive_dir: Option<String>,
    template_dir: Option<String>,
}

impl Default for GlobalConfigBuilder {
    fn default() -> Self {
        Self {
            user_name: Some("Test User".to_string()),
            use_git_user: false,
            editor: Some("true".to_string()), // no-op editor
            interactive: true,
            id_pattern: "%y%m%d-%T%RRR".to_string(),
            stack_dir: None,
            archive_dir: None,
            template_dir: None,
        }
    }
}

impl GlobalConfigBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn user_name(mut self, name: impl Into<String>) -> Self {
        self.user_name = Some(name.into());
        self
    }

    pub fn use_git_user(mut self, use_git: bool) -> Self {
        self.use_git_user = use_git;
        self
    }

    pub fn editor(mut self, editor: impl Into<String>) -> Self {
        self.editor = Some(editor.into());
        self
    }

    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    pub fn id_pattern(mut self, pattern: impl Into<String>) -> Self {
        self.id_pattern = pattern.into();
        self
    }

    pub fn stack_dir(mut self, dir: impl Into<String>) -> Self {
        self.stack_dir = Some(dir.into());
        self
    }

    pub fn archive_dir(mut self, dir: impl Into<String>) -> Self {
        self.archive_dir = Some(dir.into());
        self
    }

    pub fn template_dir(mut self, dir: impl Into<String>) -> Self {
        self.template_dir = Some(dir.into());
        self
    }

    pub fn build(&self) -> String {
        let mut lines = ConfigLines::new();
        lines.add_string("user_name", self.user_name.as_deref());
        lines.add_bool("use_git_user", Some(self.use_git_user));
        lines.add_string("editor", self.editor.as_deref());
        lines.add_bool("interactive", Some(self.interactive));
        lines.add_string("id_pattern", Some(&self.id_pattern));
        lines.add_string("stack_dir", self.stack_dir.as_deref());
        lines.add_string("archive_dir", self.archive_dir.as_deref());
        lines.add_string("template_dir", self.template_dir.as_deref());
        lines.build()
    }
}

/// Builder for creating project configurations.
///
/// All fields are optional - project config values override global config.
pub struct ProjectConfigBuilder {
    user_name: Option<String>,
    use_git_user: Option<bool>,
    editor: Option<String>,
    interactive: Option<bool>,
    id_pattern: Option<String>,
    stack_dir: Option<String>,
    archive_dir: Option<String>,
    template_dir: Option<String>,
}

impl Default for ProjectConfigBuilder {
    fn default() -> Self {
        Self {
            user_name: None,
            use_git_user: None,
            editor: None,
            interactive: None,
            id_pattern: None,
            stack_dir: Some("queuestack".to_string()),
            archive_dir: Some("archive".to_string()),
            template_dir: None,
        }
    }
}

impl ProjectConfigBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn user_name(mut self, name: impl Into<String>) -> Self {
        self.user_name = Some(name.into());
        self
    }

    pub fn use_git_user(mut self, use_git: bool) -> Self {
        self.use_git_user = Some(use_git);
        self
    }

    pub fn editor(mut self, editor: impl Into<String>) -> Self {
        self.editor = Some(editor.into());
        self
    }

    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = Some(interactive);
        self
    }

    pub fn id_pattern(mut self, pattern: impl Into<String>) -> Self {
        self.id_pattern = Some(pattern.into());
        self
    }

    pub fn stack_dir(mut self, dir: impl Into<String>) -> Self {
        self.stack_dir = Some(dir.into());
        self
    }

    pub fn archive_dir(mut self, dir: impl Into<String>) -> Self {
        self.archive_dir = Some(dir.into());
        self
    }

    pub fn template_dir(mut self, dir: impl Into<String>) -> Self {
        self.template_dir = Some(dir.into());
        self
    }

    pub fn build(&self) -> String {
        let mut lines = ConfigLines::new();
        lines.add_string("user_name", self.user_name.as_deref());
        lines.add_bool("use_git_user", self.use_git_user);
        lines.add_string("editor", self.editor.as_deref());
        lines.add_bool("interactive", self.interactive);
        lines.add_string("id_pattern", self.id_pattern.as_deref());
        lines.add_string("stack_dir", self.stack_dir.as_deref());
        lines.add_string("archive_dir", self.archive_dir.as_deref());
        lines.add_string("template_dir", self.template_dir.as_deref());
        lines.build()
    }
}

/// Creates test item file content with optional attachments.
///
/// Use `None` for attachments when not needed, or `Some(&[...])` to include them.
pub fn make_item_content(
    id: &str,
    title: &str,
    status: &str,
    labels: &[&str],
    category: Option<&str>,
    attachments: Option<&[&str]>,
) -> String {
    let labels_yaml = if labels.is_empty() {
        "[]".to_string()
    } else {
        format!(
            "\n{}",
            labels
                .iter()
                .map(|l| format!("  - {}", l))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };

    let category_yaml = match category {
        Some(cat) => format!("category: {cat}"),
        None => "category: ~".to_string(),
    };

    let attachments_yaml = match attachments {
        Some(att) if !att.is_empty() => format!(
            "attachments:\n{}",
            att.iter()
                .map(|a| format!("  - {}", a))
                .collect::<Vec<_>>()
                .join("\n")
        ),
        _ => String::new(),
    };

    format!(
        r#"---
id: {id}
title: {title}
author: Test User
created_at: 2026-01-09T12:00:00Z
status: {status}
labels: {labels_yaml}
{category_yaml}
{attachments_yaml}
---

Test item body.
"#
    )
}

/// Creates an item file directly in the test environment.
pub fn create_test_item(
    env: &TestEnv,
    id: &str,
    title: &str,
    status: &str,
    labels: &[&str],
    category: Option<&str>,
) -> PathBuf {
    let content = make_item_content(id, title, status, labels, category, None);
    write_test_item(&env.stack_path(), id, title, category, &content)
}

/// Creates a closed item file directly in the archive.
pub fn create_archived_item(
    env: &TestEnv,
    id: &str,
    title: &str,
    labels: &[&str],
    category: Option<&str>,
) -> PathBuf {
    let content = make_item_content(id, title, "closed", labels, category, None);
    write_test_item(&env.archive_path(), id, title, category, &content)
}

/// Creates a template file directly in the test environment.
pub fn create_test_template(
    env: &TestEnv,
    id: &str,
    title: &str,
    labels: &[&str],
    category: Option<&str>,
) -> PathBuf {
    let content = make_item_content(id, title, "template", labels, category, None);
    write_test_item(&env.template_path(), id, title, category, &content)
}

/// Writes an item file and returns its path.
pub fn write_test_item(
    root: &Path,
    id: &str,
    title: &str,
    category: Option<&str>,
    content: &str,
) -> PathBuf {
    let slug = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>();
    let dir = category.map_or_else(|| root.to_path_buf(), |cat| root.join(cat));
    fs::create_dir_all(&dir).expect("Failed to create directory");

    let path = dir.join(format!("{id}-{slug}.md"));
    fs::write(&path, content).expect("Failed to write item file");
    path
}

// =============================================================================
// Attachment Test Helpers
// =============================================================================

impl TestEnv {
    /// Creates a test file that can be attached.
    pub fn create_test_file(&self, name: &str, content: &str) -> PathBuf {
        let path = self.project_dir.path().join(name);
        fs::write(&path, content).expect("Failed to write test file");
        path
    }

    /// Returns the attachment directory path for an item file.
    pub fn attachment_dir_for_item(item_path: &Path) -> PathBuf {
        let stem = item_path.file_stem().unwrap_or_default();
        item_path.with_file_name(format!("{}.attachments", stem.to_string_lossy()))
    }

    /// Lists attachment files in the `.attachments/` directory for an item.
    fn list_attachment_files_for_item(&self, item_path: &Path) -> Vec<PathBuf> {
        let attachment_dir = Self::attachment_dir_for_item(item_path);
        if !attachment_dir.exists() {
            return Vec::new();
        }

        fs::read_dir(&attachment_dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect()
    }

    /// Lists attachment files for an item by ID prefix (excludes archive).
    pub fn list_attachment_files(&self, item_id: &str) -> Vec<PathBuf> {
        // Find the item file first (excluding archive)
        let archive = self.archive_path();
        let item_path = walkdir::WalkDir::new(self.stack_path())
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "md"))
            .map(|e| e.into_path())
            .filter(|p| !p.starts_with(&archive)) // Exclude archive
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.to_lowercase().contains(&item_id.to_lowercase()))
            });

        item_path
            .map(|p| self.list_attachment_files_for_item(&p))
            .unwrap_or_default()
    }

    /// Lists attachment files in the archive directory for an item ID.
    pub fn list_archive_attachment_files(&self, item_id: &str) -> Vec<PathBuf> {
        // Find the item in archive
        let archive_items = self.list_archive_files();
        for item_path in archive_items {
            if item_path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.to_lowercase().contains(&item_id.to_lowercase()))
            {
                return self.list_attachment_files_for_item(&item_path);
            }
        }
        Vec::new()
    }
}

/// Creates a test item with pre-existing attachments.
///
/// Attachments are stored in a sibling `.attachments/` directory.
/// Attachment names in the list should use the new format: `{counter}-{name}.{ext}`
pub fn create_test_item_with_attachments(
    env: &TestEnv,
    id: &str,
    title: &str,
    status: &str,
    attachments: &[&str],
    category: Option<&str>,
) -> PathBuf {
    let content = make_item_content(id, title, status, &[], category, Some(attachments));
    let item_path = write_test_item(&env.stack_path(), id, title, category, &content);

    // Create the attachment directory and files
    let file_attachments: Vec<_> = attachments
        .iter()
        .filter(|a| !a.starts_with("http://") && !a.starts_with("https://"))
        .collect();

    if !file_attachments.is_empty() {
        let attachment_dir = item_path.with_extension("attachments");
        fs::create_dir_all(&attachment_dir).expect("Failed to create attachment directory");

        for attachment in file_attachments {
            let attachment_path = attachment_dir.join(attachment);
            fs::write(&attachment_path, "test attachment content")
                .expect("Failed to write attachment");
        }
    }

    item_path
}
