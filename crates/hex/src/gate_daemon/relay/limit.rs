//! The rate limit of relayed input: a token bucket per grant, so one
//! hostile session page cannot make the daemon sign and fsync without end.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Frames a grant may send at once.
const BURST: f64 = 20.0;

/// Frames a grant earns back each second.
const REFILL_PER_SECOND: f64 = 10.0;

/// A bucket idle this long is full again, so it is forgotten.
const FORGET_AFTER: Duration = Duration::from_secs(60);

struct Bucket {
    tokens: f64,
    at: Instant,
}

/// The buckets of every grant, keyed by session label and pairing.
#[derive(Default)]
pub(super) struct InputLimit {
    buckets: Mutex<HashMap<(String, String), Bucket>>,
}

impl InputLimit {
    /// Takes one token from the grant's bucket; false when it is empty.
    pub(super) fn take(&self, label: &str, pairing: &str) -> bool {
        let now = Instant::now();
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        buckets.retain(|_, bucket| now.saturating_duration_since(bucket.at) < FORGET_AFTER);
        let bucket = buckets
            .entry((label.to_owned(), pairing.to_owned()))
            .or_insert(Bucket {
                tokens: BURST,
                at: now,
            });
        let earned = now.saturating_duration_since(bucket.at).as_secs_f64() * REFILL_PER_SECOND;
        bucket.tokens = (bucket.tokens + earned).min(BURST);
        bucket.at = now;
        if bucket.tokens < 1.0 {
            return false;
        }
        bucket.tokens -= 1.0;
        true
    }
}
