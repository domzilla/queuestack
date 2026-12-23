//! # Attachment Command Tests
//!
//! Tests for the `qs attachments add`, `qs attachments remove`, and `qs list --attachments` commands.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use common::{
    create_test_item, create_test_item_with_attachments, qs_cmd, setup_test_env_non_interactive,
    TestEnv,
};
use queuestack::{
    commands::{self, AttachAddArgs, AttachRemoveArgs},
    Item,
};

// =============================================================================
// Attach Add Command Tests
// =============================================================================

#[test]
fn test_attach_add_file() {
    let env = setup_test_env_non_interactive();

    // Create an item
    let item_path = create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);
    let item_id = "260101-AAA";

    // Create a test file
    let test_file = env.create_test_file("test.txt", "test content");

    // Attach the file
    let args = AttachAddArgs {
        id: Some(item_id.to_string()),
        file: None,
        sources: vec![test_file.to_string_lossy().to_string()],
    };
    commands::attach_add(args).expect("attach add should succeed");

    // Verify attachment file was copied
    let attachments = env.list_attachment_files(item_id);
    assert_eq!(attachments.len(), 1, "Should have one attachment file");
    assert!(
        attachments[0]
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .contains("test"),
        "Filename should contain original name"
    );

    // Verify frontmatter was updated
    let content = std::fs::read_to_string(&item_path).unwrap();
    assert!(
        content.contains("attachments:"),
        "Item should have attachments field"
    );
}

#[test]
fn test_attach_add_url() {
    let env = setup_test_env_non_interactive();

    let item_path = create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);
    let item_id = "260101-AAA";

    let args = AttachAddArgs {
        id: Some(item_id.to_string()),
        file: None,
        sources: vec!["https://github.com/user/repo/issues/42".to_string()],
    };
    commands::attach_add(args).expect("attach add URL should succeed");

    // No file should be created for URLs
    let attachments = env.list_attachment_files(item_id);
    assert!(
        attachments.is_empty(),
        "URL attachments should not create files"
    );

    // Verify frontmatter was updated
    let content = std::fs::read_to_string(&item_path).unwrap();
    assert!(
        content.contains("https://github.com/user/repo/issues/42"),
        "Item should contain the URL"
    );
}

#[test]
fn test_attach_add_multiple() {
    let env = setup_test_env_non_interactive();

    let item_path = create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);
    let item_id = "260101-AAA";

    let file1 = env.create_test_file("file1.txt", "content 1");
    let file2 = env.create_test_file("file2.txt", "content 2");

    let args = AttachAddArgs {
        id: Some(item_id.to_string()),
        file: None,
        sources: vec![
            file1.to_string_lossy().to_string(),
            file2.to_string_lossy().to_string(),
            "https://example.com".to_string(),
        ],
    };
    commands::attach_add(args).expect("attach add multiple should succeed");

    let attachments = env.list_attachment_files(item_id);
    assert_eq!(attachments.len(), 2, "Should have two attachment files");
    assert_eq!(
        Item::load(&item_path).unwrap().attachments(),
        ["1-file1.txt", "2-file2.txt", "https://example.com"]
    );
}

#[test]
fn test_attach_add_counter_increments() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);
    let item_id = "260101-AAA";

    // Add first file
    let file1 = env.create_test_file("first.txt", "content 1");
    let args1 = AttachAddArgs {
        id: Some(item_id.to_string()),
        file: None,
        sources: vec![file1.to_string_lossy().to_string()],
    };
    commands::attach_add(args1).unwrap();

    // Add second file
    let file2 = env.create_test_file("second.txt", "content 2");
    let args2 = AttachAddArgs {
        id: Some(item_id.to_string()),
        file: None,
        sources: vec![file2.to_string_lossy().to_string()],
    };
    commands::attach_add(args2).unwrap();

    let attachments = env.list_attachment_files(item_id);
    assert_eq!(attachments.len(), 2);

    // Check that counters are different (new format: {counter}-{name}.{ext})
    let names: Vec<String> = attachments
        .iter()
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(String::from))
        .collect();
    assert!(
        names.iter().any(|n| n.starts_with("1-")),
        "Should have counter 1"
    );
    assert!(
        names.iter().any(|n| n.starts_with("2-")),
        "Should have counter 2"
    );
}

#[test]
fn test_attach_add_nonexistent_file() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);

    let args = AttachAddArgs {
        id: Some("260101-AAA".to_string()),
        file: None,
        sources: vec!["/nonexistent/file.txt".to_string()],
    };
    // Should fail when all files are not found
    let result = commands::attach_add(args);
    assert!(
        result.is_err(),
        "Should fail when no attachments were added"
    );

    let attachments = env.list_attachment_files("260101-AAA");
    assert!(attachments.is_empty(), "No attachments should be created");
}

#[test]
fn test_attach_add_nonexistent_item() {
    let _env = setup_test_env_non_interactive();

    let args = AttachAddArgs {
        id: Some("NONEXISTENT".to_string()),
        file: None,
        sources: vec!["https://example.com".to_string()],
    };
    let result = commands::attach_add(args);
    assert!(result.is_err(), "Should fail for nonexistent item");
}

