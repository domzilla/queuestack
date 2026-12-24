//! # YAML Frontmatter Parser
//!
//! Parses and serializes Markdown files with YAML frontmatter.
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use anyhow::{Context, Result};

use super::Frontmatter;
use crate::constants::FRONTMATTER_DELIMITER;

/// Parses a Markdown file with YAML frontmatter.
///
/// # Arguments
/// * `content` - The full file content
///
/// # Returns
/// A tuple of (Frontmatter, body markdown)
pub fn parse(content: &str) -> Result<(Frontmatter, String)> {
    let content = content.trim_start();

    if !content.starts_with(FRONTMATTER_DELIMITER) {
        anyhow::bail!("File does not start with YAML frontmatter (---)");
    }

    let after_start = &content[FRONTMATTER_DELIMITER.len()..];
    let end_pos = after_start
        .find(&format!("\n{FRONTMATTER_DELIMITER}"))
        .ok_or_else(|| anyhow::anyhow!("No closing frontmatter delimiter found"))?;

    let yaml_content = &after_start[..end_pos];
    let after_end = &after_start[end_pos + 1 + FRONTMATTER_DELIMITER.len()..];
    let body = match after_end.split_once('\n') {
        // Whitespace after the delimiter isn't part of the body
        Some((delimiter_line, body)) if delimiter_line.trim().is_empty() => body,
        _ => after_end,
    }
    .trim_start_matches(['\n', '\r'])
    .to_string();

    let mut frontmatter: Frontmatter =
        yaml_serde::from_str(yaml_content).context("Failed to parse YAML frontmatter")?;
    frontmatter.extra = unknown_fields(yaml_content);

    Ok((frontmatter, body))
}

/// Returns the lines of the top-level fields that aren't in `Frontmatter`.
fn unknown_fields(yaml: &str) -> String {
    let mut fields = String::new();
    let mut is_unknown = false;

    for line in yaml.lines() {
        // Other lines belong to the value of the field before them
        if let Some(name) = field_name(line) {
            is_unknown = !Frontmatter::FIELDS.contains(&name);
        }
        if is_unknown {
            fields.push_str(line);
            fields.push('\n');
        }
    }
    fields
}

/// Returns the name of the field that starts on a line of YAML, if there is one.
fn field_name(line: &str) -> Option<&str> {
    if line.starts_with([' ', '\t', '#']) || line.starts_with("- ") {
        return None;
    }

    // A colon within a name isn't followed by whitespace
    let (end, _) = line.match_indices(':').find(|(index, _)| {
        let value = &line[index + 1..];
        value.is_empty() || value.starts_with(char::is_whitespace)
    })?;
    let name = line[..end].trim();
    let unquoted = ['"', '\'']
        .iter()
        .find_map(|quote| name.strip_prefix(*quote)?.strip_suffix(*quote));
    Some(unquoted.unwrap_or(name))
}

