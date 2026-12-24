//! # List Command Tests
//!
//! Tests for filtering and sorting in the `qs list` command. The output formats of its modes are
//! covered in `output_format.rs`.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use common::{
    create_archived_item, create_test_item, create_test_template, qs_cmd, qs_stdout,
    setup_test_env, GlobalConfigBuilder, TestEnv,
};

/// Creates an item with a certain author and creation date
fn create_item_by(env: &TestEnv, id: &str, author: &str, created_at: &str) {
    let path = create_test_item(env, id, "Task", "open", &[], None);
    let content = env
        .read_item(&path)
        .replace("Test User", author)
        .replace("2026-01-09T12:00:00Z", created_at);
    std::fs::write(path, content).unwrap();
}

#[test]
fn test_list_filter_by_status() {
    let env = setup_test_env();
    create_test_item(&env, "260101-AAA", "Open", "open", &[], None);
    create_archived_item(&env, "260102-BBB", "Closed", &[], None);

    let open = "queuestack/260101-AAA-open.md\n";
    let closed = "queuestack/.archive/260102-BBB-closed.md\n";
    assert_eq!(qs_stdout(&env, &["list", "--no-interactive"]), open);
    assert_eq!(
        qs_stdout(&env, &["list", "--no-interactive", "--open"]),
        open
    );
    assert_eq!(
        qs_stdout(&env, &["list", "--no-interactive", "--closed"]),
        closed
    );
    qs_cmd(&env)
        .args(["list", "--open", "--closed"])
        .assert()
        .code(2);
}

#[test]
fn test_list_skips_symlinks() {
    let env = setup_test_env();
    let item = create_test_item(&env, "260101-AAA", "Task", "open", &[], None);
    let outside = env.project_path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::copy(&item, outside.join("260102-BBB.md")).unwrap();
    std::os::unix::fs::symlink(&item, env.stack_path().join("260103-CCC.md")).unwrap();
    std::os::unix::fs::symlink(&outside, env.stack_path().join("linked")).unwrap();

    assert_eq!(
        qs_stdout(&env, &["list", "--no-interactive"]),
        "queuestack/260101-AAA-task.md\n"
    );
}

#[test]
fn test_list_filter_by_label() {
    let env = setup_test_env();
    create_test_item(&env, "260101-AAA", "A", "open", &["bug"], None);
    create_test_item(&env, "260102-BBB", "B", "open", &["my-label"], None);
    create_test_item(&env, "260103-CCC", "C", "open", &["feature"], None);

    let list = |labels: &[&str]| {
        qs_stdout(
            &env,
            &[&["list", "--no-interactive", "--label"], labels].concat(),
        )
    };
    assert_eq!(list(&["BUG"]), "queuestack/260101-AAA-a.md\n");
    assert_eq!(
        list(&["bug", "my label"]),
        "queuestack/260101-AAA-a.md\nqueuestack/260102-BBB-b.md\n"
    );
    assert_eq!(list(&["nonexistent"]), "No items found.\n");
}

#[test]
fn test_list_filter_by_category() {
    let env = setup_test_env();
    create_test_item(&env, "260101-AAA", "A", "open", &[], Some("my-bugs"));
    create_test_item(&env, "260102-BBB", "B", "open", &[], None);

    let list = |category| qs_stdout(&env, &["list", "--no-interactive", "--category", category]);
    assert_eq!(list("My Bugs"), "queuestack/my-bugs/260101-AAA-a.md\n");
    assert_eq!(list("uncategorized"), "queuestack/260102-BBB-b.md\n");
}

#[test]
fn test_list_filter_by_author() {
    let env = setup_test_env();
    create_item_by(&env, "260101-AAA", "Jane Doe", "2026-01-01T00:00:00Z");
    create_item_by(&env, "260102-BBB", "John", "2026-01-02T00:00:00Z");

    assert_eq!(
        qs_stdout(&env, &["list", "--no-interactive", "--author", "jane"]),
        "queuestack/260101-AAA-task.md\n"
    );
}