#[test]
fn test_attach_add_to_closed_item_fails() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Test Item", "closed", &[], None);
    // Move to archive
    std::fs::rename(
        env.stack_path().join("260101-AAA-test-item.md"),
        env.archive_path().join("260101-AAA-test-item.md"),
    )
    .unwrap();

    let args = AttachAddArgs {
        id: Some("260101-AAA".to_string()),
        file: None,
        sources: vec!["https://example.com".to_string()],
    };
    let result = commands::attach_add(args);
    assert!(result.is_err(), "Should fail for closed item");
}

#[test]
fn test_attach_add_empty_sources_fails() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);

    let args = AttachAddArgs {
        id: Some("260101-AAA".to_string()),
        file: None,
        sources: vec![],
    };
    let result = commands::attach_add(args);
    assert!(result.is_err(), "Should fail with empty sources");
}

#[test]
fn test_attach_add_to_item_in_category() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Test Item", "open", &[], Some("bugs"));

    let test_file = env.create_test_file("test.txt", "content");
    let args = AttachAddArgs {
        id: Some("260101-AAA".to_string()),
        file: None,
        sources: vec![test_file.to_string_lossy().to_string()],
    };
    commands::attach_add(args).expect("attach add in category should succeed");

    // Verify attachment directory is in category directory
    let category_path = env.stack_path().join("bugs");
    let attachment_dirs: Vec<_> = std::fs::read_dir(&category_path)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.ends_with(".attachments"))
        })
        .collect();
    assert_eq!(
        attachment_dirs.len(),
        1,
        "Attachment dir should be in category directory"
    );

    // Verify attachment file exists
    let files = env.list_attachment_files("260101-AAA");
    assert_eq!(files.len(), 1, "Attachment file should exist");
}

// =============================================================================
// Attach Remove Command Tests
// =============================================================================

/// Runs `qs attachments remove`, without a `trash` command to keep the user's trash clean
fn remove(env: &TestEnv, indices: &[&str]) {
    qs_cmd(env)
        .env("PATH", env.home_dir.path())
        .args(["attachments", "remove", "--id", "260101-AAA"])
        .args(indices)
        .assert()
        .success();
}

#[test]
fn test_attach_remove_multiple() {
    let env = setup_test_env_non_interactive();
    let item_path = create_test_item_with_attachments(
        &env,
        "260101-AAA",
        "Test Item",
        "open",
        &["1-a.txt", "https://example.com", "2-b.txt", "3-c.txt"],
        None,
    );

    remove(&env, &["1", "4", "2"]);

    assert_eq!(Item::load(&item_path).unwrap().attachments(), ["2-b.txt"]);
    let attachment_dir = TestEnv::attachment_dir_for_item(&item_path);
    assert_eq!(
        env.list_attachment_files("260101-AAA"),
        [attachment_dir.join("2-b.txt")]
    );

    remove(&env, &["1"]);
    assert!(!attachment_dir.exists());
}

/// Files and the list in the item must stay consistent if the item can't be saved
#[test]
fn test_attachments_of_unwritable_item_stay_unchanged() {
    let env = setup_test_env_non_interactive();
    let attachments = &["1-a.txt"];
    let item_path =
        create_test_item_with_attachments(&env, "260101-AAA", "Task", "open", attachments, None);
    let mut permissions = std::fs::metadata(&item_path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&item_path, permissions).unwrap();
    env.create_test_file("b.txt", "content");

    for args in [["add", "b.txt"], ["remove", "1"]] {
        qs_cmd(&env)
            .env("PATH", env.home_dir.path())
            .args(["attachments", args[0], "--id", "260101-AAA", args[1]])
            .assert()
            .code(1);
    }

    assert_eq!(
        env.list_attachment_files("260101-AAA"),
        [TestEnv::attachment_dir_for_item(&item_path).join("1-a.txt")]
    );
}

#[test]
fn test_attach_remove_keeps_file_listed_twice() {
    let env = setup_test_env_non_interactive();
    let attachments = &["1-a.txt", "1-a.txt"];
    create_test_item_with_attachments(&env, "260101-AAA", "Task", "open", attachments, None);

    remove(&env, &["2"]);
    assert_eq!(env.list_attachment_files("260101-AAA").len(), 1);
    remove(&env, &["1"]);
    assert!(env.list_attachment_files("260101-AAA").is_empty());
}

/// Attachments written by hand can refer to files outside of the attachment directory
#[test]
fn test_attach_remove_keeps_other_files() {
    let env = setup_test_env_non_interactive();
    let file = env.create_test_file("original.txt", "content");
    let path = file.to_str().unwrap();
    let item_path = create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);
    let mut item = Item::load(&item_path).unwrap();
    item.add_attachment(path.to_string());
    item.add_attachment("../../original.txt".to_string());
    item.save(&item_path).unwrap();
    std::fs::create_dir(TestEnv::attachment_dir_for_item(&item_path)).unwrap();

    remove(&env, &["1", "2"]);

    assert!(Item::load(&item_path).unwrap().attachments().is_empty());
    assert!(file.exists());
}

