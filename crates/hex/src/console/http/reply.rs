//! Responses of the HTTP server: failures as values, rendered by `Accept`,
//! and the headers every response carries.

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use axum::Json;
use axum::body::{Body, Bytes};
use axum::http::header::{
    ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_SECURITY_POLICY,
    CONTENT_TYPE, HeaderName, HeaderValue, REFERRER_POLICY, VARY, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use crate::console::ConsoleState;
use crate::console::diagram::frame;
use crate::console::error::Error;

pub(super) const CORP: HeaderName = HeaderName::from_static("cross-origin-resource-policy");
const COOP: HeaderName = HeaderName::from_static("cross-origin-opener-policy");

/// A refusal a handler or a check returned; [`seal`] renders it by `Accept`.
#[derive(Clone)]
struct Refusal {
    status: StatusCode,
    error: Error,
}

/// A failed response with the status of the error's class. Handlers return
/// this and never render an error body themselves, so every refusal follows
/// the same JSON-or-page rule.
#[must_use]
pub fn failure(error: Error) -> Response {
    let status = StatusCode::from_u16(error.class.http_status())
        .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    refuse(status, error)
}

/// A failed response with an explicit status (413 and 431 have no class of their own).
pub(super) fn refuse(status: StatusCode, error: Error) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    response.extensions_mut().insert(Refusal { status, error });
    response
}

fn page(status: StatusCode, error: &Error) -> Response {
    let hint = error
        .hint
        .as_deref()
        .map_or_else(String::new, |hint| format!("<p>{}</p>", escape(hint)));
    let body = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{class}</title></head>\
         <body><h1>{code} {class}</h1><p>{message}</p>{hint}</body></html>",
        class = error.class,
        code = status.as_u16(),
        message = escape(&error.message),
    );
    (status, Html(body)).into_response()
}

pub(super) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Content types worth compressing: the pages, scripts, styles and SVG the console serves.
const ENCODABLE: [&str; 4] = ["text/html", "text/javascript", "text/css", "image/svg+xml"];
/// Largest body held to be compressed; a larger one is a 500, never sent whole.
const ENCODE_MAX: usize = 32 * 1024 * 1024;
/// Zstd level: the 3 default, fast enough per request and near the best ratio per CPU.
const ZSTD_LEVEL: i32 = 3;

/// Gzip level: the zlib default, a good ratio for text at a modest CPU cost.
const GZIP_LEVEL: u32 = 6;

/// A content coding the console can send.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Coding {
    Zstd,
    Gzip,
}

impl Coding {
    pub(super) const fn token(self) -> &'static str {
        match self {
            Self::Zstd => "zstd",
            Self::Gzip => "gzip",
        }
    }

    pub(super) fn compress(self, plain: &[u8]) -> Option<Vec<u8>> {
        match self {
            Self::Zstd => zstd::bulk::compress(plain, ZSTD_LEVEL).ok(),
            Self::Gzip => {
                let mut gzip =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(GZIP_LEVEL));
                gzip.write_all(plain).ok()?;
                gzip.finish().ok()
            }
        }
    }
}

/// Compressed hashed assets by path and coding, so each embedded file is
/// compressed once per coding. Only a 200 for `/assets/` lands here, and the
/// handler answers 200 for the embedded files alone, so the map is bounded by
/// their count times the codings.
static ASSETS: LazyLock<Mutex<HashMap<(Coding, String), Bytes>>> = LazyLock::new(Mutex::default);

/// Whether the request's `Accept-Encoding` offers `coding`: named with a
/// non-zero weight, or, with `star`, not named and covered by a `*` of non-zero
/// weight. The `/assets/` negotiation passes `false` and sends a coding only to
/// a client that names it; a named refusal beats `*`.
fn accepts(headers: &HeaderMap, coding: Coding, star: bool) -> bool {
    let (mut named, mut offered, mut covered) = (false, false, false);
    let items = headers
        .get_all(ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','));
    for item in items {
        let mut parts = item.split(';');
        let name = parts.next().map_or("", str::trim);
        let refused = parts.any(|param| {
            param
                .trim()
                .strip_prefix("q=")
                .and_then(|weight| weight.trim().parse::<f32>().ok())
                .is_some_and(|weight| weight <= 0.0)
        });
        if name.eq_ignore_ascii_case(coding.token()) {
            named = true;
            offered |= !refused;
        } else if name == "*" {
            covered |= !refused;
        }
    }
    offered || (star && !named && covered)
}

