//! # Close/Reopen Command Tests
//!
//! Tests for the `qs close` and `qs reopen` commands.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use common::{
    create_archived_item, create_test_item, create_test_item_with_attachments,
    create_test_template, qs_stdout, setup_test_env_non_interactive, GlobalConfigBuilder, TestEnv,
};
use queuestack::commands::{execute_close, execute_reopen};

// =============================================================================
// Close Command Tests
// =============================================================================

#[test]
fn test_close_moves_to_archive() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task to Close", "open", &[], None);

    execute_close(Some("260101".to_string()), None).expect("close should succeed");

    let stack_files = env.list_stack_files();
    assert!(stack_files.is_empty(), "Stack should be empty");

    let archive_files = env.list_archive_files();
    assert_eq!(archive_files.len(), 1, "Archive should have one item");

    // Check status was updated
    let content = env.read_item(&archive_files[0]);
    assert!(
        content.contains("status: closed"),
        "Status should be closed"
    );
}

#[test]
fn test_close_item_with_category() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Bug Task", "open", &[], Some("bugs"));

    execute_close(Some("260101".to_string()), None).expect("close should succeed");

    let category_files = env.list_category_files("bugs");
    assert!(category_files.is_empty(), "Category should be empty");

    let archive_files = env.list_archive_files();
    assert_eq!(archive_files.len(), 1, "Archive should have one item");
}

#[test]
fn test_close_nonexistent_id() {
    let _env = setup_test_env_non_interactive();

    let result = execute_close(Some("999999".to_string()), None);
    assert!(result.is_err(), "close with nonexistent ID should fail");
}

#[test]
fn test_close_already_closed() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);
    execute_close(Some("260101".to_string()), None).expect("first close should succeed");

    // Try to close again
    let result = execute_close(Some("260101".to_string()), None);
    assert!(result.is_err(), "closing already closed item should fail");
}

#[test]
fn test_close_with_partial_id() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-ABCDEFG", "Task", "open", &[], None);

    // Close with minimal partial ID
    let result = execute_close(Some("2601".to_string()), None);
    assert!(result.is_ok(), "close with partial ID should succeed");

    let archive_files = env.list_archive_files();
    assert_eq!(archive_files.len(), 1, "Item should be in archive");
}

#[test]
fn test_close_and_reopen_without_init() {
    let env = TestEnv::new();
    env.write_global_config(&GlobalConfigBuilder::new().interactive(false).build());
    let open = create_test_item(&env, "260101-AAA", "Open", "open", &[], None);
    let closed = create_archived_item(&env, "260102-BBB", "Closed", &[], None);

    assert!(execute_close(Some("260101".to_string()), None).is_err());
    assert!(execute_close(None, Some(open.clone())).is_err());
    assert!(execute_reopen(Some("260102".to_string()), None).is_err());
    assert!(env.read_item(&open).contains("status: open"));
    assert!(env.read_item(&closed).contains("status: closed"));
}

// =============================================================================
// Reopen Command Tests
// =============================================================================

#[test]
fn test_reopen_moves_from_archive() {
    let env = setup_test_env_non_interactive();

    // Create item and close it
    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);
    execute_close(Some("260101".to_string()), None).expect("close should succeed");

    // Now reopen
    execute_reopen(Some("260101".to_string()), None).expect("reopen should succeed");

    let stack_files = env.list_stack_files();
    assert_eq!(stack_files.len(), 1, "Stack should have one item");

    let archive_files = env.list_archive_files();
    assert!(archive_files.is_empty(), "Archive should be empty");

    // Check status was updated
    let content = env.read_item(&stack_files[0]);
    assert!(content.contains("status: open"), "Status should be open");
}

#[test]
fn test_reopen_restores_category() {
    let env = setup_test_env_non_interactive();

    // Create item with category and close it
    create_test_item(&env, "260101-AAA", "Bug Task", "open", &[], Some("bugs"));
    execute_close(Some("260101".to_string()), None).expect("close should succeed");

    // Reopen - should restore to category
    execute_reopen(Some("260101".to_string()), None).expect("reopen should succeed");

    let category_files = env.list_category_files("bugs");
    assert_eq!(category_files.len(), 1, "Item should be back in category");
}

#[test]
fn test_reopen_already_open() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    // Try to reopen an already open item
    let result = execute_reopen(Some("260101".to_string()), None);
    assert!(result.is_err(), "reopening already open item should fail");
}

#[test]
fn test_reopen_with_partial_id() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-ABCDEFG", "Task", "open", &[], None);
    execute_close(Some("260101".to_string()), None).expect("close should succeed");

    // Reopen with minimal partial ID
    let result = execute_reopen(Some("2601".to_string()), None);
    assert!(result.is_ok(), "reopen with partial ID should succeed");

    let stack_files = env.list_stack_files();
    assert_eq!(stack_files.len(), 1, "Item should be back in stack");
}

#[test]
fn test_reopen_nonexistent_item() {
    let _env = setup_test_env_non_interactive();

    let result = execute_reopen(Some("nonexistent".to_string()), None);
    assert!(result.is_err(), "reopen nonexistent item should fail");
}

#[test]
fn test_close_and_reopen_preserves_labels() {
    let env = setup_test_env_non_interactive();

    create_test_item(
        &env,
        "260101-AAA",
        "Task with Labels",
        "open",
        &["bug", "urgent"],
        None,
    );

    execute_close(Some("260101".to_string()), None).expect("close should succeed");
    execute_reopen(Some("260101".to_string()), None).expect("reopen should succeed");

    let item = env.find_item_by_id("260101").expect("item should exist");
    let content = env.read_item(&item);
    assert!(content.contains("- bug"), "Bug label should be preserved");
    assert!(
        content.contains("- urgent"),
        "Urgent label should be preserved"
    );
}

