//! The server process: bind, register, serve, watch and shut down within two
//! seconds. `hex mcp` calls [`run`] once; every task ends through
//! [`ConsoleState::shutdown`]. The pipelines that are not built into `run`
//! plug in at the `ConsoleState` (the record topic's provider, the socket's
//! close with 4010) and at `http::dispatch`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::task::JoinSet;

use super::error::Error;
use super::http::{self, Credentials};
use super::model::{ApiVersions, ClientInfo, ConsolePrefs, Registration, SessionLock};
use super::proto::PrefsSet;
use super::runfiles::{self, RunFileError};
use super::{Config, ConsoleState, now_rfc3339, paths, views};
use crate::mcp::{self, process};

/// Everything that must be over once the shutdown starts.
const SHUTDOWN: Duration = Duration::from_millis(1_500);

/// Serialises every read-modify-write of this process's registration file:
/// an unlocked writer loses the client or the session id that another set.
pub(crate) static REGISTRATION: Mutex<()> = Mutex::new(());

/// Runs the console until stdin closes, the parent dies or a signal arrives.
///
/// # Errors
/// `unavailable` when the port cannot be bound or the run files cannot be
/// written, `internal` when the MCP transport fails.
pub async fn run(mut config: Config) -> Result<(), Error> {
    let parent = process::parent_pid();
    process::die_with_parent();
    let private = state_is_private(&config.common_dir)?;
    if !private && !config.read_only {
        tracing::warn!("read-only: the state directories do not keep file modes");
        config.read_only = true;
    }
    let serves_http = !config.no_console;
    let print_link = config.print_link.clone();
    let state = Arc::new(ConsoleState::new(config));
    let credentials = Arc::new(Credentials::new());
    state.activity.set_credentials(Arc::clone(&credentials));
    let cancel = state.shutdown.clone();
    let mut tasks = JoinSet::new();
    let mut watcher = None;
    let mut records = None;
    if serves_http {
        let listener = http::bind(&state).await.map_err(|error| {
            Error::unavailable(format!(
                "cannot bind 127.0.0.1:{}: {error}",
                state.config.port
            ))
        })?;
        register(&state, &credentials, private).await?;
        if let Some(registration) = super::gate::register::spawn(&state) {
            // Joined inside the shutdown bound: the exit would abort the unregister
            // and leave the daemon's row until its TTL. A panic in the task is
            // already logged by the runtime, and the gate is optional, so the
            // join result is dropped.
            tasks.spawn(async move {
                let _ = registration.await;
            });
        }
        tasks.spawn({
            let (state, credentials, cancel) =
                (Arc::clone(&state), Arc::clone(&credentials), cancel.clone());
            async move {
                if let Err(error) = http::serve(listener, state, credentials, cancel.clone()).await
                {
                    tracing::error!(%error, "the HTTP server stopped");
                    cancel.cancel();
                }
            }
        });
        // Before the watcher starts, so the record topic misses no touch.
        records = Some(views::register(&state, cancel.clone()));
        watcher = start_watcher(&state).await;
        if let Some(path) = print_link {
            write_link(&path, &state, &credentials)?;
        }
    }
    sweep_comments(&state).await;
    process::watch_parent(parent, &cancel, &mut tasks);
    let mcp = tokio::spawn({
        let server = mcp::Server::new(Arc::clone(&state), Arc::clone(&credentials));
        let cancel = cancel.clone();
        async move {
            let ended = server.serve(cancel.clone()).await;
            cancel.cancel();
            ended
        }
    });
    if serves_http {
        crate::envelope::warn(&format!("hex console: listening on {}/", state.base_url()));
    }
    tokio::select! {
        () = cancel.cancelled() => {}
        () = terminated() => cancel.cancel(),
    }
    // Sockets close with 4010 now: the HTTP server's graceful stop waits on them.
    super::ws::shutdown().await;
    // The MCP future ends with the token; it is not awaited past the deadline, since a
    // stdin read cannot be cancelled and the process exit ends it.
    let ended = tokio::time::timeout(SHUTDOWN, async {
        while tasks.join_next().await.is_some() {}
        if let Some(records) = records
            && let Err(error) = records.await
        {
            tracing::warn!(%error, "the record topic task failed");
        }
        mcp.await
    })
    .await;
    drop(watcher);
    deregister(&state).await;
    match ended {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => Err(Error::internal(format!("the MCP task failed: {error}"))),
        Err(_) => Ok(()),
    }
}

