//! # Base32 Encoding
//!
//! Crockford's Base32 encoding for human-readable, URL-safe identifiers.
//! Uses alphabet: 0-9, A-Z excluding I, L, O, U (32 characters).
//!
//! Copyright (c) 2025 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

/// Crockford's Base32 alphabet (excludes I, L, O, U for readability)
const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

const ALPHABET_LEN: u64 = CROCKFORD_ALPHABET.len() as u64;

/// Encodes a u64 value into a fixed-width Crockford Base32 string.
///
/// # Arguments
/// * `value` - The number to encode
/// * `width` - The desired output width (left-padded with '0')
///
/// # Returns
/// A `String` of exactly `width` characters
pub fn encode(mut value: u64, width: usize) -> String {
    let mut digits = Vec::with_capacity(width);
    for _ in 0..width {
        digits.push(digit(value));
        value /= ALPHABET_LEN;
    }
    digits.into_iter().rev().collect()
}

/// Encodes random bytes into a Crockford Base32 string, one character per byte.
pub fn encode_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| digit(u64::from(byte))).collect()
}

/// The character for the lowest digit of a value
const fn digit(value: u64) -> char {
    CROCKFORD_ALPHABET[(value % ALPHABET_LEN) as usize] as char
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_zero() {
        assert_eq!(encode(0, 4), "0000");
    }

    #[test]
    fn test_encode_max_seconds() {
        // 86399 seconds (23:59:59) fit in 4 chars: 2*32^3 + 20*32^2 + 11*32 + 31
        assert_eq!(encode(86399, 4), "2MBZ");
    }

    #[test]
    fn test_encode_width() {
        assert_eq!(encode(1, 1), "1");
        assert_eq!(encode(1, 4), "0001");
        assert_eq!(encode(32, 4), "0010");
    }

    #[test]
    fn test_encode_bytes() {
        assert_eq!(encode_bytes(&[0, 1, 2, 31, 32, 255]), "012Z0Z");
    }
}
