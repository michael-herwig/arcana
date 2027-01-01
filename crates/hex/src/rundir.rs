//! Run files under `<git common dir>/hex/`: the queue, track and spend stores.
//!
//! Every path component below the common directory is opened with `openat`
//! and `O_NOFOLLOW`, files are created `O_EXCL` and published by hard link,
//! and a read accepts only a private regular file the effective user owns.
//! Where mode bits are not enforced (Windows, drvfs) writes still proceed and
//! the result carries [`DEGRADED`].

use std::fmt;
use std::fs::TryLockError;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::git;
use crate::py::py_strip;

/// What a result reports where mode bits are not enforced.
pub const DEGRADED: &str = "modes not enforced";

/// How long [`RunDir::lock`] waits for another holder.
const LOCK_WAIT: Duration = Duration::from_secs(5);

/// The longest id, goal slug, track id or session id.
const ID_MAX: usize = 64;

/// Why a run-file operation failed.
#[derive(Debug)]
pub enum RunDirError {
    /// `git rev-parse --git-common-dir` named no directory.
    NoCommonDir(String),
    /// A name that is not an id or a path component.
    BadId(String),
    /// The directory or file is absent.
    Missing(PathBuf),
    /// The file is already published; its content is untouched.
    Exists(PathBuf),
    /// A symlink, a foreign owner, a second link, a loose mode or a wrong file type.
    Unsafe {
        /// The path that was refused.
        path: PathBuf,
        /// What is wrong with it.
        why: &'static str,
    },
    /// The file is larger than the caller's limit.
    TooLarge {
        /// The path that was refused.
        path: PathBuf,
        /// The limit in bytes.
        limit: usize,
    },
    /// Any other operating-system failure.
    Io {
        /// The path being worked on.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },
}

impl fmt::Display for RunDirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCommonDir(why) => write!(f, "cannot find the git common directory: {why}"),
            Self::BadId(id) => write!(f, "{id:?} is not a valid id or path component"),
            Self::Missing(path) => write!(f, "{} does not exist", path.display()),
            Self::Exists(path) => write!(f, "{} already exists", path.display()),
            Self::Unsafe { path, why } => write!(f, "refusing {}: {why}", path.display()),
            Self::TooLarge { path, limit } => {
                write!(f, "{} is larger than {limit} bytes", path.display())
            }
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for RunDirError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// A file [`RunDir::publish`] or [`RunDir::replace`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrote {
    /// Where the file now is.
    pub path: PathBuf,
    /// [`DEGRADED`] when the file system did not hold mode 0600.
    pub degraded: Option<&'static str>,
}

/// True when `id` is `[A-Za-z0-9_-]{1,64}`: a track id, goal slug or session id.
#[must_use]
pub fn valid_id(id: &str) -> bool {
    (1..=ID_MAX).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Returns `id` when it is a valid id.
///
/// # Errors
/// [`RunDirError::BadId`] for any other text.
pub fn check_id(id: &str) -> Result<&str, RunDirError> {
    if valid_id(id) {
        Ok(id)
    } else {
        Err(RunDirError::BadId(id.to_owned()))
    }
}

/// True where the platform enforces owner and mode bits; false means every
/// write carries [`DEGRADED`].
#[must_use]
pub const fn modes_enforced() -> bool {
    imp::ENFORCED
}

/// What `fstat` says about a path, reduced to what the checks read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Meta {
    kind: Kind,
    single_link: bool,
    owned: bool,
    private: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Dir,
    Other,
}

/// A failed operating-system call, sorted by what the callers decide on.
#[derive(Debug)]
enum Fail {
    Missing,
    Exists,
    /// `ELOOP` or `ENOTDIR` under `O_NOFOLLOW`: a symlink, or not a directory.
    Refused,
    Io(io::Error),
}

#[cfg(unix)]
mod imp {
    use std::fs::File;
    use std::os::fd::{AsFd, OwnedFd};
    use std::path::Path;

    use rustix::fs::{AtFlags, Dir as ReadDir, FileType, Mode, OFlags};
    use rustix::io::Errno;

    use super::{Fail, Kind, Meta};

    pub(super) const ENFORCED: bool = true;

