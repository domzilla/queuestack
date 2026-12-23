//! # Fetch Schedule
//!
//! Decides when an open list fetches: at once, then every minute and when the user asks for it,
//! but never twice at the same time.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::time::Instant;

use anyhow::Result;

use crate::{constants::FETCH_INTERVAL, storage::remote::BackgroundFetch};

/// A running fetch.
struct ActiveFetch {
    fetch: BackgroundFetch,
    /// Whether the user asked for it and wants to know if it fails
    is_manual: bool,
}

pub(super) struct FetchSchedule<'a> {
    /// Starts a fetch, or returns `None` if there is nothing to fetch from
    start: Box<dyn Fn() -> Option<BackgroundFetch> + 'a>,
    active: Option<ActiveFetch>,
    /// When to fetch automatically
    next: Instant,
}

impl<'a> FetchSchedule<'a> {
    pub fn new(now: Instant, start: impl Fn() -> Option<BackgroundFetch> + 'a) -> Self {
        Self {
            start: Box::new(start),
            active: None,
            next: now,
        }
    }

    pub const fn is_fetching(&self) -> bool {
        self.active.is_some()
    }

    /// Checks if it's time for an automatic fetch.
    pub fn is_due(&self, now: Instant) -> bool {
        !self.is_fetching() && now >= self.next
    }

    /// Starts a fetch, unless one is running. That one counts as manual then if this one is.
    pub fn request(&mut self, now: Instant, is_manual: bool) {
        if let Some(active) = &mut self.active {
            active.is_manual |= is_manual;
        } else {
            self.next = now + FETCH_INTERVAL;
            self.active = (self.start)().map(|fetch| ActiveFetch { fetch, is_manual });
        }
    }

    /// Returns the result of a fetch once it has ended, and whether it was manual.
    pub fn take_result(&mut self) -> Option<(Result<()>, bool)> {
        let ActiveFetch { fetch, is_manual } = self.active.as_ref()?;
        let result = (fetch.result()?, *is_manual);
        self.active = None;
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        sync::mpsc::{self, Sender},
        time::Duration,
    };

    use anyhow::anyhow;

    use super::*;

    #[test]
    fn test_fetches_at_once_and_after_the_interval() {
        // Without an upstream, nothing is ever started, but it isn't tried all the time either
        for has_upstream in [true, false] {
            let start = Instant::now();
            let mut schedule = FetchSchedule::new(start, || {
                has_upstream.then(|| BackgroundFetch(mpsc::channel().1))
            });
            assert!(schedule.is_due(start));

            schedule.request(start, false);
            assert_eq!(schedule.is_fetching(), has_upstream);
            assert_eq!(schedule.take_result().is_some(), has_upstream);
            assert!(!schedule.is_due(start));
            assert!(!schedule.is_due(start + FETCH_INTERVAL - Duration::from_millis(1)));
            assert!(schedule.is_due(start + FETCH_INTERVAL));

            // A manual one postpones the next automatic one
            let manual = start + FETCH_INTERVAL / 2;
            schedule.request(manual, true);
            schedule.take_result();
            assert!(!schedule.is_due(start + FETCH_INTERVAL));
            assert!(schedule.is_due(manual + FETCH_INTERVAL));
        }
    }

    #[test]
    fn test_only_one_fetch_at_a_time() {
        let senders: RefCell<Vec<Sender<Result<()>>>> = RefCell::default();
        let start = Instant::now();
        let mut schedule = FetchSchedule::new(start, || {
            let (sender, receiver) = mpsc::channel();
            senders.borrow_mut().push(sender);
            Some(BackgroundFetch(receiver))
        });

        schedule.request(start, false);
        assert!(!schedule.is_due(start + 2 * FETCH_INTERVAL));
        assert!(schedule.take_result().is_none());
        schedule.request(start, true);
        schedule.request(start, false);
        assert_eq!(senders.borrow().len(), 1);

        senders.borrow()[0].send(Err(anyhow!("offline"))).unwrap();
        let (result, is_manual) = schedule.take_result().unwrap();
        assert!(result.is_err());
        assert!(is_manual, "the user asked for it while it was running");
        assert!(schedule.take_result().is_none());

        schedule.request(start, false);
        assert_eq!(senders.borrow().len(), 2);
        senders.borrow()[1].send(Ok(())).unwrap();
        let (result, is_manual) = schedule.take_result().unwrap();
        assert!(result.is_ok());
        assert!(!is_manual);
    }
}
