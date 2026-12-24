//! # Storage
//!
//! File system operations for queuestack items.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

pub mod git;
pub mod remote;

use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};

use crate::{
    config::Config,
    constants::{ATTACHMENTS_DIR_SUFFIX, ITEM_FILE_EXTENSION},
    id,
    item::{is_url, slugify, Item, Status},
};

// =============================================================================
// Locations
// =============================================================================

/// The directories items live in. Each of them has its own category subdirectories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Location {
    /// Open items
    Stack,
    /// Closed items
    Archive,
    /// Templates
    Templates,
}

impl Location {
    /// The stack comes last because it contains the other ones
    const ALL: [Self; 3] = [Self::Archive, Self::Templates, Self::Stack];

    fn root(self, config: &Config) -> PathBuf {
        match self {
            Self::Stack => config.stack_path(),
            Self::Archive => config.archive_path(),
            Self::Templates => config.template_path(),
        }
    }

    /// Returns the directory for items of a category.
    ///
    /// Fails if that's the archive or template directory, whose names can be configured.
    fn dir(self, config: &Config, category: Option<&str>) -> Result<PathBuf> {
        let root = self.root(config);
        let Some(category) = category else {
            return Ok(root);
        };

        let is_reserved = [config.archive_dir(), config.template_dir()]
            .iter()
            .any(|dir| dir.eq_ignore_ascii_case(category));
        if self == Self::Stack && is_reserved {
            bail!("'{category}' can't be a category, as it's the name of a special directory");
        }
        Ok(root.join(category))
    }
}

/// Returns the location and the category of an item file, or `None` if it's not in the project.
fn locate(config: &Config, path: &Path) -> Option<(Location, Option<String>)> {
    // Canonicalize paths to handle symlinks (e.g., /var -> /private/var on macOS)
    let path = path.canonicalize().ok()?;

    Location::ALL.into_iter().find_map(|location| {
        let root = location.root(config).canonicalize().ok()?;
        let category = path
            .strip_prefix(root)
            .ok()?
            .parent()?
            .iter()
            .next()
            .map(|dir| dir.to_string_lossy().into_owned());
        Some((location, category))
    })
}

/// Derives the category from an item's file path.
///
/// Returns `Some(category)` if the item is in a category subdirectory,
/// or `None` if it's in the root of queuestack/archive/templates.
/// Also works for remote items, whose files are in a mirror.
pub fn derive_category(config: &Config, path: &Path) -> Option<String> {
    let mirror = remote::mirror_config(config, path);
    locate(mirror.as_ref().unwrap_or(config), path)?.1
}

/// Returns the category of an item loaded from disk.
pub fn item_category(config: &Config, item: &Item) -> Option<String> {
    derive_category(config, item.path.as_ref()?)
}

// =============================================================================
// Finding Items
// =============================================================================

/// Depth of the items in a location: in a category or in the location itself
const ITEM_DEPTH: usize = 2;

/// One level more than in the other locations: items in subdirectories of a category, created by
/// hand, were always listed as open and would disappear otherwise
const STACK_ITEM_DEPTH: usize = ITEM_DEPTH + 1;

/// Walks item files in a directory up to the given depth, skipping attachments.
fn walk_item_files(root: &Path, max_depth: usize) -> impl Iterator<Item = PathBuf> {
    let mut paths = Vec::new();
    collect_item_files(root, max_depth, &mut paths);
    paths.into_iter()
}

/// Skips everything that can't be read, and symlinks.
fn collect_item_files(dir: &Path, max_depth: usize, paths: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_dir() {
            if max_depth > 1 && !is_attachment_dir(&path) {
                collect_item_files(&path, max_depth - 1, paths);
            }
        } else if file_type.is_file() && has_item_extension(&path) {
            paths.push(path);
        }
    }
}

/// Checks the extension only. Files in attachment directories can have it too.
fn has_item_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext == ITEM_FILE_EXTENSION)
}

fn is_attachment_dir(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().ends_with(ATTACHMENTS_DIR_SUFFIX))
}

/// Walks all item files in the queuestack directory.
///
/// Excludes items in the archive and template directories.
pub fn walk_items(config: &Config) -> impl Iterator<Item = PathBuf> {
    let archive_path = config.archive_path();
    let template_path = config.template_path();

    walk_item_files(&config.stack_path(), STACK_ITEM_DEPTH)
        .filter(move |p| !p.starts_with(&archive_path) && !p.starts_with(&template_path))
}

