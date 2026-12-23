//! # Item
//!
//! Represents a queuestack item (task/issue) with YAML frontmatter metadata.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

pub mod parser;
pub mod search;
pub mod slug;

use std::{
    fmt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub use self::{
    search::{matches_filter, matches_query, FilterCriteria},
    slug::slugify,
};
use crate::constants::ITEM_FILE_EXTENSION;

/// Normalizes a label or category by replacing invalid characters with hyphens
/// and converting to lowercase.
///
/// Only alphanumeric characters, hyphens, and underscores are allowed.
/// All other characters are silently replaced with hyphens.
#[must_use]
pub fn normalize_identifier(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .to_lowercase()
}

/// Item status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Open,
    Closed,
    Template,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Open => "open",
            Self::Closed => "closed",
            Self::Template => "template",
        })
    }
}

/// YAML frontmatter for an item
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Frontmatter {
    /// Unique sortable ID
    pub id: String,

    /// Original full title
    pub title: String,

    /// Creator's name
    pub author: String,

    /// Creation timestamp (UTC)
    pub created_at: DateTime<Utc>,

    /// Item status
    #[serde(default)]
    pub status: Status,

    /// Metadata labels/tags
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,

    /// Names of the files in the attachment directory, and URLs
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,

    /// Fields queuestack doesn't know, as they are written in the file.
    ///
    /// Kept as text: parsing and serializing them would change values like `1.10`.
    #[serde(skip)]
    pub extra: String,
}

impl Frontmatter {
    /// Names of the fields above, as written to the file
    pub(crate) const FIELDS: &'static [&'static str] = &[
        "id",
        "title",
        "author",
        "created_at",
        "status",
        "labels",
        "attachments",
    ];
}

/// A complete item with frontmatter and body
#[derive(Debug, Clone)]
pub struct Item {
    /// YAML frontmatter
    pub frontmatter: Frontmatter,

    /// Markdown body content
    pub body: String,

    /// File path (if loaded from disk)
    pub path: Option<PathBuf>,
}

impl Item {
    /// Creates a new item with the given frontmatter
    pub const fn new(frontmatter: Frontmatter) -> Self {
        Self {
            frontmatter,
            body: String::new(),
            path: None,
        }
    }

    /// Loads an item from a file path
    pub fn load(path: &Path) -> Result<Self> {
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("Failed to read item: {}", path.display()))?;

        let (frontmatter, body) = parser::parse(&content)
            .with_context(|| format!("Failed to parse item: {}", path.display()))?;

        Ok(Self {
            frontmatter,
            body,
            path: Some(path.to_path_buf()),
        })
    }

    /// Saves the item to disk
    pub fn save(&self, path: &Path) -> Result<()> {
        let content = parser::serialize(&self.frontmatter, &self.body)?;
        std::fs::write(path, content)
            .with_context(|| format!("Failed to write item: {}", path.display()))
    }

    /// Returns the filename for this item: `{id}-{slug}.md`
    pub fn filename(&self) -> String {
        let id = self.id();
        let slug = slugify(self.title());
        if slug.is_empty() {
            format!("{id}.{ITEM_FILE_EXTENSION}")
        } else {
            format!("{id}-{slug}.{ITEM_FILE_EXTENSION}")
        }
    }

    /// Returns the ID
    pub fn id(&self) -> &str {
        &self.frontmatter.id
    }

    /// Returns the title
    pub fn title(&self) -> &str {
        &self.frontmatter.title
    }

    /// Returns the status
    pub const fn status(&self) -> Status {
        self.frontmatter.status
    }

    /// Returns the author
    pub fn author(&self) -> &str {
        &self.frontmatter.author
    }

    /// Returns the labels
    pub fn labels(&self) -> &[String] {
        &self.frontmatter.labels
    }

    /// Returns the creation timestamp
    pub const fn created_at(&self) -> DateTime<Utc> {
        self.frontmatter.created_at
    }

    /// Sets the status
    pub const fn set_status(&mut self, status: Status) {
        self.frontmatter.status = status;
    }

    /// Sets the title
    pub fn set_title(&mut self, title: String) {
        self.frontmatter.title = title;
    }

    /// Adds a normalized label, unless the item already has it
    pub fn add_label(&mut self, label: &str) {
        let label = normalize_identifier(label);
        if !label.is_empty() && !self.frontmatter.labels.contains(&label) {
            self.frontmatter.labels.push(label);
        }
    }

    /// Removes a label and returns whether the item had it.
    ///
    /// Labels written by hand may not be normalized, so an exact match takes precedence.
    pub fn remove_label(&mut self, label: &str) -> bool {
        let labels = &mut self.frontmatter.labels;
        let count = labels.len();
        if labels.iter().any(|l| l == label) {
            labels.retain(|l| l != label);
        } else {
            let normalized = normalize_identifier(label);
            labels.retain(|l| normalize_identifier(l) != normalized);
        }
        labels.len() != count
    }

    /// Replaces the labels, which are taken as they are
    pub fn set_labels(&mut self, labels: Vec<String>) {
        self.frontmatter.labels = labels;
    }

    /// Returns the attachments
    pub fn attachments(&self) -> &[String] {
        &self.frontmatter.attachments
    }

    /// Adds an attachment
    pub fn add_attachment(&mut self, attachment: String) {
        self.frontmatter.attachments.push(attachment);
    }

    /// Removes an attachment by index (0-based)
    ///
    /// Returns the removed attachment, or None if index out of bounds
    pub fn remove_attachment(&mut self, index: usize) -> Option<String> {
        if index < self.frontmatter.attachments.len() {
            Some(self.frontmatter.attachments.remove(index))
        } else {
            None
        }
    }

    /// Returns the next attachment counter: the highest one in the `{counter}-{name}` attachments + 1
    pub fn next_attachment_counter(&self) -> u32 {
        self.attachments()
            .iter()
            .filter(|a| !is_url(a))
            .filter_map(|a| a.split_once('-')?.0.parse::<u32>().ok())
            .max()
            .map_or(1, |n| n + 1)
    }
}

