//! The shell every request passes: the `Host` check, the duplicate-cookie
//! rule, the fetch-metadata checks, the body cap, and the headers every
//! response carries.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE, HOST, ORIGIN,
    SET_COOKIE, UPGRADE,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::Limits;
use crate::gate_daemon::state::{AuditLog, GateState, HostKind, Hosts};

/// The one route whose cross-origin refusal is an audited act: a consent is
/// what the human's click means, so a forged one is worth a log line.
const CONSENT_ROUTE: &str = "/api/v1/consent";

/// At most this many cross-origin consent refusals are logged per window.
const REFUSALS_PER_WINDOW: u32 = 16;
const REFUSAL_WINDOW: Duration = Duration::from_secs(60);

/// The cookies that carry a credential: the gate's and a session host's.
const CREDENTIAL_COOKIES: [&str; 2] = ["hex_gate", "hex_gs"];

/// How long a body may take to arrive once the headers are in.
const BODY_DEADLINE: Duration = Duration::from_secs(10);

/// The stored side of the credential cookies, for the duplicate-cookie rule.
pub trait Credentials: Send + Sync {
    /// True when `value` hashes to a stored value of the cookie `name`
    /// (`hex_gate` or `hex_gs`).
    fn is_live(&self, name: &str, value: &str) -> bool;
}

/// No stored credential: every value is unknown.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoCredentials;

impl Credentials for NoCredentials {
    fn is_live(&self, _name: &str, _value: &str) -> bool {
        false
    }
}

#[derive(Clone)]
struct Shell {
    hosts: Arc<dyn Hosts>,
    credentials: Arc<dyn Credentials>,
    audit: Arc<dyn AuditLog>,
    max_body: usize,
    refusals: Arc<Mutex<RefusalWindow>>,
}

impl Shell {
    fn admit_refusal(&self) -> bool {
        let mut window = self.refusals.lock().unwrap_or_else(PoisonError::into_inner);
        window.admit(Instant::now())
    }
}

/// `router` behind the shell. Every module applies this to the routes it
/// serves, so the checks and headers cannot be left off one of them.
pub fn checked(
    router: Router,
    state: &Arc<GateState>,
    credentials: Arc<dyn Credentials>,
) -> Router {
    let shell = Shell {
        hosts: Arc::clone(&state.hosts),
        credentials,
        audit: Arc::clone(&state.audit),
        max_body: Limits::default().max_body_bytes,
        refusals: Arc::new(Mutex::new(RefusalWindow::new())),
    };
    router.layer(middleware::from_fn_with_state(shell, run))
}

/// A refusal in C-3073's `error` object.
pub(super) fn error_response(status: StatusCode, class: &str, message: &str) -> Response {
    let body = json!({"error": {"class": class, "retryable": false, "message": message}});
    (status, axum::Json(body)).into_response()
}

fn forbidden(message: &str) -> Response {
    error_response(StatusCode::FORBIDDEN, "policy", message)
}

/// The one value of a header, or `None` when it is absent, repeated or not
/// text.
fn single<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    match (values.next(), values.next()) {
        (Some(value), None) => value.to_str().ok(),
        _ => None,
    }
}

fn is_gate(kind: &HostKind) -> bool {
    matches!(
        kind,
        HostKind::Gate | HostKind::Localhost | HostKind::Allowed
    )
}

/// The CSP of an HTML page served on `host`.
fn policy(host: &str) -> String {
    format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; connect-src 'self' ws://{host}; base-uri 'none'; form-action 'none'; \
         frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types hex-morph"
    )
}

/// What the duplicate-cookie rule found in a request's `Cookie` headers.
struct Duplicates {
    /// The credential names carried more than once.
    names: Vec<&'static str>,
    /// True when one of those names has no stored value among its copies.
    unmatched: bool,
    /// The `Cookie` line with each such name reduced to its stored value.
    rewritten: Option<String>,
}

