//! Host dispatch: the origin listener serves the gate pages on the gate
//! hosts and relayed session content on the session hosts, and nothing else.
//! Each module contributes the routes of its own area.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::HOST;
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use tower::ServiceExt;

use crate::gate_daemon::origin::Credentials;
use crate::gate_daemon::state::{GateState, HostKind, Hosts};
use crate::gate_daemon::{consent, origin, overview, pair, relay};

/// The label of the session host a request came to, set on every request the
/// session router serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHost(pub String);

/// The answer of a route whose module is not written yet.
pub async fn not_implemented() -> StatusCode {
    StatusCode::NOT_IMPLEMENTED
}

/// A router whose every route in `paths` answers 501 for any method.
pub fn stub_routes(state: Arc<GateState>, paths: &[&str]) -> Router {
    paths
        .iter()
        .fold(Router::<Arc<GateState>>::new(), |router, path| {
            router.route(path, any(not_implemented))
        })
        .with_state(state)
}

#[derive(Clone)]
struct Dispatch {
    hosts: Arc<dyn Hosts>,
    gate: Router,
    session: Router,
}

/// The routers of the modules a running daemon built itself, in place of the
/// stubs [`build`] makes from a bare state.
pub struct Mount {
    /// The pairing routes of the gate hosts.
    pub pairing: Router,
    /// The overview's routes of the gate hosts.
    pub overview: Router,
    /// The overview's one route of a session host: a ticket becomes a cookie.
    pub enter: Router,
    /// The consent view and click of the gate hosts.
    pub consent: Router,
    /// Every other path of a session host.
    pub relay: Router,
}

/// The origin listener's router over the stub of every module: a request goes
/// to the gate routes or the session routes by its `Host` header, and a
/// `Host` of no origin gets 403. The origin checks are not in it; see
/// [`mount`].
pub fn build(state: &Arc<GateState>) -> Router {
    let gate = Router::new()
        .merge(pair::router(state))
        .merge(overview::router(Arc::clone(state)))
        .merge(consent::router(Arc::clone(state)));
    let session = relay::router(Arc::clone(state)).merge(overview::enter_router(Arc::clone(state)));
    assemble(state, gate, session)
}

/// The origin listener's whole application for a daemon that built its
/// modules: their routers mounted by host, and every one behind the checks
/// and headers of [`origin::checked`], so no route is served without them.
pub fn mount(state: &Arc<GateState>, parts: Mount, credentials: Arc<dyn Credentials>) -> Router {
    let gate = Router::new()
        .merge(parts.pairing)
        .merge(parts.overview)
        .merge(parts.consent);
    let session = parts.relay.merge(parts.enter);
    origin::checked(assemble(state, gate, session), state, credentials)
}

fn assemble(state: &Arc<GateState>, routes: Router, session: Router) -> Router {
    let gate = Router::new()
        .merge(origin::router(Arc::clone(state)))
        .merge(routes);
    let table = Dispatch {
        hosts: Arc::clone(&state.hosts),
        gate,
        session,
    };
    Router::new().fallback(dispatch).with_state(table)
}

async fn dispatch(State(table): State<Dispatch>, mut request: Request) -> Response {
    let kind = request
        .headers()
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .map_or(HostKind::Unknown, |host| table.hosts.classify(host));
    let target = match &kind {
        HostKind::Gate | HostKind::Localhost | HostKind::Allowed => table.gate,
        HostKind::Session(label) => {
            request.extensions_mut().insert(SessionHost(label.clone()));
            table.session
        }
        HostKind::Unknown => return StatusCode::FORBIDDEN.into_response(),
    };
    request.extensions_mut().insert(kind);
    let Ok(response) = target.oneshot(request).await;
    response
}

#[cfg(test)]
mod tests {
    use axum::body::Body;

    use super::*;

    async fn status(host: Option<&str>, path: &str) -> StatusCode {
        let mut request = Request::builder().uri(path);
        if let Some(host) = host {
            request = request.header(HOST, host);
        }
        let request = request.body(Body::empty()).expect("request");
        let Ok(response) = build(&Arc::new(GateState::unwired()))
            .oneshot(request)
            .await;
        response.status()
    }

