//! # New Command
//!
//! Creates a new queuestack item with the given title.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use anyhow::{bail, Result};

use super::{ensure_not_empty, list::sort_items, SortBy};
use crate::{
    color::Colorize,
    config::Config,
    editor, id,
    item::{normalize_identifier, Frontmatter, Item, Status},
    storage::{self, remote::ListedItem, AttachmentResult, LoadedItem, Vocabulary},
    timestamp::Timestamp,
    tui::{self, screens::NewItemWizard},
    ui::{self, InteractiveArgs, StatusColumn},
};

/// Arguments for the new command
#[derive(Debug, Default)]
pub struct NewArgs {
    pub title: Option<String>,
    pub labels: Vec<String>,
    pub category: Option<String>,
    pub attachments: Vec<String>,
    pub interactive: InteractiveArgs,
    pub as_template: bool,
    /// `Some(None)` shows a selection of templates
    #[allow(clippy::option_option)]
    pub from_template: Option<Option<String>>,
}

/// Content of an item to create
struct Draft {
    title: String,
    status: Status,
    labels: Vec<String>,
    category: Option<String>,
    body: String,
}

/// Executes the new command.
pub fn execute(args: NewArgs) -> Result<()> {
    let mut config = Config::load()?;

    ensure_not_empty("Title", &args.title)?;
    ensure_not_empty("Label", &args.labels)?;
    ensure_not_empty("Category", &args.category)?;

    let template = match &args.from_template {
        Some(Some(reference)) => Some(storage::find_template(&config, reference)?),
        Some(None) => {
            if !args.interactive.is_wizard_allowed() {
                bail!("Template reference required in non-interactive mode");
            }
            let Some(template) = select_template(&config)? else {
                ui::print_cancelled();
                return Ok(());
            };
            Some(template)
        }
        None => None,
    };

    let mut labels = template
        .as_ref()
        .map(|template| template.labels().to_vec())
        .unwrap_or_default();
    labels.extend(args.labels.iter().map(|label| normalize_identifier(label)));

    // The category of a template can be a directory that was created by hand, so it's not normalized
    let category = args
        .category
        .as_deref()
        .map(normalize_identifier)
        .or_else(|| storage::item_category(&config, template.as_ref()?));

    let status = if args.as_template {
        Status::Template
    } else {
        Status::Open
    };
    let body = template
        .as_ref()
        .map(|template| template.body.clone())
        .unwrap_or_default();

    let Some(title) = args.title else {
        if !args.interactive.is_wizard_allowed() {
            bail!("Title is required in non-interactive mode");
        }
        let draft = Draft {
            title: template
                .as_ref()
                .map(|template| template.title().to_string())
                .unwrap_or_default(),
            status,
            labels,
            category,
            body,
        };
        let mut attachments = template
            .as_ref()
            .map(attachment_sources)
            .unwrap_or_default();
        attachments.extend(args.attachments);
        return execute_wizard(&mut config, draft, attachments);
    };

    let interactive = args.interactive.is_enabled(&config);
    let draft = Draft {
        title,
        status,
        labels,
        category,
        body,
    };
    let mut created = create(&mut config, draft, interactive)?;
    if let Some(template) = &template {
        copy_template_attachments(template, &mut created)?;
    }
    finish(&config, created, &args.attachments, interactive)
}

/// Lets the user complete a draft in the wizard, then creates the item.
fn execute_wizard(config: &mut Config, draft: Draft, attachments: Vec<String>) -> Result<()> {
    let items = storage::load_items(storage::walk_all(config));
    let wizard = NewItemWizard::new(Vocabulary::new(config, &items))
        .with_title(&draft.title)
        .with_attachments(attachments)
        .with_category(draft.category)
        .with_labels(&draft.labels);

    let Some(output) = tui::run(wizard)? else {
        ui::print_cancelled();
        return Ok(());
    };

    let draft = Draft {
        title: output.title,
        labels: output.labels,
        category: output.category,
        ..draft
    };
    let created = create(config, draft, true)?;
    finish(config, created, &output.attachments, !output.skip_editor)
}

/// Creates the file of a new item, whose author is prompted for if that's allowed.
fn create(config: &mut Config, draft: Draft, can_prompt: bool) -> Result<LoadedItem> {
    let mut item = Item::new(Frontmatter {
        id: id::generate(config.id_pattern()),
        title: draft.title,
        author: config.user_name_or_prompt(can_prompt)?,
        created_at: Timestamp::now(),
        status: draft.status,
        labels: vec![],
        attachments: vec![],
        extra: String::new(),
    });
    for label in &draft.labels {
        item.add_label(label);
    }
    item.body = draft.body;
    let path = storage::create_item(config, &item, draft.category.as_deref())?;

    Ok(LoadedItem { path, item })
}

/// Adds the attachments to a created item, opens the editor and prints the path for scripts.
fn finish(
    config: &Config,
    LoadedItem { path, mut item }: LoadedItem,
    attachments: &[String],
    opens_editor: bool,
) -> Result<()> {
    if !attachments.is_empty() {
        ui::process_and_save_attachments(&mut item, &path, attachments)?;
    }
    if opens_editor {
        editor::open(&path, config)?;
    }

    println!("{}", config.relative_path(&path).display());
    Ok(())
}

/// Returns the attachments of a template in a form that can be added to another item.
fn attachment_sources(template: &Item) -> Vec<String> {
    let names = template.attachments().iter();
    names
        .map(|name| storage::attachment_source(template, name))
        .collect()
}

/// Copies the attachments of a template to a new item.
fn copy_template_attachments(
    template: &Item,
    LoadedItem { path, item }: &mut LoadedItem,
) -> Result<()> {
    let names = template.attachments();
    if names.is_empty() {
        return Ok(());
    }

    let sources = attachment_sources(template);
    storage::add_attachments(item, path, &sources, |index, result| match result {
        AttachmentResult::UrlAdded(url) => ui::print_added_attachment(&url, None),
        AttachmentResult::FileCopied { new_name, .. } => {
            ui::print_added_attachment(&names[index], Some(&new_name));
        }
        AttachmentResult::FileNotFound(_) => {
            let name = &names[index];
            eprintln!("  {} Template attachment not found: {name}", "!".yellow());
        }
    })
}

/// Shows the template selection and returns the selected template.
fn select_template(config: &Config) -> Result<Option<Item>> {
    let templates = storage::load_items(storage::walk_templates(config));
    if templates.is_empty() {
        bail!("No templates found. Create one with: qs new --as-template \"Template Name\"");
    }
    let mut templates = ListedItem::combine(templates, vec![], &[]);
    sort_items(&mut templates, SortBy::Id);

    let selection = ui::select_item(
        "Select a template",
        &templates,
        config,
        StatusColumn::Hidden,
    )?;
    Ok(selection.map(|index| templates.swap_remove(index).item))
}
