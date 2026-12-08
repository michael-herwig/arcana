//! The short-lived stores of the pairing module: codes, finish tokens and
//! challenges that expire, the attempt limiter, and the manual code. Every
//! store is bounded, so a flood of requests cannot grow memory.

use std::collections::VecDeque;
use std::path::PathBuf;

use crate::gate::proto::PairMethod;

/// Entries that expire, each under a key, oldest first, at most `cap`.
pub(crate) struct Expiring<T> {
    cap: usize,
    items: Vec<(String, u64, T)>,
}

impl<T> Expiring<T> {
    pub(crate) const fn new(cap: usize) -> Self {
        Self {
            cap,
            items: Vec::new(),
        }
    }

    /// Stores `value` under `key` until `expires_ms` and returns what had to
    /// go to make room: the expired, then the oldest.
    pub(crate) fn put(&mut self, key: String, expires_ms: u64, value: T, now: u64) -> Vec<T> {
        let mut gone = self.purge(now);
        self.items.push((key, expires_ms, value));
        while self.items.len() > self.cap {
            gone.push(self.items.remove(0).2);
        }
        gone
    }

    /// Removes and returns the live entry under `key`; an expired one is
    /// dropped and answers `None`.
    pub(crate) fn take(&mut self, key: &str, now: u64) -> Option<T> {
        let at = self.items.iter().position(|(held, ..)| held == key)?;
        let (_, expires_ms, value) = self.items.remove(at);
        (now < expires_ms).then_some(value)
    }

    /// Removes every entry whose time is up and returns them.
    pub(crate) fn purge(&mut self, now: u64) -> Vec<T> {
        let (live, dead): (Vec<_>, Vec<_>) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|(_, expires_ms, _)| now < *expires_ms);
        self.items = live;
        dead.into_iter().map(|(.., value)| value).collect()
    }
}

/// A code on a page in the runtime directory.
pub(crate) struct PageCode {
    pub(crate) file: PathBuf,
    /// The pairing this code's page replaces, for a repair.
    pub(crate) replaces: Option<String>,
}

/// What a finish token stands for.
pub(crate) struct Finish {
    pub(crate) origin: String,
    pub(crate) method: PairMethod,
    pub(crate) replaces: Option<String>,
}

/// The `/pair` attempt limit: ten a minute, and a 15-minute lock after thirty
/// failures.
#[derive(Default)]
pub(crate) struct Limiter {
    attempts: VecDeque<u64>,
    failures: VecDeque<u64>,
    lock_until: u64,
}

const MINUTE_MS: u64 = 60_000;
const ATTEMPTS: usize = 10;
const FAILURES: usize = 30;
const LOCK_MS: u64 = 15 * MINUTE_MS;

fn seconds_to(wait_ms: u64) -> u64 {
    wait_ms.div_ceil(1000).max(1)
}

impl Limiter {
    /// Counts an attempt, or says how many seconds to wait. An attempt that
    /// is refused is not counted.
    pub(crate) fn admit(&mut self, now: u64) -> Result<(), u64> {
        if self.lock_until > now {
            return Err(seconds_to(self.lock_until - now));
        }
        if self.lock_until != 0 {
            self.lock_until = 0;
            self.failures.clear();
        }
        while self
            .attempts
            .front()
            .is_some_and(|at| now - at >= MINUTE_MS)
        {
            self.attempts.pop_front();
        }
        if self.attempts.len() >= ATTEMPTS {
            let oldest = self.attempts.front().copied().unwrap_or(now);
            return Err(seconds_to(oldest + MINUTE_MS - now));
        }
        self.attempts.push_back(now);
        Ok(())
    }

    /// Counts a failure; true when it is the one that locks `/pair`.
    pub(crate) fn fail(&mut self, now: u64) -> bool {
        while self.failures.front().is_some_and(|at| now - at >= LOCK_MS) {
            self.failures.pop_front();
        }
        self.failures.push_back(now);
        if self.failures.len() >= FAILURES && self.lock_until == 0 {
            self.lock_until = now + LOCK_MS;
            return true;
        }
        false
    }
}

/// The browser a manual code was typed into, as the terminal shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingBrowser {
    /// The browser's `User-Agent`.
    pub ua: String,
    /// The origin it reached the gate on.
    pub origin: String,
}

/// Where a manual code stands.
pub(crate) enum Phase {
    /// Shown at the terminal, not typed yet.
    Live,
    /// Typed in a browser; the terminal asks.
    Pending {
        ticket: String,
        browser: PendingBrowser,
    },
    /// Answered `y`; the browser fetches its finish token once.
    Approved { ticket: String, token: String },
    /// Answered anything else.
    Refused { ticket: String },
}

/// The one live manual code.
pub(crate) struct Manual {
    pub(crate) code: String,
    pub(crate) expires_ms: u64,
    pub(crate) tries: u32,
    pub(crate) phase: Phase,
}

/// Wrong tries that burn a manual code.
pub(crate) const MANUAL_TRIES: u32 = 5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_lives_until_its_time_and_goes_once() {
        let mut store = Expiring::new(2);
        store.put("a".to_owned(), 100, 1, 0);
        assert_eq!(store.take("a", 99), Some(1));
        assert_eq!(store.take("a", 99), None);
        store.put("b".to_owned(), 100, 2, 0);
        assert_eq!(store.take("b", 100), None);
    }

    #[test]
    fn the_oldest_goes_when_the_store_is_full() {
        let mut store = Expiring::new(2);
        store.put("a".to_owned(), 100, 1, 0);
        store.put("b".to_owned(), 100, 2, 0);
        assert_eq!(store.put("c".to_owned(), 100, 3, 0), vec![1]);
        assert_eq!(store.take("a", 0), None);
        assert_eq!(store.take("c", 0), Some(3));
    }

    #[test]
    fn ten_attempts_pass_a_minute_and_thirty_failures_lock() {
        let mut limiter = Limiter::default();
        for _ in 0..10 {
            assert!(limiter.admit(0).is_ok());
        }
        assert_eq!(limiter.admit(59_999), Err(1));
        assert!(limiter.admit(60_000).is_ok());
        let locked = (0..30).filter(|at| limiter.fail(*at)).count();
        assert_eq!(locked, 1);
        assert_eq!(limiter.admit(100_000), Err(801));
        assert!(limiter.admit(29 + LOCK_MS).is_ok());
    }
}
