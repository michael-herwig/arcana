//! The user directories the gate keeps its state in, and the checks and
//! writes that keep that state private.
//!
//! The bases come from the platform's own folders, read from the environment
//! once per process. Before use every directory from a base down to the leaf is a real
//! directory the effective user owns that no one else can write, and a base
//! inside a git work tree is refused, because an environment variable set by
//! a repository's own configuration could point it there. Files are created
//! with their final mode, written to a temporary name, synced and renamed;
//! a file system that ignores modes makes the state unusable.

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::console::paths::{Platform, user_state_dir_from};

/// The mode of every state directory.
pub const DIR_MODE: u32 = 0o700;

/// The mode of every state file.
pub const FILE_MODE: u32 = 0o600;

/// The name of the gate's own directory below the user state directory.
const GATE_DIR: &str = "hex-gate";

/// The failure class every [`PathsError`] belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// The state directories or files cannot be trusted: the daemon exits 3.
    StateUnusable,
}

impl Class {
    /// The class name as errors and JSON print it.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::StateUnusable => "state_unusable",
        }
    }
}

/// Why a directory, a file or the bases themselves were refused.
#[derive(Debug)]
enum Why {
    NoHome,
    Unsafe(&'static str),
    Io(io::Error),
}

/// A refusal or an operating-system failure on a state path.
#[derive(Debug)]
pub struct PathsError {
    path: PathBuf,
    why: Why,
}

impl PathsError {
    fn refused(path: &Path, why: &'static str) -> Self {
        Self {
            path: path.to_owned(),
            why: Why::Unsafe(why),
        }
    }

    fn io(path: &Path, source: io::Error) -> Self {
        Self {
            path: path.to_owned(),
            why: Why::Io(source),
        }
    }

    /// The class of the failure; every one is [`Class::StateUnusable`].
    #[must_use]
    pub const fn class(&self) -> Class {
        Class::StateUnusable
    }

    /// The path that was refused; empty when no home directory exists.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl fmt::Display for PathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.why {
            Why::NoHome => write!(f, "cannot find the user's home directory"),
            Why::Unsafe(why) => write!(f, "refusing {}: {why}", self.path.display()),
            Why::Io(source) => write!(f, "{}: {source}", self.path.display()),
        }
    }
}

impl std::error::Error for PathsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.why {
            Why::Io(source) => Some(source),
            _ => None,
        }
    }
}

/// The gate's directories, resolved from the platform's bases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    state_base: PathBuf,
    config_base: PathBuf,
    run_base: PathBuf,
    state: PathBuf,
    run: PathBuf,
    config: PathBuf,
    run_in_runtime_dir: bool,
}

impl Dirs {
    /// Derives the directories from the two bases and the per-login runtime
    /// directory, when the platform has one.
    #[must_use]
    pub fn from_bases(state_base: &Path, config_base: &Path, runtime: Option<&Path>) -> Self {
        let state = state_base.join(GATE_DIR);
        let (run_base, run) = match runtime {
            Some(dir) => (dir.to_owned(), dir.join(GATE_DIR)),
            None => (state_base.to_owned(), state.join("run")),
        };
        Self {
            state_base: state_base.to_owned(),
            config_base: config_base.to_owned(),
            run_base,
            state,
            run,
            config: config_base.join("hex"),
            run_in_runtime_dir: runtime.is_some(),
        }
    }

    /// The user state directory the gate's and `hex`'s state live under.
    #[must_use]
    pub fn user_state(&self) -> &Path {
        &self.state_base
    }

    /// The gate's state directory (keys, trust, pairings, audit log, logs).
    #[must_use]
    pub fn state(&self) -> &Path {
        &self.state
    }

    /// The gate's run directory (lock, `gate.json`, control token, pairing files).
    #[must_use]
    pub fn run(&self) -> &Path {
        &self.run
    }

    /// The `hex` directory below the user config directory (pin, `gate.toml`).
    #[must_use]
    pub fn config(&self) -> &Path {
        &self.config
    }

    /// Checks every directory from each base down to the leaves and creates
    /// the missing ones with mode 0700.
    ///
    /// # Errors
    /// [`PathsError`] naming the first path that is a symlink, belongs to
    /// another user, can be written by its group or others, lies inside a git
    /// work tree, or cannot be created.
    pub fn prepare(&self) -> Result<(), PathsError> {
        self.prepare_with(refuse_work_tree)
    }

