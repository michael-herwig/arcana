//! Display nonces: one is issued at each render and answers one click.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The most views open at once; the oldest one goes first.
const CAPACITY: usize = 256;

/// How long a display nonce answers a click.
pub(super) const LIFE: Duration = Duration::from_secs(600);

/// How long after the render a click is too early.
pub(super) const ARM: Duration = Duration::from_millis(1_000);

/// What a display nonce is bound to.
#[derive(Debug, Clone)]
pub(super) struct Shown {
    pub(super) pairing: String,
    pub(super) server_id: String,
    pub(super) decision: String,
    pub(super) subject_sha256: String,
    pub(super) at: Instant,
    /// The same moment on the wall clock, Unix seconds.
    pub(super) unix: u64,
}

/// Why a display nonce does not answer a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// Never issued, used already, expired or issued to another pairing.
    Unknown,
    /// Issued less than [`ARM`] ago.
    TooEarly,
}

#[derive(Default)]
pub(super) struct Nonces {
    shown: HashMap<String, Shown>,
}

impl Nonces {
    pub(super) fn issue(&mut self, nonce: String, shown: Shown, now: Instant) {
        self.shown
            .retain(|_, kept| now.saturating_duration_since(kept.at) < LIFE);
        if self.shown.len() >= CAPACITY
            && let Some(oldest) = self
                .shown
                .iter()
                .min_by_key(|(_, kept)| kept.at)
                .map(|(key, _)| key.clone())
        {
            self.shown.remove(&oldest);
        }
        self.shown.insert(nonce, shown);
    }

    /// What `nonce` was issued for, if it answers `pairing` now.
    pub(super) fn peek(&self, nonce: &str, pairing: &str) -> Option<&Shown> {
        self.shown.get(nonce).filter(|kept| kept.pairing == pairing)
    }

    /// Uses `nonce` up when it answers `pairing` at `now`. A nonce another
    /// pairing holds, or one too early, stays.
    pub(super) fn take(
        &mut self,
        nonce: &str,
        pairing: &str,
        now: Instant,
    ) -> Result<Shown, Refusal> {
        let Some(kept) = self.shown.get(nonce) else {
            return Err(Refusal::Unknown);
        };
        if kept.pairing != pairing {
            return Err(Refusal::Unknown);
        }
        let age = now.saturating_duration_since(kept.at);
        if age >= LIFE {
            self.shown.remove(nonce);
            return Err(Refusal::Unknown);
        }
        if age < ARM {
            return Err(Refusal::TooEarly);
        }
        self.shown.remove(nonce).ok_or(Refusal::Unknown)
    }
}
