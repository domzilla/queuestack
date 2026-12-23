//! # Search Command Tests
//!
//! Tests for the `qs search` command.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use common::{
    create_archived_item, create_test_item, qs_cmd, qs_stdout, setup_test_env,
    setup_test_env_non_interactive, GlobalConfigBuilder, TestEnv,
};
use predicates::prelude::*;

const LOGIN_BUG: &str = "queuestack/260101-AAA-login-bug.md\n";

/// Creates two open items and a closed one
fn setup_items() -> TestEnv {
    let env = setup_test_env();
    create_test_item(&env, "260101-AAA", "Login Bug", "open", &[], None);
    create_test_item(&env, "260102-BBB", "Feature Request", "open", &[], None);
    create_archived_item(&env, "260103-CCC", "Old Login", &[], None);
    env
}

fn search(env: &TestEnv, args: &[&str]) -> String {
    qs_stdout(env, &[&["search", "--no-interactive"], args].concat())
}

fn assert_no_match(env: &TestEnv, args: &[&str]) {
    qs_cmd(env)
        .args(["search", "--no-interactive"])
        .args(args)
        .assert()
        .code(1)
        .stdout("")
        // Matched by the Mac app
        .stderr(predicate::str::contains("No items found"));
}

#[test]
fn test_search_title_and_id() {
    let env = setup_items();
    assert_eq!(search(&env, &["LOGIN"]), LOGIN_BUG);
    assert_eq!(search(&env, &["og"]), LOGIN_BUG);
    assert_eq!(search(&env, &["101-aaa"]), LOGIN_BUG);
}

#[test]
fn test_search_no_results() {
    let env = setup_items();
    assert_no_match(&env, &["nonexistent"]);
    assert_no_match(&env, &["  "]);
}

#[test]
fn test_search_body_only_with_full_text() {
    let env = setup_items();
    assert_no_match(&env, &["item body"]);
    assert_eq!(
        search(&env, &["Item Body", "--full-text"]),
        format!("{LOGIN_BUG}queuestack/260102-BBB-feature-request.md\n")
    );
}

#[test]
fn test_search_closed_items() {
    let env = setup_items();
    let old_login = "queuestack/.archive/260103-CCC-old-login.md\n";
    assert_eq!(search(&env, &["login", "--closed"]), old_login);
    assert_eq!(
        search(&env, &["item body", "--closed", "--full-text"]),
        old_login
    );
}

/// Several matches need a selection, so listing them shows that the flag or config is applied
#[test]
fn test_search_non_interactive_lists_all_matches() {
    let expected = "queuestack/260101-AAA-task-a.md\nqueuestack/260102-BBB-task-b.md\n";
    let create_items = |env: &TestEnv| {
        create_test_item(env, "260101-AAA", "Task A", "open", &[], None);
        create_test_item(env, "260102-BBB", "Task B", "open", &[], None);
    };

    let env = setup_test_env();
    create_items(&env);
    assert_eq!(search(&env, &["task"]), expected);
    qs_cmd(&env).args(["search", "task"]).assert().code(1);
    drop(env);

    let env = setup_test_env_non_interactive();
    create_items(&env);
    assert_eq!(qs_stdout(&env, &["search", "task"]), expected);
}

#[test]
fn test_search_without_init() {
    let env = TestEnv::new();
    env.write_global_config(&GlobalConfigBuilder::new().build());
    create_test_item(&env, "260101-AAA", "Test", "open", &[], None);

    qs_cmd(&env)
        .args(["search", "test", "--no-interactive"])
        .assert()
        .code(1)
        .stdout("");
}
