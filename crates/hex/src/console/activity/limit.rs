//! The per-session ingest rate limit: 50 hook calls per second.

use std::time::Instant;

/// Calls per second the bucket refills, and the burst it holds.
const RATE: f64 = 50.0;

/// A token bucket, so a burst of 50 passes and a sustained rate above 50 per
/// second is dropped.
#[derive(Debug)]
pub(super) struct Bucket {
    tokens: f64,
    last: Instant,
}

impl Bucket {
    pub(super) const fn new(now: Instant) -> Self {
        Self {
            tokens: RATE,
            last: now,
        }
    }

    /// Takes one token at `now`; false when the call is over the limit.
    pub(super) fn take(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = elapsed.mul_add(RATE, self.tokens).min(RATE);
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_burst_of_50_passes_then_the_bucket_refills_at_50_per_second() {
        let start = Instant::now();
        let mut bucket = Bucket::new(start);
        assert!((0..50).all(|_| bucket.take(start)));
        assert!(!bucket.take(start));
        assert!(bucket.take(start + Duration::from_millis(20)));
        assert!(!bucket.take(start + Duration::from_millis(20)));
    }
}
