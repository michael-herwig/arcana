//! What the pairing module asks of its surroundings, behind traits so a test
//! supplies its own: opening a page, closing sockets, the settings that
//! bind them to a daemon.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use super::clock::{SystemWallClock, WallClock};
use super::platform::{Os, Platform};

/// The WebSocket close code of a revoked pairing.
pub const CLOSE_PAIRING_REVOKED: u16 = 4103;

/// Opens a local file in the user's browser.
pub trait Opener: Send + Sync {
    /// Opens `file`; the browser is handed the path and nothing else.
    ///
    /// # Errors
    /// An [`io::Error`] when no browser could be started.
    fn open(&self, file: &Path) -> io::Result<()>;
}

/// Closes the sockets a pairing owns.
pub trait Revoke: Send + Sync {
    /// Closes every socket of `pairing` with `close_code`.
    fn revoke(&self, pairing: &str, close_code: u16);
}

/// A revoke that has no sockets to close.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRevoke;

impl Revoke for NoRevoke {
    fn revoke(&self, _pairing: &str, _close_code: u16) {}
}

/// The user's default browser, through the `webbrowser` crate.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemOpener;

impl Opener for SystemOpener {
    fn open(&self, file: &Path) -> io::Result<()> {
        webbrowser::open(&file_url(file))
    }
}

/// A script that stands in for the browser: `HEX_GATE_OPENER`, honoured in
/// debug builds only. It gets the page's path as its one argument.
#[derive(Debug, Clone)]
pub struct ScriptOpener(pub PathBuf);

impl Opener for ScriptOpener {
    fn open(&self, file: &Path) -> io::Result<()> {
        let status = Command::new(&self.0).arg(file).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("the opener exited with {status}")))
        }
    }
}

/// `file` as a `file://` URL.
fn file_url(file: &Path) -> String {
    let text = file.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");
    if !text.starts_with('/') {
        url.push('/');
    }
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~:".contains(&byte) {
            url.push(char::from(byte));
        } else {
            // Writing to a `String` cannot fail.
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url
}

/// Everything one daemon binds the pairing module to.
pub struct Settings {
    /// The gate's state directory: `pairings.json`, `pair-offer.json`.
    pub state_dir: PathBuf,
    /// The gate's runtime directory: the `pair-<id>.html` pages.
    pub run_dir: PathBuf,
    /// The session the daemon runs in.
    pub platform: Platform,
    /// How a page is opened.
    pub opener: Arc<dyn Opener>,
    /// The clock.
    pub clock: Arc<dyn WallClock>,
    /// Who closes sockets when a pairing ends.
    pub revoke: Arc<dyn Revoke>,
}

impl Settings {
    /// The settings of a real daemon, read from `get`. In a debug build a
    /// non-empty `HEX_GATE_OPENER` names the script that opens pages and
    /// stands for a display, so a headless run can pair.
    pub fn from_env(
        state_dir: PathBuf,
        run_dir: PathBuf,
        get: impl Fn(&str) -> Option<OsString>,
    ) -> Self {
        let os = Os::current();
        let mut platform = Platform::from_env(os, macos_major(os), &get);
        let mut opener: Arc<dyn Opener> = Arc::new(SystemOpener);
        if cfg!(debug_assertions)
            && let Some(script) = get("HEX_GATE_OPENER").filter(|value| !value.is_empty())
        {
            platform.display = true;
            opener = Arc::new(ScriptOpener(PathBuf::from(script)));
        }
        Self {
            state_dir,
            run_dir,
            platform,
            opener,
            clock: Arc::new(SystemWallClock),
            revoke: Arc::new(NoRevoke),
        }
    }
}

/// The major version of macOS, when this is macOS and it says.
fn macos_major(os: Os) -> Option<u32> {
    if os != Os::Macos {
        return None;
    }
    let output = Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .split('.')
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_becomes_a_file_url() {
        assert_eq!(
            file_url(Path::new("/run/user/1000/hex-gate/pair-ab.html")),
            "file:///run/user/1000/hex-gate/pair-ab.html"
        );
        assert_eq!(file_url(Path::new("/a b/c")), "file:///a%20b/c");
        assert_eq!(
            file_url(Path::new("C:\\Temp\\p.html")),
            "file:///C:/Temp/p.html"
        );
    }
}
