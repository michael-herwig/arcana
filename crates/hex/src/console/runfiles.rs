//! Run files: the small JSON files the console keeps under the git common
//! directory. Directories are private (0700) and files are private (0600),
//! both verified after creation. A create is exclusive, so the file is its
//! own dedupe; a replace goes through a temp file and a rename; a reader
//! refuses a file written by a newer version and never rewrites it.

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use tempfile::Builder;

use super::error::Error;

/// Why a run-file operation failed.
#[derive(Debug)]
pub enum RunFileError {
    /// An exclusive create found the file already there.
    Exists(PathBuf),
    /// The file does not exist.
    Missing(PathBuf),
    /// A file or directory has a mode other than the private one asked for.
    Insecure {
        /// The path.
        path: PathBuf,
        /// Its mode bits.
        mode: u32,
    },
    /// The file was written by a newer version and is left untouched.
    TooNew {
        /// The path.
        path: PathBuf,
        /// The version the file carries.
        found: u64,
        /// The highest version the reader understands.
        supported: u32,
    },
    /// The file is not the JSON the reader expects.
    Corrupt {
        /// The path.
        path: PathBuf,
        /// What the parser said.
        reason: String,
    },
    /// Any other I/O failure.
    Io(io::Error),
}

impl fmt::Display for RunFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exists(path) => write!(f, "{} already exists", path.display()),
            Self::Missing(path) => write!(f, "{} does not exist", path.display()),
            Self::Insecure { path, mode } => {
                write!(
                    f,
                    "{} has mode {mode:o}, not a private mode",
                    path.display()
                )
            }
            Self::TooNew {
                path,
                found,
                supported,
            } => write!(
                f,
                "{} has schema_version {found}, this reader supports up to {supported}",
                path.display()
            ),
            Self::Corrupt { path, reason } => {
                write!(f, "{} is not valid: {reason}", path.display())
            }
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RunFileError {}

impl From<io::Error> for RunFileError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<RunFileError> for Error {
    fn from(error: RunFileError) -> Self {
        match error {
            RunFileError::Exists(_) => Self::conflict(error.to_string()),
            RunFileError::Missing(_) => Self::not_found(error.to_string()),
            RunFileError::TooNew { .. } | RunFileError::Insecure { .. } => {
                Self::unavailable(error.to_string())
            }
            RunFileError::Corrupt { .. } | RunFileError::Io(_) => Self::internal(error.to_string()),
        }
    }
}

#[cfg(unix)]
mod mode {
    use std::fs::{self, DirBuilder, File};
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::path::Path;

    use super::RunFileError;

    pub(super) const DIR: u32 = 0o700;
    pub(super) const FILE: u32 = 0o600;

    pub(super) fn create_dir_all(path: &Path) -> io::Result<()> {
        DirBuilder::new().recursive(true).mode(DIR).create(path)
    }

    pub(super) fn set(path: &Path, mode: u32) -> io::Result<()> {
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
    }

    pub(super) fn verify(path: &Path, want: u32) -> Result<(), RunFileError> {
        let mode = fs::metadata(path)?.permissions().mode() & 0o777;
        if mode == want {
            Ok(())
        } else {
            Err(RunFileError::Insecure {
                path: path.to_path_buf(),
                mode,
            })
        }
    }

    pub(super) fn open_new(path: &Path) -> io::Result<File> {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(FILE)
            .open(path)
    }
}

#[cfg(not(unix))]
mod mode {
    use std::fs::{self, File, OpenOptions};
    use std::io;
    use std::path::Path;

    use super::RunFileError;

    pub(super) const DIR: u32 = 0;
    pub(super) const FILE: u32 = 0;

    pub(super) fn create_dir_all(path: &Path) -> io::Result<()> {
        fs::create_dir_all(path)
    }

    pub(super) fn set(_path: &Path, _mode: u32) -> io::Result<()> {
        Ok(())
    }

    // Windows keeps a profile directory private by ACL, which `std` cannot read back.
    pub(super) fn verify(_path: &Path, _want: u32) -> Result<(), RunFileError> {
        Ok(())
    }

    pub(super) fn open_new(path: &Path) -> io::Result<File> {
        OpenOptions::new().write(true).create_new(true).open(path)
    }
}

/// Creates `dir` and every missing parent with mode 0700, and verifies the mode.
///
/// # Errors
/// An I/O error, or [`RunFileError::Insecure`] when the directory does not
/// end up private (a filesystem that ignores modes).
pub fn ensure_dir(dir: &Path) -> Result<(), RunFileError> {
    mode::create_dir_all(dir)?;
    if mode::verify(dir, mode::DIR).is_err() {
        mode::set(dir, mode::DIR)?;
    }
    mode::verify(dir, mode::DIR)
}

