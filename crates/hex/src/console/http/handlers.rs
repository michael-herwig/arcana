//! Handlers of the routes this server owns: assets, `/healthz`, `/f/`, the
//! view routes with the path check of `/r/`, and the hook routes.

use std::fmt::Write as _;
use std::sync::Arc;

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::Request;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_ENCODING, CONTENT_SECURITY_POLICY, CONTENT_TYPE, LOCATION, VARY,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use super::reply::{self, Coding};
use super::{HOOK_BODY_MAX, failure, safe};
use crate::console::diagram::frame;
use crate::console::error::Error;
use crate::console::model::HookInput;
use crate::console::routes::Route;
use crate::console::{ConsoleState, gate, ingest, model, views};

/// Runs blocking file or git work off the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err(Error::internal("the request task failed")))
}

fn asset_type(file: &str) -> &'static str {
    match file.rsplit('.').next().unwrap_or("") {
        "js" => "text/javascript",
        "css" => "text/css",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// `/assets/<hash>/<file>`: only the hash `asset_url` gives for the embedded
/// file answers, so an old hash is a 404 and every hit may be cached for ever.
pub(super) fn asset(hash: &str, file: &str) -> Response {
    let current = hex_ui::asset_url(file);
    if current.as_deref() != Some(format!("/assets/{hash}/{file}").as_str()) {
        return failure(Error::not_found("no such asset"));
    }
    let Some(embedded) = hex_ui::Assets::get(file) else {
        return failure(Error::not_found("no such asset"));
    };
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, asset_type(file)),
            (CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        embedded.data.into_owned(),
    )
        .into_response()
}

/// The embedded zstd bytes of a frame file, sent as they are. Under `test-seams`
/// the override replaces `frame.html` and `boot.js`, whose stored bytes then no
/// longer match what is served.
fn stored_zst(file: &str) -> Option<&'static [u8]> {
    if file != "mermaid.js" && frame::overridden() {
        return None;
    }
    match file {
        "frame.html" => Some(hex_ui::frame::FRAME_HTML_ZST),
        "mermaid.js" => Some(hex_ui::frame::MERMAID_JS_ZST),
        "boot.js" => Some(hex_ui::frame::BOOT_JS_ZST),
        _ => None,
    }
}

/// The body of a frame file and the coding it is in. Only the requested file is
/// decoded, and a gzip hit decodes nothing. Decoding and the transcode are CPU
/// work, so callers run this off the async threads.
fn frame_body(
    file: &str,
    path: &str,
    wanted: Option<Coding>,
) -> Result<(Bytes, Option<Coding>), Error> {
    if wanted == Some(Coding::Zstd)
        && let Some(stored) = stored_zst(file)
    {
        return Ok((Bytes::from_static(stored), wanted));
    }
    if wanted == Some(Coding::Gzip)
        && let Some(bytes) = reply::frame_gzip(path, || frame::served_file(file).ok())
    {
        return Ok((bytes, wanted));
    }
    let plain =
        frame::served_file(file).map_err(|_| Error::internal("the frame files do not load"))?;
    // A failed encoder sends the plain file: the client gets the content, only larger.
    if wanted == Some(Coding::Zstd)
        && let Some(packed) = Coding::Zstd.compress(&plain)
    {
        return Ok((Bytes::from(packed), wanted));
    }
    Ok((Bytes::from(plain), None))
}

/// The policy of `frame.html`: scripts only from this frame's own path, no
/// connection, no network of any kind, framed only by the console's pages, and
/// an opaque origin even when opened at top level. `None` when a configured
/// host is not a plain host[:port], so the frame is never served without it.
fn frame_csp(console: &ConsoleState, hash: &str) -> Option<String> {
    let hosts = reply::console_hosts(console)?;
    let scripts: Vec<String> = hosts
        .iter()
        .map(|host| format!("http://{host}/d/{hash}/"))
        .collect();
    let ancestors: Vec<String> = hosts.iter().map(|host| format!("http://{host}")).collect();
    Some(format!(
        "default-src 'none'; script-src {}; style-src 'unsafe-inline'; img-src data:; \
         font-src 'none'; connect-src 'none'; base-uri 'none'; form-action 'none'; \
         frame-ancestors {}; sandbox allow-scripts",
        scripts.join(" "),
        ancestors.join(" "),
    ))
}