/// The coding to answer with: zstd when the client takes it, else gzip (the
/// only one `WebKit` offers), else none.
pub(super) fn negotiate(headers: &HeaderMap) -> Option<Coding> {
    [Coding::Zstd, Coding::Gzip]
        .into_iter()
        .find(|coding| accepts(headers, *coding, false))
}

/// [`negotiate`] for the `/d/` frame files, where a `*` covers a coding the
/// request does not list.
pub(super) fn frame_coding(headers: &HeaderMap) -> Option<Coding> {
    [Coding::Zstd, Coding::Gzip]
        .into_iter()
        .find(|coding| accepts(headers, *coding, true))
}

type GzipCell = Arc<OnceLock<Option<Bytes>>>;

/// Gzip transcodes of the frame files by `/d/<h>/<file>` path. A cell is made
/// on the first request that needs it, so the 80 ms transcode runs once per file.
static FRAME_GZIP: LazyLock<Mutex<HashMap<String, GzipCell>>> = LazyLock::new(Mutex::default);

/// The gzip -6 transcode for `path`, made on the first call and kept. `plain`
/// runs only on that first call, so a cache hit decodes nothing. Blocks for the
/// decode and the transcode: call it off the async threads.
pub(super) fn frame_gzip(path: &str, plain: impl FnOnce() -> Option<Vec<u8>>) -> Option<Bytes> {
    let cell = Arc::clone(
        FRAME_GZIP
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(path.to_owned())
            .or_default(),
    );
    cell.get_or_init(|| {
        let plain = plain()?;
        Coding::Gzip.compress(&plain).map(Bytes::from)
    })
    .clone()
}

/// Adds `Vary: Accept-Encoding` to a 200 of an encodable type and, when a
/// coding was negotiated, sends the body compressed with that
/// `Content-Encoding`. Any other response, and one already encoded, passes
/// untouched. A `/d/` reply is never compressed here (its handler encodes it)
/// and always varies, a refusal included.
pub(super) async fn encode(mut response: Response, coding: Option<Coding>, path: &str) -> Response {
    if path.starts_with("/d/") {
        if !response.headers().contains_key(VARY) {
            response
                .headers_mut()
                .append(VARY, HeaderValue::from_static("Accept-Encoding"));
        }
        return response;
    }
    let encodable = response.status() == StatusCode::OK
        && !response.headers().contains_key(CONTENT_ENCODING)
        && response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| ENCODABLE.iter().any(|kind| value.starts_with(kind)));
    if !encodable {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    parts
        .headers
        .append(VARY, HeaderValue::from_static("Accept-Encoding"));
    let Some(coding) = coding else {
        return Response::from_parts(parts, body);
    };
    let is_asset = path.starts_with("/assets/");
    let cached = if is_asset {
        ASSETS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(coding, path.to_owned()))
            .cloned()
    } else {
        None
    };
    let packed = if let Some(packed) = cached {
        packed
    } else {
        let Ok(plain) = axum::body::to_bytes(body, ENCODE_MAX).await else {
            return failure(Error::internal(
                "the response body is too large to compress",
            ));
        };
        let source = plain.clone();
        let compressed = tokio::task::spawn_blocking(move || coding.compress(&source)).await;
        // An encoder fault sends the plain body: the client gets the content, only larger.
        let Ok(Some(packed)) = compressed else {
            parts.headers.remove(CONTENT_LENGTH);
            return Response::from_parts(parts, Body::from(plain));
        };
        let packed = Bytes::from(packed);
        if is_asset {
            ASSETS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert((coding, path.to_owned()), packed.clone());
        }
        packed
    };
    parts.headers.remove(CONTENT_LENGTH);
    parts
        .headers
        .insert(CONTENT_ENCODING, HeaderValue::from_static(coding.token()));
    Response::from_parts(parts, Body::from(packed))
}

