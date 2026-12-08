//! What the consent routes answer with.

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

/// The error object of every refusal that is not a consent verdict.
pub(super) fn error(status: StatusCode, class: &str, message: &str) -> Response {
    let mut error = Map::new();
    error.insert("class".to_owned(), json!(class));
    error.insert("retryable".to_owned(), json!(false));
    error.insert("message".to_owned(), json!(message));
    (status, axum::Json(json!({ "error": error }))).into_response()
}

pub(super) fn unauthorized() -> Response {
    error(
        StatusCode::UNAUTHORIZED,
        "unauthorized",
        "this browser is not paired",
    )
}

pub(super) fn invalid(message: &str) -> Response {
    error(StatusCode::BAD_REQUEST, "invalid_input", message)
}

pub(super) fn not_found(message: &str) -> Response {
    error(StatusCode::NOT_FOUND, "not_found", message)
}

pub(super) fn internal(message: &str) -> Response {
    error(StatusCode::INTERNAL_SERVER_ERROR, "internal", message)
}

pub(super) fn html(status: StatusCode, body: String) -> Response {
    (status, [(CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response()
}

/// A consent verdict: `{outcome, reason?}` with `status`.
pub(super) fn verdict(status: StatusCode, outcome: &str, reason: Option<&str>) -> Response {
    let mut body = json!({ "outcome": outcome });
    if let (Some(reason), Value::Object(fields)) = (reason, &mut body) {
        fields.insert("reason".to_owned(), json!(reason));
    }
    (status, axum::Json(body)).into_response()
}
