//! A throwaway user environment for the gate: three base directories under a
//! temporary root, handed to a child through its environment.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

use super::GateKitError;

/// The gate's directory below the state and runtime bases.
const GATE_DIR: &str = "hex-gate";

/// The user bases of one test, mode 0700, removed on drop, laid out as the
/// gate resolves them on this platform: `XDG_STATE_HOME`, `XDG_CONFIG_HOME`
/// and `XDG_RUNTIME_DIR` on Linux and other Unix; `$HOME/Library/Application
/// Support` for both state and config, with no runtime directory, on macOS;
/// `%LOCALAPPDATA%` and `%APPDATA%`, with no runtime directory, on Windows.
/// The test process's own environment is never changed: a child gets the
/// variables through [`GateEnv::apply`].
#[derive(Debug)]
pub struct GateEnv {
    _guard: TempDir,
    root: PathBuf,
    state_home: PathBuf,
    config_home: PathBuf,
    runtime_dir: Option<PathBuf>,
}

impl GateEnv {
    /// Creates the root under the temp directory and the three bases, and the
    /// gate's own directories below them, all 0700. The temp directory must
    /// lie outside a git work tree (set `TMPDIR`): the gate refuses state
    /// there, and a test would only time out waiting for its daemon.
    ///
    /// # Errors
    /// [`GateKitError::Io`] when a directory cannot be created;
    /// [`GateKitError::Shape`] when the root lies inside a git work tree.
    pub fn new() -> Result<Self, GateKitError> {
        Self::new_in(&std::env::temp_dir())
    }

    /// [`GateEnv::new`] with the root under `parent`.
    ///
    /// # Errors
    /// As [`GateEnv::new`].
    pub fn new_in(parent: &Path) -> Result<Self, GateKitError> {
        let root = tempfile::Builder::new()
            .prefix("hex-gate-env-")
            .tempdir_in(parent)?;
        let base = root.path().canonicalize()?;
        if base
            .ancestors()
            .any(|dir| fs::symlink_metadata(dir.join(".git")).is_ok())
        {
            return Err(GateKitError::Shape(format!(
                "{} lies inside a git work tree, where the gate refuses its state; \
                 set TMPDIR to a directory outside any work tree",
                base.display()
            )));
        }
        let (state_home, config_home) = if cfg!(target_os = "macos") {
            let support = base.join("Library").join("Application Support");
            (support.clone(), support)
        } else {
            (base.join("state"), base.join("config"))
        };
        let runtime_dir = (cfg!(unix) && !cfg!(target_os = "macos")).then(|| base.join("runtime"));
        let env = Self {
            _guard: root,
            root: base,
            state_home,
            config_home,
            runtime_dir,
        };
        let bases = [
            Some(env.state_home.clone()),
            Some(env.config_home.clone()),
            env.runtime_dir.clone(),
            Some(env.state_dir()),
            Some(env.run_dir()),
            Some(env.config_dir()),
        ];
        for dir in bases.into_iter().flatten() {
            private_dir(&dir)?;
        }
        Ok(env)
    }

    /// The temporary root every other path lies under, canonical so it
    /// agrees with what `HOME` and the child's own lookups resolve to (macOS
    /// `/var` is a symlink to `/private/var`).
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The user state base: `XDG_STATE_HOME`, `$HOME/Library/Application
    /// Support` on macOS, `%LOCALAPPDATA%` on Windows.
    #[must_use]
    pub fn state_home(&self) -> &Path {
        &self.state_home
    }

    /// The user config base: `XDG_CONFIG_HOME`, `$HOME/Library/Application
    /// Support` on macOS, `%APPDATA%` on Windows.
    #[must_use]
    pub fn config_home(&self) -> &Path {
        &self.config_home
    }

    /// The value of `XDG_RUNTIME_DIR`; `None` where the platform has no
    /// runtime directory (macOS, Windows).
    #[must_use]
    pub fn runtime_dir(&self) -> Option<&Path> {
        self.runtime_dir.as_deref()
    }

    /// The gate's state directory: keys, trust, pairings, audit log.
    #[must_use]
    pub fn state_dir(&self) -> PathBuf {
        self.state_home.join(GATE_DIR)
    }

    /// The gate's run directory: lock, `gate.json`, control token. Below the
    /// runtime directory when there is one, else `<state dir>/run`.
    #[must_use]
    pub fn run_dir(&self) -> PathBuf {
        match &self.runtime_dir {
            Some(runtime) => runtime.join(GATE_DIR),
            None => self.state_dir().join("run"),
        }
    }

    /// The `hex` directory below the config base: the pin and `gate.toml`.
    #[must_use]
    pub fn config_dir(&self) -> PathBuf {
        self.config_home.join("hex")
    }

    /// `trust.json` in the state directory.
    #[must_use]
    pub fn trust_path(&self) -> PathBuf {
        self.state_dir().join("trust.json")
    }

    /// `gate-pin.json` in the config directory.
    #[must_use]
    pub fn pin_path(&self) -> PathBuf {
        self.config_dir().join("gate-pin.json")
    }