/// Walks all archived item files.
pub fn walk_archived(config: &Config) -> impl Iterator<Item = PathBuf> {
    walk_item_files(&config.archive_path(), ITEM_DEPTH)
}

/// Walks all template files.
pub fn walk_templates(config: &Config) -> impl Iterator<Item = PathBuf> {
    walk_item_files(&config.template_path(), ITEM_DEPTH)
}

/// Walks all items (both active and archived).
pub fn walk_all(config: &Config) -> impl Iterator<Item = PathBuf> {
    walk_items(config).chain(walk_archived(config))
}

/// Loads items into memory. Silently skips those that fail to parse.
pub fn load_items(paths: impl Iterator<Item = PathBuf>) -> Vec<Item> {
    paths.filter_map(|path| Item::load(&path).ok()).collect()
}

/// The labels and categories used by items, sorted alphabetically.
#[derive(Debug, Clone, Default)]
pub struct Vocabulary {
    /// Unique labels
    pub labels: Vec<String>,
    /// Unique categories
    pub categories: Vec<String>,
}

impl Vocabulary {
    /// Collects the labels and categories of the given items.
    pub fn new<T: AsRef<Item>>(config: &Config, items: &[T]) -> Self {
        let items = items.iter().map(AsRef::as_ref);
        let labels: BTreeSet<_> = items.clone().flat_map(Item::labels).cloned().collect();
        let categories: BTreeSet<_> = items
            .filter_map(|item| item_category(config, item))
            .collect();

        Self {
            labels: labels.into_iter().collect(),
            categories: categories.into_iter().collect(),
        }
    }
}

/// An item loaded from disk along with its path.
#[derive(Debug)]
pub struct LoadedItem {
    /// The path to the item file
    pub path: PathBuf,
    /// The loaded item
    pub item: Item,
}

/// Specifies how to identify an item - either by ID or file path.
#[derive(Debug, Clone)]
pub enum ItemRef {
    /// Partial ID match
    Id(String),
    /// Direct file path, absolute or relative to the current working directory
    File(PathBuf),
}

impl ItemRef {
    /// Creates an `ItemRef` from optional id and file arguments.
    ///
    /// Returns an error if neither or both are specified.
    pub fn from_options(id: Option<String>, file: Option<PathBuf>) -> Result<Self> {
        match (id, file) {
            (Some(id), None) => Ok(Self::Id(id)),
            (None, Some(file)) => Ok(Self::File(file)),
            (None, None) => bail!("Either --id or --file must be specified"),
            (Some(_), Some(_)) => bail!("Cannot specify both --id and --file"),
        }
    }

    /// Resolves the reference to a loaded item that is going to be changed.
    ///
    /// Fails for remote items. Their files are write-protected, but could still be moved.
    pub fn resolve_for_change(&self, config: &Config) -> Result<LoadedItem> {
        let loaded = self.resolve(config)?;
        if remote::mirror_config(config, &loaded.path).is_some() {
            bail!(
                "Item '{}' is a read-only copy from the remote. It has to be pulled before it can be changed.",
                loaded.item.id()
            );
        }
        Ok(loaded)
    }

    /// Resolves the reference to a loaded item, which can be a remote item.
    pub fn resolve(&self, config: &Config) -> Result<LoadedItem> {
        let path = match self {
            Self::Id(id) => find_by_id(config, id)?,
            Self::File(file) => {
                let path = std::path::absolute(file).context("Failed to get current directory")?;
                if !path.exists() {
                    bail!("File not found: {}", file.display());
                }
                path
            }
        };
        let item = Item::load(&path)?;
        Ok(LoadedItem { path, item })
    }
}

/// Finds an item by partial ID match.
///
/// Returns the full path to the item file.
fn find_by_id(config: &Config, partial_id: &str) -> Result<PathBuf> {
    let not_found = || format!("No item found matching '{partial_id}'");
    if partial_id.is_empty() {
        bail!(not_found());
    }

    let partial_upper = partial_id.to_uppercase();
    let is_match = |text: &str| text.to_uppercase().contains(&partial_upper);

    // Filenames start with the ID, so only a few files have to be read
    let mut matches: Vec<_> = walk_all(config)
        .filter(|path| is_match(&file_stem(path)) && is_match(&read_id(path)))
        .collect();
    if matches.is_empty() {
        // The file can have been renamed
        matches = walk_all(config)
            .filter(|path| is_match(&read_id(path)))
            .collect();
    }

    unique_match(
        matches,
        || format!("Multiple items match '{partial_id}'"),
        |path| file_stem(path),
    )?
    .with_context(not_found)
}

