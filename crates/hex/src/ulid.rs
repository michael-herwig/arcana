//! Monotonic ULIDs for event files and record ids.
//!
//! A ULID sorts as text in creation order, so the files of one record fold in
//! the order they were written. A record id is `d` followed by one ULID.

use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use ::ulid::{Generator, Ulid};

/// How far past the local clock a ULID may lie before a reader rejects it.
pub const SKEW_MS: u64 = 60_000;

/// Characters in a ULID.
const LEN: usize = 26;

static GENERATOR: Mutex<Generator> = Mutex::new(Generator::new());

/// Why a text is not an acceptable ULID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UlidError {
    /// Not 26 Crockford base32 characters of a 128-bit value.
    Malformed,
    /// Its timestamp is later than now plus [`SKEW_MS`].
    Future,
}

impl std::fmt::Display for UlidError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Malformed => "not a ULID",
            Self::Future => "a ULID dated later than now plus 60 seconds",
        })
    }
}

impl std::error::Error for UlidError {}

/// The next ULID: larger than every earlier one this process returned, even
/// within one millisecond.
#[must_use]
pub fn next() -> String {
    let mut generator = GENERATOR.lock().unwrap_or_else(PoisonError::into_inner);
    let ulid = match generator.generate() {
        Ok(ulid) => ulid,
        // The 80 random bits of one millisecond are used up: carry into the next value.
        Err(overflow) => overflow.commit_overflow_increment(),
    };
    ulid.to_string()
}

/// A new record id: `d` and one ULID.
#[must_use]
pub fn record_id() -> String {
    format!("d{}", next())
}

fn crockford(text: &str) -> bool {
    text.len() == LEN
        && text
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'H' | b'J' | b'K' | b'M' | b'N' | b'P'..=b'T' | b'V'..=b'Z'))
}

/// True when `id` matches `^d[0-9A-HJKMNP-TV-Z]{26}$`.
#[must_use]
pub fn valid_record_id(id: &str) -> bool {
    id.strip_prefix('d').is_some_and(crockford)
}

/// Milliseconds since the Unix epoch on the local clock.
#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// The timestamp of `text` in milliseconds, rejecting a ULID dated later than
/// the local clock plus [`SKEW_MS`].
///
/// # Errors
/// [`UlidError::Malformed`] or [`UlidError::Future`].
pub fn parse(text: &str) -> Result<u64, UlidError> {
    parse_at(text, now_ms())
}

/// [`parse`] against a given clock reading.
///
/// # Errors
/// [`UlidError::Malformed`] or [`UlidError::Future`].
pub fn parse_at(text: &str, now_ms: u64) -> Result<u64, UlidError> {
    if !crockford(text) {
        return Err(UlidError::Malformed);
    }
    let ms = Ulid::from_string(text)
        .map_err(|_| UlidError::Malformed)?
        .timestamp_ms();
    if ms > now_ms.saturating_add(SKEW_MS) {
        return Err(UlidError::Future);
    }
    Ok(ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ulids_increase_within_one_process() {
        let ids: Vec<String> = (0..2_000).map(|_| next()).collect();
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(ids.iter().all(|id| crockford(id)));
    }

    #[test]
    fn a_record_id_is_d_and_a_ulid() {
        let id = record_id();
        assert_eq!(id.len(), 27);
        assert!(valid_record_id(&id), "{id}");
    }

    #[test]
    fn the_record_id_grammar_is_exact() {
        let ulid = next();
        let short: String = ulid.chars().skip(1).collect();
        assert!(valid_record_id(&format!("d{ulid}")));
        let mut bad_ids = vec![
            ulid.clone(),
            format!("D{ulid}"),
            format!("d{short}"),
            format!("d{ulid}0"),
            format!("d{}", ulid.to_lowercase()),
            String::new(),
        ];
        // I, L, O and U are not Crockford digits.
        bad_ids.extend(["I", "L", "O", "U"].map(|c| format!("d{short}{c}")));
        for bad in bad_ids {
            assert!(!valid_record_id(&bad), "{bad}");
        }
    }

    #[test]
    fn a_ulid_from_the_future_is_rejected() {
        let now = 1_700_000_000_000;
        let at = |ms: u64| Ulid::from_parts(ms, 7).to_string();
        assert_eq!(parse_at(&at(now), now), Ok(now));
        assert_eq!(parse_at(&at(now + SKEW_MS), now), Ok(now + SKEW_MS));
        assert_eq!(
            parse_at(&at(now + SKEW_MS + 1), now),
            Err(UlidError::Future)
        );
        assert_eq!(parse("not a ulid"), Err(UlidError::Malformed));
        assert_eq!(parse(&at(now_ms() + 10 * SKEW_MS)), Err(UlidError::Future));
        assert!(parse(&next()).is_ok());
    }
}