#[test]
fn test_list_combined_filters() {
    let env = setup_test_env();
    create_test_item(&env, "260101-AAA", "A", "open", &["bug"], Some("ui"));
    create_test_item(&env, "260102-BBB", "B", "open", &["bug"], None);
    create_test_item(&env, "260103-CCC", "C", "open", &["feature"], Some("ui"));

    assert_eq!(
        qs_stdout(
            &env,
            &[
                "list",
                "--no-interactive",
                "--label",
                "bug",
                "--category",
                "ui"
            ]
        ),
        "queuestack/ui/260101-AAA-a.md\n"
    );
}

#[test]
fn test_list_sort() {
    let env = setup_test_env();
    create_item_by(&env, "260101-AAA", "Me", "2026-01-02T00:00:00Z");
    create_item_by(&env, "260102-BBB", "Me", "2026-01-03T00:00:00Z");
    create_item_by(&env, "260103-CCC", "Me", "2026-01-01T00:00:00Z");

    let ids = |sort| {
        let stdout = qs_stdout(&env, &["list", "--no-interactive", "--sort", sort]);
        let lines = stdout.lines();
        lines
            .map(|line| line["queuestack/260101-".len()..][..3].to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("id"), ["AAA", "BBB", "CCC"]);
    assert_eq!(ids("date"), ["BBB", "AAA", "CCC"]);
}

#[test]
fn test_list_sort_by_title() {
    let env = setup_test_env();
    create_test_item(&env, "260101-AAA", "zebra", "open", &[], None);
    create_test_item(&env, "260102-BBB", "Apple", "open", &[], None);
    create_test_item(&env, "260103-CCC", "mango", "open", &[], None);

    assert_eq!(
        qs_stdout(&env, &["list", "--no-interactive", "--sort", "title"]),
        "queuestack/260102-BBB-apple.md\nqueuestack/260103-CCC-mango.md\nqueuestack/260101-AAA-zebra.md\n"
    );
}

#[test]
fn test_list_templates_applies_filters() {
    let env = setup_test_env();
    create_test_template(&env, "260101-AAA", "Bug", &["bug"], Some("ui"));
    create_test_template(&env, "260102-BBB", "Feature", &["feature"], None);

    assert_eq!(
        qs_stdout(&env, &["list", "--templates", "--label", "bug"]),
        "queuestack/.templates/ui/260101-AAA-bug.md\n"
    );
    assert_eq!(
        qs_stdout(&env, &["list", "--templates", "--category", "bugs"]),
        "No templates found.\n"
    );
}

/// The reader may only want the first lines
#[test]
fn test_list_with_closed_output() {
    let env = setup_test_env();
    create_test_item(&env, "260101-AAA", "A", "open", &[], None);

    for args in [
        &["list", "--no-interactive"][..],
        &["list", "--meta", "--id", "260101-AAA"],
    ] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = std::process::Command::new(assert_cmd::cargo::cargo_bin!("qs"))
            .args(args)
            .current_dir(env.project_path())
            .env("HOME", env.home_dir.path())
            .stdout(writer)
            .stderr(std::process::Stdio::piped())
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
    }
}

/// Items in a project whose own path looks like an attachment directory are items nevertheless
#[test]
fn test_list_in_directory_named_like_attachments() {
    let env = TestEnv::new();
    env.write_global_config(&GlobalConfigBuilder::new().build());
    let project = env.project_path().join("mail.attachments");
    std::fs::create_dir_all(project.join("queuestack")).unwrap();
    std::fs::write(project.join(".queuestack"), "").unwrap();

    let list = |args: &[&str]| {
        let assert = qs_cmd(&env).current_dir(&project).args(args).assert();
        String::from_utf8(assert.success().get_output().stdout.clone()).unwrap()
    };
    let path = list(&["new", "Task", "--no-interactive"]);
    assert_eq!(list(&["list", "--no-interactive"]), path);
}

#[test]
fn test_list_without_init() {
    let env = TestEnv::new();
    env.write_global_config(&GlobalConfigBuilder::new().build());
    create_test_item(&env, "260101-AAA", "A", "open", &["bug"], Some("bugs"));

    for mode in [&[][..], &["--labels"], &["--categories"], &["--templates"]] {
        let args = [&["list", "--no-interactive"], mode].concat();
        qs_cmd(&env).args(args).assert().code(1).stdout("");
    }
}
