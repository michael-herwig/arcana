//! Durable writes and path containment.

use std::io::{self, Write};
use std::path::Path;

use tempfile::{Builder, NamedTempFile};

use crate::py::resolve;

/// Writes `bytes` to a temp file in `path`'s parent, syncs it, then renames it
/// over `path`. A crash leaves the old file or the new one, never a torn mix.
fn replace_via_temp(path: &Path, bytes: &[u8], keep_mode: bool) -> io::Result<()> {
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    let parent = parent.unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    // A short fixed prefix keeps the temp name under NAME_MAX for any target name that fits.
    let mut temp: NamedTempFile = Builder::new()
        .prefix(".hex-")
        .suffix(".tmp")
        .tempfile_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    set_mode(&temp, path, keep_mode)?;
    temp.persist(path).map_err(|error| error.error)?;
    // A directory that cannot be opened or synced (Windows) leaves the rename as durable as the platform makes it.
    if let Ok(dir) = std::fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

#[cfg(unix)]
fn set_mode(temp: &NamedTempFile, target: &Path, keep_mode: bool) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if keep_mode {
        // A new file keeps the temp file's private mode, as `mkstemp` leaves it.
        if let Ok(old) = std::fs::metadata(target) {
            temp.as_file().set_permissions(old.permissions())?;
        }
        return Ok(());
    }
    temp.as_file()
        .set_permissions(std::fs::Permissions::from_mode(0o644))
}

#[cfg(not(unix))]
fn set_mode(_temp: &NamedTempFile, _target: &Path, _keep_mode: bool) -> io::Result<()> {
    Ok(())
}

/// Writes `bytes` to `path` durably with mode 0644 on Unix, creating missing
/// parent directories (`doctor._atomic_write`).
///
/// # Errors
/// The I/O error of the first step that failed; no temp file is left behind.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace_via_temp(path, bytes, false)
}

/// Like [`atomic_write`] but an existing file keeps its mode (`goal._atomic`);
/// a new file is private (0600 on Unix). The parent must exist.
///
/// # Errors
/// The I/O error of the first step that failed; no temp file is left behind.
pub(crate) fn atomic_replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace_via_temp(path, bytes, true)
}

/// True when `target` is `root` or lies under it, both taken as real paths
/// (`doctor._inside`).
#[must_use]
pub(crate) fn inside(root: &Path, target: &Path) -> bool {
    resolve(target).starts_with(resolve(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut found: Vec<String> = std::fs::read_dir(dir)
            .expect("list")
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
        found.sort();
        found
    }

    #[test]
    fn atomic_write_creates_parents_replaces_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("a").join("b").join("f.json");
        atomic_write(&target, b"one").expect("first write");
        atomic_write(&target, b"two").expect("second write");
        assert_eq!(std::fs::read(&target).expect("read"), b"two");
        assert_eq!(names(target.parent().expect("parent")), ["f.json"]);
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_sets_0644_and_atomic_replace_keeps_the_old_mode() {
        use std::os::unix::fs::PermissionsExt;
        let mode =
            |path: &Path| std::fs::metadata(path).expect("meta").permissions().mode() & 0o777;
        let dir = tempfile::tempdir().expect("tempdir");
        let written = dir.path().join("w");
        atomic_write(&written, b"x").expect("write");
        assert_eq!(mode(&written), 0o644);

        let kept = dir.path().join("k");
        std::fs::write(&kept, "old").expect("seed");
        std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        atomic_replace(&kept, b"new").expect("replace");
        assert_eq!(
            (mode(&kept), std::fs::read(&kept).expect("read")),
            (0o600, b"new".to_vec())
        );
        std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        atomic_replace(&kept, b"newer").expect("replace");
        assert_eq!(mode(&kept), 0o755);

        let fresh = dir.path().join("n");
        atomic_replace(&fresh, b"x").expect("replace");
        assert_eq!(mode(&fresh), 0o600);
    }

    #[test]
    fn a_target_name_near_name_max_still_writes() {
        let dir = tempfile::tempdir().expect("tempdir");
        // Windows caps the whole path at MAX_PATH (259 usable), not just the name.
        let len = 250.min(258usize.saturating_sub(dir.path().as_os_str().len()));
        let target = dir.path().join("n".repeat(len));
        atomic_write(&target, b"one").expect("write");
        atomic_replace(&target, b"two").expect("replace");
        assert_eq!(std::fs::read(&target).expect("read"), b"two");
        assert_eq!(names(dir.path()), ["n".repeat(len)]);
    }

    #[test]
    fn a_failed_write_leaves_no_temp_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        // The target is a directory: the rename fails after the temp file exists.
        let target = dir.path().join("d");
        std::fs::create_dir(&target).expect("mkdir");
        std::fs::write(target.join("keep"), "x").expect("seed");
        assert!(atomic_write(&target, b"x").is_err());
        assert_eq!(names(dir.path()), ["d"]);
    }

    #[test]
    fn inside_is_the_root_or_a_descendant_by_real_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = resolve(dir.path());
        std::fs::create_dir_all(root.join("a")).expect("mkdir");
        assert!(inside(&root, &root));
        assert!(inside(&root, &root.join("a").join("missing.txt")));
        assert!(inside(&root, &root.join("a").join("..").join("a")));
        assert!(!inside(&root.join("a"), &root));
        assert!(!inside(&root.join("a"), &root.join("ab")));
        assert!(!inside(
            &root,
            &root.join("a").join("..").join("..").join("elsewhere")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn inside_follows_a_symlink_out_of_the_root() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = resolve(dir.path());
        let root = base.join("root");
        std::fs::create_dir_all(&root).expect("mkdir");
        std::os::unix::fs::symlink(&base, root.join("escape")).expect("symlink");
        assert!(!inside(&root, &root.join("escape").join("x")));
    }
}
