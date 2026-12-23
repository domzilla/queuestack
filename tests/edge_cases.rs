//! # Edge Cases and Error Handling Tests
//!
//! Tests for edge cases, special characters, partial ID matching,
//! and other unusual scenarios.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use common::{create_test_item, setup_test_env, setup_test_env_non_interactive, NO_INTERACTIVE};
use queuestack::{
    commands::{self, NewArgs, UpdateArgs},
    Item,
};

// =============================================================================
// Special Characters and Unicode
// =============================================================================

#[test]
fn test_special_characters_in_title() {
    let env = setup_test_env();

    let args = NewArgs {
        title: Some("Bug: 100% failure rate (critical!)".to_string()),
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed with special characters");
    let item = Item::load(&env.list_stack_files()[0]).unwrap();
    assert_eq!(item.title(), "Bug: 100% failure rate (critical!)");
}

#[test]
fn test_unicode_in_title() {
    let env = setup_test_env();

    let args = NewArgs {
        title: Some("Support für Umlaute (日本語テスト)".to_string()),
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed with unicode");
    let item = Item::load(&env.list_stack_files()[0]).unwrap();
    assert_eq!(item.title(), "Support für Umlaute (日本語テスト)");
}

#[test]
fn test_empty_title() {
    let env = setup_test_env();

    // Empty title should be rejected
    let args = NewArgs {
        title: Some("".to_string()),
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    let result = commands::new(args);
    assert!(result.is_err(), "new should fail with empty title");
    assert_eq!(env.count_all_items(), 0);
}

#[test]
fn test_very_long_title() {
    let env = setup_test_env();

    let long_title = "A".repeat(500);
    let args = NewArgs {
        title: Some(long_title),
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed with long title");
    assert_eq!(env.count_all_items(), 1);

    // Filename should be truncated
    let files = env.list_stack_files();
    let filename = files[0].file_name().unwrap().to_str().unwrap();
    assert!(filename.len() < 200, "Filename should be truncated");
}

#[test]
fn test_whitespace_only_title() {
    let _env = setup_test_env();

    let args = NewArgs {
        title: Some("   ".to_string()),
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    // Whitespace-only title should be rejected (trimmed to empty)
    let result = commands::new(args);
    assert!(result.is_err(), "whitespace-only title should be rejected");
}

#[test]
fn test_category_with_special_characters() {
    let env = setup_test_env();

    let args = NewArgs {
        title: Some("Task".to_string()),
        category: Some("my-category_v2".to_string()),
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed");
    assert_eq!(env.list_category_files("my-category_v2").len(), 1);
}

#[test]
fn test_label_with_special_characters() {
    let env = setup_test_env();

    let args = NewArgs {
        title: Some("Task".to_string()),
        labels: vec![
            "bug-fix".to_string(),
            "v2.0".to_string(), // will be normalized to v2-0
            "priority_high".to_string(),
        ],
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed");

    let files = env.list_stack_files();
    let content = env.read_item(&files[0]);
    assert!(content.contains("- bug-fix"), "Label with dash");
    assert!(
        content.contains("- v2-0"),
        "Label with dot normalized to dash"
    );
    assert!(content.contains("- priority_high"), "Label with underscore");
}

#[test]
fn test_duplicate_labels_ignored() {
    let env = setup_test_env();

    let args = NewArgs {
        title: Some("Task".to_string()),
        labels: vec!["bug".to_string(), "bug".to_string(), "bug".to_string()],
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed");

    let files = env.list_stack_files();
    assert_eq!(Item::load(&files[0]).unwrap().labels(), ["bug"]);
}

// =============================================================================
// Partial ID Matching
// =============================================================================

#[test]
fn test_partial_id_matching() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-ABCD", "Task One", "open", &[], None);
    create_test_item(&env, "260201-EFGH", "Task Two", "open", &[], None);

    // Update with partial ID
    let args = UpdateArgs {
        id: Some("2601".to_string()), // Should match "260101-ABCD"
        title: Some("Updated".to_string()),
        ..UpdateArgs::default()
    };

    commands::update(args).expect("update with partial ID should succeed");
    assert!(env.stack_path().join("260101-ABCD-updated.md").exists());
    assert!(env.stack_path().join("260201-EFGH-task-two.md").exists());
}

#[test]
fn test_ambiguous_partial_id() {
    let env = setup_test_env_non_interactive();

    create_test_item(&env, "260101-AAAA", "Task One", "open", &[], None);
    create_test_item(&env, "260101-BBBB", "Task Two", "open", &[], None);

    // Ambiguous ID should fail
    let args = UpdateArgs {
        id: Some("2601".to_string()), // Matches both items
        title: Some("Updated".to_string()),
        ..UpdateArgs::default()
    };

    let result = commands::update(args);
    assert!(result.is_err(), "update with ambiguous ID should fail");
}

/// An unset variable in a script must not match the only item
#[test]
fn test_empty_id_matches_nothing() {
    let env = setup_test_env_non_interactive();
    let path = create_test_item(&env, "260101-AAAA", "Task", "open", &[], None);

    assert!(commands::execute_close(Some(String::new()), None).is_err());
    assert!(path.exists());
}

#[test]
fn test_title_is_not_part_of_the_id() {
    let env = setup_test_env_non_interactive();
    let path = create_test_item(&env, "260109", "Fix Login", "open", &[], None);

    assert!(commands::execute_close(Some("fix".to_string()), None).is_err());
    assert!(path.exists());
    commands::execute_close(Some("260109".to_string()), None).unwrap();
}

#[test]
fn test_renamed_files_are_found_by_id() {
    let env = setup_test_env_non_interactive();
    let path = create_test_item(&env, "260101-AAA", "Task", "open", &[], None);
    std::fs::rename(path, env.stack_path().join("notes.md")).unwrap();

    commands::execute_close(Some("260101-aaa".to_string()), None).unwrap();
    assert!(env.archive_path().join("notes.md").exists());
}

/// The pattern determines the shape of the ID, so the filename doesn't tell where it ends
#[test]
fn test_custom_id_patterns_are_found() {
    for (id, partial) in [
        ("26009-0A2BK4", "26009"),
        ("0A2BK4MN", "k4m"),
        ("PROJ-ABC", "proj-abc"),
        ("260109-0A2B-K4M", "0a2b-k4m"),
    ] {
        let env = setup_test_env_non_interactive();
        create_test_item(&env, id, "Some k4 proj task", "open", &[], None);
        create_test_item(&env, "260101-XXX", "k4m proj abc 26009", "open", &[], None);

        commands::execute_close(Some(partial.to_string()), None)
            .unwrap_or_else(|e| panic!("{partial} should match {id}: {e}"));
        assert_eq!(
            env.list_archive_files(),
            [env.archive_path()
                .join(format!("{id}-some-k4-proj-task.md"))]
        );
    }
}