fn duplicates(headers: &HeaderMap, credentials: &dyn Credentials) -> Duplicates {
    let pairs: Vec<(&str, &str)> = headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .collect();
    let mut found = Duplicates {
        names: Vec::new(),
        unmatched: false,
        rewritten: None,
    };
    let mut stored: Vec<(&str, &str)> = Vec::new();
    for name in CREDENTIAL_COOKIES {
        let values = pairs.iter().filter(|(n, _)| *n == name).map(|(_, v)| *v);
        if values.clone().count() < 2 {
            continue;
        }
        found.names.push(name);
        match values.into_iter().find(|v| credentials.is_live(name, v)) {
            Some(value) => stored.push((name, value)),
            None => found.unmatched = true,
        }
    }
    if !found.unmatched && !stored.is_empty() {
        let mut kept: Vec<(&str, &str)> = Vec::new();
        for &(name, value) in &pairs {
            match stored.iter().find(|(n, _)| *n == name) {
                Some(chosen) if !kept.contains(chosen) && *chosen == (name, value) => {
                    kept.push(*chosen);
                }
                Some(_) => {}
                None => kept.push((name, value)),
            }
        }
        let joined: Vec<String> = kept.iter().map(|(n, v)| format!("{n}={v}")).collect();
        found.rewritten = Some(joined.join("; "));
    }
    found
}

/// The fetch-metadata verdict on a request that changes state or upgrades.
fn same_origin_only(request: &Request, host: &str, kind: &HostKind) -> bool {
    let headers = request.headers();
    let origin = single(headers, ORIGIN.as_str());
    let site = single(headers, "sec-fetch-site");
    let pair_form = request.method() == Method::POST
        && request.uri().path() == "/pair"
        && is_gate(kind)
        && origin == Some("null")
        && matches!(site, Some("cross-site" | "none"))
        && single(headers, "sec-fetch-mode") == Some("navigate");
    let own = origin.is_some_and(|origin| {
        origin
            .strip_prefix("http://")
            .is_some_and(|rest| rest.eq_ignore_ascii_case(host))
    });
    pair_form || (own && site == Some("same-origin"))
}

/// Appends the `refused` entry of a cross-origin consent. The log syncs a
/// file, so it runs off the async threads; the 403 stands if it fails.
async fn refused(audit: &Arc<dyn AuditLog>) {
    let audit = Arc::clone(audit);
    let fields = json!({"route": CONSENT_ROUTE, "reason": "cross_origin"});
    match tokio::task::spawn_blocking(move || audit.append("refused", fields)).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => tracing::error!(%error, "a refused consent was not logged"),
        Err(error) => tracing::error!(%error, "a refused consent was not logged"),
    }
}

/// The fixed window that bounds the `refused` entries: the check runs before
/// authentication, so without a bound any page could force an fsync'd audit
/// line per POST.
struct RefusalWindow {
    start: Instant,
    taken: u32,
    warned: bool,
}

impl RefusalWindow {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            taken: 0,
            warned: false,
        }
    }

    /// True when this refusal may be written to the audit log.
    fn admit(&mut self, now: Instant) -> bool {
        if now.duration_since(self.start) >= REFUSAL_WINDOW {
            *self = Self {
                start: now,
                ..Self::new()
            };
        }
        if self.taken < REFUSALS_PER_WINDOW {
            self.taken += 1;
            return true;
        }
        if !self.warned {
            self.warned = true;
            tracing::warn!("cross-origin consent refusals are no longer logged in this window");
        }
        false
    }
}

async fn body_within(request: Request, max: usize) -> Result<Request, Response> {
    let (parts, body) = request.into_parts();
    let declared = parts
        .headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok());
    let too_large = || {
        error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "invalid_input",
            "the request body is too large",
        )
    };
    if declared.is_some_and(|length| length > max) {
        return Err(too_large());
    }
    match tokio::time::timeout(BODY_DEADLINE, axum::body::to_bytes(body, max)).await {
        Ok(Ok(bytes)) => Ok(Request::from_parts(parts, Body::from(bytes))),
        Ok(Err(_)) => Err(too_large()),
        Err(_) => Err(error_response(
            StatusCode::REQUEST_TIMEOUT,
            "timeout",
            "the request body did not arrive in time",
        )),
    }
}