/// Returns the ID of an item file.
///
/// It's taken from the filename if the file can't be parsed. Loading the item tells the user why.
fn read_id(path: &Path) -> String {
    Item::load(path).map_or_else(|_| id_from_filename(path), |item| item.id().to_string())
}

fn id_from_filename(path: &Path) -> String {
    id::extract_from_file_stem(&file_stem(path))
        .unwrap_or_default()
        .to_string()
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Returns the only match, or `None` if there is none.
///
/// Fails if there are several, listing their names after the given message.
fn unique_match<T>(
    mut matches: Vec<T>,
    message: impl Fn() -> String,
    name: impl Fn(&T) -> String,
) -> Result<Option<T>> {
    if matches.len() > 1 {
        let names: Vec<_> = matches.iter().map(name).collect();
        bail!("{}:\n  {}", message(), names.join("\n  "));
    }
    Ok(matches.pop())
}

/// Finds a template by reference (ID, title, or slug match).
///
/// Tries to match in order: ID (partial), title (case-insensitive substring),
/// slug (case-insensitive substring from filename).
pub fn find_template(config: &Config, reference: &str) -> Result<Item> {
    let ref_upper = reference.to_uppercase();
    let templates = load_items(walk_templates(config));

    let find = |kind: &str, name: fn(&Item) -> String, listed_name: fn(&Item) -> String| {
        let matches = templates
            .iter()
            .filter(|t| !ref_upper.is_empty() && name(t).to_uppercase().contains(&ref_upper))
            .collect();
        unique_match(
            matches,
            || format!("Multiple templates match {kind} '{reference}'"),
            |template| listed_name(template),
        )
    };

    let template = match find("ID", |t| t.id().to_string(), item_file_stem)? {
        Some(template) => Some(template),
        None => match find(
            "title",
            |t| t.title().to_string(),
            |t| t.title().to_string(),
        )? {
            Some(template) => Some(template),
            None => find("slug", item_slug, item_slug)?,
        },
    };

    template
        .cloned()
        .with_context(|| format!("No template found matching '{reference}'"))
}

fn item_file_stem(item: &Item) -> String {
    item.path.as_deref().map(file_stem).unwrap_or_default()
}

/// Returns the slug in an item's filename: `bug-report` for `260116-188QYZ0-bug-report.md`.
fn item_slug(item: &Item) -> String {
    let stem = item_file_stem(item);
    stem.strip_prefix(item.id())
        .unwrap_or(&stem)
        .trim_start_matches('-')
        .to_string()
}

// =============================================================================
// Storing Items
// =============================================================================

/// Creates the file of a new item or template and returns its path.
///
/// Fails if the file exists, which can happen if the ID pattern has no random part.
pub fn create_item(config: &Config, item: &Item, category: Option<&str>) -> Result<PathBuf> {
    let location = if item.status() == Status::Template {
        Location::Templates
    } else {
        Location::Stack
    };
    let dir = location.dir(config, category)?;

    std::fs::create_dir_all(&dir)
        .with_context(|| format!("Failed to create directory: {}", dir.display()))?;

    let path = dir.join(item.filename());
    if path.exists() {
        bail!("File already exists: {}", path.display());
    }
    item.save(&path)?;

    Ok(path)
}

/// Saves a changed item and moves its file to where its title and category belong.
///
/// Archived items and templates stay in their location.
/// Returns the new path and any warnings from moving attachments.
pub fn update_item(
    config: &Config,
    path: &Path,
    item: &Item,
    category: Option<&str>,
) -> Result<(PathBuf, Vec<String>)> {
    let mut dest = path.to_path_buf();

    // The user may have renamed the file, so only a different title changes its name
    if Item::load(path)?.filename() != item.filename() {
        dest.set_file_name(item.filename());
    }

    if derive_category(config, path).as_deref() != category {
        let (location, _) = locate(config, path).with_context(|| not_in_project(path))?;
        dest = location
            .dir(config, category)?
            .join(dest.file_name().unwrap_or_default());
    }

    let warnings = move_and_save(config, item, path, &dest)?;
    Ok((dest, warnings))
}

/// Saves a closed item in the archive.
///
/// Preserves category folder structure in archive.
/// Returns the new path and any warnings from moving attachments.
pub fn archive_item(config: &Config, path: &Path, item: &Item) -> Result<(PathBuf, Vec<String>)> {
    change_location(config, path, item, Location::Archive)
}

/// Saves a reopened item in the category of the queuestack it was in before.
///
/// Returns the new path and any warnings from moving attachments.
pub fn unarchive_item(config: &Config, path: &Path, item: &Item) -> Result<(PathBuf, Vec<String>)> {
    change_location(config, path, item, Location::Stack)
}

fn change_location(
    config: &Config,
    path: &Path,
    item: &Item,
    location: Location,
) -> Result<(PathBuf, Vec<String>)> {
    let (_, category) = locate(config, path).with_context(|| not_in_project(path))?;
    let dest = location
        .dir(config, category.as_deref())?
        .join(path.file_name().unwrap_or_default());

    let warnings = move_and_save(config, item, path, &dest)?;
    Ok((dest, warnings))
}

fn not_in_project(path: &Path) -> String {
    format!("Item is not in this project: {}", path.display())
}

/// Saves an item and moves its file along with its attachments. If one of both fails, the file
/// stays as it was.
///
/// Returns any warnings from moving attachments.
fn move_and_save(config: &Config, item: &Item, from: &Path, to: &Path) -> Result<Vec<String>> {
    // The paths can be spelled differently (e.g., /var and /private/var on macOS)
    let is_same_file =
        from == to || matches!((from.canonicalize(), to.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if is_same_file {
        item.save(from)?;
        return Ok(Vec::new());
    }

    let original =
        std::fs::read(from).with_context(|| format!("Failed to read item: {}", from.display()))?;
    item.save(from)?;
    if let Err(error) = git::move_file(from, to) {
        let _ = std::fs::write(from, original);
        return Err(error);
    }

    let warnings = move_attachments(from, to);
    if let Some(dir) = from.parent() {
        remove_empty_category_dir(config, dir);
    }

    Ok(warnings)
}

/// Removes a category directory if it's empty.
fn remove_empty_category_dir(config: &Config, dir: &Path) {
    let roots = Location::ALL.map(|location| location.root(config));
    let is_category_dir = dir
        .parent()
        .is_some_and(|parent| roots.iter().any(|root| root == parent));

    if is_category_dir && !roots.iter().any(|root| root == dir) {
        remove_empty_dir(dir);
    }
}

/// Deletes an item file and its attachment directory.
///
/// Uses `trash` command if available (macOS), otherwise uses git rm or standard remove.
pub fn delete_item(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }

    if !move_to_trash(path) {
        git::remove_file(path)?;
    }

    let attachment_dir = attachment_dir_for_item(path);
    if attachment_dir.exists() && !move_to_trash(&attachment_dir) {
        std::fs::remove_dir_all(&attachment_dir).with_context(|| {
            format!(
                "Failed to remove attachment directory: {}",
                attachment_dir.display()
            )
        })?;
    }

    Ok(())
}

/// Moves a file or directory to the trash and returns whether that worked.
///
/// Only macOS has the `trash` command.
fn move_to_trash(path: &Path) -> bool {
    use std::process::{Command, Stdio};

    cfg!(target_os = "macos")
        && Command::new("trash")
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
}

// =============================================================================
// Attachment Operations
// =============================================================================

/// Returns the attachment directory path for an item file.
///
/// e.g., `bugs/260131-ABCDEF-fix-login.md` → `bugs/260131-ABCDEF-fix-login.attachments/`
pub fn attachment_dir_for_item(item_path: &Path) -> PathBuf {
    item_path.with_file_name(format!("{}{ATTACHMENTS_DIR_SUFFIX}", file_stem(item_path)))
}

/// Returns an item's attachment in a form that can be added to another item: a full path or URL.
pub fn attachment_source(item: &Item, attachment: &str) -> String {
    match &item.path {
        Some(path) if !is_url(attachment) => attachment_dir_for_item(path)
            .join(attachment)
            .display()
            .to_string(),
        _ => attachment.to_string(),
    }
}

/// Result of processing a single attachment.
#[derive(Debug)]
pub enum AttachmentResult {
    /// URL was added directly to frontmatter
    UrlAdded(String),
    /// File was copied and added
    FileCopied {
        /// Source as given by the user
        original: String,
        /// Name in the attachment directory
        new_name: String,
    },
    /// File was not found
    FileNotFound(String),
}

/// Adds attachment sources (file paths or URLs) to an item and saves it.
///
/// `on_result` is called with the index and the result of each source.
pub fn add_attachments(
    item: &mut Item,
    path: &Path,
    sources: &[String],
    mut on_result: impl FnMut(usize, AttachmentResult),
) -> Result<()> {
    // If the item can't be saved, no files may be copied
    item.save(path)?;

    let result = sources.iter().enumerate().try_for_each(|(index, source)| {
        on_result(index, process_attachment(source, item, path)?);
        Ok(())
    });

    // Also if one of them failed: the files of the previous ones are already copied
    item.save(path)?;
    result
}

/// Adds an attachment source to an item, which the caller has to save.
///
/// Files are copied to the item's attachment directory with a standardized name.
fn process_attachment(source: &str, item: &mut Item, item_path: &Path) -> Result<AttachmentResult> {
    if is_url(source) {
        item.add_attachment(source.to_string());
        return Ok(AttachmentResult::UrlAdded(source.to_string()));
    }

    let source_path = std::env::current_dir()?.join(source);
    if !source_path.is_file() {
        return Ok(AttachmentResult::FileNotFound(
            source_path.display().to_string(),
        ));
    }

    let new_name = copy_attachment(
        &source_path,
        &attachment_dir_for_item(item_path),
        item.next_attachment_counter(),
    )?;
    item.add_attachment(new_name.clone());

    Ok(AttachmentResult::FileCopied {
        original: source.to_string(),
        new_name,
    })
}

/// Copies a file to an item's attachment directory, which is created if it doesn't exist.
///
/// The counter is raised if there already is such a file, which the item doesn't know about.
/// Returns the new filename: `{counter}-{name}.{ext}`
pub fn copy_attachment(source: &Path, attachment_dir: &Path, counter: u32) -> Result<String> {
    let slug = slugify(&file_stem(source));
    let name = if slug.is_empty() { "file" } else { &slug };
    let extension = source
        .extension()
        .and_then(OsStr::to_str)
        .map_or_else(String::new, |ext| format!(".{ext}"));

    let mut counter = counter;
    let mut new_filename = format!("{counter}-{name}{extension}");
    while attachment_dir.join(&new_filename).exists() {
        counter += 1;
        new_filename = format!("{counter}-{name}{extension}");
    }

    std::fs::create_dir_all(attachment_dir).with_context(|| {
        format!(
            "Failed to create attachment directory: {}",
            attachment_dir.display()
        )
    })?;

    let dest = attachment_dir.join(&new_filename);
    std::fs::copy(source, &dest).with_context(|| {
        format!(
            "Failed to copy attachment: {} -> {}",
            source.display(),
            dest.display()
        )
    })?;

    Ok(new_filename)
}

/// Deletes the file of an attachment that was removed from an item.
///
/// Does nothing if there is no such file in the item's attachment directory: the attachment can be
/// a URL, or a path that was written by hand and refers to a file somewhere else.
pub fn delete_attachment(item_path: &Path, attachment: &str) -> Result<()> {
    let attachment_dir = attachment_dir_for_item(item_path);
    let path = attachment_dir.join(attachment);

    if path.file_name() != Some(OsStr::new(attachment)) || !path.exists() {
        return Ok(());
    }

    if !move_to_trash(&path) {
        git::remove_file(&path)?;
    }
    remove_empty_dir(&attachment_dir);
    Ok(())
}

/// Removes a directory if it's empty.
fn remove_empty_dir(dir: &Path) {
    // Fails if the directory isn't empty
    let _ = std::fs::remove_dir(dir);
}

/// Moves the attachments of an item that was moved.
///
/// Returns a list of warnings for any issues during the move.
fn move_attachments(src_item_path: &Path, dest_item_path: &Path) -> Vec<String> {
    let src_dir = attachment_dir_for_item(src_item_path);
    let dest_dir = attachment_dir_for_item(dest_item_path);

    if !src_dir.exists() {
        return Vec::new();
    }

    let entries = match std::fs::read_dir(&src_dir) {
        Ok(entries) => entries,
        Err(e) => {
            return vec![format!(
                "Failed to read attachment directory {}: {e}",
                src_dir.display()
            )]
        }
    };

    // Not the directory as a whole: git needs to track individual files
    let warnings = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let src_path = entry.path();
            let error = git::move_file(&src_path, &dest_dir.join(entry.file_name())).err()?;
            Some(format!(
                "Failed to move attachment {}: {error:#}",
                src_path.display()
            ))
        })
        .collect();

    remove_empty_dir(&src_dir);

    warnings
}
