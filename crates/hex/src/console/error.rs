//! The error every fallible console call returns: a class from a fixed set,
//! a retry verdict and a message. Tools, HTTP routes and socket acks all
//! render the same object.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Version of the error object and of every tool result that carries one.
pub const SCHEMA_VERSION: u32 = 1;

/// A tool failure text stays under this many bytes.
pub const MAX_TOOL_TEXT_BYTES: usize = 10_000;

/// The nine failure classes. A slug is never reused with another meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    /// A schema or cross-field rule failed.
    InvalidInput,
    /// The record, thread or item does not exist.
    NotFound,
    /// The credential is missing or wrong.
    Unauthorized,
    /// The client's view is stale; it must refresh first.
    Conflict,
    /// A limit was hit; retry after `retry_after_seconds`.
    RateLimited,
    /// A render or wait deadline passed.
    Timeout,
    /// There is no console, no git repository or no binding yet.
    Unavailable,
    /// The console is read-only, the tool is removed by a flag, or the path is forbidden.
    Policy,
    /// A fault; it is logged.
    Internal,
}

impl ErrorClass {
    /// Every class, in documentation order.
    pub const ALL: [Self; 9] = [
        Self::InvalidInput,
        Self::NotFound,
        Self::Unauthorized,
        Self::Conflict,
        Self::RateLimited,
        Self::Timeout,
        Self::Unavailable,
        Self::Policy,
        Self::Internal,
    ];

    /// The wire slug.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::NotFound => "not_found",
            Self::Unauthorized => "unauthorized",
            Self::Conflict => "conflict",
            Self::RateLimited => "rate_limited",
            Self::Timeout => "timeout",
            Self::Unavailable => "unavailable",
            Self::Policy => "policy",
            Self::Internal => "internal",
        }
    }

    /// Whether the same call can succeed later without the client changing it.
    #[must_use]
    pub const fn retryable(self) -> bool {
        matches!(self, Self::RateLimited | Self::Timeout | Self::Unavailable)
    }

    /// The HTTP status a route answers with for this class.
    #[must_use]
    pub const fn http_status(self) -> u16 {
        match self {
            Self::InvalidInput => 400,
            Self::Unauthorized => 401,
            Self::Policy => 403,
            Self::NotFound => 404,
            Self::Conflict => 409,
            Self::RateLimited => 429,
            Self::Internal => 500,
            Self::Unavailable => 503,
            Self::Timeout => 504,
        }
    }
}

impl fmt::Display for ErrorClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.slug())
    }
}

/// The error object as it appears on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorObject {
    /// The failure class.
    pub class: ErrorClass,
    /// Whether the same call can succeed later.
    pub retryable: bool,
    /// Seconds to wait before retrying, set for `rate_limited`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<u64>,
    /// What went wrong, in one sentence.
    pub message: String,
    /// What to do about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// The body of a tool failure and of a JSON route failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorBody {
    /// Version of this object.
    pub schema_version: u32,
    /// The failure.
    pub error: ErrorObject,
}

/// A failed console call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// The class.
    pub class: ErrorClass,
    /// One sentence naming the fault.
    pub message: String,
    /// Seconds before a retry, for `rate_limited`.
    pub retry_after_seconds: Option<u64>,
    /// What to do about it.
    pub hint: Option<String>,
}

impl Error {
    /// An error of `class` with `message`.
    #[must_use]
    pub fn new(class: ErrorClass, message: impl Into<String>) -> Self {
        Self {
            class,
            message: message.into(),
            retry_after_seconds: None,
            hint: None,
        }
    }

    /// A schema or cross-field failure.
    #[must_use]
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::InvalidInput, message)
    }

    /// An unknown record, thread or item.
    #[must_use]
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::NotFound, message)
    }

    /// A missing or wrong credential.
    #[must_use]
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Unauthorized, message)
    }

    /// A stale `rev` or anchor.
    #[must_use]
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Conflict, message)
    }

    /// A limit was hit; the client retries after `retry_after_seconds`.
    #[must_use]
    pub fn rate_limited(message: impl Into<String>, retry_after_seconds: u64) -> Self {
        Self {
            retry_after_seconds: Some(retry_after_seconds),
            ..Self::new(ErrorClass::RateLimited, message)
        }
    }

    /// A render or wait deadline passed.
    #[must_use]
    pub fn timeout(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Timeout, message)
    }

    /// No console, not a git repository, or not bound yet.
    #[must_use]
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Unavailable, message)
    }

    /// Read-only mode, a flag-removed tool or a forbidden path.
    #[must_use]
    pub fn policy(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Policy, message)
    }

    /// A fault of the console itself.
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Internal, message)
    }

    /// The same error with a hint.
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Whether the same call can succeed later.
    #[must_use]
    pub const fn retryable(&self) -> bool {
        self.class.retryable()
    }

    /// The wire object.
    #[must_use]
    pub fn to_object(&self) -> ErrorObject {
        ErrorObject {
            class: self.class,
            retryable: self.retryable(),
            retry_after_seconds: self.retry_after_seconds,
            message: self.message.clone(),
            hint: self.hint.clone(),
        }
    }

    /// The `structuredContent` of a failed tool call and the JSON body of a failed route.
    #[must_use]
    pub fn to_body(&self) -> ErrorBody {
        ErrorBody {
            schema_version: SCHEMA_VERSION,
            error: self.to_object(),
        }
    }

    /// The text block of a failed tool call:
    /// `<class> (retryable|not retryable): <message>`, cut to
    /// [`MAX_TOOL_TEXT_BYTES`] on a character boundary.
    #[must_use]
    pub fn tool_text(&self) -> String {
        let verdict = if self.retryable() {
            "retryable"
        } else {
            "not retryable"
        };
        let mut text = format!("{} ({verdict}): {}", self.class, self.message);
        if text.len() > MAX_TOOL_TEXT_BYTES {
            let mut cut = MAX_TOOL_TEXT_BYTES;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
        }
        text
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.class, self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::internal(format!("I/O error: {error}"))
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::internal(format!("JSON error: {error}"))
    }
}