/// Resolves when the process is asked to stop (`SIGINT`, `SIGTERM`, Ctrl-C).
async fn terminated() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut term) = signal(SignalKind::terminate()) else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Whether the console directory and an existing user state directory keep
/// the file modes they are given; the server starts read-only when one does not.
fn state_is_private(common_dir: &Path) -> Result<bool, Error> {
    let dir = paths::console_dir(common_dir);
    let console = match runfiles::ensure_dir(&dir) {
        Ok(()) => runfiles::modes_enforced(&dir),
        Err(RunFileError::Insecure { .. }) => false,
        Err(error) => return Err(error.into()),
    };
    let user = paths::user_state_dir()
        .map(|dir| dir.join("hex"))
        .filter(|dir| dir.is_dir())
        .is_none_or(|dir| runfiles::modes_enforced(&dir));
    Ok(console && user)
}

/// Starts the records watcher; a failure leaves the console without live
/// record updates, which the snapshots still serve.
async fn start_watcher(state: &Arc<ConsoleState>) -> Option<super::records::WatchHandle> {
    let records = Arc::clone(&state.records);
    let token = state.shutdown.clone();
    match tokio::task::spawn_blocking(move || records.watch(token)).await {
        Ok(Ok(handle)) => Some(handle),
        Ok(Err(error)) => {
            tracing::warn!(%error, "no live record updates");
            None
        }
        Err(error) => {
            tracing::warn!(%error, "the records watcher did not start");
            None
        }
    }
}

/// Deletes resolved comment threads past their retention.
async fn sweep_comments(state: &Arc<ConsoleState>) {
    let comments = Arc::clone(&state.comments);
    if state.config.read_only {
        return;
    }
    match tokio::task::spawn_blocking(move || comments.sweep(jiff::Timestamp::now())).await {
        Ok(Ok(removed)) if removed > 0 => tracing::info!(removed, "comment retention sweep"),
        Ok(Ok(_)) => {}
        Ok(Err(error)) => tracing::warn!(%error, "the comment retention sweep failed"),
        Err(error) => tracing::warn!(%error, "the comment retention sweep did not run"),
    }
}

// --- registration ------------------------------------------------------------------

fn registration_for(state: &ConsoleState, credentials: &Credentials) -> Registration {
    let path = |path: &Path| path.to_string_lossy().into_owned();
    Registration {
        schema_version: super::model::SCHEMA_VERSION,
        server_id: state.config.server_id.clone(),
        epoch: state.config.epoch.clone(),
        pid: std::process::id(),
        ancestry: process::ancestry(),
        port: state.port(),
        hook_secret: credentials.hook_secret().to_owned(),
        worktree: path(&state.config.worktree),
        common_dir: path(&state.config.common_dir),
        session_id: None,
        client: None,
        started: now_rfc3339(),
        api: ApiVersions {
            ws: 1,
            hook: 1,
            gate: 1,
        },
    }
}

/// Writes this server's registration. Where the filesystem keeps no modes
/// (`private` false) the file is written plainly: the server is read-only
/// there and a hook must still find it.
async fn register(
    state: &Arc<ConsoleState>,
    credentials: &Arc<Credentials>,
    private: bool,
) -> Result<(), Error> {
    let (state, credentials) = (Arc::clone(state), Arc::clone(credentials));
    tokio::task::spawn_blocking(move || {
        let registration = registration_for(&state, &credentials);
        let path = paths::registration_file(&state.config.common_dir, &state.config.server_id)?;
        let _guard = REGISTRATION.lock().unwrap_or_else(PoisonError::into_inner);
        if private {
            Ok(runfiles::create_json(&path, &registration)?)
        } else {
            write_plain(&path, &registration)
        }
    })
    .await
    .map_err(|error| Error::internal(format!("the registration did not run: {error}")))?
}