/// Whether `host` can stand in a CSP host-source: a name of letters, digits,
/// `-` and `.` and an optional `:port` of digits, so no `_` and no IPv6
/// literal. `hex mcp` refuses an `--allowed-host` that fails this at start.
#[must_use]
pub fn host_usable(host: &str) -> bool {
    let (name, port) = host
        .split_once(':')
        .map_or((host, None), |(n, p)| (n, Some(p)));
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-".contains(&byte))
        && port.is_none_or(|p| !p.is_empty() && p.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The `host:port` names the console answers to: the two loopback names, then
/// each `--allowed-host`. The page `frame-src` and the frame's own policy read
/// this one list, so the two cannot name different hosts. `None` when an
/// allowed host holds anything outside host[:port] characters: such a name
/// spliced into a policy would add directives, so no policy is built from it.
pub(super) fn console_hosts(console: &ConsoleState) -> Option<Vec<String>> {
    let port = console.port();
    let allowed = &console.config.allowed_hosts;
    allowed.iter().all(|host| host_usable(host)).then(|| {
        [format!("127.0.0.1:{port}"), format!("localhost:{port}")]
            .into_iter()
            .chain(allowed.iter().cloned())
            .collect()
    })
}

/// The exact page policy for the console: the base policy, and the
/// `frame-src` of the served frame when there is one. `None` when the policy
/// cannot be built or is not a header value; [`seal`] then refuses the page.
async fn csp(console: &ConsoleState) -> Option<HeaderValue> {
    let port = console.port();
    let hosts = console_hosts(console)?;
    let frames = frame::frame_hash_async()
        .await
        .map_or_else(String::new, |hash| {
            let files: Vec<String> = hosts
                .iter()
                .map(|host| format!("http://{host}/d/{hash}/frame.html"))
                .collect();
            format!(" frame-src {};", files.join(" "))
        });
    HeaderValue::from_str(&format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; connect-src 'self' ws://127.0.0.1:{port} ws://localhost:{port}; \
         base-uri 'none'; form-action 'none';{frames} frame-ancestors 'none'; \
         require-trusted-types-for 'script'; trusted-types hex-morph"
    ))
    .ok()
}

/// Renders a refusal by `Accept` and adds the floor headers. A header the
/// handler already set stays: hashed assets are `immutable`, `/f/*.svg`
/// carries `sandbox`, the frame scripts are `cross-origin`. A refusal keeps
/// the `Vary` it arrived with. An HTML reply whose page policy cannot be
/// built becomes an empty 500: a page is never sent without its policy.
pub(super) async fn seal(
    mut response: Response,
    accept_json: bool,
    console: &ConsoleState,
) -> Response {
    if let Some(Refusal { status, error }) = response.extensions_mut().remove::<Refusal>() {
        let vary = response.headers().get(VARY).cloned();
        response = if accept_json {
            (status, Json(error.to_body())).into_response()
        } else {
            page(status, &error)
        };
        if let Some(vary) = vary {
            response.headers_mut().insert(VARY, vary);
        }
    }
    let is_html = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/html"));
    let policy = if is_html && !response.headers().contains_key(CONTENT_SECURITY_POLICY) {
        let policy = csp(console).await;
        if policy.is_none() {
            response = Response::new(Body::empty());
            *response.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
        }
        policy
    } else {
        None
    };
    let headers = response.headers_mut();
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    if !headers.contains_key(CORP) {
        headers.insert(CORP, HeaderValue::from_static("same-origin"));
    }
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    if !headers.contains_key(CACHE_CONTROL) {
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    if is_html {
        headers.insert(COOP, HeaderValue::from_static("same-origin"));
        if let Some(value) = policy {
            headers.insert(CONTENT_SECURITY_POLICY, value);
        }
    }
    // One request per connection: the header read time then covers every request.
    if !headers.contains_key(header::CONNECTION) {
        headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    }
    response
}
