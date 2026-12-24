//! # ID Generation
//!
//! Generates unique, sortable identifiers using a configurable pattern.
//! Default pattern: `%y%m%d-%T%RRR` (e.g., `260109-02F7K9M`)
//!
//! ## Tokens
//! - `%y`, `%m`, `%d`: Year, Month, Day (2 digits)
//! - `%j`: Day of year (001-366)
//! - `%T`: Base32 time (4 chars, seconds since midnight UTC)
//! - `%R`: Base32 random (count of R determines length)
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

pub mod base32;

use std::{
    fmt::Write,
    hash::{BuildHasher, RandomState},
};

use jiff::{civil::Time, tz::Offset, Timestamp};

/// Default ID pattern: YYMMDD-TTTTRRR
pub const DEFAULT_PATTERN: &str = "%y%m%d-%T%RRR";

/// Width of the encoded time: 32^4 is more than the 86,400 seconds of a day
const TIME_WIDTH: usize = 4;

/// Extracts an ID in the default format from the stem of an item's filename.
///
/// Given a stem like `260109-02F7K9M-some-title`, extracts `260109-02F7K9M`.
/// Returns `None` if the ID was generated with a pattern of a different shape.
pub fn extract_from_file_stem(stem: &str) -> Option<&str> {
    let mut parts = stem.splitn(3, '-');
    let date_part = parts.next()?;
    let time_part = parts.next()?;

    if date_part.len() != 6 || !date_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }

    let id_end = date_part.len() + 1 + time_part.len();
    Some(&stem[..id_end])
}

/// Generates a unique ID based on the given pattern.
///
/// # Arguments
/// * `pattern` - The pattern string with tokens to expand
///
/// # Returns
/// A `String` containing the generated ID
pub fn generate(pattern: &str) -> String {
    let now = Offset::UTC.to_datetime(Timestamp::now());
    let mut result = String::with_capacity(pattern.len() + 8);
    let mut chars = pattern.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.next() {
                Some('y') => {
                    let _ = write!(result, "{:02}", now.year() % 100);
                }
                Some('m') => {
                    let _ = write!(result, "{:02}", now.month());
                }
                Some('d') => {
                    let _ = write!(result, "{:02}", now.day());
                }
                Some('j') => {
                    let _ = write!(result, "{:03}", now.day_of_year());
                }
                Some('T') => {
                    let seconds = now.time().duration_since(Time::midnight()).as_secs();
                    result.push_str(&base32::encode(seconds.unsigned_abs(), TIME_WIDTH));
                }
                Some('R') => {
                    let mut count = 1;
                    while chars.next_if_eq(&'R').is_some() {
                        count += 1;
                    }
                    let random_bytes: Vec<u8> =
                        (0..count).map(|_| random().to_le_bytes()[0]).collect();
                    result.push_str(&base32::encode_bytes(&random_bytes));
                }
                Some('%') | None => {
                    result.push('%');
                }
                Some(other) => {
                    // Unknown token, keep as-is
                    result.push('%');
                    result.push(other);
                }
            }
        } else {
            result.push(c);
        }
    }

    result
}

/// Returns a random number from the keys the standard library uses for hash maps.
///
/// Good enough to avoid collisions, but not for anything secret.
pub(crate) fn random() -> u64 {
    RandomState::new().hash_one(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_pattern_format() {
        let id = generate(DEFAULT_PATTERN);
        // Format: YYMMDD-TTTTRRR (14 chars: 6 date + 1 hyphen + 4 time + 3 random)
        assert_eq!(id.len(), 14);
        assert_eq!(&id[6..7], "-");
    }

    #[test]
    fn test_date_tokens() {
        let id = generate("%y%m%d");
        assert_eq!(id.len(), 6);
        // Should be numeric
        assert!(id.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn test_random_length() {
        let id1 = generate("%R");
        let id2 = generate("%RR");
        let id3 = generate("%RRR");
        assert_eq!(id1.len(), 1);
        assert_eq!(id2.len(), 2);
        assert_eq!(id3.len(), 3);
    }

    #[test]
    fn test_random_characters_are_evenly_distributed() {
        const COUNT: usize = 32_000;
        let mut counts = std::collections::HashMap::new();
        for c in generate(&format!("%{}", "R".repeat(COUNT))).chars() {
            *counts.entry(c).or_insert(0_usize) += 1;
        }
        assert_eq!(counts.len(), 32);
        assert!(counts.values().all(|count| (700..1300).contains(count)));
    }

    #[test]
    fn test_literal_passthrough() {
        let id = generate("prefix-%y-suffix");
        assert!(id.starts_with("prefix-"));
        assert!(id.ends_with("-suffix"));
    }

    #[test]
    fn test_escaped_percent() {
        let id = generate("100%%");
        assert_eq!(id, "100%");
    }

    #[test]
    fn test_day_of_year() {
        let id = generate("%j");
        assert_eq!(id.len(), 3);
        let day: u32 = id.parse().unwrap();
        assert!((1..=366).contains(&day));
    }

    #[test]
    fn test_extract_from_file_stem() {
        assert_eq!(
            extract_from_file_stem("260109-02F7K9M-some-title"),
            Some("260109-02F7K9M")
        );
        assert_eq!(
            extract_from_file_stem("260109-02F7K9M"),
            Some("260109-02F7K9M")
        );
    }

    #[test]
    fn test_extract_from_file_stem_invalid() {
        assert_eq!(extract_from_file_stem("invalid"), None);
        assert_eq!(extract_from_file_stem("26010-02F7K9M"), None); // 5 digits
        assert_eq!(extract_from_file_stem("abcdef-02F7K9M"), None); // non-numeric
    }
}