/// What the checks decided: a request to pass on, or the refusal to send.
async fn check(
    shell: &Shell,
    mut request: Request,
    expire: &mut Vec<&'static str>,
) -> Result<(Request, String), Response> {
    let Some(host) = single(request.headers(), HOST.as_str()).map(str::to_owned) else {
        return Err(forbidden("the Host is not one of this gate's"));
    };
    let kind = shell.hosts.classify(&host);
    if kind == HostKind::Unknown {
        return Err(forbidden("the Host is not one of this gate's"));
    }

    let found = duplicates(request.headers(), shell.credentials.as_ref());
    expire.extend(found.names);
    if found.unmatched {
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "more than one cookie of one name and none is this gate's",
        ));
    }
    if let Some(line) = found.rewritten {
        request.headers_mut().remove(COOKIE);
        if let Ok(value) = HeaderValue::from_str(&line) {
            request.headers_mut().insert(COOKIE, value);
        }
    }

    let upgrade = request.headers().contains_key(UPGRADE);
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    if !reads || upgrade {
        if !same_origin_only(&request, &host, &kind) {
            if request.uri().path() == CONSENT_ROUTE && shell.admit_refusal() {
                refused(&shell.audit).await;
            }
            return Err(forbidden("the request is not from this origin"));
        }
    } else if is_gate(&kind)
        && let Some(site) = single(request.headers(), "sec-fetch-site")
        && !matches!(site, "same-origin" | "same-site" | "none")
    {
        return Err(forbidden("the request is from another site"));
    }

    if is_gate(&kind) && !reads && !upgrade {
        request = body_within(request, shell.max_body).await?;
    }
    Ok((request, host))
}

async fn run(State(shell): State<Shell>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut expire = Vec::new();
    let (mut response, host) = match check(&shell, request, &mut expire).await {
        Ok((request, host)) => (next.run(request).await, Some(host)),
        Err(refusal) => (refusal, None),
    };
    decorate(&mut response, host.as_deref(), &path, &expire);
    response
}

fn decorate(response: &mut Response, host: Option<&str>, path: &str, expire: &[&str]) {
    let html = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().starts_with("text/html"));
    let headers = response.headers_mut();
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    // Only a hashed asset may say how long it keeps.
    if !(path.starts_with("/assets/") && headers.contains_key(CACHE_CONTROL)) {
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    if html {
        headers.remove(CONTENT_SECURITY_POLICY);
        if let Some(value) = host.and_then(|host| HeaderValue::from_str(&policy(host)).ok()) {
            headers.insert(CONTENT_SECURITY_POLICY, value);
        }
        headers.insert(
            "cross-origin-opener-policy",
            HeaderValue::from_static("same-origin"),
        );
        headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    }
    for name in expire {
        let line = format!("{name}=; Max-Age=0; Path=/; Domain=hex-gate.localhost");
        if let Ok(value) = HeaderValue::from_str(&line) {
            headers.append(SET_COOKIE, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{REFUSAL_WINDOW, REFUSALS_PER_WINDOW, RefusalWindow};

    #[test]
    fn the_refusal_window_drops_past_its_bound_and_reopens_after_a_minute() {
        let mut window = RefusalWindow::new();
        let start = window.start;
        for _ in 0..REFUSALS_PER_WINDOW {
            assert!(window.admit(start), "the first sixteen are logged");
        }
        assert!(
            !window.admit(start + REFUSAL_WINDOW / 2),
            "the 17th is dropped"
        );
        assert!(window.warned, "the first drop of a window warns");
        assert!(
            window.admit(start + REFUSAL_WINDOW),
            "a new window logs again"
        );
        assert!(!window.warned, "a new window may warn again");
        assert_eq!(window.taken, 1);
    }
}
