//! `hex mcp`: the MCP server on stdio that also serves the session console.
//! Only the MCP transport writes stdout; logs go to stderr.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Args as ClapArgs;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, CancelTaskParams, GetTaskParams,
    GetTaskResult, Implementation, InitializeRequestParams, InitializeResult, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData, ServerHandler, ServiceExt};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use self::schema::TOOLS;
use self::tools::Surface;
use crate::console::error::{Error, ErrorClass};
use crate::console::http::{Credentials, host_usable};
use crate::console::model::{IdleProbe, IdleRung};
use crate::console::{Config, ConsoleState, paths, server};

mod call;
mod link;
pub(crate) mod process;
pub mod schema;
mod tasks;
mod tools;

/// The probe result built into the binary.
const EMBEDDED_PROBE: &str = include_str!("../../data/idle-probe.json");

/// The environment variable that sets the console port when `--port` does not.
const PORT_VAR: &str = "HEX_CONSOLE_PORT";

/// Arguments of `hex mcp`.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Bind the console to this port on 127.0.0.1; a free one when it cannot.
    /// Without it, `HEX_CONSOLE_PORT` sets the port, else the system picks.
    #[arg(long, value_name = "PORT", value_parser = clap::value_parser!(u16).range(1..))]
    pub port: Option<u16>,
    /// Refuse every mutation: input, acknowledgements, replies and hand-off.
    #[arg(long)]
    pub read_only: bool,
    /// List only these tools (comma-separated names).
    #[arg(long, value_delimiter = ',', value_name = "NAME")]
    pub tools: Option<Vec<String>>,
    /// Serve the tools without an HTTP server.
    #[arg(long)]
    pub no_console: bool,
    /// Accept this `host:port` as `Host`, for a port forward; repeatable.
    #[arg(long = "allowed-host", value_name = "HOST:PORT")]
    pub allowed_host: Vec<String>,
    /// Write a one-time first-hop URL to this file (mode 0600), for tests.
    #[arg(long, value_name = "FILE")]
    pub print_link: Option<PathBuf>,
    /// Serve `/gallery` in a release build.
    #[arg(long)]
    pub gallery: bool,
}

/// The MCP handler over the console state.
pub struct Server {
    state: Arc<ConsoleState>,
    credentials: Arc<Credentials>,
    tasks: Arc<tasks::Tasks>,
}

impl Server {
    /// A handler for `state`; `credentials` are the ones its HTTP server checks.
    #[must_use]
    pub fn new(state: Arc<ConsoleState>, credentials: Arc<Credentials>) -> Self {
        Self {
            state,
            credentials,
            tasks: Arc::default(),
        }
    }

    /// The console state the tools read and write.
    #[must_use]
    pub const fn state(&self) -> &Arc<ConsoleState> {
        &self.state
    }

    /// The credentials the tools mint first-hop links from.
    #[must_use]
    pub const fn credentials(&self) -> &Arc<Credentials> {
        &self.credentials
    }

    /// Serves MCP over stdin and stdout until the client closes it or `cancel` fires.
    ///
    /// # Errors
    /// `internal` when the transport fails after the handshake.
    pub async fn serve(self, cancel: CancellationToken) -> Result<(), Error> {
        let running = match self.serve_with_ct(rmcp::transport::stdio(), cancel).await {
            Ok(running) => running,
            // Input that ends before `initialize` is an end, not a fault.
            Err(error) => {
                tracing::debug!(%error, "stdio ended before initialize");
                return Ok(());
            }
        };
        running
            .waiting()
            .await
            .map(drop)
            .map_err(|error| Error::internal(format!("the MCP transport failed: {error}")))
    }
}