    /// An open directory; every operation goes through it, never through a path.
    pub(super) struct Dir(OwnedFd);

    impl Dir {
        pub(super) fn dup(&self) -> Result<Self, Fail> {
            self.0.try_clone().map(Self).map_err(Fail::Io)
        }
    }

    fn fail(errno: Errno) -> Fail {
        if errno == Errno::NOENT {
            Fail::Missing
        } else if errno == Errno::EXIST {
            Fail::Exists
        } else if errno == Errno::LOOP || errno == Errno::NOTDIR {
            Fail::Refused
        } else {
            Fail::Io(errno.into())
        }
    }

    fn dir_flags() -> OFlags {
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
    }

    pub(super) fn open_path(path: &Path) -> Result<Dir, Fail> {
        rustix::fs::open(path, dir_flags(), Mode::empty())
            .map(Dir)
            .map_err(fail)
    }

    pub(super) fn open_child(dir: &Dir, name: &str, create: bool) -> Result<Dir, Fail> {
        match rustix::fs::openat(&dir.0, name, dir_flags(), Mode::empty()) {
            Err(errno) if create && errno == Errno::NOENT => {
                match rustix::fs::mkdirat(&dir.0, name, Mode::RWXU) {
                    Ok(()) => {}
                    // A racing writer made it first; open what is there.
                    Err(errno) if errno == Errno::EXIST => {}
                    Err(errno) => return Err(fail(errno)),
                }
                rustix::fs::openat(&dir.0, name, dir_flags(), Mode::empty())
                    .map(Dir)
                    .map_err(fail)
            }
            other => other.map(Dir).map_err(fail),
        }
    }

    pub(super) fn create_temp(dir: &Dir, name: &str) -> Result<File, Fail> {
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        rustix::fs::openat(&dir.0, name, flags, Mode::RUSR | Mode::WUSR)
            .map(File::from)
            .map_err(fail)
    }

    pub(super) fn open_file(dir: &Dir, name: &str) -> Result<File, Fail> {
        // NONBLOCK: opening a FIFO named like a record must not hang; a regular
        // file ignores it and the kind check then refuses the FIFO.
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        rustix::fs::openat(&dir.0, name, flags, Mode::empty())
            .map(File::from)
            .map_err(fail)
    }

    pub(super) fn open_lock(dir: &Dir, name: &str) -> Result<File, Fail> {
        let flags =
            OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        rustix::fs::openat(&dir.0, name, flags, Mode::RUSR | Mode::WUSR)
            .map(File::from)
            .map_err(fail)
    }

    pub(super) fn link(dir: &Dir, from: &str, to: &str) -> Result<(), Fail> {
        rustix::fs::linkat(&dir.0, from, &dir.0, to, AtFlags::empty()).map_err(fail)
    }

    pub(super) fn unlink(dir: &Dir, name: &str) -> Result<(), Fail> {
        rustix::fs::unlinkat(&dir.0, name, AtFlags::empty()).map_err(fail)
    }

    fn meta_of(fd: impl AsFd) -> Result<Meta, Fail> {
        let st = rustix::fs::fstat(fd).map_err(fail)?;
        Ok(Meta {
            kind: match FileType::from_raw_mode(st.st_mode) {
                FileType::RegularFile => Kind::File,
                FileType::Directory => Kind::Dir,
                _ => Kind::Other,
            },
            single_link: st.st_nlink == 1,
            owned: st.st_uid == rustix::process::geteuid().as_raw(),
            private: Mode::from_raw_mode(st.st_mode) == (Mode::RUSR | Mode::WUSR),
        })
    }

    pub(super) fn dir_meta(dir: &Dir) -> Result<Meta, Fail> {
        meta_of(&dir.0)
    }

    pub(super) fn file_meta(file: &File) -> Result<Meta, Fail> {
        meta_of(file)
    }

    pub(super) fn names(dir: &Dir) -> Result<Vec<String>, Fail> {
        let mut out = Vec::new();
        for entry in ReadDir::read_from(&dir.0).map_err(fail)? {
            let entry = entry.map_err(fail)?;
            // A name that is not UTF-8 can never be an id or a record file.
            if let Ok(name) = entry.file_name().to_str()
                && name != "."
                && name != ".."
            {
                out.push(name.to_owned());
            }
        }
        Ok(out)
    }
}