    /// [`Self::prepare`] with the work-tree check given, so a test does not
    /// depend on where the temporary directory lies.
    fn prepare_with(
        &self,
        work_tree: impl Fn(&Path) -> Result<(), PathsError>,
    ) -> Result<(), PathsError> {
        for base in [&self.state_base, &self.config_base, &self.run_base] {
            work_tree(base)?;
        }
        ensure_chain(&self.state_base, &[GATE_DIR])?;
        if self.run_in_runtime_dir {
            ensure_chain(&self.run_base, &[GATE_DIR])?;
        } else {
            ensure_chain(&self.state_base, &[GATE_DIR, "run"])?;
        }
        ensure_chain(&self.config_base, &["hex"])
    }
}

static DIRS: OnceLock<Dirs> = OnceLock::new();

/// The gate's directories, resolved once per process from the platform's
/// known folders (`$XDG_STATE_HOME`, `$XDG_CONFIG_HOME` and `$XDG_RUNTIME_DIR`
/// on Linux).
///
/// # Errors
/// [`PathsError`] when the platform names no home directory.
pub fn dirs() -> Result<&'static Dirs, PathsError> {
    if let Some(dirs) = DIRS.get() {
        return Ok(dirs);
    }
    let resolved =
        dirs_from(Platform::current(), |name| std::env::var_os(name)).ok_or(PathsError {
            path: PathBuf::new(),
            why: Why::NoHome,
        })?;
    Ok(DIRS.get_or_init(|| resolved))
}

/// [`dirs`] from an environment lookup: the state base is the user state
/// directory, the config base is `$XDG_CONFIG_HOME` or `~/.config` on Unix,
/// `~/Library/Application Support` on macOS and `%APPDATA%` on Windows, and
/// only Unix has a runtime directory (`$XDG_RUNTIME_DIR`). `None` when a base
/// cannot be found.
fn dirs_from(platform: Platform, get: impl Fn(&str) -> Option<OsString>) -> Option<Dirs> {
    let var = |name: &str| {
        get(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let state = user_state_dir_from(platform, &get)?;
    let config = match platform {
        Platform::Unix => var("XDG_CONFIG_HOME")
            .filter(|dir| dir.is_absolute())
            .or_else(|| var("HOME").map(|home| home.join(".config"))),
        Platform::Macos => var("HOME").map(|home| home.join("Library").join("Application Support")),
        Platform::Windows => var("APPDATA"),
    }?;
    let runtime = match platform {
        Platform::Unix => var("XDG_RUNTIME_DIR").filter(|dir| dir.is_absolute()),
        Platform::Macos | Platform::Windows => None,
    };
    Some(Dirs::from_bases(&state, &config, runtime.as_deref()))
}

/// Refuses `base` when it or an ancestor holds a `.git` entry.
fn refuse_work_tree(base: &Path) -> Result<(), PathsError> {
    if base
        .ancestors()
        .any(|dir| fs::symlink_metadata(dir.join(".git")).is_ok())
    {
        return Err(PathsError::refused(base, "inside a git work tree"));
    }
    Ok(())
}

/// Checks `base`, then each of `parts` below it, creating what is missing.
fn ensure_chain(base: &Path, parts: &[&str]) -> Result<(), PathsError> {
    let mut path = base.to_owned();
    ensure_dir(&path)?;
    for part in parts {
        path.push(part);
        ensure_dir(&path)?;
    }
    Ok(())
}

fn ensure_dir(path: &Path) -> Result<(), PathsError> {
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match imp::create_dir(path) {
                Ok(()) => {}
                // A racing process made it first; the check below judges what is there.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(PathsError::io(path, error)),
            }
        }
        Err(error) => return Err(PathsError::io(path, error)),
    }
    let meta = fs::symlink_metadata(path).map_err(|error| PathsError::io(path, error))?;
    match imp::judge_dir(&meta) {
        Some(why) => Err(PathsError::refused(path, why)),
        None => Ok(()),
    }
}