/// Checks if a string is a URL (starts with http:// or https://)
pub fn is_url(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

impl AsRef<Self> for Item {
    fn as_ref(&self) -> &Self {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_frontmatter(id: &str) -> Frontmatter {
        Frontmatter {
            id: id.to_string(),
            title: "Test Item".to_string(),
            author: "Test".to_string(),
            created_at: Utc::now(),
            status: Status::Open,
            labels: vec![],
            attachments: vec![],
            extra: String::new(),
        }
    }

    #[test]
    fn test_add_label_normalizes_and_ignores_duplicates() {
        let mut item = Item::new(sample_frontmatter("260109-AAA"));
        for label in ["My Label", "my-label", "my label"] {
            item.add_label(label);
        }
        assert_eq!(item.labels(), ["my-label"]);
    }

    #[test]
    fn test_remove_label_prefers_exact_match() {
        let mut item = Item::new(sample_frontmatter("260109-AAA"));
        item.set_labels(vec!["My Label".to_string(), "my-label".to_string()]);
        assert!(item.remove_label("my-label"));
        assert_eq!(item.labels(), ["My Label"]);
        assert!(item.remove_label("my label"));
        assert!(item.labels().is_empty());
        assert!(!item.remove_label("my-label"));
    }

    #[test]
    fn test_filename_generation() {
        let mut fm = sample_frontmatter("260109-02F7K9M");
        fm.title = "Fix Login Bug".to_string();
        let item = Item::new(fm);
        assert_eq!(item.filename(), "260109-02F7K9M-fix-login-bug.md");
    }

    #[test]
    fn test_filename_empty_title() {
        let mut fm = sample_frontmatter("260109-02F7K9M");
        fm.title = "!!!".to_string(); // Results in empty slug
        let item = Item::new(fm);
        assert_eq!(item.filename(), "260109-02F7K9M.md");
    }

    #[test]
    fn test_status_display() {
        assert_eq!(Status::Open.to_string(), "open");
        assert_eq!(Status::Closed.to_string(), "closed");
        assert_eq!(Status::Template.to_string(), "template");
    }

    // ==========================================================================
    // Attachment Tests
    // ==========================================================================

    #[test]
    fn test_is_url_http() {
        assert!(is_url("http://example.com"));
        assert!(is_url("http://example.com/path?query=1"));
    }

    #[test]
    fn test_is_url_https() {
        assert!(is_url("https://example.com"));
        assert!(is_url("https://github.com/user/repo/issues/42"));
    }

    #[test]
    fn test_is_url_file_path_returns_false() {
        assert!(!is_url("1-screenshot.png"));
        assert!(!is_url("/path/to/file.txt"));
        assert!(!is_url("relative/path.md"));
        assert!(!is_url("ftp://example.com")); // Only http(s) are URLs
    }

    #[test]
    fn test_remove_attachment_valid_index() {
        let mut fm = sample_frontmatter("260109-AAA");
        fm.attachments = vec![
            "file1.txt".to_string(),
            "file2.txt".to_string(),
            "file3.txt".to_string(),
        ];
        let mut item = Item::new(fm);

        let removed = item.remove_attachment(1);
        assert_eq!(removed, Some("file2.txt".to_string()));
        assert_eq!(item.attachments().len(), 2);
        assert_eq!(item.attachments()[0], "file1.txt");
        assert_eq!(item.attachments()[1], "file3.txt");
    }

    #[test]
    fn test_remove_attachment_invalid_index() {
        let fm = sample_frontmatter("260109-AAA");
        let mut item = Item::new(fm);
        assert_eq!(item.remove_attachment(0), None);
        assert_eq!(item.remove_attachment(100), None);
    }

    #[test]
    fn test_next_counter_empty_attachments() {
        let fm = sample_frontmatter("260109-AAA");
        let item = Item::new(fm);
        assert_eq!(item.next_attachment_counter(), 1);
    }

    #[test]
    fn test_next_counter_with_existing() {
        let mut fm = sample_frontmatter("260109-AAA");
        fm.attachments = vec!["1-file.txt".to_string(), "2-image.png".to_string()];
        let item = Item::new(fm);
        assert_eq!(item.next_attachment_counter(), 3);
    }

    #[test]
    fn test_next_counter_with_gaps() {
        let mut fm = sample_frontmatter("260109-AAA");
        fm.attachments = vec![
            "1-file.txt".to_string(),
            "5-image.png".to_string(), // Gap: 2,3,4 missing
        ];
        let item = Item::new(fm);
        assert_eq!(item.next_attachment_counter(), 6);
    }

    #[test]
    fn test_next_counter_ignores_urls() {
        let mut fm = sample_frontmatter("260109-AAA");
        fm.attachments = vec![
            "2-file.txt".to_string(),
            "https://example.com".to_string(),
            "http://test.com/page".to_string(),
        ];
        let item = Item::new(fm);
        assert_eq!(item.next_attachment_counter(), 3);
    }

    #[test]
    fn test_next_counter_urls_only() {
        let mut fm = sample_frontmatter("260109-AAA");
        fm.attachments = vec![
            "https://example.com".to_string(),
            "http://test.com".to_string(),
        ];
        let item = Item::new(fm);
        assert_eq!(item.next_attachment_counter(), 1);
    }
}
