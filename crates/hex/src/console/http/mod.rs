//! The HTTP server: loopback bind, `Host` and `Origin` checks, response
//! headers, limits and the route table. The route classes come from
//! [`super::routes`]; nothing here decides a class itself.
//!
//! Every request passes [`guard`]: the checks, the credential of its route
//! class, the limits, the handler, then the headers. The credential comes
//! before the connection slot and the hook body, so a request without one
//! uses neither. A handler returns [`failure`] for a refusal and never renders
//! an error body. Handlers of other pipelines (views, socket) plug in as an
//! arm of [`dispatch`]; a route without an arm answers 404.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{FromRequestParts, Request, State, WebSocketUpgrade};
use axum::http::header::{ACCEPT, HOST, ORIGIN};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::any_service;
use tokio::sync::Semaphore;

use super::ConsoleState;
use super::diagram::frame;
use super::error::Error;
use super::routes::{self, Route, RouteClass};

mod auth;
mod conn;
mod handlers;
mod reply;
pub(crate) mod safe;
#[cfg(test)]
mod tests;

pub use auth::{Clock, Credentials};
pub use conn::{Guarded, Listener, bind, serve};
pub use reply::{failure, host_usable};

/// Request headers over this many bytes are refused with 431 (C-3039).
const HEADER_MAX: usize = 16 * 1024;
/// A `/hook/v1` request body over this many bytes is refused with 413 (C-3039).
const HOOK_BODY_MAX: usize = 64 * 1024;
/// Authenticated HTTP requests served at once; each has its own connection (C-3039).
const HTTP_SLOTS: usize = 32;

struct Http {
    console: Arc<ConsoleState>,
    credentials: Arc<Credentials>,
    slots: Arc<Semaphore>,
}

/// The router of the console with fresh credentials, for callers that never
/// mint a link.
pub fn router(state: Arc<ConsoleState>) -> Router {
    router_with(state, Arc::new(Credentials::new()))
}

/// The router of the console, with every check in front of every route.
pub fn router_with(state: Arc<ConsoleState>, credentials: Arc<Credentials>) -> Router {
    build(state, credentials, Arc::new(Semaphore::new(HTTP_SLOTS)))
}

fn build(
    console: Arc<ConsoleState>,
    credentials: Arc<Credentials>,
    slots: Arc<Semaphore>,
) -> Router {
    // The first hash decodes ~2.9 MB of zstd: do it now on a blocking thread so a
    // request never pays for it on a worker. Detached on purpose: the result is
    // the cache, and a request that beats it waits through `frame_hash_async`.
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        drop(runtime.spawn_blocking(frame::frame_hash));
    }
    let http = Arc::new(Http {
        console,
        credentials,
        slots,
    });
    Router::new()
        .route(
            "/gate/v1/{*rest}",
            any_service(super::gate::router(Arc::clone(&http.console))),
        )
        .fallback(dispatch)
        .with_state(Arc::clone(&http))
        .layer(middleware::from_fn_with_state(http, guard))
}

/// The handler of a recognised route.
async fn dispatch(State(http): State<Arc<Http>>, request: Request) -> Response {
    match routes::parse(request.uri().path()) {
        Some(Route::Auth) => auth::exchange(
            &http.credentials,
            request.uri().query(),
            http.console.port(),
        ),
        // `/gate/v1/*` is mounted on the router and never reaches this fallback.
        Some(Route::Gate { .. }) | None => failure(Error::not_found("no such route")),
        Some(Route::Healthz) => handlers::healthz(&http.console),
        Some(Route::Asset { hash, file }) => handlers::asset(&hash, &file),
        Some(Route::Frame { hash, file }) => {
            let query = request.uri().query().is_some();
            handlers::frame_file(&http.console, &hash, &file, query, request.headers()).await
        }
        Some(Route::File { path }) => handlers::file(&http.console, path).await,
        Some(
            route @ (Route::Home
            | Route::Inbox
            | Route::InboxItem { .. }
            | Route::Activity
            | Route::Record { .. }
            | Route::RecordThreads { .. }
            | Route::RecordDag { .. }
            | Route::RecordStep { .. }
            | Route::RecordReview { .. }
            | Route::Thread { .. }),
        ) => handlers::view(&http.console, route).await,
        Some(Route::Records { .. }) => {
            let query = request.uri().query().unwrap_or_default().to_owned();
            handlers::view(&http.console, Route::Records { query }).await
        }
        Some(Route::Gallery { .. }) => {
            let ws = request.uri().query() == Some("ws=1");
            handlers::view(&http.console, Route::Gallery { ws }).await
        }
        Some(Route::Hook { rest }) => handlers::hook(&http.console, &rest, request).await,
        Some(Route::Ws) => socket(&http.console, request, false).await,
    }
}

/// The router of the session routes the gate relays: the views, files, assets
/// and `ws/v1` of the console with no cookie, no `Host` or `Origin` check and no
/// link. The caller has checked the bearer and the `Origin` before it nests this
/// router, and the pages carry the paired credential, the socket acks input `policy`.
pub fn relayed(console: Arc<ConsoleState>) -> Router {
    Router::new()
        .fallback(dispatch_relayed)
        .with_state(Arc::clone(&console))
        .layer(middleware::from_fn_with_state(console, seal_relayed))
}

/// Renders a refusal by `Accept` and adds the floor headers, as [`guard`] does.
async fn seal_relayed(
    State(console): State<Arc<ConsoleState>>,
    request: Request,
    next: Next,
) -> Response {
    let accept_json = accepts_json(request.headers());
    reply::seal(next.run(request).await, accept_json, &console).await
}

