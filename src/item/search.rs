//! # Search and Filter
//!
//! Item search and filtering logic. This module provides the single source of truth
//! for all item filtering operations, used by both CLI commands and TUI.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use super::{normalize_identifier, Item};
use crate::constants::UNCATEGORIZED;

/// Unified filter criteria for item filtering.
///
/// Used by both CLI commands (`qs list`) and TUI filter overlay.
/// All fields are optional - empty/None means "match all".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FilterCriteria {
    /// Text search query (matches title, ID, and body).
    pub search: String,
    /// Labels to filter by (OR logic - item must have ANY of these).
    pub labels: Vec<String>,
    /// Category to filter by, or "uncategorized" for items without one.
    pub category: Option<String>,
    /// Author to filter by (substring match, case-insensitive).
    pub author: Option<String>,
}

impl FilterCriteria {
    /// Returns true if no filters are active.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Checks if an item matches the filter criteria.
///
/// This is the canonical filtering logic used by both CLI and TUI.
///
/// # Arguments
/// * `item` - The item to check
/// * `criteria` - Filter criteria to match against
/// * `item_category` - The item's category (derived from path, not stored in item)
pub fn matches_filter(item: &Item, criteria: &FilterCriteria, item_category: Option<&str>) -> bool {
    (criteria.search.is_empty() || matches_query(item, &criteria.search, true))
        && (criteria.labels.is_empty() || has_any_label(item.labels(), &criteria.labels))
        && criteria
            .category
            .as_ref()
            .is_none_or(|category| is_in_category(item_category, category))
        && criteria.author.as_ref().is_none_or(|author| {
            item.author()
                .to_lowercase()
                .contains(&author.to_lowercase())
        })
}

/// Labels and filters are both normalized: the filter is typed like the label was when it was
/// added, and labels edited by hand may not be normalized.
fn has_any_label(item_labels: &[String], filter_labels: &[String]) -> bool {
    filter_labels.iter().any(|filter| {
        let filter = normalize_identifier(filter);
        item_labels
            .iter()
            .any(|label| normalize_identifier(label) == filter)
    })
}

fn is_in_category(item_category: Option<&str>, filter_category: &str) -> bool {
    normalize_identifier(item_category.unwrap_or(UNCATEGORIZED))
        == normalize_identifier(filter_category)
}

/// Checks if an item's title or ID contains the query (case-insensitive).
///
/// When `full_text` is true, the body is searched too.
pub fn matches_query(item: &Item, query: &str, full_text: bool) -> bool {
    let query = query.to_lowercase();

    item.title().to_lowercase().contains(&query)
        || item.id().to_lowercase().contains(&query)
        || (full_text && item.body.to_lowercase().contains(&query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        item::{Frontmatter, Status},
        timestamp::Timestamp,
    };

    fn sample_item(title: &str, body: &str) -> Item {
        let frontmatter = Frontmatter {
            id: "260109-02F7K9M".to_string(),
            title: title.to_string(),
            author: "Test".to_string(),
            created_at: Timestamp::now(),
            status: Status::Open,
            labels: vec![],
            attachments: vec![],
            extra: String::new(),
        };
        let mut item = Item::new(frontmatter);
        item.body = body.to_string();
        item
    }

    #[test]
    fn test_matches_title() {
        let item = sample_item("Fix Login Bug", "");
        assert!(matches_query(&item, "login", false));
        assert!(matches_query(&item, "LOGIN", false)); // case insensitive
        assert!(matches_query(&item, "LoGiN", false)); // mixed case
        assert!(matches_query(&item, "bug", false));
    }

    #[test]
    fn test_matches_id() {
        let item = sample_item("Some Title", "");
        assert!(matches_query(&item, "260109", false));
        assert!(matches_query(&item, "02f7k9m", false)); // case insensitive
    }

    #[test]
    fn test_no_match() {
        let item = sample_item("Fix Login Bug", "Some body content");
        assert!(!matches_query(&item, "xyz", false));
        assert!(!matches_query(&item, "body", false)); // not full_text
    }

    #[test]
    fn test_full_text_matches_body() {
        let item = sample_item("Title", "The error occurs in production");
        assert!(!matches_query(&item, "production", false));
        assert!(matches_query(&item, "production", true));
    }

    #[test]
    fn test_full_text_still_matches_title_and_id() {
        let item = sample_item("Important Task", "Body text");
        assert!(matches_query(&item, "important", true));
        assert!(matches_query(&item, "260109", true));
    }

    fn matches(item: &Item, category: Option<&str>, criteria: &FilterCriteria) -> bool {
        matches_filter(item, criteria, category)
    }

    #[test]
    fn test_label_filter() {
        let mut item = sample_item("Title", "");
        item.frontmatter.labels = vec!["über-label".to_string(), "By Hand".to_string()];
        let filter = |labels: &[&str]| FilterCriteria {
            labels: labels.iter().map(ToString::to_string).collect(),
            ..FilterCriteria::default()
        };

        assert!(matches(&item, None, &filter(&["Über Label"])));
        assert!(matches(&item, None, &filter(&["by hand"])));
        assert!(matches(&item, None, &filter(&["other", "über-label"])));
        assert!(!matches(&item, None, &filter(&["label"])));
    }

    #[test]
    fn test_category_filter() {
        let item = sample_item("Title", "");
        let filter = |category: &str| FilterCriteria {
            category: Some(category.to_string()),
            ..FilterCriteria::default()
        };

        assert!(matches(&item, Some("my-bugs"), &filter("My Bugs")));
        assert!(!matches(&item, Some("my-bugs"), &filter("uncategorized")));
        assert!(matches(&item, None, &filter("uncategorized")));
        assert!(!matches(&item, None, &filter("my-bugs")));
    }

    #[test]
    fn test_filter_criteria_are_combined() {
        let item = sample_item("Title", "Some body");
        let mut criteria = FilterCriteria {
            search: "body".to_string(),
            author: Some("tes".to_string()),
            ..FilterCriteria::default()
        };
        assert!(matches(&item, None, &criteria));

        criteria.author = Some("other".to_string());
        assert!(!matches(&item, None, &criteria));
    }
}