impl Server {
    fn surface(&self) -> Surface<'_> {
        let config = &self.state.config;
        Surface {
            read_only: config.read_only,
            only: config.tools.as_deref(),
            rung: self.state.idle_rung(),
        }
    }

    async fn dispatch(
        &self,
        name: &'static str,
        arguments: Value,
    ) -> Result<CallToolResult, Error> {
        if name == "hex_console_wait" {
            return call::wait(&self.state, arguments).await;
        }
        let (state, credentials) = (Arc::clone(&self.state), Arc::clone(&self.credentials));
        tokio::task::spawn_blocking(move || call::run(&state, &credentials, name, arguments))
            .await
            .map_err(|error| Error::internal(format!("the tool call did not run: {error}")))?
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let config = &self.state.config;
        let base = (!config.no_console).then(|| self.state.base_url());
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_tasks()
                .build(),
        )
        .with_server_info(Implementation::new("hex", env!("CARGO_PKG_VERSION")))
        .with_instructions(tools::instructions(
            base.as_deref(),
            config.read_only,
            self.state.idle_rung(),
        ))
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, ErrorData>> + Send + '_ {
        std::future::ready(Ok(ListToolsResult::with_all_items(self.surface().listed())))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // An unknown tool is a protocol error; everything else, a refusal included, is a result.
        let Some(spec) = TOOLS.iter().find(|spec| spec.name == request.name) else {
            return Err(ErrorData::invalid_params(
                format!("unknown tool {}", request.name),
                None,
            ));
        };
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let refusal = self.surface().refusal(spec);
        // A client that declares tasks backgrounds the wait; any other blocks on it.
        if spec.name == "hex_console_wait"
            && refusal.is_none()
            && context
                .client_capabilities()
                .is_some_and(|capabilities| capabilities.supports_tasks())
        {
            let state = Arc::clone(&self.state);
            return Ok(CallToolResponse::Task(
                self.tasks
                    .spawn(async move { call::wait(&state, arguments).await }),
            ));
        }
        let outcome = match refusal {
            Some(reason) => Err(Error::policy(reason)),
            None => self.dispatch(spec.name, arguments).await,
        };
        Ok(CallToolResponse::Complete(outcome.unwrap_or_else(
            |error| {
                if error.class == ErrorClass::Internal {
                    tracing::error!(tool = spec.name, %error, "a tool call failed");
                }
                call::failure(&error)
            },
        )))
    }

    async fn get_task(
        &self,
        request: GetTaskParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetTaskResult, ErrorData> {
        let id = request.task_id;
        if let Some(task) = self.tasks.get(&id) {
            return Ok(GetTaskResult::new(task));
        }
        let state = Arc::clone(&self.state);
        tokio::task::spawn_blocking(move || call::ended_wait(&state, &id))
            .await
            .map_err(|error| ErrorData::internal_error(error.to_string(), None))?
            .map(GetTaskResult::new)
            .ok_or_else(|| ErrorData::invalid_params("unknown task", None))
    }

    fn cancel_task(
        &self,
        request: CancelTaskParams,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<(), ErrorData>> + Send + '_ {
        let id = &request.task_id;
        // A well-formed id this process does not hold names a wait that is already over.
        std::future::ready(
            if self.tasks.cancel(id) || ulid::Ulid::from_string(id).is_ok() {
                Ok(())
            } else {
                Err(ErrorData::invalid_params("unknown task", None))
            },
        )
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        context.peer.set_peer_info(request.clone());
        let client = &request.client_info;
        server::record_client(&self.state, client.name.clone(), client.version.clone()).await;
        // The rung binds here: C-3059's version rules need the client's version.
        self.state.bind_idle_rung(rung_for(Some(&client.version)));
        self.negotiate_initialize(&request)
    }
}

/// The probe result built into the binary; `None` when it cannot be read.
fn embedded_probe() -> Option<IdleProbe> {
    serde_json::from_str(EMBEDDED_PROBE).ok()
}

/// The probe result of a local run at `path`; `None` when absent, unreadable or not version 1.
fn read_probe(path: &Path) -> Option<IdleProbe> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "the local idle probe was not read");
            return None;
        }
    };
    match serde_json::from_str::<IdleProbe>(&text) {
        Ok(probe) if probe.schema_version == 1 => Some(probe),
        Ok(_) => {
            tracing::warn!(path = %path.display(), "the local idle probe has an unknown schema_version");
            None
        }
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "the local idle probe is not valid");
            None
        }
    }
}

/// The numeric parts of a dotted version; `None` when a part is not a number.
fn version_parts(text: &str) -> Option<Vec<u64>> {
    text.split('.').map(|part| part.parse().ok()).collect()
}

/// The idle rung: a local probe wins on an equal `client_version`; else the
/// embedded one applies when its version is not newer than the client's; else `none`.
/// `client` is `None` while the client has not said its version, and then
/// both results count as matching.
fn select_rung(
    local: Option<&IdleProbe>,
    embedded: Option<&IdleProbe>,
    client: Option<&str>,
) -> IdleRung {
    if let Some(local) = local
        && client.is_none_or(|client| client == local.client_version)
    {
        return local.chosen;
    }
    let Some(embedded) = embedded else {
        return IdleRung::None;
    };
    let applies = client.is_none_or(|client| {
        // An unparseable version cannot be shown not newer, so it does not apply.
        matches!(
            (version_parts(&embedded.client_version), version_parts(client)),
            (Some(probed), Some(running)) if probed <= running
        )
    });
    if applies {
        embedded.chosen
    } else {
        IdleRung::None
    }
}