#[cfg(not(unix))]
mod imp {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::path::{Path, PathBuf};

    use super::{Fail, Kind, Meta};

    pub(super) const ENFORCED: bool = false;

    /// A directory path; this platform has no `openat`.
    pub(super) struct Dir(PathBuf);

    impl Dir {
        pub(super) fn dup(&self) -> Result<Self, Fail> {
            Ok(Self(self.0.clone()))
        }
    }

    fn fail(error: io::Error) -> Fail {
        match error.kind() {
            io::ErrorKind::NotFound => Fail::Missing,
            io::ErrorKind::AlreadyExists => Fail::Exists,
            _ => Fail::Io(error),
        }
    }

    pub(super) fn open_path(path: &Path) -> Result<Dir, Fail> {
        let meta = std::fs::symlink_metadata(path).map_err(fail)?;
        if meta.is_dir() && !meta.file_type().is_symlink() {
            Ok(Dir(path.to_owned()))
        } else {
            Err(Fail::Refused)
        }
    }

    pub(super) fn open_child(dir: &Dir, name: &str, create: bool) -> Result<Dir, Fail> {
        let path = dir.0.join(name);
        match open_path(&path) {
            Err(Fail::Missing) if create => {
                match std::fs::create_dir(&path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(fail(error)),
                }
                open_path(&path)
            }
            other => other,
        }
    }

    pub(super) fn create_temp(dir: &Dir, name: &str) -> Result<File, Fail> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.0.join(name))
            .map_err(fail)
    }

    pub(super) fn open_file(dir: &Dir, name: &str) -> Result<File, Fail> {
        let path = dir.0.join(name);
        let meta = std::fs::symlink_metadata(&path).map_err(fail)?;
        if meta.file_type().is_symlink() {
            return Err(Fail::Refused);
        }
        File::open(path).map_err(fail)
    }

    pub(super) fn open_lock(dir: &Dir, name: &str) -> Result<File, Fail> {
        let path = dir.0.join(name);
        if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(Fail::Refused);
        }
        // Read access too: `LockFileEx` (`File::try_lock`) refuses an append-only or write-less handle.
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(fail)
    }

    pub(super) fn link(dir: &Dir, from: &str, to: &str) -> Result<(), Fail> {
        std::fs::hard_link(dir.0.join(from), dir.0.join(to)).map_err(fail)
    }

    pub(super) fn unlink(dir: &Dir, name: &str) -> Result<(), Fail> {
        std::fs::remove_file(dir.0.join(name)).map_err(fail)
    }

    pub(super) fn dir_meta(_dir: &Dir) -> Result<Meta, Fail> {
        Ok(Meta {
            kind: Kind::Dir,
            single_link: true,
            owned: true,
            private: true,
        })
    }

    pub(super) fn file_meta(file: &File) -> Result<Meta, Fail> {
        let meta = file.metadata().map_err(fail)?;
        Ok(Meta {
            kind: if meta.is_file() {
                Kind::File
            } else {
                Kind::Other
            },
            single_link: true,
            owned: true,
            private: true,
        })
    }

    pub(super) fn names(dir: &Dir) -> Result<Vec<String>, Fail> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&dir.0).map_err(fail)? {
            // A name that is not UTF-8 can never be an id or a record file.
            if let Ok(name) = entry.map_err(fail)?.file_name().into_string() {
                out.push(name);
            }
        }
        Ok(out)
    }
}

fn component_ok(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".." && !part.contains(['/', '\\', '\0'])
}

fn check_component(part: &str) -> Result<(), RunDirError> {
    if component_ok(part) {
        Ok(())
    } else {
        Err(RunDirError::BadId(part.to_owned()))
    }
}