/// Files that were copied before an error must not end up without a reference in the item
#[test]
fn test_attach_add_error_keeps_previous_attachments() {
    use std::os::unix::fs::PermissionsExt;

    let env = setup_test_env_non_interactive();
    let item_path = create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);
    env.create_test_file("readable.txt", "content");
    let unreadable = env.create_test_file("unreadable.txt", "content");
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();

    let result = commands::attach_add(AttachAddArgs {
        id: Some("260101-AAA".to_string()),
        file: None,
        sources: vec!["readable.txt".to_string(), "unreadable.txt".to_string()],
    });

    assert!(result.is_err());
    assert_eq!(
        Item::load(&item_path).unwrap().attachments(),
        ["1-readable.txt"]
    );
}

/// The file can be there without being listed in the item, e.g. if that was edited by hand
#[test]
fn test_attach_add_does_not_overwrite() {
    let env = setup_test_env_non_interactive();
    let item_path = create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);
    let attachment_dir = TestEnv::attachment_dir_for_item(&item_path);
    std::fs::create_dir(&attachment_dir).unwrap();
    std::fs::write(attachment_dir.join("1-log.txt"), "old").unwrap();
    env.create_test_file("log.txt", "new");

    commands::attach_add(AttachAddArgs {
        id: Some("260101-AAA".to_string()),
        file: None,
        sources: vec!["log.txt".to_string()],
    })
    .unwrap();

    assert_eq!(Item::load(&item_path).unwrap().attachments(), ["2-log.txt"]);
    let old = std::fs::read_to_string(attachment_dir.join("1-log.txt")).unwrap();
    assert_eq!(old, "old");
}

#[test]
fn test_attach_add_directory_is_skipped() {
    let env = setup_test_env_non_interactive();
    let item_path = create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);
    std::fs::create_dir(env.project_path().join("directory")).unwrap();
    env.create_test_file("file.txt", "content");

    commands::attach_add(AttachAddArgs {
        id: Some("260101-AAA".to_string()),
        file: None,
        sources: vec!["directory".to_string(), "file.txt".to_string()],
    })
    .unwrap();

    assert_eq!(
        Item::load(&item_path).unwrap().attachments(),
        ["1-file.txt"]
    );
}

#[test]
fn test_attach_remove_url_only_updates_frontmatter() {
    let env = setup_test_env_non_interactive();

    let item_id = "260101-AAA";
    let item_path = create_test_item_with_attachments(
        &env,
        item_id,
        "Test Item",
        "open",
        &["https://example.com", "https://other.com"],
        None,
    );

    let args = AttachRemoveArgs {
        id: Some(item_id.to_string()),
        file: None,
        indices: vec![1],
    };
    commands::attach_remove(args).expect("remove URL should succeed");

    let content = std::fs::read_to_string(&item_path).unwrap();
    assert!(
        !content.contains("https://example.com"),
        "First URL should be removed"
    );
    assert!(
        content.contains("https://other.com"),
        "Second URL should remain"
    );
}

#[test]
fn test_attach_remove_invalid_index() {
    let env = setup_test_env_non_interactive();

    let item_id = "260101-AAA";
    create_test_item_with_attachments(
        &env,
        item_id,
        "Test Item",
        "open",
        &["https://example.com"],
        None,
    );

    let args = AttachRemoveArgs {
        id: Some(item_id.to_string()),
        file: None,
        indices: vec![5], // Only 1 attachment exists
    };
    let result = commands::attach_remove(args);
    assert!(result.is_err(), "Should fail with invalid index");
}

#[test]
fn test_attach_remove_from_empty_item() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);

    let args = AttachRemoveArgs {
        id: Some("260101-AAA".to_string()),
        file: None,
        indices: vec![1],
    };
    let result = commands::attach_remove(args);
    assert!(result.is_err(), "Should fail when item has no attachments");
}

// =============================================================================
// Markdown Attachment Exclusion Tests
// =============================================================================

/// Markdown files inside .attachments directories must not appear as items.
#[test]
fn test_markdown_attachment_not_listed_as_item() {
    let env = setup_test_env_non_interactive();

    // Create an item
    let _item_path = create_test_item(&env, "260101-AAA", "Test Item", "open", &[], None);

    // Create a markdown file as an attachment
    let test_md = env.create_test_file("notes.md", "# Important Notes\n\nSome markdown content.");

    // Attach the markdown file
    let args = AttachAddArgs {
        id: Some("260101-AAA".to_string()),
        file: None,
        sources: vec![test_md.to_string_lossy().to_string()],
    };
    commands::attach_add(args).expect("attach add should succeed");

    // Verify attachment was created
    let attachments = env.list_attachment_files("260101-AAA");
    assert_eq!(attachments.len(), 1);
    assert!(attachments[0].to_string_lossy().ends_with(".md"));

    // Use walk_items to list items - should only show the original item
    let config = queuestack::Config::load().unwrap();
    let items: Vec<_> = queuestack::storage::walk_items(&config).collect();

    assert_eq!(
        items.len(),
        1,
        "Only the item should be listed, not the markdown attachment"
    );
    assert!(items[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .contains("260101-AAA"));
}
