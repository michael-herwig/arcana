//! The daemon's diagnostics: one line per event in `<S>/log/gate.log`, which
//! continues in `gate.log.1` and `gate.log.2` when it reaches its size.
//!
//! The log is a `tracing` subscriber of its own, because the daemon needs no
//! more than lines of text. It prints an event's message and its fields,
//! and drops a field whose name says it carries a credential.

use std::fmt::{self, Debug, Write as _};
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::paths::{self, PathsError};

use super::Error;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

/// The files kept: the current log and two older ones.
const KEPT: [&str; 3] = ["gate.log", "gate.log.1", "gate.log.2"];

/// Field names that may carry a credential; their values are never written.
const WITHHELD: [&str; 7] = [
    "token",
    "secret",
    "cookie",
    "query",
    "authorization",
    "seed",
    "password",
];

struct Writer {
    dir: PathBuf,
    file: File,
    size: u64,
    limit: u64,
}

impl Writer {
    fn open(dir: &Path, limit: u64) -> Result<Self, PathsError> {
        let file = paths::open_append(&dir.join(KEPT[0]))?;
        let size = file.metadata().map_or(0, |meta| meta.len());
        Ok(Self {
            dir: dir.to_owned(),
            file,
            size,
            limit,
        })
    }

    /// Writes one line, first moving to a new file when the line would not
    /// fit in the current one.
    fn write(&mut self, line: &str) -> io::Result<()> {
        let len = u64::try_from(line.len()).unwrap_or(u64::MAX);
        if self.size > 0 && self.size.saturating_add(len) > self.limit {
            self.rotate()?;
        }
        self.file.write_all(line.as_bytes())?;
        self.size = self.size.saturating_add(len);
        Ok(())
    }

    /// Shifts each file one place back, so the oldest is overwritten and the
    /// log never holds more than the three files of [`KEPT`].
    fn rotate(&mut self) -> io::Result<()> {
        for pair in KEPT.windows(2).rev() {
            if let [newer, older] = pair {
                match fs::rename(self.dir.join(newer), self.dir.join(older)) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
        }
        self.file = paths::open_append(&self.dir.join(KEPT[0])).map_err(io::Error::other)?;
        self.size = 0;
        Ok(())
    }
}

/// The subscriber: lines of `<time> <level> <target>: <message> <fields>`.
pub(super) struct FileLog {
    writer: Mutex<Writer>,
    next_span: AtomicU64,
}

impl FileLog {
    /// Opens the log in `<S>/log`, creating the directory with mode 0700.
    pub(super) fn open(state: &Path, limit: u64) -> Result<Self, Error> {
        let dir = state.join("log");
        create_dir(&dir)?;
        let writer = Writer::open(&dir, limit).map_err(|error| Error::state(&error))?;
        Ok(Self {
            writer: Mutex::new(writer),
            next_span: AtomicU64::new(1),
        })
    }

    /// Installs the log as the process's subscriber; a second call changes nothing.
    pub(super) fn install(self) {
        // A subscriber set earlier in this process keeps the events; there is nothing to report.
        let _ = tracing::subscriber::set_global_default(self);
    }
}

#[cfg(unix)]
fn make_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(paths::DIR_MODE).create(dir)
}

#[cfg(not(unix))]
fn make_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir)
}

/// Creates the log directory if it is missing and refuses a symlink: it
/// would send the log, and what the log holds, somewhere else.
fn create_dir(dir: &Path) -> Result<(), Error> {
    let unusable = |error: &dyn std::fmt::Display| Error::State {
        path: dir.to_owned(),
        reason: "state_unusable",
        message: format!("{}: {error}", dir.display()),
    };
    match make_dir(dir) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(unusable(&error)),
    }
    let meta = fs::symlink_metadata(dir).map_err(|error| unusable(&error))?;
    if meta.is_dir() {
        Ok(())
    } else {
        Err(unusable(&"not a directory, or a symlink"))
    }
}

#[derive(Default)]
struct Fields {
    message: String,
    rest: String,
}

impl Fields {
    fn push(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "message" {
            // Writing to a String cannot fail.
            write!(self.message, "{value:?}").ok();
        } else if !WITHHELD.contains(&field.name()) {
            write!(self.rest, " {}={value:?}", field.name()).ok();
        }
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else if !WITHHELD.contains(&field.name()) {
            write!(self.rest, " {}={value}", field.name()).ok();
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.push(field, value);
    }
}

impl Subscriber for FileLog {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() <= Level::INFO
    }

    fn new_span(&self, _attributes: &Attributes<'_>) -> Id {
        Id::from_u64(self.next_span.fetch_add(1, Ordering::Relaxed))
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        let line = format!(
            "{} {} {}: {}{}\n",
            crate::console::now_rfc3339(),
            event.metadata().level(),
            event.metadata().target(),
            fields.message,
            fields.rest
        );
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        // A log that cannot be written has nowhere to report that.
        let _ = writer.write(&line);
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

impl fmt::Debug for FileLog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileLog").finish_non_exhaustive()
    }
}
