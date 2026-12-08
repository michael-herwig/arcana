//! A debug-only page server: `router::build` over the test kit's state fakes,
//! on one port in both loopback families. A page area's browser spec runs
//! against it before the daemon lifecycle exists.
//!
//! `cargo run -p hex --example gate_pages -- <port>`; port 0 takes a free one.
//! The line `pages: listening on http://hex-gate.localhost:<port>/` on stderr
//! names the port. The server ends on Ctrl-C or SIGTERM.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use hex::gate::proto::{Api, Client, RegisterRequest};
use hex::gate_daemon::audit::{Log, Options};
use hex::gate_daemon::consent::Consent;
use hex::gate_daemon::control::{Control, SessionTable, SystemClock};
use hex::gate_daemon::origin::NoCredentials;
use hex::gate_daemon::overview::{self, Browsers};
use hex::gate_daemon::pair::{self, ProofError};
use hex::gate_daemon::relay;
use hex::gate_daemon::router::{self, Mount};
use hex::gate_daemon::state::{GateState, StaticConfig};
use hex_testkit::gate::{FakeSession, Forger, GateEnv, GateKitError, Reply, SessionSpec};
use tokio::net::TcpListener;
use tokio::task::JoinSet;
use tower::ServiceExt as _;

const SERVER: &str = "srv-confirm";
const EPOCH: &str = "01J8K5M3N7P9Q2R4S6T8V0W1X3";
const CONTROL_PORT: u16 = 41_733;

#[expect(
    dead_code,
    reason = "the server needs the state only, not the fakes' handles"
)]
#[path = "../tests/gate_common/state_fakes.rs"]
mod state_fakes;

#[tokio::main]
async fn main() -> ExitCode {
    if !cfg!(debug_assertions) {
        eprintln!("pages: a debug build only; it serves fakes with no key");
        return ExitCode::from(3);
    }
    let Some(port) = std::env::args()
        .nth(1)
        .and_then(|text| text.parse::<u16>().ok())
    else {
        eprintln!("usage: pages <port>");
        return ExitCode::from(2);
    };
    match serve(port).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pages: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn serve(port: u16) -> std::io::Result<()> {
    let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let port = v4.local_addr()?.port();
    // A host without IPv6 serves IPv4 only, as the daemon does.
    let v6 = TcpListener::bind((Ipv6Addr::LOCALHOST, port)).await;
    let (state, fakes) = state_fakes::fakes(StaticConfig {
        port,
        ..StaticConfig::default()
    });
    // The environment and the session live until the server ends.
    let (app, _held) = match std::env::var_os("HEX_GATE_PAGES_SUBJECTS") {
        Some(dir) => {
            let (app, held) = with_consent(&state, &fakes.forger, dir.as_ref()).await?;
            (app, Some(held))
        }
        None => (router::build(&state), None),
    };
    eprintln!("pages: listening on http://hex-gate.localhost:{port}/");

    let mut servers = JoinSet::new();
    let v4_app = app.clone();
    servers.spawn(async move { axum::serve(v4, v4_app).await });
    match v6 {
        Ok(listener) => {
            servers.spawn(async move { axum::serve(listener, app).await });
        }
        Err(error) => eprintln!("pages: no [::1]:{port}: {error}"),
    }
    tokio::select! {
        _ = tokio::signal::ctrl_c() => Ok(()),
        Some(done) = servers.join_next() => done.map_err(std::io::Error::other)?,
    }
}

/// Every browser that carries the cookie `hex_gate=paired` is paired.
struct Paired;

impl Browsers for Paired {
    fn authenticate(&self, headers: &HeaderMap) -> Option<String> {
        headers
            .get("cookie")?
            .to_str()
            .ok()?
            .contains("hex_gate=paired")
            .then(|| "pages".to_owned())
    }

    fn verify_proof(&self, _: &str, _: &str, _: &str, _: &str, _: &str) -> Result<(), ProofError> {
        Ok(())
    }
}

/// The page server of `HEX_GATE_PAGES_SUBJECTS=<dir>`: one registered session
/// `srv-confirm` that serves each `<id>.json` of `dir` as the `question.json`
/// of an assumed decision `<id>`, and the real consent module over it. The
/// returned pair is what keeps the session alive.
async fn with_consent(
    state: &Arc<GateState>,
    forger: &Forger,
    dir: &Path,
) -> std::io::Result<(Router, (GateEnv, FakeSession))> {
    let kit = |error: GateKitError| std::io::Error::other(error.to_string());
    let env = GateEnv::new().map_err(kit)?;
    let log = Arc::new(
        Log::open(
            &env.state_dir(),
            Arc::new(state_fakes::KeySigner(forger.clone())),
            Options::default(),
        )
        .map_err(std::io::Error::other)?,
    );
    let secret = "pages-session-secret";
    let session = FakeSession::start(SessionSpec::new(SERVER, EPOCH, secret)).map_err(kit)?;
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        session.script(
            "GET",
            &format!("/gate/v1/subject/{id}"),
            Reply::json(
                200,
                &serde_json::json!({
                    "schema_version": 1,
                    "id": id,
                    "state": "assumed",
                    "question": BASE64_URL_SAFE_NO_PAD.encode(std::fs::read(&path)?),
                }),
            ),
        );
    }

    let table = Arc::new(SessionTable::new(Arc::new(SystemClock)));
    let mut wired = (**state).clone();
    wired.registry = table.clone();
    wired.audit = log.clone();
    let state = Arc::new(wired);
    register(&state, &table, session.port(), secret).await?;

    let consent = Consent::new(
        Arc::clone(&state),
        Arc::new(Paired),
        table,
        log,
        Arc::new(SystemClock),
    );
    let app = router::mount(
        &state,
        Mount {
            pairing: pair::router(&state),
            overview: overview::router(Arc::clone(&state)),
            enter: overview::enter_router(Arc::clone(&state)),
            consent: consent.router(),
            relay: relay::router(Arc::clone(&state)),
        },
        Arc::new(NoCredentials),
    );
    Ok((app, (env, session)))
}

/// Registers the session through the control routes, as a session does.
async fn register(
    state: &Arc<GateState>,
    table: &Arc<SessionTable>,
    port: u16,
    secret: &str,
) -> std::io::Result<()> {
    let token = "pages-control-token";
    let control = Control::new(Arc::clone(state), Arc::clone(table), token, CONTROL_PORT);
    let request = RegisterRequest {
        server_id: SERVER.to_owned(),
        epoch: EPOCH.to_owned(),
        port,
        session_id: Some("session-pages".to_owned()),
        worktree: "/work/confirm-tree".to_owned(),
        common_dir: "/work/confirm-tree/.git".to_owned(),
        client: Client {
            name: "claude".to_owned(),
            version: "1".to_owned(),
        },
        api: Api {
            ws: 1,
            hook: 1,
            gate: 1,
        },
        version: "0.1.0".to_owned(),
        pid: 4242,
        gate_secret: secret.to_owned(),
    };
    let call = Request::builder()
        .method("POST")
        .uri("/control/v1/register")
        .header("host", format!("127.0.0.1:{CONTROL_PORT}"))
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&request)?))
        .map_err(std::io::Error::other)?;
    let Ok(response) = control.router().oneshot(call).await;
    match response.status() {
        StatusCode::OK => Ok(()),
        status => Err(std::io::Error::other(format!("register: {status}"))),
    }
}