    /// `audit.jsonl` in the state directory.
    #[must_use]
    pub fn audit_path(&self) -> PathBuf {
        self.state_dir().join("audit.jsonl")
    }

    /// `audit.head` in the state directory.
    #[must_use]
    pub fn audit_head_path(&self) -> PathBuf {
        self.state_dir().join("audit.head")
    }

    /// Sets the variables the gate reads on this platform, on `command` only:
    /// the `XDG_*` bases and `HOME` (the root, so no fallback leaves it; on
    /// macOS the bases derive from it), and `LOCALAPPDATA` and `APPDATA` on
    /// Windows.
    pub fn apply<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        command
            .env("XDG_STATE_HOME", &self.state_home)
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("HOME", &self.root);
        if let Some(runtime) = &self.runtime_dir {
            command.env("XDG_RUNTIME_DIR", runtime);
        }
        if cfg!(windows) {
            command
                .env("LOCALAPPDATA", &self.state_home)
                .env("APPDATA", &self.config_home);
        }
        command
    }
}

/// Creates `dir` and its parents and sets mode 0700 on `dir` where the
/// platform has modes.
pub(super) fn private_dir(dir: &Path) -> Result<(), GateKitError> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Writes `bytes` to `path`, creating its parent, with mode 0600 where the
/// platform has modes.
pub(super) fn write_private(path: &Path, bytes: &[u8]) -> Result<(), GateKitError> {
    if let Some(parent) = path.parent() {
        private_dir(parent)?;
    }
    fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[cfg(unix)]
    fn mode(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).expect("metadata").permissions().mode() & 0o777
    }

    #[cfg(unix)]
    #[test]
    fn every_directory_is_private() {
        let env = GateEnv::new().expect("env");
        for dir in [
            env.state_home(),
            env.config_home(),
            env.state_dir().as_path(),
            env.run_dir().as_path(),
            env.config_dir().as_path(),
        ]
        .into_iter()
        .chain(env.runtime_dir())
        {
            assert_eq!(mode(dir), 0o700, "{}", dir.display());
        }
    }

    #[test]
    fn a_child_gets_the_variables_and_this_process_none() {
        let before = std::env::var_os("XDG_STATE_HOME");
        let env = GateEnv::new().expect("env");
        let mut command = Command::new("true");
        env.apply(&mut command);
        let got = |name: &str| {
            command
                .get_envs()
                .find(|(key, _)| *key == OsStr::new(name))
                .and_then(|(_, value)| value.map(Path::new))
                .map(Path::to_owned)
        };
        assert_eq!(got("XDG_STATE_HOME").as_deref(), Some(env.state_home()));
        assert_eq!(got("XDG_CONFIG_HOME").as_deref(), Some(env.config_home()));
        assert_eq!(got("XDG_RUNTIME_DIR").as_deref(), env.runtime_dir());
        assert_eq!(got("HOME").as_deref(), Some(env.root()));
        if cfg!(windows) {
            assert_eq!(got("LOCALAPPDATA").as_deref(), Some(env.state_home()));
            assert_eq!(got("APPDATA").as_deref(), Some(env.config_home()));
        }
        assert_eq!(std::env::var_os("XDG_STATE_HOME"), before);
    }

    #[test]
    fn two_environments_share_nothing_and_vanish_on_drop() {
        let (a, b) = (GateEnv::new().expect("a"), GateEnv::new().expect("b"));
        assert_ne!(a.root(), b.root());
        let root = a.root().to_owned();
        drop(a);
        assert!(!root.exists());
    }

    #[test]
    fn the_paths_follow_the_gate_layout() {
        let env = GateEnv::new().expect("env");
        assert_eq!(
            env.trust_path(),
            env.state_home().join("hex-gate/trust.json")
        );
        assert_eq!(env.pin_path(), env.config_home().join("hex/gate-pin.json"));
        let run = match env.runtime_dir() {
            Some(runtime) => runtime.join("hex-gate"),
            None => env.state_home().join("hex-gate/run"),
        };
        assert_eq!(env.run_dir(), run);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_state_and_config_derive_from_home_with_no_runtime_dir() {
        let env = GateEnv::new().expect("env");
        let support = env.root().join("Library/Application Support");
        assert_eq!(env.state_home(), support);
        assert_eq!(env.config_home(), support);
        assert_eq!(env.runtime_dir(), None);
    }

    #[test]
    fn a_root_inside_a_work_tree_is_refused_with_the_remedy() {
        let outer = tempfile::tempdir().expect("outer");
        fs::create_dir(outer.path().join(".git")).expect("a .git entry");
        let error = GateEnv::new_in(outer.path()).expect_err("refused");
        let text = error.to_string();
        assert!(
            text.contains("git work tree") && text.contains("TMPDIR"),
            "{text}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_private_write_is_mode_0600() {
        let env = GateEnv::new().expect("env");
        let path = env.state_dir().join("nested").join("file");
        write_private(&path, b"x").expect("write");
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().expect("parent")), 0o700);
    }
}