/// Creates `path` with `bytes` and mode 0600. The create is exclusive
/// (`O_EXCL`): when the file exists the call fails and writes nothing. It is
/// never a temp file and a rename, which would silently replace.
///
/// # Errors
/// [`RunFileError::Exists`] when the file is there already, or an I/O or mode error.
pub fn create_excl(path: &Path, bytes: &[u8]) -> Result<(), RunFileError> {
    if let Some(parent) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        ensure_dir(parent)?;
    }
    let mut file = match mode::open_new(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Err(RunFileError::Exists(path.to_path_buf()));
        }
        Err(error) => return Err(error.into()),
    };
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    mode::verify(path, mode::FILE)
}

/// Writes `bytes` to a temp file beside `path`, syncs it and renames it over
/// `path`, so a reader sees the old file or the new one. The result has mode 0600.
///
/// # Errors
/// An I/O or mode error; no temp file is left behind.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<(), RunFileError> {
    write_renamed(path, bytes, true)
}

/// [`replace_json`] without the sync, for advisory state a crash may lose: an
/// fsync under heavy disk writes stalls for seconds, longer than the state is worth.
///
/// # Errors
/// As [`replace_json`].
pub fn replace_json_unsynced<T: Serialize>(path: &Path, value: &T) -> Result<(), RunFileError> {
    write_renamed(path, &json_bytes(path, value)?, false)
}

fn write_renamed(path: &Path, bytes: &[u8], sync: bool) -> Result<(), RunFileError> {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_dir(parent)?;
    let mut temp = Builder::new()
        .prefix(".run.")
        .suffix(".tmp")
        .tempfile_in(parent)?;
    temp.write_all(bytes)?;
    if sync {
        temp.as_file().sync_all()?;
    }
    mode::set(temp.path(), mode::FILE)?;
    temp.persist(path).map_err(|error| error.error)?;
    mode::verify(path, mode::FILE)
}

/// Serialises `value` as JSON with a trailing newline and creates `path` exclusively.
///
/// # Errors
/// As [`create_excl`], or [`RunFileError::Corrupt`] when `value` cannot be serialised.
pub fn create_json<T: Serialize>(path: &Path, value: &T) -> Result<(), RunFileError> {
    create_excl(path, &json_bytes(path, value)?)
}

/// Serialises `value` as JSON with a trailing newline and replaces `path`.
///
/// # Errors
/// As [`replace`], or [`RunFileError::Corrupt`] when `value` cannot be serialised.
pub fn replace_json<T: Serialize>(path: &Path, value: &T) -> Result<(), RunFileError> {
    replace(path, &json_bytes(path, value)?)
}

fn json_bytes<T: Serialize>(path: &Path, value: &T) -> Result<Vec<u8>, RunFileError> {
    let mut bytes = serde_json::to_vec(value).map_err(|error| RunFileError::Corrupt {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Reads `path` as a `T` after checking its `schema_version`. A file whose
/// version is above `supported` is refused and left as it is; a file without
/// a version counts as version 1.
///
/// # Errors
/// [`RunFileError::Missing`], [`RunFileError::TooNew`], [`RunFileError::Corrupt`] or an I/O error.
pub fn read_versioned<T: DeserializeOwned>(path: &Path, supported: u32) -> Result<T, RunFileError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(RunFileError::Missing(path.to_path_buf()));
        }
        Err(error) => return Err(error.into()),
    };
    let corrupt = |reason: String| RunFileError::Corrupt {
        path: path.to_path_buf(),
        reason,
    };
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|error| corrupt(error.to_string()))?;
    let found = value
        .get("schema_version")
        .map_or(Some(1), serde_json::Value::as_u64)
        .ok_or_else(|| corrupt("schema_version is not an integer".to_owned()))?;
    if found > u64::from(supported) {
        return Err(RunFileError::TooNew {
            path: path.to_path_buf(),
            found,
            supported,
        });
    }
    serde_json::from_value(value).map_err(|error| corrupt(error.to_string()))
}

/// Whether the filesystem under `dir` keeps the modes it is given. A server
/// on one that does not (drvfs, FAT) starts read-only, because private files
/// would not be private. `dir` must exist and be writable.
#[must_use]
pub fn modes_enforced(dir: &Path) -> bool {
    let Ok(probe) = Builder::new()
        .prefix(".mode.")
        .suffix(".tmp")
        .tempfile_in(dir)
    else {
        return false;
    };
    if mode::set(probe.path(), mode::FILE).is_err() {
        return false;
    }
    mode::verify(probe.path(), mode::FILE).is_ok()
}

/// Removes `path`; a missing file is not an error.
///
/// # Errors
/// An I/O error other than not-found.
pub fn remove(path: &Path) -> Result<(), RunFileError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}