fn write_plain(path: &Path, registration: &Registration) -> Result<(), Error> {
    let io = |error: std::io::Error| Error::unavailable(format!("{}: {error}", path.display()));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io)?;
    }
    let mut bytes = serde_json::to_vec(registration)?;
    bytes.push(b'\n');
    // The file holds the hook secret: a default umask would make it world-readable.
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(io)
}

/// Records the client the MCP `initialize` named in this server's registration.
pub(crate) async fn record_client(state: &Arc<ConsoleState>, name: String, version: String) {
    let state = Arc::clone(state);
    let done = tokio::task::spawn_blocking(move || -> Result<(), Error> {
        let path = paths::registration_file(&state.config.common_dir, &state.config.server_id)?;
        let _guard = REGISTRATION.lock().unwrap_or_else(PoisonError::into_inner);
        let mut registration = match runfiles::read_versioned::<Registration>(&path, 1) {
            Ok(registration) => registration,
            Err(RunFileError::Missing(_)) => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        registration.client = Some(ClientInfo { name, version });
        if state.config.read_only {
            write_plain(&path, &registration)
        } else {
            Ok(runfiles::replace_json(&path, &registration)?)
        }
    })
    .await;
    match done {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!(%error, "the client could not be recorded"),
        Err(error) => tracing::warn!(%error, "the client record did not run"),
    }
}

/// Removes this server's registration and the session lock it holds.
async fn deregister(state: &Arc<ConsoleState>) {
    let state = Arc::clone(state);
    let _ = tokio::task::spawn_blocking(move || {
        let common = &state.config.common_dir;
        let id = &state.config.server_id;
        if let Ok(path) = paths::registration_file(common, id)
            && let Err(error) = runfiles::remove(&path)
        {
            tracing::warn!(%error, "the registration could not be removed");
        }
        let held = state.session.snapshot();
        let Some(session) = held.session_id.filter(|_| held.bound) else {
            return;
        };
        if let Ok(path) = paths::session_lock_file(common, &session)
            && matches!(
                runfiles::read_versioned::<SessionLock>(&path, 1),
                Ok(lock) if lock.server_id == *id
            )
            && let Err(error) = runfiles::remove(&path)
        {
            tracing::warn!(%error, "the session lock could not be removed");
        }
    })
    .await;
}

/// Writes a one-time first-hop URL to `path`, readable by this user only.
fn write_link(path: &Path, state: &ConsoleState, credentials: &Credentials) -> Result<(), Error> {
    let url = format!(
        "{}/auth?t={}\n",
        state.base_url(),
        credentials.mint_first_hop()
    );
    let failed = |error: std::io::Error| {
        Error::unavailable(format!("--print-link {}: {error}", path.display()))
    };
    // Not `runfiles`: its writers make the parent directory private, and this one is the caller's.
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(failed(error)),
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .and_then(|mut file| file.write_all(url.as_bytes()))
        .map_err(failed)
}

// --- preferences -------------------------------------------------------------------

fn prefs_path() -> Option<PathBuf> {
    paths::user_state_dir().map(|dir| paths::prefs_file(&dir))
}

fn load_prefs(path: &Path) -> Result<ConsolePrefs, Error> {
    match runfiles::read_versioned::<ConsolePrefs>(path, 1) {
        Ok(prefs) => Ok(prefs),
        Err(RunFileError::Missing(_)) => Ok(ConsolePrefs::default()),
        Err(error) => Err(error.into()),
    }
}

/// The console preferences of this user; the defaults when the file is
/// absent, unreadable or newer than this reader.
#[must_use]
pub fn prefs() -> ConsolePrefs {
    let Some(path) = prefs_path() else {
        return ConsolePrefs::default();
    };
    load_prefs(&path).unwrap_or_else(|error| {
        tracing::warn!(%error, "the console preferences were not read");
        ConsolePrefs::default()
    })
}

/// [`set_prefs`] on an explicit file, for the socket's per-environment prefs path.
pub(crate) fn store_prefs(path: &Path, change: &PrefsSet) -> Result<ConsolePrefs, Error> {
    let mut prefs = load_prefs(path)?;
    if let Some(theme) = change.theme {
        prefs.theme = theme;
    }
    if let Some(shortcuts) = change.shortcuts {
        prefs.shortcuts = shortcuts;
    }
    runfiles::replace_json(path, &prefs)?;
    Ok(prefs)
}

/// Applies `change` to the stored preferences and returns the result. The
/// caller has refused the change in read-only mode already.
///
/// # Errors
/// `unavailable` when there is no user state directory or the file cannot be
/// written privately, `internal` on another I/O fault.
pub fn set_prefs(change: &PrefsSet) -> Result<ConsolePrefs, Error> {
    let path = prefs_path()
        .ok_or_else(|| Error::unavailable("there is no user state directory for preferences"))?;
    store_prefs(&path, change)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::model::Theme;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("a temp dir")
    }

    #[test]
    fn preferences_default_then_merge_and_persist() {
        let home = dir();
        let path = paths::prefs_file(home.path());
        assert_eq!(
            load_prefs(&path).expect("absent is the default"),
            ConsolePrefs::default()
        );
        let set = store_prefs(
            &path,
            &PrefsSet {
                theme: Some(Theme::Dark),
                shortcuts: None,
            },
        )
        .expect("writes");
        assert_eq!(set.theme, Theme::Dark);
        assert!(set.shortcuts, "an unset field keeps its value");
        let again = store_prefs(
            &path,
            &PrefsSet {
                theme: None,
                shortcuts: Some(false),
            },
        )
        .expect("writes");
        assert_eq!((again.theme, again.shortcuts), (Theme::Dark, false));
        assert_eq!(load_prefs(&path).expect("reads"), again);
    }

    #[test]
    fn preferences_of_a_newer_writer_are_refused_and_left_alone() {
        let home = dir();
        let path = paths::prefs_file(home.path());
        fs::create_dir_all(path.parent().expect("a parent")).expect("dir");
        fs::write(
            &path,
            r#"{"schema_version":9,"theme":"dark","shortcuts":true}"#,
        )
        .expect("file");
        assert!(store_prefs(&path, &PrefsSet::default()).is_err());
        assert!(
            fs::read_to_string(&path)
                .expect("kept")
                .contains("\"schema_version\":9")
        );
    }

    #[test]
    fn the_registration_names_the_server_and_its_secret() {
        let home = dir();
        let config = Config::new(home.path(), home.path().join(".git"));
        let state = ConsoleState::new(config);
        let credentials = Credentials::new();
        let registration = registration_for(&state, &credentials);
        assert_eq!(registration.server_id, state.config.server_id);
        assert_eq!(registration.hook_secret, credentials.hook_secret());
        assert_eq!(registration.pid, std::process::id());
        assert!(registration.session_id.is_none() && registration.client.is_none());
        assert!(registration.ancestry.len() <= 8);
    }

    #[test]
    fn a_plain_registration_is_written_where_modes_are_not_kept() {
        let home = dir();
        let state = ConsoleState::new(Config::new(home.path(), home.path().join(".git")));
        let registration = registration_for(&state, &Credentials::new());
        let path = home.path().join("servers").join("a.json");
        write_plain(&path, &registration).expect("writes");
        let back: Registration =
            runfiles::read_versioned(&path, 1).expect("reads as a registration");
        assert_eq!(back, registration);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "the registration holds the hook secret");
        }
    }

    #[test]
    fn a_link_file_is_replaced_and_private() {
        let home = dir();
        let state = ConsoleState::new(Config::new(home.path(), home.path().join(".git")));
        let credentials = Credentials::new();
        let path = home.path().join("link");
        write_link(&path, &state, &credentials).expect("first");
        write_link(&path, &state, &credentials).expect("second replaces the first");
        let text = fs::read_to_string(&path).expect("reads");
        assert!(text.contains("/auth?t=") && text.ends_with('\n'));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }
}