/// Serializes frontmatter and body back to Markdown format.
///
/// # Arguments
/// * `frontmatter` - The YAML frontmatter data
/// * `body` - The Markdown body content
///
/// # Returns
/// The complete file content as a String
///
/// Fails if the unknown fields can't be kept: they can depend on something in the known ones that
/// gets lost, like an anchor. Writing them anyway would make the item unreadable.
pub fn serialize(frontmatter: &Frontmatter, body: &str) -> Result<String> {
    let mut yaml = yaml_serde::to_string(frontmatter).context("Failed to serialize frontmatter")?;
    if !frontmatter.extra.is_empty() {
        yaml.push_str(&frontmatter.extra);
        yaml_serde::from_str::<Frontmatter>(&yaml).context(
            "The item has fields that can't be kept when saving it. Edit the file instead",
        )?;
    }

    let mut result = String::new();
    result.push_str(FRONTMATTER_DELIMITER);
    result.push('\n');
    result.push_str(&yaml);
    result.push_str(FRONTMATTER_DELIMITER);
    result.push_str("\n\n\n"); // Two empty lines after frontmatter

    if !body.is_empty() {
        result.push_str(body);
        if !body.ends_with('\n') {
            result.push('\n');
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Status;

    fn sample_frontmatter() -> Frontmatter {
        Frontmatter {
            id: "260109-02F7K9M".to_string(),
            title: "Test: \"Item\" #1\n--- 'x'".to_string(),
            author: "Test Author".to_string(),
            created_at: "2026-01-09T12:00:00.123456Z".parse().unwrap(),
            status: Status::Closed,
            labels: vec!["bug".to_string(), "no".to_string()],
            attachments: vec!["1-a.png".to_string(), "https://example.com".to_string()],
            extra: String::new(),
        }
    }

    #[test]
    fn test_roundtrip() {
        let fm = sample_frontmatter();
        let body = "    Indented first line.\n\n---\n\nMore.";

        let (parsed_fm, parsed_body) = parse(&serialize(&fm, body).unwrap()).unwrap();

        assert_eq!(parsed_fm.id, fm.id);
        assert_eq!(parsed_fm.title, fm.title);
        assert_eq!(parsed_fm.author, fm.author);
        assert_eq!(parsed_fm.created_at, fm.created_at);
        assert_eq!(parsed_fm.status, fm.status);
        assert_eq!(parsed_fm.labels, fm.labels);
        assert_eq!(parsed_fm.attachments, fm.attachments);
        assert_eq!(parsed_body, format!("{body}\n"));
    }

    #[test]
    fn test_unknown_fields_are_kept_unchanged() {
        let known = "id: 260109-AAA\ntitle: 2026\nauthor: Me\ncreated_at: 2026-01-09T12:00:00Z\n";
        let unknown = "dc:title: keep\n\
            fixed_in: 1.10\n\
            links:\n- a\n- b: c\n\
            \"quoted\": |\n  title: x\n\n  more\n\
            tracking: 794612345678901234567890\n\
            twice: 1\ntwice: 2\n";
        let content = format!("---\n{known}{unknown}labels:\n- bug\n---\n\nBody\n");

        let (fm, body) = parse(&content).unwrap();
        assert_eq!(fm.title, "2026");
        assert_eq!(fm.labels, ["bug"]);
        assert_eq!(fm.extra, unknown);

        let saved = serialize(&fm, &body).unwrap();
        assert!(saved.contains(unknown));
        let (fm, _) = parse(&saved).unwrap();
        assert_eq!(fm.extra, unknown);
        assert_eq!(fm.labels, ["bug"]);
    }

    /// `reviewer` needs the anchor, which isn't written back
    #[test]
    fn test_unknown_fields_are_never_dropped() {
        let content = "---\nid: a\ntitle: b\nauthor: &me Bob\nreviewer: *me\ncustom: keep\n\
            created_at: 2026-01-09T12:00:00Z\n---\n";
        let (fm, body) = parse(content).unwrap();
        assert_eq!(fm.author, "Bob");
        assert_eq!(fm.extra, "reviewer: *me\ncustom: keep\n");
        assert!(serialize(&fm, &body).is_err());
    }

    #[test]
    fn test_field_in_multi_line_string() {
        let content = "---\nid: a\ntitle: \"b\nnote: \\\"c\"\nauthor: c\n\
            created_at: 2026-01-09T12:00:00Z\n---\n";
        let (fm, _) = parse(content).unwrap();
        assert_eq!(fm.title, "b note: \"c");
        assert!(parse(&serialize(&fm, "").unwrap()).is_ok());
    }

    #[test]
    fn test_invalid_time_is_located() {
        let content = "---\nid: a\ntitle: b\nauthor: c\ncreated_at: nope\n---\n";
        let error = format!("{:#}", parse(content).unwrap_err());
        assert!(error.contains("created_at"), "{error}");
        assert!(error.contains("line 5"), "{error}");
    }

    #[test]
    fn test_whitespace_after_delimiter() {
        let content =
            "---\nid: a\ntitle: b\nauthor: c\ncreated_at: 2026-01-09T12:00:00Z\n--- \r\n\r\nBody";
        assert_eq!(parse(content).unwrap().1, "Body");
    }

    #[test]
    fn test_parse_empty_body() {
        let serialized = serialize(&sample_frontmatter(), "").unwrap();
        assert!(parse(&serialized).unwrap().1.is_empty());
    }

    #[test]
    fn test_missing_frontmatter() {
        assert!(parse("No frontmatter here").is_err());
    }

    #[test]
    fn test_unclosed_frontmatter() {
        assert!(parse("---\nid: test\n").is_err());
    }
}
