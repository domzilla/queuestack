//! # Colors
//!
//! ANSI colors and styles for messages.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::fmt::Display;

/// Adds colors and styles to everything that can be displayed.
pub trait Colorize: Display {
    /// Colors the text red.
    fn red(&self) -> String {
        format!("\x1b[31m{self}\x1b[39m")
    }

    /// Colors the text green.
    fn green(&self) -> String {
        format!("\x1b[32m{self}\x1b[39m")
    }

    /// Colors the text yellow.
    fn yellow(&self) -> String {
        format!("\x1b[33m{self}\x1b[39m")
    }

    /// Colors the text cyan.
    fn cyan(&self) -> String {
        format!("\x1b[36m{self}\x1b[39m")
    }

    /// Makes the text bold.
    fn bold(&self) -> String {
        format!("\x1b[1m{self}\x1b[0m")
    }

    /// Makes the text less prominent.
    fn dimmed(&self) -> String {
        format!("\x1b[2m{self}\x1b[0m")
    }
}

impl<T: Display + ?Sized> Colorize for T {}
