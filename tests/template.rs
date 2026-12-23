//! # Template Tests
//!
//! Tests for the template feature: creating templates, listing templates,
//! and creating items from templates.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use common::{create_test_template, qs_cmd, qs_stdout, setup_test_env, TestEnv, NO_INTERACTIVE};
use queuestack::{
    commands::{self, NewArgs},
    storage, Item,
};

// =============================================================================
// Creating Templates
// =============================================================================

#[test]
fn test_new_as_template() {
    let env = setup_test_env();

    let args = NewArgs {
        title: Some("Bug Report Template".to_string()),
        labels: vec!["bug".to_string()],
        interactive: NO_INTERACTIVE,
        as_template: true,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed");

    // Template should be in .templates directory
    let templates = env.list_template_files();
    assert_eq!(templates.len(), 1, "Should have one template");

    let content = env.read_item(&templates[0]);
    assert!(
        content.contains("title: Bug Report Template"),
        "Should have correct title"
    );
    assert!(
        content.contains("status: template"),
        "Should have template status"
    );
    assert!(content.contains("- bug"), "Should have bug label");
}

#[test]
fn test_new_as_template_with_category() {
    let env = setup_test_env();

    let args = NewArgs {
        title: Some("Feature Request Template".to_string()),
        labels: vec!["feature".to_string()],
        category: Some("features".to_string()),
        interactive: NO_INTERACTIVE,
        as_template: true,
        ..NewArgs::default()
    };

    commands::new(args).expect("new should succeed");

    // Template should be in .templates/features directory
    let templates = env.list_template_files();
    assert_eq!(templates.len(), 1, "Should have one template");

    let template_path = &templates[0];
    assert!(
        template_path
            .to_string_lossy()
            .contains(".templates/features/"),
        "Template should be in features category: {}",
        template_path.display()
    );
}

// =============================================================================
// Listing Templates
// =============================================================================

#[test]
fn test_list_templates() {
    let env = setup_test_env();

    // Create two templates
    for title in ["Bug Report", "Feature Request"] {
        let args = NewArgs {
            title: Some(title.to_string()),
            interactive: NO_INTERACTIVE,
            as_template: true,
            ..NewArgs::default()
        };
        commands::new(args).expect("new should succeed");
    }

    let stdout = qs_stdout(&env, &["list", "--templates", "--no-interactive"]);
    let mut listed: Vec<_> = stdout
        .lines()
        .map(|path| env.project_path().join(path))
        .collect();
    let mut templates = env.list_template_files();
    listed.sort();
    templates.sort();
    assert_eq!(templates.len(), 2);
    assert_eq!(listed, templates);
}

// =============================================================================
// Creating from Templates
// =============================================================================

#[test]
fn test_new_from_template() {
    let env = setup_test_env();

    // First, create a template
    let template_args = NewArgs {
        title: Some("Bug Report".to_string()),
        labels: vec!["bug".to_string()],
        interactive: NO_INTERACTIVE,
        as_template: true,
        ..NewArgs::default()
    };
    commands::new(template_args).expect("create template should succeed");

    // Get template ID for reference
    let templates = env.list_template_files();
    let template = Item::load(&templates[0]).unwrap();
    let template_id = template.id();

    // Create item from template
    let item_args = NewArgs {
        title: Some("Login Bug".to_string()),
        interactive: NO_INTERACTIVE,
        from_template: Some(Some(template_id.to_string())),
        ..NewArgs::default()
    };
    commands::new(item_args).expect("create from template should succeed");

    // Verify item was created (not template)
    let items = env.list_stack_files();
    assert_eq!(items.len(), 1, "Should have one item");

    let item_content = env.read_item(&items[0]);
    assert!(
        item_content.contains("title: Login Bug"),
        "Should have new title"
    );
    assert!(item_content.contains("status: open"), "Should be open");
}

#[test]
fn test_new_from_template_inherits_labels() {
    let env = setup_test_env();

    // Create template with labels
    let template_args = NewArgs {
        title: Some("Bug Template".to_string()),
        labels: vec!["bug".to_string(), "needs-triage".to_string()],
        interactive: NO_INTERACTIVE,
        as_template: true,
        ..NewArgs::default()
    };
    commands::new(template_args).expect("create template should succeed");

    let templates = env.list_template_files();
    let template = Item::load(&templates[0]).unwrap();
    let template_id = template.id();

    // Create item from template with additional label
    let item_args = NewArgs {
        title: Some("Crash Bug".to_string()),
        labels: vec!["critical".to_string()],
        interactive: NO_INTERACTIVE,
        from_template: Some(Some(template_id.to_string())),
        ..NewArgs::default()
    };
    commands::new(item_args).expect("create from template should succeed");

    // Verify item has merged labels
    let items = env.list_stack_files();
    let item_content = env.read_item(&items[0]);
    assert!(item_content.contains("- bug"), "Should inherit bug label");
    assert!(
        item_content.contains("- needs-triage"),
        "Should inherit needs-triage label"
    );
    assert!(item_content.contains("- critical"), "Should have CLI label");
}

#[test]
fn test_new_from_template_inherits_category() {
    let env = setup_test_env();

    // Create template in a category
    let template_args = NewArgs {
        title: Some("Bug Template".to_string()),
        category: Some("bugs".to_string()),
        interactive: NO_INTERACTIVE,
        as_template: true,
        ..NewArgs::default()
    };
    commands::new(template_args).expect("create template should succeed");

    let templates = env.list_template_files();
    let template = Item::load(&templates[0]).unwrap();
    let template_id = template.id();

    // Create item from template without specifying category
    let item_args = NewArgs {
        title: Some("New Bug".to_string()),
        interactive: NO_INTERACTIVE,
        from_template: Some(Some(template_id.to_string())),
        ..NewArgs::default()
    };
    commands::new(item_args).expect("create from template should succeed");

    // Verify item is in the bugs category
    let items = env.list_category_files("bugs");
    assert_eq!(items.len(), 1, "Should have one item in bugs category");
}

// =============================================================================
// Template Exclusion
// =============================================================================

#[test]
fn test_templates_excluded_from_list() {
    let env = setup_test_env();

    // Create a regular item
    let item_args = NewArgs {
        title: Some("Regular Item".to_string()),
        interactive: NO_INTERACTIVE,
        ..NewArgs::default()
    };
    commands::new(item_args).expect("create item should succeed");

    // Create a template
    let template_args = NewArgs {
        title: Some("Bug Template".to_string()),
        interactive: NO_INTERACTIVE,
        as_template: true,
        ..NewArgs::default()
    };
    commands::new(template_args).expect("create template should succeed");

    let items = env.list_stack_files();
    assert_eq!(items.len(), 1);
    assert_eq!(
        qs_stdout(&env, &["list", "--no-interactive"]),
        format!(
            "queuestack/{}\n",
            items[0].file_name().unwrap().to_str().unwrap()
        )
    );
}

#[test]
fn test_find_template_by_title() {
    let env = setup_test_env();

    // Create a template
    let template_args = NewArgs {
        title: Some("Bug Report".to_string()),
        labels: vec!["bug".to_string()],
        interactive: NO_INTERACTIVE,
        as_template: true,
        ..NewArgs::default()
    };
    commands::new(template_args).expect("create template should succeed");

    // Create item from template by title reference
    let item_args = NewArgs {
        title: Some("My Bug".to_string()),
        interactive: NO_INTERACTIVE,
        from_template: Some(Some("bug report".to_string())), // Case-insensitive title match
        ..NewArgs::default()
    };
    commands::new(item_args).expect("create from template by title should succeed");

    // Verify item was created with inherited label
    let items = env.list_stack_files();
    let item_content = env.read_item(&items[0]);
    assert!(item_content.contains("- bug"), "Should inherit bug label");
}

#[test]
fn test_find_template_by_slug() {
    let env = setup_test_env();
    let path = create_test_template(&env, "260101-AAA", "Crash", &["bug"], None);
    let content = env.read_item(&path).replace("title: Crash", "title: Bug");
    std::fs::write(path, content).unwrap();

    qs_stdout(&env, &["new", "Task", "--from-template", "crash"]);

    let item = Item::load(&env.list_stack_files()[0]).unwrap();
    assert_eq!(item.labels(), ["bug"]);
}

#[test]
fn test_ambiguous_template_reference() {
    let env = setup_test_env();
    create_test_template(&env, "260101-AAA", "Bug A", &[], None);
    create_test_template(&env, "260101-BBB", "Bug B", &[], None);

    for reference in ["260101", "bug"] {
        qs_cmd(&env)
            .args(["new", "Task", "--from-template", reference])
            .assert()
            .code(1)
            .stdout("");
    }
    assert!(env.list_stack_files().is_empty());
}

/// Files that were copied before an error must not end up without a reference in the item
#[test]
fn test_new_from_template_error_keeps_previous_attachments() {
    use std::os::unix::fs::PermissionsExt;

    let env = setup_test_env();
    let path = create_test_template(&env, "260101-AAA", "Template", &[], None);
    let mut template = Item::load(&path).unwrap();
    let attachment_dir = TestEnv::attachment_dir_for_item(&path);
    std::fs::create_dir(&attachment_dir).unwrap();
    for (name, mode) in [("1-a.txt", 0o644), ("2-b.txt", 0o000)] {
        let file = attachment_dir.join(name);
        std::fs::write(&file, "content").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        template.add_attachment(name.to_string());
    }
    template.save(&path).unwrap();

    qs_cmd(&env)
        .args(["new", "Task", "--from-template", "Template"])
        .assert()
        .code(1);

    let item = Item::load(&env.list_stack_files()[0]).unwrap();
    assert_eq!(item.attachments().len(), 1);
}

#[test]
fn test_new_from_template_copies_attachments() {
    let env = setup_test_env();
    let file = env.create_test_file("notes.txt", "content");
    qs_stdout(
        &env,
        &[
            "new",
            "Template",
            "--as-template",
            "--attachment",
            file.to_str().unwrap(),
            "https://example.com",
        ],
    );
    let template_path = &env.list_template_files()[0];
    let template = Item::load(template_path).unwrap();
    assert_eq!(
        template.attachments(),
        ["1-notes.txt", "https://example.com"]
    );

    // The wizard gets the attachments as sources, which have to exist
    let source = storage::attachment_source(&template, "1-notes.txt");
    assert_eq!(std::fs::read_to_string(source).unwrap(), "content");
    let source = storage::attachment_source(&template, "https://example.com");
    assert_eq!(source, "https://example.com");

    qs_stdout(&env, &["new", "Item", "--from-template", "Template"]);
    let item_path = &env.list_stack_files()[0];
    let item = Item::load(item_path).unwrap();
    assert_eq!(item.attachments().len(), 2);
    assert_eq!(item.attachments()[1], "https://example.com");
    let copy = TestEnv::attachment_dir_for_item(item_path).join(&item.attachments()[0]);
    assert_eq!(std::fs::read_to_string(copy).unwrap(), "content");
}
