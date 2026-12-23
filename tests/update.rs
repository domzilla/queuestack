//! # Update Command Tests
//!
//! Tests for the `qs update` command.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use common::{
    create_archived_item, create_test_item, create_test_item_with_attachments,
    create_test_template, qs_stdout, setup_test_env_non_interactive, GlobalConfigBuilder, TestEnv,
};
use queuestack::{
    commands::{self, UpdateArgs},
    Item,
};

#[test]
fn test_update_title() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Old Title", "open", &[], None);

    let args = UpdateArgs {
        id: Some("260101".to_string()),
        title: Some("New Title".to_string()),
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update should succeed");

    let path = env.stack_path().join("260101-AAA-new-title.md");
    assert_eq!(env.list_stack_files(), [path.clone()]);
    assert_eq!(Item::load(&path).unwrap().title(), "New Title");
}

#[test]
fn test_update_add_labels() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &["existing"], None);

    let args = UpdateArgs {
        id: Some("260101".to_string()),
        labels: vec!["new-label".to_string()],
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update should succeed");

    let item = env.find_item_by_id("260101").expect("item should exist");
    let content = env.read_item(&item);
    assert!(
        content.contains("- existing"),
        "Original label should remain"
    );
    assert!(content.contains("- new-label"), "New label should be added");
}

#[test]
fn test_update_move_to_category() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    let args = UpdateArgs {
        id: Some("260101".to_string()),
        category: Some("bugs".to_string()),
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update should succeed");

    let files = env.list_category_files("bugs");
    assert_eq!(files.len(), 1, "Item should be in bugs category");
}

#[test]
fn test_update_clear_category() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &[], Some("bugs"));

    let args = UpdateArgs {
        id: Some("260101".to_string()),
        remove_category: true,
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update should succeed");

    let stack_files = env.list_stack_files();
    assert_eq!(stack_files.len(), 1, "Item should be in root stack");

    let category_files = env.list_category_files("bugs");
    assert!(category_files.is_empty(), "Category should be empty");
}

#[test]
fn test_update_nonexistent_id() {
    let _env = setup_test_env_non_interactive();

    let args = UpdateArgs {
        id: Some("999999".to_string()),
        title: Some("New Title".to_string()),
        ..UpdateArgs::default()
    };

    let result = commands::update(args);
    assert!(result.is_err(), "update with nonexistent ID should fail");
}

#[test]
fn test_update_multiple_labels_at_once() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    let args = UpdateArgs {
        id: Some("260101".to_string()),
        labels: vec![
            "bug".to_string(),
            "urgent".to_string(),
            "critical".to_string(),
        ],
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update should succeed");

    let item = env.find_item_by_id("260101").expect("item should exist");
    let content = env.read_item(&item);
    assert!(content.contains("- bug"), "Should have bug label");
    assert!(content.contains("- urgent"), "Should have urgent label");
    assert!(content.contains("- critical"), "Should have critical label");
}

#[test]
fn test_update_title_and_category_combined() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Old Title", "open", &[], None);

    let args = UpdateArgs {
        id: Some("260101".to_string()),
        title: Some("New Title".to_string()),
        category: Some("bugs".to_string()),
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update should succeed");

    let files = env.list_category_files("bugs");
    assert_eq!(files.len(), 1, "Item should be in bugs category");

    let content = env.read_item(&files[0]);
    assert!(
        content.contains("title: New Title"),
        "Title should be updated"
    );
}

#[test]
fn test_update_title_and_labels_combined() {
    let env = setup_test_env_non_interactive();

    create_test_item(
        &env,
        "260101-AAA",
        "Old Title",
        "open",
        &["old-label"],
        None,
    );

    let args = UpdateArgs {
        id: Some("260101".to_string()),
        title: Some("New Title".to_string()),
        labels: vec!["new-label".to_string()],
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update should succeed");

    let item = env.find_item_by_id("260101").expect("item should exist");
    let content = env.read_item(&item);
    assert!(
        content.contains("title: New Title"),
        "Title should be updated"
    );
    assert!(
        content.contains("- old-label"),
        "Old label should be preserved"
    );
    assert!(content.contains("- new-label"), "New label should be added");
}

#[test]
fn test_update_all_fields_combined() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Original", "open", &[], None);

    let args = UpdateArgs {
        id: Some("260101".to_string()),
        title: Some("Updated Title".to_string()),
        labels: vec!["label1".to_string(), "label2".to_string()],
        category: Some("features".to_string()),
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update should succeed");

    let files = env.list_category_files("features");
    assert_eq!(files.len(), 1, "Item should be in features category");

    let content = env.read_item(&files[0]);
    assert!(content.contains("title: Updated Title"), "Title updated");
    assert!(content.contains("- label1"), "Label1 added");
    assert!(content.contains("- label2"), "Label2 added");
}

#[test]
fn test_update_category_then_clear() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);

    // First, move to category
    let args = UpdateArgs {
        id: Some("260101".to_string()),
        category: Some("bugs".to_string()),
        ..UpdateArgs::default()
    };
    commands::update(args).expect("update should succeed");

    // Then clear category
    let args = UpdateArgs {
        id: Some("260101".to_string()),
        remove_category: true,
        ..UpdateArgs::default()
    };
    commands::update(args).expect("clear category should succeed");

    let files = env.list_stack_files();
    assert_eq!(files.len(), 1, "Item should be in root stack");

    let category_files = env.list_category_files("bugs");
    assert!(category_files.is_empty(), "Category should be empty");
}

