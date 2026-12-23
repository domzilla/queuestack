//! # Edit Tests
//!
//! Tests for applying the changes made to an item in the wizard.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use std::path::{Path, PathBuf};

use common::{
    create_archived_item, create_test_item, create_test_item_with_attachments,
    setup_test_env_non_interactive, TestEnv,
};
use queuestack::{commands::edit, tui::screens::WizardOutput, Config, Item};

/// What the wizard returns if nothing is changed
fn unchanged(item: &Item, category: Option<&str>) -> WizardOutput {
    WizardOutput {
        title: item.title().to_string(),
        attachments: item.attachments().to_vec(),
        category: category.map(String::from),
        labels: item.labels().to_vec(),
        skip_editor: true,
    }
}

fn apply(path: &Path, output: &WizardOutput) -> PathBuf {
    let config = Config::load().unwrap();
    edit::apply(&config, path, &Item::load(path).unwrap(), output).unwrap()
}

#[test]
fn test_edit_moves_item_and_attachments() {
    let env = setup_test_env_non_interactive();
    let path =
        create_test_item_with_attachments(&env, "260101-AAA", "Old", "open", &["1-a.txt"], None);
    let file = env.create_test_file("b.txt", "content");

    let mut output = unchanged(&Item::load(&path).unwrap(), Some("bugs"));
    output.title = "New".to_string();
    output.labels = vec!["bug".to_string()];
    output.attachments.push(file.to_str().unwrap().to_string());
    let new_path = apply(&path, &output);

    assert_eq!(
        new_path.canonicalize().unwrap(),
        env.stack_path()
            .join("bugs/260101-AAA-new.md")
            .canonicalize()
            .unwrap()
    );
    let item = Item::load(&new_path).unwrap();
    assert_eq!(item.title(), "New");
    assert_eq!(item.labels(), ["bug"]);
    assert_eq!(item.attachments(), ["1-a.txt", "2-b.txt"]);

    let attachment_dir = TestEnv::attachment_dir_for_item(&new_path);
    assert!(attachment_dir.join("1-a.txt").exists());
    assert!(attachment_dir.join("2-b.txt").exists());
    assert!(!TestEnv::attachment_dir_for_item(&path).exists());
}

#[test]
fn test_edit_removes_attachments() {
    let env = setup_test_env_non_interactive();
    let urls = ["https://a.com", "https://b.com", "https://b.com"];
    let path = create_test_item_with_attachments(&env, "260101-AAA", "Task", "open", &urls, None);

    let mut output = unchanged(&Item::load(&path).unwrap(), None);
    output.attachments.truncate(2);
    output.attachments[1] = "https://c.com".to_string();
    let new_path = apply(&path, &output);

    assert_eq!(
        Item::load(&new_path).unwrap().attachments(),
        ["https://a.com", "https://c.com"]
    );
}

/// The wizard only removes attachments from the end, so later ones have to be entered again
#[test]
fn test_edit_keeps_attachments_entered_again() {
    let env = setup_test_env_non_interactive();
    let attachments = ["https://a.com", "2-b.txt"];
    let path =
        create_test_item_with_attachments(&env, "260101-AAA", "Task", "open", &attachments, None);

    let mut output = unchanged(&Item::load(&path).unwrap(), None);
    output.attachments = vec!["2-b.txt".to_string()];
    apply(&path, &output);

    assert_eq!(Item::load(&path).unwrap().attachments(), ["2-b.txt"]);
    assert_eq!(env.list_attachment_files("260101-AAA").len(), 1);
}

#[test]
fn test_edit_keeps_label_listed_twice() {
    let env = setup_test_env_non_interactive();
    let path = create_test_item(&env, "260101-AAA", "Task", "open", &["bug", "bug"], None);

    let mut output = unchanged(&Item::load(&path).unwrap(), None);
    // The wizard lists every label once
    output.labels = vec!["bug".to_string()];
    apply(&path, &output);

    assert!(Item::load(&path)
        .unwrap()
        .labels()
        .contains(&"bug".to_string()));
}

/// The item must not list a file that's gone
#[test]
fn test_failed_edit_keeps_removed_attachments() {
    let env = setup_test_env_non_interactive();
    let attachments = ["1-a.txt"];
    let path =
        create_test_item_with_attachments(&env, "260101-AAA", "Old", "open", &attachments, None);
    // In the way of the renamed item
    create_test_item(&env, "260101-AAA", "New", "open", &[], None);
    let original = Item::load(&path).unwrap();
    let mut output = unchanged(&original, None);
    output.title = "New".to_string();
    output.attachments.clear();

    let config = Config::load().unwrap();
    assert!(edit::apply(&config, &path, &original, &output).is_err());

    assert_eq!(Item::load(&path).unwrap().attachments(), attachments);
    let attachment_dir = TestEnv::attachment_dir_for_item(&path);
    assert!(attachment_dir.join("1-a.txt").exists());
}

#[test]
fn test_edit_applies_other_changes_if_an_attachment_fails() {
    use std::os::unix::fs::PermissionsExt;

    let env = setup_test_env_non_interactive();
    let attachments = ["https://a.com"];
    let path =
        create_test_item_with_attachments(&env, "260101-AAA", "Old", "open", &attachments, None);
    let unreadable = env.create_test_file("unreadable.txt", "content");
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
    let original = Item::load(&path).unwrap();
    let mut output = unchanged(&original, Some("bugs"));
    output.title = "New".to_string();
    output.labels = vec!["bug".to_string()];
    output.attachments = vec![unreadable.to_str().unwrap().to_string()];

    let config = Config::load().unwrap();
    assert!(edit::apply(&config, &path, &original, &output).is_err());

    let item = Item::load(&env.stack_path().join("bugs/260101-AAA-new.md")).unwrap();
    assert_eq!(item.labels(), ["bug"]);
    assert!(item.attachments().is_empty());
}

#[test]
fn test_edit_keeps_changes_made_in_the_meantime() {
    let env = setup_test_env_non_interactive();
    let labels = &["old", "kept"];
    let path = create_test_item(&env, "260101-AAA", "Task", "open", labels, None);
    let original = Item::load(&path).unwrap();
    let mut output = unchanged(&original, None);
    output.labels = vec!["kept".to_string(), "new".to_string()];

    let mut item = original.clone();
    item.add_label("other");
    item.add_attachment("https://a.com".to_string());
    item.body.push_str("Notes\n");
    item.save(&path).unwrap();
    edit::apply(&Config::load().unwrap(), &path, &original, &output).unwrap();

    let item = Item::load(&path).unwrap();
    assert_eq!(item.labels(), ["kept", "other", "new"]);
    assert_eq!(item.attachments(), ["https://a.com"]);
    assert!(item.body.ends_with("Notes\n"));
}

#[test]
fn test_edit_keeps_closed_items_in_the_archive() {
    let env = setup_test_env_non_interactive();
    let path = create_archived_item(&env, "260101-AAA", "Task", &[], None);

    let output = unchanged(&Item::load(&path).unwrap(), Some("bugs"));
    apply(&path, &output);

    assert!(env.archive_path().join("bugs/260101-AAA-task.md").exists());
}