/// Reads `path` after checking it is a regular file the effective user owns
/// that no one else can write, opened without following a symlink.
///
/// # Errors
/// [`PathsError`] for a symlink, another type of file, a foreign owner or a
/// file others can write, or an operating-system failure (a missing file
/// included, as [`io::ErrorKind::NotFound`] in the source).
pub fn read_private(path: &Path, limit: usize) -> Result<Vec<u8>, PathsError> {
    let mut file = imp::open_read(path)?;
    let meta = file
        .metadata()
        .map_err(|error| PathsError::io(path, error))?;
    if let Some(why) = imp::judge_file(&meta) {
        return Err(PathsError::refused(path, why));
    }
    let mut bytes = Vec::new();
    let cap = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    Read::take(&mut file, cap)
        .read_to_end(&mut bytes)
        .map_err(|error| PathsError::io(path, error))?;
    if bytes.len() > limit {
        return Err(PathsError::refused(path, "larger than its limit"));
    }
    Ok(bytes)
}

/// Writes `bytes` as `path` with mode 0600: a new temporary file in the same
/// directory is created with that mode (`create_new`), written, synced,
/// checked and renamed over `path`, and the directory is synced.
///
/// # Errors
/// [`PathsError`] for an operating-system failure, or when the file system
/// does not keep the mode (the temporary file is removed).
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), PathsError> {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .map_or_else(|| "state".into(), |name| name.to_string_lossy());
    let temp = parent.join(format!(".{name}.{}.tmp", crate::ulid::next()));
    let staged = stage(&temp, bytes);
    let renamed =
        staged.and_then(|()| fs::rename(&temp, path).map_err(|e| PathsError::io(path, e)));
    if renamed.is_err() {
        // The temp file holds the bytes the caller wanted private; it must not outlive the failure.
        let _ = fs::remove_file(&temp);
    }
    renamed?;
    imp::sync_dir(parent).map_err(|error| PathsError::io(parent, error))
}

fn stage(temp: &Path, bytes: &[u8]) -> Result<(), PathsError> {
    let mut file = imp::create_new(temp).map_err(|error| PathsError::io(temp, error))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| PathsError::io(temp, error))?;
    let meta = file
        .metadata()
        .map_err(|error| PathsError::io(temp, error))?;
    match imp::judge_mode(&meta) {
        Some(why) => Err(PathsError::refused(temp, why)),
        None => Ok(()),
    }
}

/// Opens `path` for appending, creating it with mode 0600 and refusing a
/// symlink, a foreign owner or a file others can write.
///
/// # Errors
/// [`PathsError`] as for [`read_private`], or when the mode is not kept.
pub fn open_append(path: &Path) -> Result<File, PathsError> {
    let file = imp::open_append(path).map_err(|error| imp::open_error(path, error))?;
    let meta = file
        .metadata()
        .map_err(|error| PathsError::io(path, error))?;
    match imp::judge_file(&meta).or_else(|| imp::judge_mode(&meta)) {
        Some(why) => Err(PathsError::refused(path, why)),
        None => Ok(file),
    }
}

#[cfg(unix)]
mod imp {
    use std::fs::{DirBuilder, File, Metadata, OpenOptions};
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
    use std::path::Path;

    use rustix::fs::{Mode, OFlags};
    use rustix::io::Errno;

    use super::{DIR_MODE, FILE_MODE, PathsError};

    /// Group- and world-write bits.
    const OTHERS_WRITE: u32 = 0o022;

    /// What the directory and file checks read from a stat.
    #[derive(Debug, Clone, Copy)]
    pub(super) struct Facts {
        pub(super) symlink: bool,
        pub(super) dir: bool,
        pub(super) file: bool,
        pub(super) uid: u32,
        pub(super) mode: u32,
    }

    impl Facts {
        fn of(meta: &Metadata) -> Self {
            Self {
                symlink: meta.file_type().is_symlink(),
                dir: meta.is_dir(),
                file: meta.is_file(),
                uid: meta.uid(),
                mode: meta.mode(),
            }
        }
    }

