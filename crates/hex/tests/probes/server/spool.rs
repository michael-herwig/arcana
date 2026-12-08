//! Shared plumbing: the spool directory, clocks and the poll tick.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// One poll interval; `park_timeout` is the wait, as a fixed sleep is not allowed.
pub(crate) fn tick() {
    std::thread::park_timeout(Duration::from_millis(25));
}

/// Wall-clock milliseconds since the Unix epoch.
pub(crate) fn unix_ms() -> u64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

/// Locks a mutex whose holder panicked: the probe's logs outlive one bad thread.
pub(crate) fn lock<T: ?Sized>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the oldest-named spool file and returns its marker (the trimmed
/// content, or the file name when empty). The removal is the claim: of two
/// consumers racing for one file, only one gets the marker.
pub(crate) fn take_marker(dir: &Path) -> Option<String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| !name.to_string_lossy().starts_with('.'))
        })
        .collect();
    files.sort();
    let path = files.into_iter().next()?;
    let text = fs::read_to_string(&path).ok()?;
    fs::remove_file(&path).ok()?;
    let marker = text.trim();
    if marker.is_empty() {
        return path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
    }
    Some(marker.to_owned())
}

/// `secs` since the epoch as an RFC 3339 UTC timestamp.
pub(crate) fn rfc3339(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    // Days to a civil date: Howard Hinnant's algorithm, shifted to 0000-03-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe.div_euclid(1_460) + doe.div_euclid(36_524) - doe.div_euclid(146_096))
        .div_euclid(365);
    let doy = doe - (365 * yoe + yoe.div_euclid(4) - yoe.div_euclid(100));
    let mp = (5 * doy + 2).div_euclid(153);
    let day = doy - (153 * mp + 2).div_euclid(5) + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest.div_euclid(3_600),
        rest.rem_euclid(3_600).div_euclid(60),
        rest.rem_euclid(60)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_known_instants() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn take_marker_claims_files_in_name_order_and_skips_dot_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".staged"), "hidden").unwrap();
        fs::write(dir.path().join("b"), "second\n").unwrap();
        fs::write(dir.path().join("a"), "").unwrap();
        assert_eq!(take_marker(dir.path()).as_deref(), Some("a"));
        assert_eq!(take_marker(dir.path()).as_deref(), Some("second"));
        assert_eq!(take_marker(dir.path()), None);
        assert!(dir.path().join(".staged").exists());
    }
}