async fn dispatch_relayed(State(console): State<Arc<ConsoleState>>, request: Request) -> Response {
    match routes::parse(request.uri().path()) {
        Some(Route::Asset { hash, file }) => handlers::asset(&hash, &file),
        Some(Route::File { path }) => handlers::file(&console, path).await,
        Some(
            route @ (Route::Home
            | Route::Inbox
            | Route::InboxItem { .. }
            | Route::Activity
            | Route::Record { .. }
            | Route::RecordThreads { .. }
            | Route::RecordDag { .. }
            | Route::RecordStep { .. }
            | Route::RecordReview { .. }
            | Route::Thread { .. }),
        ) => handlers::relayed_view(&console, route).await,
        Some(Route::Records { .. }) => {
            let query = request.uri().query().unwrap_or_default().to_owned();
            handlers::relayed_view(&console, Route::Records { query }).await
        }
        Some(Route::Ws) => socket(&console, request, true).await,
        _ => failure(Error::not_found("no such route")),
    }
}

/// Extracts the upgrade from the request and hands it to the socket endpoint.
async fn socket(console: &Arc<ConsoleState>, request: Request, relayed: bool) -> Response {
    let (mut parts, _body) = request.into_parts();
    match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
        Ok(upgrade) => {
            let console = State(Arc::clone(console));
            if relayed {
                super::ws::upgrade_relayed(console, upgrade).await
            } else {
                super::ws::upgrade(console, upgrade).await
            }
        }
        Err(_) => failure(Error::invalid_input("the request is not a socket upgrade")),
    }
}

fn accepts_json(headers: &HeaderMap) -> bool {
    headers
        .get(ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("application/json"))
}

fn header_bytes(request: &Request) -> usize {
    request
        .headers()
        .iter()
        .map(|(name, value)| name.as_str().len() + value.len() + 4)
        .sum::<usize>()
        + request.uri().to_string().len()
}

/// `Host` must be the loopback name with the bound port, or an allowed host.
fn host_allowed(console: &ConsoleState, host: &str) -> bool {
    let port = console.port();
    host == format!("127.0.0.1:{port}")
        || host == format!("localhost:{port}")
        || console
            .config
            .allowed_hosts
            .iter()
            .any(|allowed| allowed == host)
}

/// The checks of C-3082 that stop rebinding and cross-site requests.
fn browser_checks(headers: &HeaderMap, host: &str, needs_origin: bool) -> Result<(), Error> {
    let origin = headers
        .get(ORIGIN)
        .map(|value| value.to_str().unwrap_or(""));
    match origin {
        Some(origin) if origin != format!("http://{host}") => {
            return Err(Error::policy("the Origin does not match the Host"));
        }
        None if needs_origin => return Err(Error::policy("the socket upgrade needs an Origin")),
        _ => {}
    }
    match headers
        .get("sec-fetch-site")
        .map(|value| value.to_str().unwrap_or(""))
    {
        Some("same-origin" | "none") | None => Ok(()),
        Some(_) => Err(Error::policy("the request is cross-site")),
    }
}

/// Reads the body of a hook request under its limit.
async fn limited(request: Request) -> Result<Request, Response> {
    let too_large = || {
        reply::refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            Error::invalid_input("the request body is over 64 KiB"),
        )
    };
    let declared = request
        .headers()
        .get(axum::http::header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok());
    if declared.is_some_and(|length| length > HOOK_BODY_MAX) {
        return Err(too_large());
    }
    let (parts, body) = request.into_parts();
    let bytes = axum::body::to_bytes(body, HOOK_BODY_MAX)
        .await
        .map_err(|_| too_large())?;
    Ok(Request::from_parts(parts, Body::from(bytes)))
}

async fn guard(State(http): State<Arc<Http>>, request: Request, next: Next) -> Response {
    let accept_json = accepts_json(request.headers());
    let coding = reply::negotiate(request.headers());
    let path = request.uri().path().to_owned();
    // Under `test-seams` every request leaves a stderr line, so an e2e test can prove a request never arrived.
    #[cfg(feature = "test-seams")]
    tracing::info!(target: "hex::request", path = %path);
    let response = checked(&http, request, next).await;
    reply::seal(
        reply::encode(response, coding, &path).await,
        accept_json,
        &http.console,
    )
    .await
}

async fn checked(http: &Http, request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !host_allowed(&http.console, &host) {
        return failure(Error::policy("the Host is not this console's address"));
    }
    if header_bytes(&request) > HEADER_MAX {
        return reply::refuse(
            StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE,
            Error::invalid_input("the request headers are over 16 KiB"),
        );
    }
    let route = routes::parse(request.uri().path());
    let class = route.as_ref().map(Route::class);
    let browser = matches!(class, Some(RouteClass::Read | RouteClass::Input));
    if browser
        && let Err(error) = browser_checks(request.headers(), &host, route == Some(Route::Ws))
    {
        return failure(error);
    }
    let port = http.console.port();
    let credential_ok = match class {
        Some(RouteClass::Read | RouteClass::Input) => {
            http.credentials.has_cookie(request.headers(), port)
        }
        Some(RouteClass::Hook) => http.credentials.has_hook_secret(request.headers()),
        _ => true,
    };
    if !credential_ok {
        return auth::unauthorized(match class {
            Some(RouteClass::Hook) => "the hook secret",
            _ => "the session cookie",
        });
    }
    let _slot = if browser {
        match Arc::clone(&http.slots).try_acquire_owned() {
            Ok(permit) => Some(permit),
            Err(_) => return failure(Error::unavailable("too many open connections")),
        }
    } else {
        None
    };
    let request = if class == Some(RouteClass::Hook) {
        match limited(request).await {
            Ok(request) => request,
            Err(refusal) => return refusal,
        }
    } else {
        request
    };
    next.run(request).await
}