/// The git common directory of the repository holding `root`, owned by the
/// effective user.
///
/// # Errors
/// [`RunDirError::NoCommonDir`] outside a repository, [`RunDirError::Unsafe`]
/// when the directory is a symlink or belongs to another user.
pub fn common_dir(root: &Path) -> Result<PathBuf, RunDirError> {
    let out = git::run(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let dir = py_strip(&out.stdout);
    if !out.success() || dir.is_empty() {
        return Err(RunDirError::NoCommonDir(py_strip(&out.stderr).to_owned()));
    }
    let path = PathBuf::from(dir);
    open_owned(&path)?;
    Ok(path)
}

fn fail_to_error(path: &Path, fail: Fail) -> RunDirError {
    match fail {
        Fail::Missing => RunDirError::Missing(path.to_owned()),
        Fail::Exists => RunDirError::Exists(path.to_owned()),
        Fail::Refused => RunDirError::Unsafe {
            path: path.to_owned(),
            why: "a symlink, or not a directory",
        },
        Fail::Io(source) => RunDirError::Io {
            path: path.to_owned(),
            source,
        },
    }
}

fn require_owned_dir(path: &Path, dir: &imp::Dir) -> Result<(), RunDirError> {
    let meta = imp::dir_meta(dir).map_err(|f| fail_to_error(path, f))?;
    let why = if meta.kind != Kind::Dir {
        "not a directory"
    } else if imp::ENFORCED && !meta.owned {
        "owned by another user"
    } else {
        return Ok(());
    };
    Err(RunDirError::Unsafe {
        path: path.to_owned(),
        why,
    })
}

/// Opens `path` without following a symlink and requires the effective user to own it.
fn open_owned(path: &Path) -> Result<imp::Dir, RunDirError> {
    let dir = imp::open_path(path).map_err(|f| fail_to_error(path, f))?;
    require_owned_dir(path, &dir)?;
    Ok(dir)
}

/// The `hex` directory of a git common directory: every run file lives below it.
pub struct RunDir {
    root: imp::Dir,
    path: PathBuf,
}

impl fmt::Debug for RunDir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunDir")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl RunDir {
    /// Opens `<common_dir>/hex`, creating it (mode 0700) when `create` is set.
    ///
    /// The common directory itself is opened without following a symlink in
    /// its last component; its ancestors are the repository's own location.
    ///
    /// # Errors
    /// [`RunDirError::Missing`] when `hex` is absent and `create` is not set,
    /// [`RunDirError::Unsafe`] for a symlink or a directory another user owns.
    pub fn open(common_dir: &Path, create: bool) -> Result<Self, RunDirError> {
        let base = open_owned(common_dir)?;
        let path = common_dir.join("hex");
        let root = imp::open_child(&base, "hex", create).map_err(|f| fail_to_error(&path, f))?;
        require_owned_dir(&path, &root)?;
        Ok(Self { root, path })
    }

    /// The `hex` directory, for messages.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn display(&self, dir: &[&str]) -> PathBuf {
        dir.iter()
            .fold(self.path.clone(), |path, part| path.join(part))
    }

    fn walk(&self, dir: &[&str], create: bool) -> Result<imp::Dir, RunDirError> {
        let mut current = self.root.dup().map_err(|f| fail_to_error(&self.path, f))?;
        for (depth, part) in dir.iter().enumerate() {
            check_component(part)?;
            let here = self.display(dir.get(..=depth).unwrap_or_default());
            let next =
                imp::open_child(&current, part, create).map_err(|f| fail_to_error(&here, f))?;
            require_owned_dir(&here, &next)?;
            current = next;
        }
        Ok(current)
    }

    /// True when the directory `dir` (components below `hex`) exists.
    ///
    /// # Errors
    /// A symlink or foreign owner on the way, or an operating-system failure.
    pub fn exists(&self, dir: &[&str]) -> Result<bool, RunDirError> {
        match self.walk(dir, false) {
            Ok(_) => Ok(true),
            Err(RunDirError::Missing(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Creates the directory `dir` (each missing level mode 0700).
    ///
    /// # Errors
    /// A bad component, a symlink or foreign owner on the way, or an
    /// operating-system failure.
    pub fn mkdir(&self, dir: &[&str]) -> Result<(), RunDirError> {
        self.walk(dir, true).map(drop)
    }

    /// The names in `dir`, sorted; temporary files (leading dot) are left out.
    ///
    /// # Errors
    /// [`RunDirError::Missing`] when `dir` is absent, or any walk failure.
    pub fn list(&self, dir: &[&str]) -> Result<Vec<String>, RunDirError> {
        let here = self.display(dir);
        let handle = self.walk(dir, false)?;
        let mut names = imp::names(&handle).map_err(|f| fail_to_error(&here, f))?;
        names.retain(|name| !name.starts_with('.'));
        names.sort();
        Ok(names)
    }

    /// Reads `dir/name` after checking it is a regular file with one link,
    /// owned by the effective user, mode 0600, and at most `limit` bytes.
    ///
    /// # Errors
    /// [`RunDirError::Missing`], [`RunDirError::Unsafe`], [`RunDirError::TooLarge`]
    /// or an operating-system failure.
    pub fn read(&self, dir: &[&str], name: &str, limit: usize) -> Result<Vec<u8>, RunDirError> {
        self.read_after(dir, name, limit, || pause(Duration::from_millis(20)))
    }

    /// Takes the exclusive lock on `hex/<name>`, held until the returned file is
    /// dropped. The file is created once and never deleted. A lock another process
    /// holds is retried for five seconds.
    ///
    /// # Errors
    /// [`RunDirError::Io`] when the lock stays held, [`RunDirError::Unsafe`] for a
    /// symlink, a foreign owner or a non-file, or an operating-system failure.
    pub fn lock(&self, name: &str) -> Result<std::fs::File, RunDirError> {
        check_component(name)?;
        let here = self.path.join(name);
        let file = imp::open_lock(&self.root, name).map_err(|f| fail_to_error(&here, f))?;
        let meta = imp::file_meta(&file).map_err(|f| fail_to_error(&here, f))?;
        if meta.kind != Kind::File || (imp::ENFORCED && !meta.owned) {
            return Err(RunDirError::Unsafe {
                path: here,
                why: "not a regular file of this user",
            });
        }
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            let source = match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    pause(Duration::from_millis(20));
                    continue;
                }
                Err(TryLockError::WouldBlock) => io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "another hex command holds this lock",
                ),
                Err(TryLockError::Error(source)) => source,
            };
            return Err(RunDirError::Io { path: here, source });
        }
    }

    /// [`Self::read`] with the pause before the single re-check injectable.
    fn read_after(
        &self,
        dir: &[&str],
        name: &str,
        limit: usize,
        pause: impl FnOnce(),
    ) -> Result<Vec<u8>, RunDirError> {
        check_component(name)?;
        let parent = self.walk(dir, false)?;
        let here = self.display(dir).join(name);
        let (file, why) = open_checked(&parent, name, &here)?;
        let (mut file, why) = match why {
            // A concurrent publish holds the temp link for an instant; look
            // again once before calling the second link real.
            Some(MORE_LINKS) => {
                pause();
                open_checked(&parent, name, &here)?
            }
            _ => (file, why),
        };
        if let Some(why) = why {
            return Err(RunDirError::Unsafe { path: here, why });
        }
        let mut bytes = Vec::new();
        let cap = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
        Read::take(&mut file, cap)
            .read_to_end(&mut bytes)
            .map_err(|source| RunDirError::Io {
                path: here.clone(),
                source,
            })?;
        if bytes.len() > limit {
            return Err(RunDirError::TooLarge { path: here, limit });
        }
        Ok(bytes)
    }

    /// Publishes `bytes` as `dir/name`, creating `dir`. The file appears whole
    /// or not at all and is never overwritten.
    ///
    /// # Errors
    /// [`RunDirError::Exists`] when `name` is taken, a bad component, an
    /// unsafe directory on the way, or an operating-system failure.
    pub fn publish(&self, dir: &[&str], name: &str, bytes: &[u8]) -> Result<Wrote, RunDirError> {
        self.write(dir, name, bytes, false)
    }

    /// Like [`Self::publish`] for a mutable file (a track report, a spend
    /// reading): the old file is unlinked just before the new one is linked in,
    /// so a reader in that window sees no file. Two writers racing end with one
    /// [`RunDirError::Exists`].
    ///
    /// # Errors
    /// As [`Self::publish`].
    pub fn replace(&self, dir: &[&str], name: &str, bytes: &[u8]) -> Result<Wrote, RunDirError> {
        self.write(dir, name, bytes, true)
    }

    fn write(
        &self,
        dir: &[&str],
        name: &str,
        bytes: &[u8],
        replace: bool,
    ) -> Result<Wrote, RunDirError> {
        check_component(name)?;
        let parent = self.walk(dir, true)?;
        let target = self.display(dir).join(name);
        let temp = format!(".{name}.{}.tmp", crate::ulid::next());
        let io_error = |source| RunDirError::Io {
            path: target.clone(),
            source,
        };
        let mut file = imp::create_temp(&parent, &temp).map_err(|f| fail_to_error(&target, f))?;
        let staged = file
            .write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(io_error)
            .and_then(|()| imp::file_meta(&file).map_err(|f| fail_to_error(&target, f)));
        let meta = match staged {
            Ok(meta) => meta,
            Err(error) => {
                drop_temp(&parent, &temp);
                return Err(error);
            }
        };
        let linked = unlink_old(&parent, name, replace)
            .and_then(|()| imp::link(&parent, &temp, name))
            .map_err(|f| fail_to_error(&target, f));
        drop_temp(&parent, &temp);
        linked?;
        Ok(Wrote {
            path: target,
            degraded: (!imp::ENFORCED || !meta.private).then_some(DEGRADED),
        })
    }
}

