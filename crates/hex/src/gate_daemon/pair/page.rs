//! What the pairing routes answer with: the `file://` page that carries the
//! code, the gate's own pages with their per-response metas, and the error
//! object of every refusal.

use std::fmt::Write as _;

use axum::Json;
use axum::http::header::{CONTENT_TYPE, RETRY_AFTER};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

/// The gate's address as the file page names it.
pub(crate) struct Targets {
    /// The action of the form: the gate host, or `localhost`.
    pub(crate) primary: String,
    /// The `localhost` address Safari before 26 needs, when it differs.
    pub(crate) safari: Option<String>,
}

/// The page the opener shows: a form that posts the single-use code to the
/// gate, submitted by script, with a button for the browser that runs none.
pub(crate) fn file_page(code: &str, targets: &Targets) -> String {
    let (note, branch) = match &targets.safari {
        Some(url) => (
            format!(
                "<p>Safari before macOS 26 cannot open hex-gate.localhost; \
this page then pairs through {url}.</p>"
            ),
            format!(
                "if(/^((?!chrome|android).)*safari/i.test(navigator.userAgent)){{f.action=\"{url}\";}}"
            ),
        ),
        None => (String::new(), String::new()),
    };
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
<title>Pair this browser with hex-gate</title></head>\
<body><h1>Pair this browser with hex-gate</h1>\
<form method=\"post\" action=\"{action}\">\
<input type=\"hidden\" name=\"code\" value=\"{code}\">\
<button type=\"submit\">Pair this browser</button></form>{note}\
<script>(function(){{var f=document.forms[0];{branch}f.submit();}})();</script>\
</body></html>\n",
        action = targets.primary,
    )
}

/// `page` with `<meta name content>` elements added to its head.
pub(crate) fn with_metas(page: &str, metas: &[(&str, &str)]) -> String {
    let tags = metas
        .iter()
        .fold(String::new(), |mut tags, (name, content)| {
            // Writing to a `String` cannot fail.
            let _ = write!(tags, "<meta name=\"{name}\" content=\"{content}\">");
            tags
        });
    page.replacen("</head>", &format!("{tags}</head>"), 1)
}

/// An HTML answer.
pub(crate) fn html(status: StatusCode, body: String) -> Response {
    (status, [(CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response()
}

/// A JSON answer.
pub(crate) fn json_reply(status: StatusCode, body: &Value) -> Response {
    (status, Json(body.clone())).into_response()
}

/// A refusal with C-3073's body: `{error: {class, retryable, message, …}}`.
pub(crate) fn refuse(
    status: StatusCode,
    class: &str,
    message: &str,
    hint: Option<&str>,
    retry_after: Option<u64>,
) -> Response {
    let mut error = Map::new();
    error.insert("class".to_owned(), json!(class));
    error.insert(
        "retryable".to_owned(),
        json!(matches!(class, "rate_limited" | "unavailable" | "timeout")),
    );
    error.insert("message".to_owned(), json!(message));
    if let Some(seconds) = retry_after {
        error.insert("retry_after_seconds".to_owned(), json!(seconds));
    }
    if let Some(hint) = hint {
        error.insert("hint".to_owned(), json!(hint));
    }
    let mut response = json_reply(status, &json!({ "error": error }));
    if let Some(seconds) = retry_after
        && let Ok(value) = HeaderValue::from_str(&seconds.to_string())
    {
        response.headers_mut().insert(RETRY_AFTER, value);
    }
    response
}

/// 401: the code, token, cookie or proof is not good.
pub(crate) fn unauthorized(message: &str) -> Response {
    refuse(
        StatusCode::UNAUTHORIZED,
        "unauthorized",
        message,
        None,
        None,
    )
}

/// 429, with the seconds to wait.
pub(crate) fn rate_limited(message: &str, seconds: u64) -> Response {
    refuse(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        message,
        None,
        Some(seconds.max(1)),
    )
}

/// 409: the state of the daemon does not allow it, with the way out.
pub(crate) fn conflict(message: &str, hint: &str) -> Response {
    refuse(StatusCode::CONFLICT, "conflict", message, Some(hint), None)
}

/// 400: the request body is not what the route takes.
pub(crate) fn invalid(message: &str) -> Response {
    refuse(
        StatusCode::BAD_REQUEST,
        "invalid_input",
        message,
        None,
        None,
    )
}

/// 403: the `Host` names no origin of the gate.
pub(crate) fn forbidden() -> Response {
    refuse(
        StatusCode::FORBIDDEN,
        "policy",
        "this host is not an origin of the gate",
        None,
        None,
    )
}

/// 500: a state file could not be written.
pub(crate) fn internal(message: &str) -> Response {
    refuse(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        message,
        None,
        None,
    )
}

/// 503: the daemon cannot do it now.
pub(crate) fn unavailable(message: &str, hint: &str) -> Response {
    refuse(
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
        message,
        Some(hint),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meta_lands_in_the_head_once() {
        let page = with_metas("<head></head><body></body>", &[("hex-mode", "auto")]);
        assert_eq!(
            page,
            "<head><meta name=\"hex-mode\" content=\"auto\"></head><body></body>"
        );
    }
}