/// `/d/<hash>/<file>`: a frame file, with no credential. Only the served
/// frame's hash answers and a query never does, so the path carries no data
/// and every hit may be cached for ever. The reply sets its own encoding
/// and headers.
pub(super) async fn frame_file(
    console: &ConsoleState,
    hash: &str,
    file: &str,
    has_query: bool,
    headers: &HeaderMap,
) -> Response {
    if has_query || frame::frame_hash_async().await.as_deref() != Some(hash) {
        return failure(Error::not_found("no such frame file"));
    }
    let (name, path) = (file.to_owned(), format!("/d/{hash}/{file}"));
    let wanted = reply::frame_coding(headers);
    let (body, coding) = match blocking(move || frame_body(&name, &path, wanted)).await {
        Ok(done) => done,
        Err(error) => return failure(error),
    };
    let mut response = (StatusCode::OK, body).into_response();
    let out = response.headers_mut();
    out.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    out.insert(VARY, HeaderValue::from_static("Accept-Encoding"));
    if let Some(coding) = coding {
        out.insert(CONTENT_ENCODING, HeaderValue::from_static(coding.token()));
    }
    if file == "frame.html" {
        let Some(Ok(policy)) = frame_csp(console, hash).map(|text| HeaderValue::from_str(&text))
        else {
            return failure(Error::internal("the frame policy is not a header value"));
        };
        out.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        out.insert(CONTENT_SECURITY_POLICY, policy);
        out.insert(
            HeaderName::from_static("x-dns-prefetch-control"),
            HeaderValue::from_static("off"),
        );
    } else {
        out.insert(CONTENT_TYPE, HeaderValue::from_static("text/javascript"));
        out.insert(reply::CORP, HeaderValue::from_static("cross-origin"));
    }
    response
}

/// `/healthz`: what the doctor and the views read about this server.
pub(super) fn healthz(console: &ConsoleState) -> Response {
    let session = console.session.snapshot();
    Json(json!({
        "schema_version": model::SCHEMA_VERSION,
        "server_id": console.config.server_id,
        "epoch": console.config.epoch,
        "port": console.port(),
        "session_id": session.session_id,
        "bound": session.bound,
        "state": session.state,
        "last_hook_seen": session.last_hook_seen,
        "read_only": console.config.read_only,
        "ingest_dropped": console.session.dropped(),
        "idle_rung": console.idle_rung().as_str(),
        "gate": gate::health::snapshot(),
    }))
    .into_response()
}

/// `/f/<path>`: a repository image; an SVG is sandboxed so its script never runs.
pub(super) async fn file(console: &ConsoleState, raw: String) -> Response {
    let root = console.config.worktree.clone();
    match blocking(move || safe::read_image(&root, &raw)).await {
        Ok((bytes, content_type)) => {
            let mut response =
                (StatusCode::OK, [(CONTENT_TYPE, content_type)], bytes).into_response();
            if content_type == "image/svg+xml" {
                response
                    .headers_mut()
                    .insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox"));
            }
            response
        }
        Err(error) => failure(error),
    }
}

/// The record page that holds thread `id`, at the thread's own anchor.
fn thread_location(console: &ConsoleState, id: &str) -> Result<String, Error> {
    let thread = console.comments.thread(id)?;
    safe::resolve(&console.config.worktree, &thread.record, safe::Kind::Record)?;
    let mut path = String::new();
    for byte in thread.record.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            path.push(char::from(byte));
        } else {
            // Writing to a String cannot fail.
            let _ = write!(path, "%{byte:02X}");
        }
    }
    Ok(format!("/r/{path}#thread-{}", thread.id))
}

/// A `303` to `location`, a path on this console.
fn redirect(location: &str) -> Response {
    let Ok(value) = HeaderValue::from_str(location) else {
        return failure(Error::internal("the redirect target is not a header value"));
    };
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::SEE_OTHER;
    response.headers_mut().insert(LOCATION, value);
    response
}

/// A view route: the page of [`views::page`]. A record route resolves and
/// authorises its path first, so a link, an ignored file or a traversal never
/// reaches the view.
pub(super) async fn view(console: &Arc<ConsoleState>, route: Route) -> Response {
    page_of(console, route, false).await
}

/// [`view`] for the relayed surface: the shell is the gate-fronted, paired one.
pub(super) async fn relayed_view(console: &Arc<ConsoleState>, route: Route) -> Response {
    page_of(console, route, true).await
}

