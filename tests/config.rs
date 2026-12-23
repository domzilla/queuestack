//! # Config Tests
//!
//! Tests for configuration handling including interactive flags, use_git_user,
//! editor settings, and custom directory configurations.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use common::{
    create_test_item, qs_cmd, setup_test_env, GlobalConfigBuilder, ProjectConfigBuilder, TestEnv,
    NO_INTERACTIVE,
};
use queuestack::{
    commands::{self, execute_close, NewArgs},
    config::GlobalConfig,
    Item,
};

// =============================================================================
// use_git_user Config Tests
// =============================================================================

/// Without a user_name, the name in the git config is only used if that's allowed.
#[test]
fn test_use_git_user_without_user_name() {
    let env = setup_test_env();
    std::fs::write(
        env.home_dir.path().join(".gitconfig"),
        "[user]\nname = Git User\n",
    )
    .unwrap();
    let new = |use_git_user: bool| {
        env.write_global_config(&format!("use_git_user = {use_git_user}\n"));
        qs_cmd(&env)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["new", "Task", "--no-interactive"])
            .assert()
    };

    new(false).code(1).stdout("");
    assert!(env.list_stack_files().is_empty());

    new(true).success();
    let item = Item::load(&env.list_stack_files()[0]).unwrap();
    assert_eq!(item.author(), "Git User");
}

/// Tests that use_git_user=true allows falling back to git config.
/// Note: This test verifies the config is parsed correctly; actual git fallback
/// depends on git being configured on the test machine.
#[test]
fn test_use_git_user_enabled_with_explicit_name() {
    let env = TestEnv::new();
    // When both user_name and use_git_user are set, user_name takes precedence
    env.write_global_config(
        &GlobalConfigBuilder::new()
            .user_name("Config User")
            .use_git_user(true)
            .build(),
    );
    commands::init().expect("init should succeed");

    let args = NewArgs {
        title: Some("Test".to_string()),
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed");

    let files = env.list_stack_files();
    let content = env.read_item(&files[0]);
    assert!(
        content.contains("author: Config User"),
        "Explicit user_name should take precedence over git"
    );
}

// =============================================================================
// editor Config Tests
// =============================================================================

/// Tests that Config::editor() returns the configured value.
#[test]
fn test_config_editor_resolution() {
    use queuestack::Config;

    let env = TestEnv::new();
    env.write_global_config(
        &GlobalConfigBuilder::new()
            .editor("custom-editor")
            .interactive(false)
            .build(),
    );
    commands::init().expect("init should succeed");

    let config = Config::load().expect("load config");
    assert_eq!(
        config.editor(),
        Some("custom-editor".to_string()),
        "Config should return custom editor"
    );
}

// =============================================================================
// Custom Config Directory Tests
// =============================================================================

#[test]
fn test_custom_stack_directory() {
    let env = TestEnv::new();
    env.write_global_config(&GlobalConfigBuilder::new().build());
    env.write_project_config(&ProjectConfigBuilder::new().stack_dir("tasks").build());

    let tasks_dir = env.project_path().join("tasks");
    let archive_dir = tasks_dir.join("archive");
    std::fs::create_dir_all(&tasks_dir).expect("create tasks dir");
    std::fs::create_dir_all(&archive_dir).expect("create archive dir");

    let args = NewArgs {
        title: Some("Task".to_string()),
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed");

    // Check item was created in custom directory
    let files: Vec<_> = std::fs::read_dir(&tasks_dir)
        .expect("read tasks dir")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "md"))
        .collect();

    assert_eq!(files.len(), 1, "Item should be in custom stack dir");
}

#[test]
fn test_custom_archive_directory() {
    let env = TestEnv::new();
    env.write_global_config(&GlobalConfigBuilder::new().interactive(false).build());
    env.write_project_config(&ProjectConfigBuilder::new().archive_dir("done").build());

    std::fs::create_dir_all(env.stack_path()).expect("create stack dir");
    std::fs::create_dir_all(env.stack_path().join("done")).expect("create archive dir");

    create_test_item(&env, "260101-AAA", "Task", "open", &[], None);
    execute_close(Some("260101".to_string()), None).expect("close should succeed");

    let done_dir = env.stack_path().join("done");
    let files: Vec<_> = std::fs::read_dir(&done_dir)
        .expect("read done dir")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "md"))
        .collect();

    assert_eq!(files.len(), 1, "Item should be in custom archive dir");
}

// =============================================================================
// Global Config Isolation Tests
// =============================================================================

// =============================================================================
// Config Validation Tests (setup command updates)
// =============================================================================