    #[tokio::test]
    async fn a_gate_host_reaches_the_gate_routes() {
        for host in [
            "hex-gate.localhost:7741",
            "localhost:7741",
            "HEX-GATE.localhost:7741",
        ] {
            assert_eq!(
                status(Some(host), "/").await,
                StatusCode::UNAUTHORIZED,
                "{host}"
            );
            assert_eq!(
                status(Some(host), "/nowhere").await,
                StatusCode::NOT_FOUND,
                "{host}"
            );
        }
    }

    #[tokio::test]
    async fn a_session_host_reaches_the_relay_not_the_gate_routes() {
        let host = Some("s-01abc.hex-gate.localhost:7741");
        assert_eq!(
            status(host, "/r/anything").await,
            StatusCode::NOT_IMPLEMENTED
        );
        assert_eq!(status(host, "/_gate/enter").await, StatusCode::UNAUTHORIZED);
    }

    /// A router whose one route answers `code`.
    fn answering(path: &str, code: StatusCode) -> Router {
        Router::new().route(path, any(move || async move { code }))
    }

    fn mounted() -> Router {
        let state = Arc::new(GateState::unwired());
        let parts = Mount {
            pairing: answering("/pair", StatusCode::ACCEPTED),
            overview: answering("/", StatusCode::OK),
            enter: answering("/_gate/enter", StatusCode::CREATED),
            consent: answering("/confirm", StatusCode::RESET_CONTENT),
            relay: Router::new().fallback(|| async { StatusCode::IM_A_TEAPOT }),
        };
        mount(&state, parts, Arc::new(origin::NoCredentials))
    }

    async fn get(app: &Router, host: &str, path: &str, site: Option<&str>) -> Response {
        let mut request = Request::builder().uri(path).header(HOST, host);
        if let Some(site) = site {
            request = request.header("sec-fetch-site", site);
        }
        let request = request.body(Body::empty()).expect("request");
        let Ok(response) = app.clone().oneshot(request).await;
        response
    }

    #[tokio::test]
    async fn a_mounted_router_is_reached_by_host_behind_the_origin_checks() {
        let app = mounted();
        let gate = "hex-gate.localhost:7741";
        let session = "s-01abc.hex-gate.localhost:7741";
        for (host, path, want) in [
            (gate, "/pair", StatusCode::ACCEPTED),
            (gate, "/", StatusCode::OK),
            (gate, "/confirm", StatusCode::RESET_CONTENT),
            (gate, "/_gate/probe?n=abc", StatusCode::OK),
            (gate, "/nowhere", StatusCode::NOT_FOUND),
            (session, "/anything", StatusCode::IM_A_TEAPOT),
            (session, "/_gate/enter", StatusCode::CREATED),
            // A path of the gate host is the relay's on a session host.
            (session, "/pair", StatusCode::IM_A_TEAPOT),
            ("evil.example:7741", "/pair", StatusCode::FORBIDDEN),
        ] {
            let response = get(&app, host, path, None).await;
            assert_eq!(response.status(), want, "{host}{path}");
            // The headers are the origin layer's, on every answer.
            assert_eq!(
                response
                    .headers()
                    .get("x-content-type-options")
                    .map(axum::http::HeaderValue::as_bytes),
                Some(&b"nosniff"[..]),
                "{host}{path}"
            );
        }
        let response = get(&app, gate, "/pair", Some("cross-site")).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn a_host_of_no_origin_is_refused() {
        for host in [
            None,
            Some("evil.example:7741"),
            Some("hex-gate.localhost"),
            Some("hex-gate.localhost:7742"),
            Some("s-.hex-gate.localhost:7741"),
            Some("x.s-abc.hex-gate.localhost:7741"),
        ] {
            assert_eq!(status(host, "/").await, StatusCode::FORBIDDEN, "{host:?}");
        }
    }
}
