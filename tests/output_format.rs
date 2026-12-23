//! # Output Format Tests
//!
//! Tests that all non-interactive list outputs are plain, scriptable,
//! line-separated lists without headers or explanatory messages.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use std::{fs, path::Path};

use common::{
    create_archived_item, create_test_item, create_test_item_with_attachments,
    create_test_template, make_item_content, qs_cmd, qs_stdout, setup_test_env_non_interactive,
    write_test_item, RemoteEnv,
};
use predicates::prelude::*;

// =============================================================================
// Helper Functions
// =============================================================================

// =============================================================================
// list --no-interactive Output Tests
// =============================================================================

#[test]
fn test_list_items_output_plain_paths() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260102-BBB", "Second Task", "open", &[], None);
    create_test_item(&env, "260101-AAA", "First Task", "open", &[], Some("bugs"));

    assert_eq!(
        qs_stdout(&env, &["list", "--no-interactive"]),
        "queuestack/bugs/260101-AAA-first-task.md\nqueuestack/260102-BBB-second-task.md\n"
    );
}

#[test]
fn test_list_items_empty_no_extra_output() {
    let env = setup_test_env_non_interactive();

    // Empty list should just print "No items found." - nothing else
    qs_cmd(&env)
        .args(["list", "--no-interactive"])
        .assert()
        .success()
        .stdout(predicate::str::is_match(r"^No items found\.\n$").unwrap());
}

// =============================================================================
// --remote --no-interactive Output Tests
// =============================================================================

#[test]
fn test_remote_items_output_absolute_paths() {
    let remote = RemoteEnv::new(|_| {});
    let stack = remote.teammate().join("queuestack");
    for (id, status, root) in [
        ("260101-AAA", "open", stack.clone()),
        ("260102-BBB", "open", stack.clone()),
        ("260103-CCC", "closed", stack.join(".archive")),
        ("260104-DDD", "template", stack.join(".templates")),
    ] {
        let content = make_item_content(id, "Task", status, &[], None, None);
        write_test_item(&root, id, "Task", Some("bugs"), &content);
    }
    remote.push();
    remote.plain_fetch();

    for (args, expected) in [
        (
            &["list"][..],
            &["bugs/260101-AAA-task.md", "bugs/260102-BBB-task.md"][..],
        ),
        (
            &["search", "task"],
            &["bugs/260101-AAA-task.md", "bugs/260102-BBB-task.md"],
        ),
        (&["list", "--closed"], &[".archive/bugs/260103-CCC-task.md"]),
        (
            &["list", "--templates"],
            &[".templates/bugs/260104-DDD-task.md"],
        ),
    ] {
        let args = [args, &["--remote", "--no-interactive"]].concat();
        let output = qs_stdout(&remote.env, &args);
        assert!(output.ends_with('\n'));
        let paths: Vec<&Path> = output.lines().map(Path::new).collect();
        assert_eq!(paths.len(), expected.len(), "{output}");
        for (path, expected) in paths.iter().zip(expected) {
            assert!(path.is_absolute() && path.is_file(), "{output}");
            assert!(path.ends_with(expected), "{output}");
        }
    }
}

#[test]
fn test_remote_items_empty_no_extra_output() {
    let remote = RemoteEnv::new(|_| {});
    let list = |args: &[&str]| {
        let args = [&["list", "--remote", "--no-interactive"], args].concat();
        qs_stdout(&remote.env, &args)
    };

    assert_eq!(list(&[]), "No items found.\n");
    assert_eq!(list(&["--closed"]), "No items found.\n");
    assert_eq!(list(&["--templates"]), "No templates found.\n");
}

// =============================================================================
// list --labels --no-interactive Output Tests
// =============================================================================

/// Labels of closed items are listed too, those with the most open items first
#[test]
fn test_list_labels_output_plain_format() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "A", "open", &["bug", "urgent"], None);
    create_test_item(
        &env,
        "260102-BBB",
        "B",
        "open",
        &["feature", "urgent"],
        None,
    );
    create_archived_item(&env, "260103-CCC", "C", &["archived", "bug"], None);

    assert_eq!(
        qs_stdout(&env, &["list", "--labels", "--no-interactive"]),
        "urgent\nbug\nfeature\narchived\n"
    );
}

#[test]
fn test_list_labels_empty_no_extra_output() {
    let env = setup_test_env_non_interactive();

    // Item with no labels
    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    qs_cmd(&env)
        .args(["list", "--labels", "--no-interactive"])
        .assert()
        .success()
        .stdout(predicate::str::is_match(r"^No labels found\.\n$").unwrap());
}

// =============================================================================
// list --categories --no-interactive Output Tests
// =============================================================================