// =============================================================================
// Attachment Movement Tests (close/reopen)
// =============================================================================

#[test]
fn test_close_moves_attachments_to_archive() {
    let env = setup_test_env_non_interactive();

    let item_id = "260101-AAA";
    create_test_item_with_attachments(&env, item_id, "Test Item", "open", &["1-file.txt"], None);

    // Verify attachment exists in stack
    assert_eq!(env.list_attachment_files(item_id).len(), 1);

    // Close the item
    execute_close(Some(item_id.to_string()), None).expect("close should succeed");

    // Verify attachment moved to archive
    assert!(
        env.list_attachment_files(item_id).is_empty(),
        "No attachments in stack"
    );
    assert_eq!(
        env.list_archive_attachment_files(item_id).len(),
        1,
        "Attachment should be in archive"
    );
}

#[test]
fn test_reopen_moves_attachments_from_archive() {
    let env = setup_test_env_non_interactive();

    let item_id = "260101-AAA";
    create_test_item_with_attachments(&env, item_id, "Test Item", "open", &["1-file.txt"], None);

    // Close and then reopen
    execute_close(Some(item_id.to_string()), None).expect("close should succeed");
    execute_reopen(Some(item_id.to_string()), None).expect("reopen should succeed");

    // Verify attachment is back in stack
    assert_eq!(
        env.list_attachment_files(item_id).len(),
        1,
        "Attachment should be back in stack"
    );
    assert!(
        env.list_archive_attachment_files(item_id).is_empty(),
        "No attachments in archive"
    );
}

#[test]
fn test_close_item_with_category_moves_attachments() {
    let env = setup_test_env_non_interactive();

    let item_id = "260101-AAA";
    create_test_item_with_attachments(
        &env,
        item_id,
        "Test Item",
        "open",
        &["1-file.txt"],
        Some("bugs"),
    );

    execute_close(Some(item_id.to_string()), None).expect("close should succeed");

    assert_eq!(
        env.list_archive_attachment_files(item_id).len(),
        1,
        "Attachment should be in archive"
    );
}

// =============================================================================
// Safety
// =============================================================================

#[test]
fn test_templates_cannot_be_closed_or_reopened() {
    let env = setup_test_env_non_interactive();
    let path = create_test_template(&env, "260101-AAA", "Template", &[], None);

    assert!(execute_close(None, Some(path.clone())).is_err());
    assert!(execute_reopen(None, Some(path.clone())).is_err());
    assert!(env.read_item(&path).contains("status: template"));
}

#[test]
fn test_close_does_not_overwrite_archived_file() {
    let env = setup_test_env_non_interactive();
    let open = create_test_item(&env, "260101-AAA", "Task", "open", &["new"], None);
    let closed = create_archived_item(&env, "260101-AAA", "Task", &["old"], None);
    let contents = [env.read_item(&open), env.read_item(&closed)];

    assert!(execute_close(None, Some(open.clone())).is_err());
    assert_eq!([env.read_item(&open), env.read_item(&closed)], contents);
}

/// An item must not end up in the archive with an open status
#[test]
fn test_close_changes_nothing_if_saving_fails() {
    let env = setup_test_env_non_interactive();
    let path = create_test_item(&env, "260101-AAA", "Task", "open", &[], None);
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).unwrap();

    assert!(execute_close(Some("260101-AAA".to_string()), None).is_err());
    assert!(path.exists());
    assert!(env.list_archive_files().is_empty());
}

#[test]
fn test_items_of_other_projects_are_not_moved() {
    let env = setup_test_env_non_interactive();
    let other = env.home_dir.path().join("260101-AAA-task.md");
    let path = create_test_item(&env, "260101-AAA", "Task", "open", &[], None);
    std::fs::rename(path, &other).unwrap();

    assert!(execute_close(None, Some(other.clone())).is_err());
    assert!(env.read_item(&other).contains("status: open"));
}

#[test]
fn test_unknown_fields_are_kept() {
    let env = setup_test_env_non_interactive();
    let path = create_test_item(&env, "260101-AAA", "Task", "open", &[], None);
    let content = env.read_item(&path);
    let content = content.replace("status: open", "status: open\npriority: high");
    std::fs::write(&path, content).unwrap();

    execute_close(Some("260101-AAA".to_string()), None).unwrap();

    let archived = &env.list_archive_files()[0];
    assert!(env.read_item(archived).contains("priority: high"));
}

#[test]
fn test_close_keeps_files_tracked_by_git() {
    let env = setup_test_env_non_interactive();
    // Brackets are a pattern for git
    let category = Some("a[1]");
    create_test_item_with_attachments(
        &env,
        "260101-AAA",
        "Task",
        "open",
        &["1-tracked.txt"],
        category,
    );
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(env.project_path())
            .env("HOME", env.home_dir.path())
            .env("XDG_CONFIG_HOME", env.home_dir.path().join(".config"))
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    git(&["init", "--quiet"]);
    git(&["add", "queuestack"]);
    assert_eq!(git(&["ls-files"]).lines().count(), 2);

    qs_stdout(&env, &["close", "--id", "260101-AAA"]);

    assert_eq!(
        git(&["ls-files"]),
        "queuestack/.archive/a[1]/260101-AAA-task.attachments/1-tracked.txt\n\
         queuestack/.archive/a[1]/260101-AAA-task.md\n"
    );
    assert!(!env.stack_path().join("a[1]").exists());
}
