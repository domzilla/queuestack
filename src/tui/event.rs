//! # Events
//!
//! Provides a polling-based event handler using crossterm.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::time::Duration;

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyEvent, KeyEventKind};

/// Events that can occur in the TUI.
#[derive(Debug, Clone)]
pub enum TuiEvent {
    /// A key was pressed
    Key(KeyEvent),
    /// Content was pasted (via bracketed paste)
    Paste(String),
    /// Terminal was resized
    Resize(u16, u16),
    /// Nothing happened within the tick rate
    Tick,
}

/// Time to wait for an event before a tick
const TICK_RATE: Duration = Duration::from_millis(100);

/// Polls for events with a timeout.
#[derive(Debug)]
pub struct EventHandler {
    tick_rate: Duration,
}

impl EventHandler {
    /// Create a new event handler with the given tick rate.
    pub const fn new(tick_rate: Duration) -> Self {
        Self { tick_rate }
    }

    /// Wait for the next event, or a tick on timeout.
    pub fn next(&self) -> Result<TuiEvent> {
        if event::poll(self.tick_rate)? {
            match event::read()? {
                Event::Key(key) => {
                    if key.kind == KeyEventKind::Press {
                        Ok(TuiEvent::Key(key))
                    } else {
                        Ok(TuiEvent::Tick)
                    }
                }
                Event::Paste(content) => Ok(TuiEvent::Paste(content)),
                Event::Resize(w, h) => Ok(TuiEvent::Resize(w, h)),
                _ => Ok(TuiEvent::Tick),
            }
        } else {
            Ok(TuiEvent::Tick)
        }
    }
}

impl Default for EventHandler {
    fn default() -> Self {
        Self::new(TICK_RATE)
    }
}