/// Categories of closed items are listed too, those with the most open items first
#[test]
fn test_list_categories_output_plain_format() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "A", "open", &[], None);
    create_test_item(&env, "260102-BBB", "B", "open", &[], Some("bugs"));
    create_test_item(&env, "260103-CCC", "C", "open", &[], Some("features"));
    create_test_item(&env, "260104-DDD", "D", "open", &[], Some("features"));
    create_archived_item(&env, "260105-EEE", "E", &[], Some("archived"));

    assert_eq!(
        qs_stdout(&env, &["list", "--categories", "--no-interactive"]),
        "features\nbugs\narchived\n"
    );
}

#[test]
fn test_list_categories_uncategorized_format() {
    let env = setup_test_env_non_interactive();

    // Item without category — should not appear in non-interactive output
    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    qs_cmd(&env)
        .args(["list", "--categories", "--no-interactive"])
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_list_categories_empty_no_extra_output() {
    let env = setup_test_env_non_interactive();

    // No items at all
    qs_cmd(&env)
        .args(["list", "--categories", "--no-interactive"])
        .assert()
        .success()
        .stdout(predicate::str::is_match(r"^No categories found\.\n$").unwrap());
}

// =============================================================================
// list --attachments --id <ID> Output Tests
// =============================================================================

#[test]
fn test_list_attachments_output_plain_format() {
    let env = setup_test_env_non_interactive();

    create_test_item_with_attachments(
        &env,
        "260101-AAA",
        "Task",
        "open",
        &["1-screenshot.png", "https://example.com/doc.pdf"],
        None,
    );

    qs_cmd(&env)
        .args(["list", "--attachments", "--id", "260101"])
        .assert()
        .success()
        // Should list attachments one per line
        .stdout(predicate::str::contains("1-screenshot.png"))
        .stdout(predicate::str::contains("https://example.com/doc.pdf"))
        // No headers
        .stdout(predicate::str::contains("Attachments:").not())
        .stdout(predicate::str::contains("File").not())
        .stdout(predicate::str::contains("URL").not());
}

#[test]
fn test_list_attachments_empty_no_extra_output() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    qs_cmd(&env)
        .args(["list", "--attachments", "--id", "260101"])
        .assert()
        .success()
        .stdout(predicate::str::is_match(r"^No attachments\.\n$").unwrap());
}