/// The idle rung for a client of version `client`; `None` before `initialize`
/// has said it, which is the rung at start.
fn rung_for(client: Option<&str>) -> IdleRung {
    let local = paths::user_state_dir().and_then(|dir| read_probe(&paths::idle_probe_file(&dir)));
    select_rung(local.as_ref(), embedded_probe().as_ref(), client)
}

/// The port `HEX_CONSOLE_PORT` names; `None` when unset or empty.
///
/// # Errors
/// The usage message when the value is not a port.
fn env_port(value: Option<&OsStr>) -> Result<Option<u16>, String> {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    match value.to_str().and_then(|text| text.parse().ok()) {
        Some(port @ 1..) => Ok(Some(port)),
        _ => Err(format!(
            "{PORT_VAR}={:?} is not a port from 1 to 65535",
            value.to_string_lossy()
        )),
    }
}

/// The configuration of `hex mcp` for the project at `root`.
fn config_for(args: &Args, root: &Path) -> Result<Config, Error> {
    if let Some(unknown) = args
        .tools
        .iter()
        .flatten()
        .find(|name| !TOOLS.iter().any(|spec| spec.name == name.as_str()))
    {
        return Err(Error::invalid_input(format!(
            "--tools names no tool: {unknown}"
        )));
    }
    if let Some(host) = args.allowed_host.iter().find(|host| !host_usable(host)) {
        return Err(Error::invalid_input(format!(
            "--allowed-host {host:?} is not a host[:port] a policy can carry"
        )));
    }
    let mut config = Config::new(root, paths::common_dir(root)?);
    config.port = args.port.unwrap_or(0);
    config.read_only = args.read_only;
    config.no_console = args.no_console;
    config.gallery = args.gallery;
    config.idle_rung = rung_for(None);
    config.tools.clone_from(&args.tools);
    config.allowed_hosts.clone_from(&args.allowed_host);
    config.print_link.clone_from(&args.print_link);
    Ok(config)
}

/// Runs `hex mcp` for the project at `root` and returns the exit code.
pub fn run(args: &Args, root: &Path) -> ExitCode {
    // Only the MCP transport writes stdout.
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .try_init();
    // The flag wins, so the variable is not even read beside it.
    let from_env = match args.port {
        Some(_) => Ok(None),
        None => env_port(std::env::var_os(PORT_VAR).as_deref()),
    };
    let from_env = match from_env {
        Ok(port) => port,
        Err(message) => {
            crate::envelope::warn(&format!("hex mcp: {message}"));
            return ExitCode::from(2);
        }
    };
    let started = config_for(args, root).and_then(|mut config| {
        config.port = from_env.unwrap_or(config.port);
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|error| Error::internal(format!("no async runtime: {error}")))
            .map(|runtime| (config, runtime))
    });
    let (config, runtime) = match started {
        Ok(pair) => pair,
        Err(error) => return failed(&error),
    };
    let ended = runtime.block_on(server::run(config));
    // A stdin read in flight cannot be cancelled; do not wait for it.
    runtime.shutdown_background();
    match ended {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => failed(&error),
    }
}

fn failed(error: &Error) -> ExitCode {
    crate::envelope::warn(&format!("hex mcp: {error}"));
    ExitCode::from(1)
}

#[cfg(test)]
mod tests {
    use clap::{Command, FromArgMatches};

    use super::*;

    fn parse(argv: &[&str]) -> Args {
        let command = Args::augment_args(Command::new("mcp").args_override_self(true));
        let matches = command
            .try_get_matches_from(std::iter::once("mcp").chain(argv.iter().copied()))
            .expect("parses");
        Args::from_arg_matches(&matches).expect("reads")
    }

    #[test]
    fn allowed_host_repeats_and_tools_split_on_commas() {
        let args = parse(&[
            "--allowed-host",
            "a:1",
            "--allowed-host",
            "b:2",
            "--tools",
            "hex_inbox,hex_record_check",
        ]);
        assert_eq!(args.allowed_host, ["a:1", "b:2"]);
        assert_eq!(
            args.tools.as_deref(),
            Some(&["hex_inbox".to_owned(), "hex_record_check".to_owned()][..])
        );
        assert!(!args.read_only && !args.no_console && !args.gallery);
    }

    #[test]
    fn a_tool_name_the_server_lacks_is_refused_at_start() {
        let args = parse(&["--tools", "hex_inbox,hex_nope"]);
        let error = config_for(&args, Path::new("/nonexistent")).expect_err("refused");
        assert_eq!(error.class, ErrorClass::InvalidInput);
        assert!(error.message.contains("hex_nope"));
    }

