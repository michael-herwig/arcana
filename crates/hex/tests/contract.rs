//! The contract of the crate skeleton: every module router that is still a
//! stub answers 501 on the routes it claims (a filled module's own test file
//! is its contract), the host dispatch sends a request to the right router,
//! the kit's models stand behind the state handles, and the binary refuses a
//! bare or unknown command.

use std::process::{Command, Output};
use std::sync::{Arc, PoisonError};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use hex::gate_daemon::state::{SessionRef, StaticConfig};
use hex::gate_daemon::{consent, origin, relay, router};
use hex_testkit::gate::{GateEnv, TYPE_INPUT};
use serde_json::json;
use tower::ServiceExt;

#[path = "gate_common/mod.rs"]
mod common;

use common::state_fakes::fakes;

async fn status(router: &Router, method: &str, host: Option<&str>, path: &str) -> StatusCode {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(host) = host {
        request = request.header("host", host);
    }
    let request = request
        .body(Body::empty())
        .unwrap_or_else(|error| panic!("a request: {error}"));
    let Ok(response) = router.clone().oneshot(request).await;
    response.status()
}

const METHODS: [&str; 5] = ["GET", "POST", "PUT", "DELETE", "PATCH"];

/// A router that claims `paths` answers 501 to every method on each of them
/// and 404 to a path nobody claims.
async fn claims(router: &Router, paths: &[&str]) {
    for path in paths {
        for method in METHODS {
            assert_eq!(
                status(router, method, None, path).await,
                StatusCode::NOT_IMPLEMENTED,
                "{method} {path}"
            );
        }
    }
    assert_eq!(
        status(router, "GET", None, "/no/such/route").await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn every_module_router_answers_501_on_its_routes() {
    let (state, _) = fakes(StaticConfig::default());
    claims(
        &consent::router(Arc::clone(&state)),
        &["/confirm/abc/d1", "/api/v1/consent"],
    )
    .await;
    // The relay claims every path of a session host.
    let relay = relay::router(Arc::clone(&state));
    for path in ["/", "/r/anything", "/ws"] {
        assert_eq!(
            status(&relay, "GET", None, path).await,
            StatusCode::NOT_IMPLEMENTED,
            "{path}"
        );
    }
    // The origin shell answers 404 off its routes.
    let shell = origin::router(Arc::clone(&state));
    assert_eq!(
        status(&shell, "GET", None, "/nowhere").await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn host_dispatch_sends_a_request_to_the_router_of_its_origin() {
    let config = StaticConfig {
        allowed_hosts: vec!["forward.example:9000".to_owned()],
        ..StaticConfig::default()
    };
    let (state, _) = fakes(config);
    let app = router::build(&state);
    for host in [
        "hex-gate.localhost:7741",
        "localhost:7741",
        "forward.example:9000",
    ] {
        // The overview refuses an unpaired browser; consent is still a stub.
        for (path, code) in [
            ("/", StatusCode::UNAUTHORIZED),
            ("/ws/v1", StatusCode::UNAUTHORIZED),
            ("/confirm/s/d", StatusCode::NOT_IMPLEMENTED),
        ] {
            assert_eq!(
                status(&app, "GET", Some(host), path).await,
                code,
                "{host}{path}"
            );
        }
        assert_eq!(
            status(&app, "GET", Some(host), "/nowhere").await,
            StatusCode::NOT_FOUND,
            "{host}"
        );
    }
    // A session host answers from the relay, so a path the gate host 404s is 501 there;
    // its entry route refuses a request with no ticket.
    let session = Some("s-01abc.hex-gate.localhost:7741");
    for (path, code) in [
        ("/nowhere", StatusCode::NOT_IMPLEMENTED),
        ("/_gate/enter", StatusCode::UNAUTHORIZED),
        ("/pair", StatusCode::NOT_IMPLEMENTED),
    ] {
        assert_eq!(status(&app, "GET", session, path).await, code, "{path}");
    }
}

#[tokio::test]
async fn a_host_of_no_origin_is_refused_on_every_route() {
    let (state, _) = fakes(StaticConfig::default());
    let app = router::build(&state);
    for host in [
        None,
        Some("evil.example:7741"),
        Some("hex-gate.localhost"),
        Some("hex-gate.localhost:7742"),
        Some("localhost.evil.example:7741"),
        Some("s-.hex-gate.localhost:7741"),
        Some("s-a.b.hex-gate.localhost:7741"),
        Some("forward.example:9000"),
    ] {
        for path in ["/", "/pair", "/_gate/enter"] {
            assert_eq!(
                status(&app, "GET", host, path).await,
                StatusCode::FORBIDDEN,
                "{host:?} {path}"
            );
        }
    }
}

#[test]
fn the_kit_models_stand_behind_the_state_handles() {
    let (state, fakes) = fakes(StaticConfig::default());
    assert!(state.registry.session("srv").is_none());
    fakes.registry.add("srv", 4100, json!({"total": 0}));
    assert_eq!(
        state.registry.session("srv"),
        Some(SessionRef {
            server_id: "srv".to_owned(),
            port: 4100
        })
    );
    assert!(!state.pairings.paired());
    fakes.pairings.add("p1");
    assert!(state.pairings.paired());

    assert_eq!(state.signer.kid().as_deref(), Some(fakes.forger.kid()));
    assert!(state.signer.sign(TYPE_INPUT, b"{}").is_ok());
    assert!(state.signer.sign("application/x-other", b"{}").is_err());

    let first = state
        .audit
        .append("start", json!({"version": "1"}))
        .expect("append");
    let second = state.audit.append("stop", json!({})).expect("append");
    assert_eq!((first.seq, second.seq), (1, 2));
    let chain = fakes.audit.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(chain.head(), (2, second.head));
}

fn gate(env: &GateEnv, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
    command.arg("gate");
    env.apply(&mut command)
        .env("HEX_GATE_INVOCATION", "target/debug/hex gate")
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("hex gate starts: {error}"))
}

#[test]
fn a_bare_call_or_an_unknown_command_is_a_usage_error() {
    let env = GateEnv::new().expect("env");
    for args in [&[][..], &["nope"], &["serve", "--nope"]] {
        assert_eq!(gate(&env, args).status.code(), Some(2), "{args:?}");
    }
}
