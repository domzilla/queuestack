//! # Timestamp
//!
//! Points in time as they are written to item files and printed by `list --meta`.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{fmt, str::FromStr};

use anyhow::{Context, Result};
use jiff::fmt::strtime;
use serde::{
    de::{self, Visitor},
    Deserialize, Deserializer, Serialize,
};

/// A point in time.
///
/// Displayed like `2026-01-09 12:34:56 UTC`, and saved like `2026-01-09T12:34:56Z`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(into = "String")]
pub struct Timestamp(jiff::Timestamp);

impl Timestamp {
    /// Returns the current time.
    pub fn now() -> Self {
        Self(jiff::Timestamp::now())
    }

    /// Formats the time with as many groups of three decimal places as it needs.
    fn format(self, separator: &str, suffix: &str) -> String {
        let fraction = match self.0.subsec_nanosecond() {
            0 => "",
            nanos if nanos % 1_000_000 == 0 => "%.3f",
            nanos if nanos % 1_000 == 0 => "%.6f",
            _ => "%.9f",
        };
        self.0
            .strftime(&format!("%Y-%m-%d{separator}%H:%M:%S{fraction}{suffix}"))
            .to_string()
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.format(" ", " UTC"))
    }
}

impl From<Timestamp> for String {
    fn from(timestamp: Timestamp) -> Self {
        timestamp.format("T", "Z")
    }
}

/// Parses RFC 3339, but not as strictly, since the time can be written by hand.
///
/// The date can be separated by spaces, like in the displayed format. The offset is required.
impl FromStr for Timestamp {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        let text = s.trim().to_uppercase();
        let text = ["UTC", "Z"]
            .iter()
            .find_map(|utc| text.strip_suffix(utc))
            .map_or_else(|| text.clone(), |time| format!("{time}+0000"))
            .replacen('T', " ", 1);
        let text = truncate_fraction(&text);

        // A space matches any amount of whitespace, including none
        ["%z", "%:z"]
            .iter()
            .find_map(|offset| {
                let format = format!("%Y-%m-%d %H:%M:%S%.f {offset}");
                strtime::parse(format, &text).ok()?.to_timestamp().ok()
            })
            .map(Self)
            .with_context(|| format!("invalid time '{s}', expected one like 2026-01-09T12:34:56Z"))
    }
}

/// Cuts off the decimal places below a nanosecond, which can't be parsed.
fn truncate_fraction(text: &str) -> String {
    let Some((time, rest)) = text.split_once('.') else {
        return text.to_string();
    };
    let offset = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = &rest[..rest.len() - offset.len()];
    format!("{time}.{}{offset}", &digits[..digits.len().min(9)])
}

/// Parses within a visitor, as errors have the name and line of the field only then.
impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TimestampVisitor;

        impl Visitor<'_> for TimestampVisitor {
            type Value = Timestamp;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a time")
            }

            fn visit_str<E: de::Error>(self, s: &str) -> Result<Timestamp, E> {
                s.parse().map_err(E::custom)
            }
        }

        deserializer.deserialize_str(TimestampVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Mac app and scripts parse both formats
    #[test]
    fn test_formats() {
        for (saved, displayed) in [
            ("2026-01-09T12:00:00Z", "2026-01-09 12:00:00 UTC"),
            ("2026-01-09T12:00:00.100Z", "2026-01-09 12:00:00.100 UTC"),
            (
                "2026-01-09T12:00:00.123450Z",
                "2026-01-09 12:00:00.123450 UTC",
            ),
            (
                "2026-01-09T12:00:00.123456780Z",
                "2026-01-09 12:00:00.123456780 UTC",
            ),
            ("1969-12-31T23:59:59.500Z", "1969-12-31 23:59:59.500 UTC"),
        ] {
            let timestamp: Timestamp = saved.parse().unwrap();
            assert_eq!(String::from(timestamp), saved);
            assert_eq!(timestamp.to_string(), displayed);
            assert_eq!(displayed.parse::<Timestamp>().unwrap(), timestamp);
        }
    }

    #[test]
    fn test_parse_written_by_hand() {
        let expected: Timestamp = "2026-01-09T12:00:00Z".parse().unwrap();
        for text in [
            "2026-01-09T14:00:00+02:00",
            "2026-01-09T06:30:00-0530",
            "2026-01-09 12:00:00 +0000",
            "2026-01-09  12:00:00Z",
            "2026-01-09t12:00:00z",
            "2026-1-9T12:00:00.0utc",
        ] {
            assert_eq!(text.parse::<Timestamp>().unwrap(), expected, "{text}");
        }

        let precise = "2026-01-09T12:00:00.1234567891+00:00";
        assert_eq!(
            String::from(precise.parse::<Timestamp>().unwrap()),
            "2026-01-09T12:00:00.123456789Z"
        );
    }

    #[test]
    fn test_parse_invalid() {
        for text in [
            "",
            "2026-01-09",
            "2026-01-09T12:00:00",
            "2026-01-09T12:00Z",
            "2026-02-30T12:00:00Z",
            "2026-01-09T24:00:00Z",
            "1767960000",
        ] {
            assert!(text.parse::<Timestamp>().is_err(), "{text}");
        }
    }
}