#[test]
fn test_list_attachments_requires_id() {
    let env = setup_test_env_non_interactive();

    qs_cmd(&env)
        .args(["list", "--attachments"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--id"));
}

// =============================================================================
// list --meta --id <ID> Output Tests
// =============================================================================

#[test]
fn test_list_meta_output_plain_format() {
    let env = setup_test_env_non_interactive();

    create_test_item(
        &env,
        "260101-AAA",
        "Test Task",
        "open",
        &["bug", "urgent"],
        Some("bugs"),
    );

    qs_cmd(&env)
        .args(["list", "--meta", "--id", "260101"])
        .assert()
        .success()
        // Should have key: value format
        .stdout(predicate::str::contains("id: 260101-AAA"))
        .stdout(predicate::str::contains("title: Test Task"))
        .stdout(predicate::str::contains("author: Test User"))
        .stdout(predicate::str::contains("status: open"))
        .stdout(predicate::str::contains("labels: bug, urgent"))
        .stdout(predicate::str::contains("category: bugs"))
        // No table formatting or extra headers
        .stdout(predicate::str::contains("Metadata:").not())
        .stdout(predicate::str::contains("Frontmatter:").not())
        .stdout(predicate::str::contains("---").not());
}

#[test]
fn test_list_meta_empty_labels() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    let output = qs_cmd(&env)
        .args(["list", "--meta", "--id", "260101"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let stdout = String::from_utf8_lossy(&output);

    // Labels line should not appear when empty
    assert!(
        !stdout.contains("labels:"),
        "Labels line should not appear when empty"
    );
}

#[test]
fn test_list_meta_no_category() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    let output = qs_cmd(&env)
        .args(["list", "--meta", "--id", "260101"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let stdout = String::from_utf8_lossy(&output);

    // Category should not appear when None
    assert!(
        !stdout.contains("category:"),
        "Should not show category line when None"
    );
}

#[test]
fn test_list_meta_requires_id() {
    let env = setup_test_env_non_interactive();

    qs_cmd(&env)
        .args(["list", "--meta"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--id"));
}

#[test]
fn test_list_meta_with_attachments() {
    let env = setup_test_env_non_interactive();

    create_test_item_with_attachments(
        &env,
        "260101-AAA",
        "Task",
        "open",
        &["1-file.png", "https://example.com"],
        None,
    );

    qs_cmd(&env)
        .args(["list", "--meta", "--id", "260101"])
        .assert()
        .success()
        .stdout(predicate::str::contains("attachments:"))
        .stdout(predicate::str::contains("- 1-file.png"))
        .stdout(predicate::str::contains("- https://example.com"));
}

// =============================================================================
// General Output Consistency Tests
// =============================================================================

#[test]
fn test_data_outputs_are_plain_lines() {
    let env = setup_test_env_non_interactive();

    create_test_item_with_attachments(&env, "260101-AAA", "Task", "open", &["1-a.png"], None);
    create_test_item(&env, "260102-BBB", "Other", "open", &["bug"], Some("bugs"));
    create_test_template(&env, "260103-CCC", "Template", &[], None);

    for args in [
        vec!["list", "--no-interactive"],
        vec!["list", "--labels", "--no-interactive"],
        vec!["list", "--categories", "--no-interactive"],
        vec!["list", "--templates", "--no-interactive"],
        vec!["list", "--attachments", "--id", "260101"],
        vec!["list", "--meta", "--id", "260101"],
        vec!["search", "task", "--no-interactive"],
        vec!["new", "Task", "--no-interactive"],
    ] {
        let stdout = qs_stdout(&env, &args);
        assert!(stdout.ends_with('\n'), "{args:?} should end with a newline");
        assert!(!stdout.contains('\x1b'), "{args:?} should not be colored");
    }
}

// =============================================================================
// --file Option Tests (Alternative to --id)
// =============================================================================

#[test]
fn test_list_attachments_with_file_option() {
    let env = setup_test_env_non_interactive();

    let item_path = create_test_item_with_attachments(
        &env,
        "260101-AAA",
        "Task",
        "open",
        &["1-screenshot.png"],
        None,
    );

    // Use --file instead of --id
    qs_cmd(&env)
        .args([
            "list",
            "--attachments",
            "--file",
            item_path.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("1-screenshot.png"));
}

#[test]
fn test_list_meta_with_file_option() {
    let env = setup_test_env_non_interactive();

    let item_path = create_test_item(
        &env,
        "260101-AAA",
        "Test Task",
        "open",
        &["bug"],
        Some("bugs"),
    );

    // Use --file instead of --id
    qs_cmd(&env)
        .args(["list", "--meta", "--file", item_path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("id: 260101-AAA"))
        .stdout(predicate::str::contains("title: Test Task"))
        .stdout(predicate::str::contains("labels: bug"))
        .stdout(predicate::str::contains("category: bugs"));
}

#[test]
fn test_update_with_file_option() {
    let env = setup_test_env_non_interactive();

    let item_path = create_test_item(&env, "260101-AAA", "Original Title", "open", &[], None);

    // Update using --file
    qs_cmd(&env)
        .args([
            "update",
            "--file",
            item_path.to_str().unwrap(),
            "--title",
            "New Title",
        ])
        .assert()
        .success();

    // Verify the update took effect
    let content = fs::read_to_string(env.stack_path().join("260101-AAA-new-title.md")).unwrap();
    assert!(content.contains("title: New Title"));
}

#[test]
fn test_close_with_file_option() {
    let env = setup_test_env_non_interactive();

    let item_path = create_test_item(&env, "260101-AAA", "Task to Close", "open", &[], None);

    // Close using --file
    qs_cmd(&env)
        .args(["close", "--file", item_path.to_str().unwrap()])
        .assert()
        .success();

    // Verify item was moved to archive
    let archive_files: Vec<_> = fs::read_dir(env.archive_path())
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(archive_files.len(), 1, "Item should be in archive");
}

#[test]
fn test_reopen_with_file_option() {
    let env = setup_test_env_non_interactive();

    // Create and close an item
    create_test_item(&env, "260101-AAA", "Task to Reopen", "open", &[], None);
    qs_cmd(&env)
        .args(["close", "--id", "260101"])
        .assert()
        .success();

    // Find the archived file path
    let archived_path = env.archive_path().join("260101-AAA-task-to-reopen.md");

    // Reopen using --file
    qs_cmd(&env)
        .args(["reopen", "--file", archived_path.to_str().unwrap()])
        .assert()
        .success();

    // Verify item was moved back to stack
    let stack_files: Vec<_> = fs::read_dir(env.stack_path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "md"))
        .collect();
    assert_eq!(stack_files.len(), 1, "Item should be back in stack");
}

#[test]
fn test_file_and_id_mutually_exclusive() {
    let env = setup_test_env_non_interactive();

    let item_path = create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    // Both --id and --file should fail
    qs_cmd(&env)
        .args([
            "list",
            "--meta",
            "--id",
            "260101",
            "--file",
            item_path.to_str().unwrap(),
        ])
        .assert()
        .code(2);
}

#[test]
fn test_file_option_relative_path() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &["bug"], None);

    // Use relative path from project directory
    qs_cmd(&env)
        .args(["list", "--meta", "--file", "queuestack/260101-AAA-task.md"])
        .assert()
        .success()
        .stdout(predicate::str::contains("id: 260101-AAA"))
        .stdout(predicate::str::contains("labels: bug"));
}

#[test]
fn test_file_option_nonexistent_file() {
    let env = setup_test_env_non_interactive();

    qs_cmd(&env)
        .args(["list", "--meta", "--file", "queuestack/nonexistent-file.md"])
        .assert()
        .code(1)
        .stdout("");
}