/// The shell opening of the loopback page, and what the relayed page has instead.
const LINK_BODY: &str = "<body data-hex-credential=\"link\">";
const PAIRED_BODY: &str = "<body data-hex-gate=\"1\" data-hex-credential=\"paired\">";

async fn page_of(console: &Arc<ConsoleState>, route: Route, relayed: bool) -> Response {
    let state = Arc::clone(console);
    if let Route::Thread { id } = route {
        return match blocking(move || thread_location(&state, &id)).await {
            Ok(location) => redirect(&location),
            Err(error) => failure(error),
        };
    }
    let record = match &route {
        Route::Record { path }
        | Route::RecordThreads { path }
        | Route::RecordDag { path }
        | Route::RecordReview { path }
        | Route::RecordStep { path, .. } => Some(path.clone()),
        _ => None,
    };
    let built = blocking(move || {
        if let Some(raw) = record {
            safe::resolve(&state.config.worktree, &raw, safe::Kind::Record)?;
        }
        views::page(route, &state)
    })
    .await;
    let page = match built {
        Ok(page) if relayed => relay(&page.0),
        Ok(page) => Ok(page.0),
        Err(error) => Err(error),
    };
    match page {
        Ok(html) => (
            StatusCode::OK,
            [(CONTENT_TYPE, "text/html; charset=utf-8")],
            html,
        )
            .into_response(),
        Err(error) => failure(error),
    }
}

/// Swaps the credential marker of a page for the relayed one. A page without
/// the loopback marker is refused, so a relayed surface never serves a `link` shell.
fn relay(html: &str) -> Result<String, Error> {
    if html.contains(LINK_BODY) {
        Ok(html.replacen(LINK_BODY, PAIRED_BODY, 1))
    } else {
        Err(Error::internal("the page has no credential marker"))
    }
}

async fn body_of(request: Request) -> Result<Vec<u8>, Error> {
    axum::body::to_bytes(request.into_body(), HOOK_BODY_MAX)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| Error::invalid_input("the request body could not be read"))
}

/// `/hook/v1/*`: the credential and size were checked before this runs.
pub(super) async fn hook(console: &Arc<ConsoleState>, rest: &str, request: Request) -> Response {
    if request.method() != Method::POST {
        return failure(Error::not_found("no such hook route"));
    }
    match rest {
        "ingest" => ingest_call(console, request).await,
        #[cfg(feature = "test-seams")]
        "test/paired-item" => paired_item(console, request).await,
        _ => failure(Error::not_found("no such hook route")),
    }
}

async fn ingest_call(console: &Arc<ConsoleState>, request: Request) -> Response {
    let input = match body_of(request).await.and_then(|bytes| {
        serde_json::from_slice::<HookInput>(&bytes)
            .map_err(|error| Error::invalid_input(format!("not a hook input: {error}")))
    }) {
        Ok(input) => input,
        Err(error) => return failure(error),
    };
    let state = Arc::clone(console);
    match blocking(move || Ok(ingest(&state, input))).await {
        Ok(output) => output.body().map_or_else(
            || Response::new(Body::empty()),
            |body| Json(Value::Object(body.clone())).into_response(),
        ),
        Err(error) => failure(error),
    }
}

/// `POST /hook/v1/test/paired-item` (feature `test-seams`): creates a pending
/// inbox item credited to a paired browser. Optional JSON body: `record`, `body`.
#[cfg(feature = "test-seams")]
async fn paired_item(console: &Arc<ConsoleState>, request: Request) -> Response {
    use crate::console::inbox::NewItem;
    use crate::console::model::{Credential, InboxKind};

    let given: Value = match body_of(request).await {
        Ok(bytes) if bytes.is_empty() => json!({}),
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(error) => return failure(Error::invalid_input(format!("not JSON: {error}"))),
        },
        Err(error) => return failure(error),
    };
    let text = |key: &str, default: &str| {
        given
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or(default)
            .to_owned()
    };
    let state = Arc::clone(console);
    let item = NewItem {
        id: ulid::Ulid::generate().to_string(),
        kind: InboxKind::Comment,
        record: text("record", "docs/generic.md"),
        anchor_id: None,
        thread: None,
        control: None,
        values: None,
        decision: None,
        class: None,
        proposal: None,
        body: text("body", "from a paired browser"),
        credential: Credential::Paired,
    };
    match blocking(move || state.inbox.create(item)).await {
        Ok(created) => Json(created).into_response(),
        Err(error) => failure(error),
    }
}