/// Tests that setup adds missing options to existing config.
#[test]
fn test_setup_adds_missing_options() {
    let env = TestEnv::new();

    // Write minimal config - missing most fields
    env.write_global_config(r#"user_name = "Test User""#);

    // Validate should detect missing fields
    let validation = GlobalConfig::validate().expect("validate should succeed");
    assert!(validation.has_changes(), "Should detect missing fields");
    assert!(
        validation.missing.contains(&"use_git_user".to_string()),
        "Should report use_git_user as missing"
    );
    assert!(
        validation.missing.contains(&"interactive".to_string()),
        "Should report interactive as missing"
    );

    // Update should add the fields
    let validation = GlobalConfig::update_if_needed().expect("update should succeed");
    assert!(validation.has_changes(), "Should have made changes");

    // Re-validate should show no changes needed
    let validation = GlobalConfig::validate().expect("validate should succeed");
    assert!(
        !validation.has_changes(),
        "After update, config should be complete"
    );

    // Verify the config is parseable
    let config = GlobalConfig::load().expect("load should succeed");
    assert_eq!(config.user_name, Some("Test User".to_string()));
    assert!(config.use_git_user); // default
    assert!(config.interactive); // default
}

/// Tests that setup removes unrecognized/invalid options.
#[test]
fn test_setup_removes_invalid_options() {
    let env = TestEnv::new();

    // Write config with unknown field
    env.write_global_config(
        r#"
user_name = "Test User"
use_git_user = true
interactive = true
id_pattern = "%y%m%d-%T%RRR"
unknown_field = "should be removed"
another_typo = 42
"#,
    );

    // Validate should detect invalid fields
    let validation = GlobalConfig::validate().expect("validate should succeed");
    assert!(validation.has_changes(), "Should detect invalid fields");
    assert!(
        validation.invalid.contains(&"unknown_field".to_string()),
        "Should report unknown_field as invalid"
    );
    assert!(
        validation.invalid.contains(&"another_typo".to_string()),
        "Should report another_typo as invalid"
    );

    // Update should remove them
    GlobalConfig::update_if_needed().expect("update should succeed");

    // Re-validate should show no changes needed
    let validation = GlobalConfig::validate().expect("validate should succeed");
    assert!(
        !validation.has_changes(),
        "After update, no invalid fields should remain"
    );

    // Verify unknown fields are gone from the file content
    let content = env.read_global_config();
    assert!(
        !content.contains("unknown_field"),
        "unknown_field should be removed"
    );
    assert!(
        !content.contains("another_typo"),
        "another_typo should be removed"
    );
}

/// Tests that setup preserves user-set values during update.
#[test]
fn test_setup_preserves_user_values() {
    let env = TestEnv::new();

    // Write config with custom values
    env.write_global_config(
        r#"
user_name = "Custom Name"
use_git_user = false
editor = "nvim"
interactive = false
id_pattern = "%y%j-%RRR"
stack_dir = "tasks"
archive_dir = "done"
template_dir = "blueprints"
"#,
    );

    // This config is complete, no changes should be needed
    let validation = GlobalConfig::validate().expect("validate should succeed");
    assert!(
        !validation.has_changes(),
        "Complete config should not need changes"
    );

    // Now add an invalid field and update
    env.write_global_config(
        r#"
user_name = "Custom Name"
use_git_user = false
editor = "nvim"
interactive = false
id_pattern = "%y%j-%RRR"
stack_dir = "tasks"
archive_dir = "done"
template_dir = "blueprints"
invalid_option = true
"#,
    );

    GlobalConfig::update_if_needed().expect("update should succeed");

    // Verify custom values are preserved
    let config = GlobalConfig::load().expect("load should succeed");
    assert_eq!(config.user_name, Some("Custom Name".to_string()));
    assert!(!config.use_git_user);
    assert_eq!(config.editor, Some("nvim".to_string()));
    assert!(!config.interactive);
    assert_eq!(config.id_pattern, "%y%j-%RRR");
    assert_eq!(config.stack_dir, Some("tasks".to_string()));
    assert_eq!(config.archive_dir, Some("done".to_string()));
    assert_eq!(config.template_dir, Some("blueprints".to_string()));
}

/// Tests that setup migrates legacy field names (default_id_pattern -> id_pattern).
#[test]
fn test_setup_migrates_legacy_fields() {
    let env = TestEnv::new();

    // Write config with legacy field name
    env.write_global_config(
        r#"
user_name = "Test User"
use_git_user = true
interactive = true
default_id_pattern = "%y%j-%RRR"
"#,
    );

    // Validate should detect the legacy field
    let validation = GlobalConfig::validate().expect("validate should succeed");
    assert!(validation.has_changes(), "Should detect legacy field");
    assert!(
        validation
            .migrated
            .iter()
            .any(|(old, new)| old == "default_id_pattern" && new == "id_pattern"),
        "Should report default_id_pattern -> id_pattern migration"
    );

    // Update should migrate it
    GlobalConfig::update_if_needed().expect("update should succeed");

    // Verify the config uses new field name and preserves the value
    let content = env.read_global_config();
    assert!(
        !content.contains("default_id_pattern"),
        "Legacy field name should be removed"
    );
    assert!(
        content.contains("id_pattern"),
        "New field name should be present"
    );

    let config = GlobalConfig::load().expect("load should succeed");
    assert_eq!(
        config.id_pattern, "%y%j-%RRR",
        "ID pattern value should be preserved"
    );
}

/// Setup rewrites the config if a field is missing, which must not break quoted values.
#[test]
fn test_setup_keeps_quoted_values() {
    let env = TestEnv::new();
    let editor = r#"nvim -c ":normal G""#;
    env.write_global_config(&format!("editor = '{editor}'\n"));

    qs_cmd(&env)
        .args(["setup", "--shell", "fish"])
        .assert()
        .success();

    let config = GlobalConfig::load().unwrap();
    assert_eq!(config.editor.as_deref(), Some(editor));
    let completions = env.home_dir.path().join(".config/fish/completions/qs.fish");
    assert!(completions.exists());
}

/// The new name wins if a config contains both, which can happen when it's edited by hand.
#[test]
fn test_legacy_field_next_to_new_one() {
    let env = TestEnv::new();
    env.write_global_config("default_id_pattern = \"old\"\nid_pattern = \"new\"\n");

    assert_eq!(GlobalConfig::load().unwrap().id_pattern, "new");
    GlobalConfig::update_if_needed().unwrap();
    assert!(!env.read_global_config().contains("default_id_pattern"));
    assert_eq!(GlobalConfig::load().unwrap().id_pattern, "new");
}