    #[test]
    fn an_allowed_host_a_policy_cannot_carry_is_refused_at_start() {
        for host in [
            "my_host:80",
            "a;b",
            "bad host",
            "",
            "[::1]:8080",
            "[fe80::1]",
            "a:b:1",
            "a:",
            ":80",
        ] {
            let args = parse(&["--allowed-host", host]);
            let error = config_for(&args, Path::new("/nonexistent")).expect_err("refused");
            assert_eq!(error.class, ErrorClass::InvalidInput, "{host:?}");
            assert!(error.message.contains(&format!("{host:?}")), "{error}");
        }
        let args = parse(&["--allowed-host", "fwd.example:8443"]);
        let error = config_for(&args, Path::new("/nonexistent")).expect_err("no root");
        assert!(!error.message.contains("--allowed-host"), "{error}");
    }

    fn probe(version: &str, chosen: IdleRung) -> IdleProbe {
        IdleProbe {
            schema_version: 1,
            client: "claude-code".to_owned(),
            client_version: version.to_owned(),
            platform: "linux-x86_64".to_owned(),
            run_at: "2026-12-05T00:00:00Z".to_owned(),
            candidates: std::collections::BTreeMap::new(),
            chosen,
        }
    }

    #[test]
    fn the_embedded_probe_result_names_a_rung() {
        let embedded = embedded_probe().expect("the committed probe parses");
        assert_ne!(embedded.chosen, IdleRung::None);
        assert_eq!(
            select_rung(None, Some(&embedded), None),
            embedded.chosen,
            "the committed probe chose a rung"
        );
    }

    #[test]
    fn a_local_probe_wins_on_an_equal_client_version() {
        let local = probe("2.1.400", IdleRung::AsyncRewake);
        let embedded = probe("2.1.337", IdleRung::WaitCall);
        assert_eq!(
            select_rung(Some(&local), Some(&embedded), Some("2.1.400")),
            IdleRung::AsyncRewake
        );
        assert_eq!(
            select_rung(Some(&local), Some(&embedded), None),
            IdleRung::AsyncRewake
        );
        // A different client version: the local result does not describe it.
        assert_eq!(
            select_rung(Some(&local), Some(&embedded), Some("2.1.500")),
            IdleRung::WaitCall
        );
    }

    #[test]
    fn the_embedded_probe_applies_only_when_not_newer_than_the_client() {
        let embedded = probe("2.1.337", IdleRung::WaitCall);
        for (client, rung) in [
            ("2.1.337", IdleRung::WaitCall),
            ("2.1.338", IdleRung::WaitCall),
            ("2.2.0", IdleRung::WaitCall),
            ("2.1.9", IdleRung::None),
            ("1.9.999", IdleRung::None),
            ("not-a-version", IdleRung::None),
        ] {
            assert_eq!(
                select_rung(None, Some(&embedded), Some(client)),
                rung,
                "client {client}"
            );
        }
        assert_eq!(select_rung(None, None, None), IdleRung::None);
    }

    #[test]
    fn a_local_probe_file_is_read_only_when_valid_version_1() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path().join("idle-probe.json");
        assert!(read_probe(&path).is_none(), "absent");
        let local = probe("2.1.400", IdleRung::None);
        fs::write(&path, serde_json::to_string(&local).expect("serialises")).expect("writes");
        assert_eq!(read_probe(&path), Some(local));
        fs::write(&path, "{").expect("writes");
        assert!(read_probe(&path).is_none(), "not JSON");
        let mut newer = probe("2.1.400", IdleRung::None);
        newer.schema_version = 2;
        fs::write(&path, serde_json::to_string(&newer).expect("serialises")).expect("writes");
        assert!(read_probe(&path).is_none(), "an unknown schema_version");
    }

    #[test]
    fn initialize_names_the_version_the_console_and_the_mode() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut config = Config::new(dir.path(), dir.path().join(".git"));
        config.read_only = true;
        let state = Arc::new(ConsoleState::new(config));
        state.set_port(4321);
        let info = Server::new(state, Arc::new(Credentials::new())).get_info();
        assert_eq!(info.server_info.version, env!("CARGO_PKG_VERSION"));
        let text = info.instructions.expect("instructions");
        assert!(
            text.contains("http://127.0.0.1:4321/ (read-only: yes)"),
            "{text}"
        );
        assert!(info.capabilities.tools.is_some());
    }
}