    pub(super) fn judge_dir(meta: &Metadata) -> Option<&'static str> {
        judge_dir_facts(Facts::of(meta), rustix::process::geteuid().as_raw())
    }

    pub(super) fn judge_dir_facts(facts: Facts, euid: u32) -> Option<&'static str> {
        if facts.symlink {
            Some("a symlink")
        } else if !facts.dir {
            Some("not a directory")
        } else {
            owner_and_writers(facts, euid)
        }
    }

    pub(super) fn judge_file(meta: &Metadata) -> Option<&'static str> {
        judge_file_facts(Facts::of(meta), rustix::process::geteuid().as_raw())
    }

    pub(super) fn judge_file_facts(facts: Facts, euid: u32) -> Option<&'static str> {
        if facts.symlink {
            Some("a symlink")
        } else if !facts.file {
            Some("not a regular file")
        } else {
            owner_and_writers(facts, euid)
        }
    }

    fn owner_and_writers(facts: Facts, euid: u32) -> Option<&'static str> {
        if facts.uid != euid {
            Some("owned by another user")
        } else if facts.mode & OTHERS_WRITE != 0 {
            Some("writable by its group or others")
        } else {
            None
        }
    }

    /// The mode a finished file must carry: exactly 0600 (a file system that
    /// ignores modes reports something else).
    pub(super) fn judge_mode(meta: &Metadata) -> Option<&'static str> {
        mode_kept(meta.mode())
    }

    pub(super) fn mode_kept(mode: u32) -> Option<&'static str> {
        (mode & 0o777 != FILE_MODE).then_some("the file system does not keep file modes")
    }

    pub(super) fn create_dir(path: &Path) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(DIR_MODE)
            .create(path)
    }

    pub(super) fn create_new(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(FILE_MODE)
            .custom_flags(nofollow())
            .open(path)
    }

    pub(super) fn open_append(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .append(true)
            .create(true)
            .mode(FILE_MODE)
            .custom_flags(nofollow())
            .open(path)
    }

    pub(super) fn open_read(path: &Path) -> Result<File, PathsError> {
        // NONBLOCK: opening a FIFO named like a state file must not hang; the
        // regular-file check then refuses it.
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        rustix::fs::open(path, flags, Mode::empty())
            .map(File::from)
            .map_err(|errno| open_error(path, errno.into()))
    }

    /// `O_NOFOLLOW` as the raw flag `std` takes.
    fn nofollow() -> i32 {
        OFlags::NOFOLLOW.bits().cast_signed()
    }

    /// An open failure, naming a symlink when `O_NOFOLLOW` refused one.
    pub(super) fn open_error(path: &Path, error: io::Error) -> PathsError {
        if error.raw_os_error() == Some(Errno::LOOP.raw_os_error()) {
            PathsError::refused(path, "a symlink")
        } else {
            PathsError::io(path, error)
        }
    }

    pub(super) fn sync_dir(dir: &Path) -> io::Result<()> {
        File::open(dir)?.sync_all()
    }
}

#[cfg(not(unix))]
mod imp {
    use std::fs::{File, Metadata, OpenOptions};
    use std::io;
    use std::path::Path;

    use super::PathsError;

