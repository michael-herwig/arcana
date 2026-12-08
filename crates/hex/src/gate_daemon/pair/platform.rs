//! Where the daemon may open a browser by itself.

use std::ffi::OsString;

/// The operating system family the daemon runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    /// Any Linux, WSL included.
    Linux,
    /// macOS.
    Macos,
    /// Windows.
    Windows,
}

impl Os {
    /// The family this build runs on.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// Why the daemon does not open a browser by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// A Linux session with neither `DISPLAY` nor `WAYLAND_DISPLAY`.
    NoDisplay,
    /// Windows Subsystem for Linux: the browser is on the other side.
    Wsl,
    /// An SSH session: the browser is on another machine.
    Ssh,
}

impl Blocked {
    /// The reason in a sentence, for the error a caller sees.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NoDisplay => "this session has no display",
            Self::Wsl => "this is a WSL session, whose browser lives on Windows",
            Self::Ssh => "this is an SSH session, whose browser lives on another machine",
        }
    }
}

/// What the daemon knows about the session it runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Platform {
    /// The operating system family.
    pub os: Os,
    /// `DISPLAY` or `WAYLAND_DISPLAY` is set.
    pub display: bool,
    /// A WSL variable is set.
    pub wsl: bool,
    /// `SSH_CONNECTION` is set.
    pub ssh: bool,
    /// The macOS major version, when it is known.
    pub macos_major: Option<u32>,
}

impl Platform {
    /// Reads the session from an environment lookup. A variable that is set
    /// to nothing counts as unset.
    pub fn from_env(
        os: Os,
        macos_major: Option<u32>,
        get: impl Fn(&str) -> Option<OsString>,
    ) -> Self {
        let set = |name: &str| get(name).is_some_and(|value| !value.is_empty());
        Self {
            os,
            display: set("DISPLAY") || set("WAYLAND_DISPLAY"),
            wsl: set("WSL_DISTRO_NAME") || set("WSL_INTEROP"),
            ssh: set("SSH_CONNECTION"),
            macos_major,
        }
    }

    /// Whether the daemon may open the pairing page itself: on macOS,
    /// Windows or a Linux with a display, and in none of WSL or SSH.
    ///
    /// # Errors
    /// [`Blocked`] names the first rule the session breaks.
    pub const fn browser_allowed(&self) -> Result<(), Blocked> {
        if self.wsl {
            Err(Blocked::Wsl)
        } else if self.ssh {
            Err(Blocked::Ssh)
        } else if matches!(self.os, Os::Linux) && !self.display {
            Err(Blocked::NoDisplay)
        } else {
            Ok(())
        }
    }

    /// True when Safari cannot resolve `*.localhost` here, so the pairing
    /// page sends it to `localhost`: macOS before 26.
    #[must_use]
    pub fn safari_uses_localhost(&self) -> bool {
        matches!(self.os, Os::Macos) && self.macos_major.is_some_and(|major| major < 26)
    }
}