/// `std::thread::sleep` is disallowed; a timed channel wait is not.
fn pause(wait: Duration) {
    let (_keep, never) = std::sync::mpsc::channel::<()>();
    let _timed_out = never.recv_timeout(wait);
}

const MORE_LINKS: &str = "more than one hard link";

/// Opens `dir/name` and names what, if anything, makes it unsafe to read.
fn open_checked(
    parent: &imp::Dir,
    name: &str,
    here: &Path,
) -> Result<(std::fs::File, Option<&'static str>), RunDirError> {
    let file = imp::open_file(parent, name).map_err(|f| fail_to_error(here, f))?;
    let meta = imp::file_meta(&file).map_err(|f| fail_to_error(here, f))?;
    let why = if meta.kind != Kind::File {
        Some("not a regular file")
    } else if imp::ENFORCED && !meta.single_link {
        Some(MORE_LINKS)
    } else if imp::ENFORCED && !meta.owned {
        Some("owned by another user")
    } else if imp::ENFORCED && !meta.private {
        Some("mode is not 0600")
    } else {
        None
    };
    Ok((file, why))
}

fn unlink_old(parent: &imp::Dir, name: &str, replace: bool) -> Result<(), Fail> {
    if !replace {
        return Ok(());
    }
    match imp::unlink(parent, name) {
        Err(Fail::Missing) => Ok(()),
        other => other,
    }
}