#[test]
fn test_update_with_full_id() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-ABCDEFG", "Task", "open", &[], None);
    let other = create_test_item(&env, "260101-ABCDEFH", "Task", "open", &[], None);
    let other_content = env.read_item(&other);

    let args = UpdateArgs {
        id: Some("260101-ABCDEFG".to_string()), // Full ID
        title: Some("Updated".to_string()),
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update should succeed");

    let updated = env.stack_path().join("260101-ABCDEFG-updated.md");
    assert_eq!(Item::load(&updated).unwrap().title(), "Updated");
    let mut files = env.list_stack_files();
    files.sort();
    assert_eq!(files, [updated, other.clone()]);
    assert_eq!(env.read_item(&other), other_content);
}

#[test]
fn test_update_without_init() {
    let env = TestEnv::new();
    env.write_global_config(&GlobalConfigBuilder::new().interactive(false).build());
    let path = create_test_item(&env, "260101-AAA", "Task", "open", &[], None);
    let content = env.read_item(&path);

    for (id, file) in [
        (Some("260101".to_string()), None),
        (None, Some(path.clone())),
    ] {
        let args = UpdateArgs {
            id,
            file,
            title: Some("New Title".to_string()),
            ..UpdateArgs::default()
        };
        assert!(commands::update(args).is_err());
    }
    assert_eq!(env.read_item(&path), content);
}

#[test]
fn test_update_moves_attachments() {
    let env = setup_test_env_non_interactive();
    create_test_item_with_attachments(&env, "260101-AAA", "Old", "open", &["1-file.txt"], None);

    update(
        &env,
        &["--id", "260101-AAA", "--title", "New", "--category", "bugs"],
    );
    let bugs = env.stack_path().join("bugs");
    assert!(bugs.join("260101-AAA-new.md").exists());
    assert!(bugs.join("260101-AAA-new.attachments/1-file.txt").exists());
    assert!(!env.stack_path().join("260101-AAA-old.attachments").exists());

    update(&env, &["--id", "260101-AAA", "--title", "Newer"]);
    assert!(bugs
        .join("260101-AAA-newer.attachments/1-file.txt")
        .exists());
    assert!(!bugs.join("260101-AAA-new.attachments").exists());

    update(&env, &["--id", "260101-AAA", "--remove-category"]);
    let stack = env.stack_path();
    assert!(stack.join("260101-AAA-newer.md").exists());
    assert!(stack
        .join("260101-AAA-newer.attachments/1-file.txt")
        .exists());
    assert!(!bugs.exists());
}

/// Changing the category must neither reopen an item nor turn a template into one
#[test]
fn test_update_category_keeps_location() {
    let env = setup_test_env_non_interactive();
    create_archived_item(&env, "260101-AAA", "Closed", &[], None);
    let template = create_test_template(&env, "260102-BBB", "Template", &[], None);

    update(&env, &["--id", "260101-AAA", "--category", "bugs"]);
    let archived = env.archive_path().join("bugs/260101-AAA-closed.md");
    assert!(archived.exists());
    update(&env, &["--id", "260101-AAA", "--remove-category"]);
    assert!(env.archive_path().join("260101-AAA-closed.md").exists());

    let file = template.to_str().unwrap();
    update(&env, &["--file", file, "--category", "bugs"]);
    let template = env.template_path().join("bugs/260102-BBB-template.md");
    assert!(template.exists());
    let file = template.to_str().unwrap();
    update(&env, &["--file", file, "--remove-category"]);
    assert!(env.template_path().join("260102-BBB-template.md").exists());
}

#[test]
fn test_update_removes_labels_written_by_hand() {
    let env = setup_test_env_non_interactive();
    let labels = &["My Label", "my-label", "Über"];
    let path = create_test_item(&env, "260101-AAA", "Task", "open", labels, None);

    update(&env, &["--id", "260101-AAA", "--remove-label", "My Label"]);
    assert_eq!(Item::load(&path).unwrap().labels(), ["my-label", "Über"]);
    update(&env, &["--id", "260101-AAA", "--remove-label", "über"]);
    assert_eq!(Item::load(&path).unwrap().labels(), ["my-label"]);
}

fn update(env: &TestEnv, args: &[&str]) {
    qs_stdout(env, &[&["update"], args].concat());
}