    // Owner and ACL stay unverified here: only a symlink is refused.
    pub(super) fn judge_dir(meta: &Metadata) -> Option<&'static str> {
        if meta.file_type().is_symlink() {
            Some("a symlink")
        } else if !meta.is_dir() {
            Some("not a directory")
        } else {
            None
        }
    }

    pub(super) fn judge_file(meta: &Metadata) -> Option<&'static str> {
        if meta.file_type().is_symlink() {
            Some("a symlink")
        } else if !meta.is_file() {
            Some("not a regular file")
        } else {
            None
        }
    }

    pub(super) fn judge_mode(_meta: &Metadata) -> Option<&'static str> {
        None
    }

    pub(super) fn create_dir(path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }

    pub(super) fn create_new(path: &Path) -> io::Result<File> {
        OpenOptions::new().write(true).create_new(true).open(path)
    }

    pub(super) fn open_append(path: &Path) -> io::Result<File> {
        refuse_symlink(path)?;
        // Append-only access has no read right, and `LockFileEx` (`File::try_lock`) answers it with access denied.
        OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(path)
    }

    pub(super) fn open_read(path: &Path) -> Result<File, PathsError> {
        refuse_symlink(path).map_err(|error| open_error(path, error))?;
        File::open(path).map_err(|error| PathsError::io(path, error))
    }

    fn refuse_symlink(path: &Path) -> io::Result<()> {
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => Err(io::ErrorKind::InvalidInput.into()),
            _ => Ok(()),
        }
    }

    pub(super) fn open_error(path: &Path, error: io::Error) -> PathsError {
        if error.kind() == io::ErrorKind::InvalidInput {
            PathsError::refused(path, "a symlink")
        } else {
            PathsError::io(path, error)
        }
    }

    // A directory cannot be opened for a sync here; the rename is as durable as the platform makes it.
    pub(super) fn sync_dir(_dir: &Path) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tempdir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    /// `prepare` without the work-tree check: the temporary directory may lie in one.
    fn prepare(dirs: &Dirs) -> Result<(), PathsError> {
        dirs.prepare_with(|_| Ok(()))
    }

    #[test]
    fn directories_derive_from_the_bases() {
        let state = Path::new("/s");
        let config = Path::new("/c");
        let plain = Dirs::from_bases(state, config, None);
        assert_eq!(plain.state(), Path::new("/s/hex-gate"));
        assert_eq!(plain.run(), Path::new("/s/hex-gate/run"));
        assert_eq!(plain.config(), Path::new("/c/hex"));
        assert_eq!(plain.user_state(), state);
        let runtime = Dirs::from_bases(state, config, Some(Path::new("/r")));
        assert_eq!(runtime.run(), Path::new("/r/hex-gate"));
        assert_eq!(runtime.state(), Path::new("/s/hex-gate"));
    }

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(*value))
        }
    }

    /// `path` made absolute on this host: a drive-less `/x` is relative on Windows.
    fn abs(path: &str) -> String {
        if cfg!(windows) {
            format!("C:{path}")
        } else {
            path.to_owned()
        }
    }

    #[test]
    fn unix_bases_follow_the_xdg_variables_then_the_home_directory() {
        let (home, xs, xc, xr) = (abs("/home/u"), abs("/xs"), abs("/xc"), abs("/run/user/1"));
        let all = [
            ("HOME", home.as_str()),
            ("XDG_STATE_HOME", xs.as_str()),
            ("XDG_CONFIG_HOME", xc.as_str()),
            ("XDG_RUNTIME_DIR", xr.as_str()),
        ];
        let set = dirs_from(Platform::Unix, env(&all)).expect("bases");
        assert_eq!(set.user_state(), Path::new(&xs));
        assert_eq!(set.config(), Path::new(&xc).join("hex"));
        assert_eq!(set.run(), Path::new(&xr).join("hex-gate"));

        let only_home = dirs_from(Platform::Unix, env(&[("HOME", home.as_str())])).expect("bases");
        let home_dir = Path::new(&home);
        assert_eq!(only_home.user_state(), home_dir.join(".local/state"));
        assert_eq!(only_home.config(), home_dir.join(".config/hex"));
        assert_eq!(only_home.run(), home_dir.join(".local/state/hex-gate/run"));

        // A relative or empty variable is ignored.
        let ignored = [
            ("HOME", home.as_str()),
            ("XDG_STATE_HOME", "rel"),
            ("XDG_CONFIG_HOME", ""),
            ("XDG_RUNTIME_DIR", "rel"),
        ];
        assert_eq!(dirs_from(Platform::Unix, env(&ignored)), Some(only_home));
    }

    #[test]
    fn macos_bases_live_in_application_support_with_no_runtime_dir() {
        let vars = [("HOME", "/Users/u"), ("XDG_RUNTIME_DIR", "/run/user/1")];
        let set = dirs_from(Platform::Macos, env(&vars)).expect("bases");
        let support = Path::new("/Users/u/Library/Application Support");
        assert_eq!(set.user_state(), support);
        assert_eq!(set.config(), support.join("hex"));
        assert_eq!(set.run(), support.join("hex-gate").join("run"));
    }

    #[test]
    fn windows_bases_come_from_localappdata_and_appdata() {
        let vars = [
            ("LOCALAPPDATA", r"C:\Users\u\AppData\Local"),
            ("APPDATA", r"C:\Users\u\AppData\Roaming"),
            ("HOME", "/ignored"),
        ];
        let set = dirs_from(Platform::Windows, env(&vars)).expect("bases");
        assert_eq!(set.user_state(), Path::new(r"C:\Users\u\AppData\Local"));
        assert_eq!(
            set.config(),
            Path::new(r"C:\Users\u\AppData\Roaming").join("hex")
        );
        assert!(set.run().starts_with(set.state()));
    }

    #[test]
    fn a_missing_base_leaves_no_directories() {
        assert_eq!(dirs_from(Platform::Unix, env(&[])), None);
        assert_eq!(dirs_from(Platform::Macos, env(&[("HOME", "")])), None);
        let no_config = [("LOCALAPPDATA", r"C:\L")];
        assert_eq!(dirs_from(Platform::Windows, env(&no_config)), None);
    }

    #[test]
    fn every_error_is_state_unusable_and_names_its_path() {
        let error = PathsError::refused(Path::new("/x/y"), "a symlink");
        assert_eq!(error.class(), Class::StateUnusable);
        assert_eq!(error.class().slug(), "state_unusable");
        assert_eq!(error.path(), Path::new("/x/y"));
        assert_eq!(error.to_string(), "refusing /x/y: a symlink");
    }

    #[test]
    fn a_base_below_a_git_entry_is_refused() {
        let dir = tempdir();
        let repo = dir.path().join("repo");
        fs::create_dir_all(repo.join(".git")).expect("git dir");
        let inside = repo.join("state");
        let refused = refuse_work_tree(&inside).expect_err("inside a work tree");
        assert_eq!(refused.path(), inside);
        // A worktree's `.git` is a file.
        let linked = dir.path().join("linked");
        fs::create_dir(&linked).expect("dir");
        fs::write(linked.join(".git"), b"gitdir: x").expect("file");
        assert!(refuse_work_tree(&linked).is_err());
    }

    #[test]
    fn prepare_creates_the_leaves_and_runs_again() {
        let dir = tempdir();
        let dirs = Dirs::from_bases(&dir.path().join("state"), &dir.path().join("config"), None);
        prepare(&dirs).expect("first");
        prepare(&dirs).expect("second");
        for leaf in [dirs.state(), dirs.run(), dirs.config()] {
            assert!(leaf.is_dir(), "{}", leaf.display());
        }
    }

    #[test]
    fn a_file_in_the_way_of_a_directory_is_refused() {
        let dir = tempdir();
        let state = dir.path().join("state");
        fs::write(&state, b"x").expect("file");
        let dirs = Dirs::from_bases(&state, &dir.path().join("config"), None);
        let refused = prepare(&dirs).expect_err("not a directory");
        assert_eq!(refused.path(), state);
    }

    #[test]
    fn a_private_write_replaces_and_leaves_no_temporary_file() {
        let dir = tempdir();
        let target = dir.path().join("trust.json");
        write_private(&target, b"one").expect("first");
        write_private(&target, b"two").expect("second");
        assert_eq!(read_private(&target, 16).expect("read"), b"two");
        let names: Vec<_> = fs::read_dir(dir.path())
            .expect("list")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(names, ["trust.json"]);
    }

    #[test]
    fn a_read_over_the_limit_is_refused() {
        let dir = tempdir();
        let target = dir.path().join("f");
        write_private(&target, b"123456").expect("write");
        assert!(read_private(&target, 5).is_err());
        assert_eq!(read_private(&target, 6).expect("fits"), b"123456");
    }

    #[test]
    fn a_missing_file_is_an_io_error_naming_it() {
        let dir = tempdir();
        let target = dir.path().join("gone");
        let error = read_private(&target, 8).expect_err("missing");
        assert_eq!(error.path(), target);
        let source = std::error::Error::source(&error).and_then(|e| e.downcast_ref::<io::Error>());
        assert_eq!(source.map(io::Error::kind), Some(io::ErrorKind::NotFound));
    }

    #[cfg(unix)]
    mod unix {
        use std::os::unix::fs::{PermissionsExt, symlink};

        use super::*;
        use crate::paths::imp::{Facts, judge_dir_facts, judge_file_facts, mode_kept};

        fn mode(path: &Path) -> u32 {
            fs::metadata(path).expect("stat").permissions().mode() & 0o777
        }

        fn facts(uid: u32, mode: u32) -> Facts {
            Facts {
                symlink: false,
                dir: true,
                file: true,
                uid,
                mode,
            }
        }

        #[test]
        fn foreign_owner_symlink_or_repo_base_refused() {
            // A foreign owner needs chown, which only root may do: the judgement is a pure function of the stat.
            assert_eq!(
                judge_dir_facts(facts(1001, 0o040_700), 1000),
                Some("owned by another user")
            );
            assert_eq!(
                judge_file_facts(facts(1001, 0o100_600), 1000),
                Some("owned by another user")
            );
            assert_eq!(judge_dir_facts(facts(1000, 0o040_700), 1000), None);

            let dir = tempdir();
            let real = dir.path().join("real");
            fs::create_dir(&real).expect("dir");
            fs::set_permissions(&real, fs::Permissions::from_mode(0o700)).expect("chmod");
            let link = dir.path().join("link");
            symlink(&real, &link).expect("symlink");
            let dirs = Dirs::from_bases(&link, &dir.path().join("config"), None);
            let refused = prepare(&dirs).expect_err("a symlinked base");
            assert_eq!(refused.path(), link);
            assert!(refused.to_string().contains("a symlink"), "{refused}");
            assert!(
                !real.join("hex-gate").exists(),
                "nothing written through the link"
            );

            let repo = dir.path().join("repo");
            fs::create_dir_all(repo.join(".git")).expect("git dir");
            let dirs = Dirs::from_bases(&repo.join("state"), &dir.path().join("config"), None);
            let refused = dirs.prepare().expect_err("a base inside a work tree");
            assert!(refused.to_string().contains("git work tree"), "{refused}");
            assert!(
                !repo.join("state").exists(),
                "nothing created inside the repository"
            );
        }

        #[test]
        fn a_directory_others_can_write_is_refused() {
            let dir = tempdir();
            let state = dir.path().join("state");
            fs::create_dir(&state).expect("dir");
            fs::set_permissions(&state, fs::Permissions::from_mode(0o770)).expect("chmod");
            let dirs = Dirs::from_bases(&state, &dir.path().join("config"), None);
            let refused = prepare(&dirs).expect_err("group-writable");
            assert_eq!(refused.path(), state);
            assert!(refused.to_string().contains("writable"), "{refused}");
        }

        #[test]
        fn created_directories_are_0700_and_files_0600() {
            let dir = tempdir();
            let dirs =
                Dirs::from_bases(&dir.path().join("state"), &dir.path().join("config"), None);
            prepare(&dirs).expect("prepare");
            assert_eq!(mode(dirs.state()), 0o700);
            assert_eq!(mode(dirs.run()), 0o700);
            assert_eq!(mode(dirs.config()), 0o700);
            let file = dirs.state().join("pairings.json");
            write_private(&file, b"{}").expect("write");
            assert_eq!(mode(&file), 0o600);
        }

        #[test]
        fn a_mode_the_file_system_did_not_keep_is_refused() {
            assert_eq!(mode_kept(0o100_600), None);
            assert!(mode_kept(0o100_644).is_some());
            assert!(mode_kept(0o100_666).is_some());
        }

        #[test]
        fn a_symlinked_file_and_a_loose_file_are_refused_on_read() {
            let dir = tempdir();
            let target = dir.path().join("target");
            fs::write(&target, b"x").expect("write");
            fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).expect("chmod");
            let link = dir.path().join("link");
            symlink(&target, &link).expect("symlink");
            let refused = read_private(&link, 8).expect_err("symlink");
            assert!(refused.to_string().contains("a symlink"), "{refused}");

            fs::set_permissions(&target, fs::Permissions::from_mode(0o666)).expect("chmod");
            let refused = read_private(&target, 8).expect_err("loose mode");
            assert!(refused.to_string().contains("writable"), "{refused}");
        }

        #[test]
        fn append_creates_0600_and_refuses_a_symlink() {
            let dir = tempdir();
            let log = dir.path().join("audit.jsonl");
            let mut file = open_append(&log).expect("create");
            file.write_all(b"a\n").expect("write");
            drop(file);
            open_append(&log)
                .expect("reopen")
                .write_all(b"b\n")
                .expect("write");
            assert_eq!(mode(&log), 0o600);
            assert_eq!(fs::read(&log).expect("read"), b"a\nb\n");
            let link = dir.path().join("link");
            symlink(&log, &link).expect("symlink");
            assert!(open_append(&link).is_err());
        }
    }
}