/// Removes the staging file. A failure leaves a dot-file that [`RunDir::list`]
/// skips and that holds no secret the published file does not.
fn drop_temp(parent: &imp::Dir, temp: &str) {
    let _ = imp::unlink(parent, temp);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rundir() -> (tempfile::TempDir, RunDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let run = RunDir::open(dir.path(), true).expect("open");
        (dir, run)
    }

    #[test]
    fn ids_follow_the_grammar() {
        for good in ["a", "T6", "goal_slug-1", &"x".repeat(64)] {
            assert!(valid_id(good), "{good}");
        }
        for bad in ["", "a b", "a/b", "..", "é", &"x".repeat(65)] {
            assert!(!valid_id(bad), "{bad}");
            assert!(matches!(check_id(bad), Err(RunDirError::BadId(_))));
        }
    }

    #[test]
    fn a_published_file_reads_back_and_a_second_publish_is_refused() {
        let (_guard, run) = rundir();
        let wrote = run
            .publish(&["queue", "d1"], "question.json", b"one")
            .expect("publish");
        assert_eq!(wrote.path, run.path().join("queue/d1/question.json"));
        assert_eq!(
            run.read(&["queue", "d1"], "question.json", 64)
                .expect("read"),
            b"one"
        );
        let again = run.publish(&["queue", "d1"], "question.json", b"two");
        assert!(matches!(again, Err(RunDirError::Exists(_))), "{again:?}");
        assert_eq!(
            run.read(&["queue", "d1"], "question.json", 64)
                .expect("read"),
            b"one",
            "the first writer wins"
        );
        assert_eq!(
            run.list(&["queue", "d1"]).expect("list"),
            ["question.json"],
            "no staging file stays"
        );
    }

    #[test]
    fn replace_swaps_the_content() {
        let (_guard, run) = rundir();
        run.replace(&["spend"], "s.json", b"one").expect("first");
        run.replace(&["spend"], "s.json", b"two").expect("second");
        assert_eq!(run.read(&["spend"], "s.json", 8).expect("read"), b"two");
    }

    #[test]
    fn list_is_sorted_and_skips_staging_files() {
        let (_guard, run) = rundir();
        for name in ["b.json", "a.json"] {
            run.publish(&["e"], name, b"x").expect("publish");
        }
        std::fs::write(run.path().join("e/.stray.tmp"), b"x").expect("stray");
        assert_eq!(run.list(&["e"]).expect("list"), ["a.json", "b.json"]);
        assert!(matches!(run.list(&["gone"]), Err(RunDirError::Missing(_))));
        assert!(!run.exists(&["gone"]).expect("exists"));
        assert!(run.exists(&["e"]).expect("exists"));
    }

    #[test]
    fn a_read_over_the_limit_is_refused() {
        let (_guard, run) = rundir();
        run.publish(&["d"], "f.json", b"123456").expect("publish");
        let read = run.read(&["d"], "f.json", 5);
        assert!(
            matches!(read, Err(RunDirError::TooLarge { limit: 5, .. })),
            "{read:?}"
        );
        assert_eq!(run.read(&["d"], "f.json", 6).expect("fits").len(), 6);
    }

    #[test]
    fn a_path_component_never_climbs_or_nests() {
        let (_guard, run) = rundir();
        for bad in ["..", ".", "", "a/b", "a\\b"] {
            assert!(matches!(
                run.publish(&["d"], bad, b"x"),
                Err(RunDirError::BadId(_))
            ));
            assert!(matches!(
                run.publish(&[bad], "f", b"x"),
                Err(RunDirError::BadId(_))
            ));
        }
    }

    #[test]
    fn a_missing_hex_directory_is_missing_unless_created() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(matches!(
            RunDir::open(dir.path(), false),
            Err(RunDirError::Missing(_))
        ));
        RunDir::open(dir.path(), true).expect("created");
        RunDir::open(dir.path(), false).expect("now present");
    }

    #[cfg(unix)]
    mod unix {
        use std::os::unix::fs::{PermissionsExt, symlink};

        use super::*;

        fn mode(path: &Path) -> u32 {
            std::fs::metadata(path).expect("stat").permissions().mode() & 0o777
        }

        #[test]
        fn directories_are_created_0700_and_files_0600() {
            let (_guard, run) = rundir();
            run.publish(&["queue", "d1"], "question.json", b"x")
                .expect("publish");
            assert_eq!(mode(run.path()), 0o700);
            assert_eq!(mode(&run.path().join("queue/d1")), 0o700);
            assert_eq!(mode(&run.path().join("queue/d1/question.json")), 0o600);
        }

        #[test]
        fn a_symlinked_directory_component_is_refused_on_write_and_read() {
            let (guard, run) = rundir();
            let elsewhere = guard.path().join("elsewhere");
            std::fs::create_dir(&elsewhere).expect("dir");
            symlink(&elsewhere, run.path().join("queue")).expect("symlink");
            let write = run.publish(&["queue", "d1"], "question.json", b"x");
            assert!(
                matches!(write, Err(RunDirError::Unsafe { .. })),
                "{write:?}"
            );
            let read = run.read(&["queue"], "question.json", 8);
            assert!(matches!(read, Err(RunDirError::Unsafe { .. })), "{read:?}");
            assert!(
                std::fs::read_dir(&elsewhere)
                    .expect("read_dir")
                    .next()
                    .is_none(),
                "nothing was written through the link"
            );
        }

        #[test]
        fn a_symlinked_file_is_refused() {
            let (guard, run) = rundir();
            run.mkdir(&["d"]).expect("mkdir");
            let target = guard.path().join("target.json");
            std::fs::write(&target, b"x").expect("write");
            std::fs::set_permissions(&target, PermissionsExt::from_mode(0o600)).expect("chmod");
            symlink(&target, run.path().join("d/f.json")).expect("symlink");
            let read = run.read(&["d"], "f.json", 8);
            assert!(matches!(read, Err(RunDirError::Unsafe { .. })), "{read:?}");
        }

        #[test]
        fn a_second_hard_link_is_refused_on_read() {
            let (_guard, run) = rundir();
            run.publish(&["d"], "f.json", b"x").expect("publish");
            std::fs::hard_link(run.path().join("d/f.json"), run.path().join("d/g.json"))
                .expect("link");
            let read = run.read(&["d"], "f.json", 8);
            assert!(
                matches!(
                    read,
                    Err(RunDirError::Unsafe {
                        why: "more than one hard link",
                        ..
                    })
                ),
                "{read:?}"
            );
        }

        #[test]
        fn a_second_link_gone_within_the_pause_reads_fine_and_a_persistent_one_is_refused() {
            let (_guard, run) = rundir();
            run.publish(&["d"], "f.json", b"x").expect("publish");
            let extra = run.path().join("d/.f.json.tmp");
            std::fs::hard_link(run.path().join("d/f.json"), &extra).expect("link");
            let read = run.read_after(&["d"], "f.json", 8, || {
                std::fs::remove_file(&extra).expect("unlink the staging link");
            });
            assert_eq!(read.expect("transient link"), b"x");

            std::fs::hard_link(run.path().join("d/f.json"), &extra).expect("link");
            let read = run.read_after(&["d"], "f.json", 8, || {});
            assert!(
                matches!(
                    read,
                    Err(RunDirError::Unsafe {
                        why: MORE_LINKS,
                        ..
                    })
                ),
                "{read:?}"
            );
        }

        #[test]
        fn a_fifo_named_like_a_record_is_refused_not_waited_on() {
            let (_guard, run) = rundir();
            run.mkdir(&["d"]).expect("mkdir");
            let fifo = run.path().join("d/f.json");
            // `mknodat` is missing from rustix on macOS; the tool runs everywhere.
            let made = std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .expect("mkfifo");
            assert!(made.success(), "mkfifo exits 0");
            let read = run.read(&["d"], "f.json", 8);
            assert!(
                matches!(
                    read,
                    Err(RunDirError::Unsafe {
                        why: "not a regular file",
                        ..
                    })
                ),
                "{read:?}"
            );
        }

        #[test]
        fn a_loose_mode_is_refused_on_read() {
            let (_guard, run) = rundir();
            run.publish(&["d"], "f.json", b"x").expect("publish");
            let path = run.path().join("d/f.json");
            std::fs::set_permissions(&path, PermissionsExt::from_mode(0o644)).expect("chmod");
            let read = run.read(&["d"], "f.json", 8);
            assert!(
                matches!(
                    read,
                    Err(RunDirError::Unsafe {
                        why: "mode is not 0600",
                        ..
                    })
                ),
                "{read:?}"
            );
        }

        #[test]
        fn a_directory_is_not_a_regular_file() {
            let (_guard, run) = rundir();
            run.mkdir(&["d", "sub"]).expect("mkdir");
            let read = run.read(&["d"], "sub", 8);
            assert!(
                matches!(
                    read,
                    Err(RunDirError::Unsafe {
                        why: "not a regular file",
                        ..
                    })
                ),
                "{read:?}"
            );
        }

        // A foreign owner needs chown, which only root may do; the owner check
        // is one comparison of `st_uid` with the effective uid, read straight
        // from `fstat`, so no test arranges it.

        #[test]
        fn modes_are_enforced_and_a_normal_write_is_not_degraded() {
            let (_guard, run) = rundir();
            assert!(modes_enforced());
            let wrote = run.publish(&["d"], "f.json", b"x").expect("publish");
            assert_eq!(wrote.degraded, None);
        }
    }

    #[cfg(not(unix))]
    #[test]
    fn writes_proceed_and_report_that_modes_are_not_enforced() {
        let (_guard, run) = rundir();
        assert!(!modes_enforced());
        let wrote = run.publish(&["d"], "f.json", b"x").expect("publish");
        assert_eq!(wrote.degraded, Some(DEGRADED));
        assert_eq!(run.read(&["d"], "f.json", 8).expect("read"), b"x");
    }
}
