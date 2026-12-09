//! Credentials of the console: first-hop tokens, the session cookie and the
//! hook secret, and the `/auth` exchange that trades a token for the cookie.

use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::http::header::{COOKIE, LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;

use super::failure;
use crate::console::error::Error;

/// How long a first-hop token stays valid.
const TOKEN_TTL: Duration = Duration::from_secs(120);

/// The token lifetime: [`TOKEN_TTL`], or under `test-seams` the milliseconds
/// in `HEX_TEST_TOKEN_TTL_MS`, so an e2e run can reach expiry without waiting.
#[cfg(feature = "test-seams")]
fn token_ttl() -> Duration {
    ttl_from(std::env::var("HEX_TEST_TOKEN_TTL_MS").ok().as_deref())
}

#[cfg(not(feature = "test-seams"))]
fn token_ttl() -> Duration {
    TOKEN_TTL
}

/// `millis` as a lifetime; an absent or unparsable value keeps [`TOKEN_TTL`].
#[cfg(feature = "test-seams")]
fn ttl_from(millis: Option<&str>) -> Duration {
    millis
        .and_then(|text| text.trim().parse::<u64>().ok())
        .map_or(TOKEN_TTL, Duration::from_millis)
}

/// The header carrying the hook secret.
pub(super) const HOOK_HEADER: &str = "x-hex-hook";

/// The source of "now" for token expiry; tests move it by hand.
pub type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

struct Token {
    value: String,
    issued: Instant,
    ttl: Duration,
}

impl Token {
    fn live(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.issued) < self.ttl
    }
}

/// The secrets of one console server. Created once per server and shared by
/// the router, the registration file and the `hex_console_link` tool.
pub struct Credentials {
    tokens: Mutex<Vec<Token>>,
    cookie: String,
    hook_secret: String,
    clock: Clock,
    ttl: Duration,
}

fn random_secret() -> String {
    let bytes = rand::random::<[u8; 32]>();
    bytes
        .iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

/// Equality that looks at every byte of both values, so the time taken does
/// not tell a caller how long a correct prefix was.
fn constant_time_eq(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    let mut diff = left.len() ^ right.len();
    for index in 0..left.len().max(right.len()) {
        let a = left.get(index).copied().unwrap_or(0);
        let b = right.get(index).copied().unwrap_or(0);
        diff |= usize::from(a ^ b);
    }
    diff == 0
}

impl Default for Credentials {
    fn default() -> Self {
        Self::new()
    }
}

impl Credentials {
    /// Fresh random secrets and the system clock.
    #[must_use]
    pub fn new() -> Self {
        Self::with_clock(Arc::new(Instant::now))
    }

    /// Fresh random secrets and `clock` for the token expiry.
    #[must_use]
    pub fn with_clock(clock: Clock) -> Self {
        Self {
            tokens: Mutex::new(Vec::new()),
            cookie: random_secret(),
            hook_secret: random_secret(),
            clock,
            ttl: token_ttl(),
        }
    }

    /// The secret hook calls send in `X-Hex-Hook`.
    #[must_use]
    pub fn hook_secret(&self) -> &str {
        &self.hook_secret
    }

    /// A new single-use token, valid for 120 seconds.
    #[must_use]
    pub fn mint_first_hop(&self) -> String {
        self.mint_first_hop_for(self.ttl)
    }

    /// A new single-use token valid for `ttl`.
    #[must_use]
    pub fn mint_first_hop_for(&self, ttl: Duration) -> String {
        let value = random_secret();
        let issued = (self.clock)();
        let mut tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        tokens.retain(|token| token.live(issued));
        tokens.push(Token {
            value: value.clone(),
            issued,
            ttl,
        });
        value
    }

    /// Spends `presented`: true once for a live token, false for an unknown,
    /// spent or expired one. Every stored token is compared, so the time does
    /// not tell which one matched.
    fn spend(&self, presented: &str) -> bool {
        let now = (self.clock)();
        let mut tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        tokens.retain(|token| token.live(now));
        let mut found = None;
        for (index, token) in tokens.iter().enumerate() {
            if constant_time_eq(&token.value, presented) {
                found = Some(index);
            }
        }
        found.map(|index| tokens.swap_remove(index)).is_some()
    }

    /// Whether the request carries the session cookie of port `port`.
    pub(super) fn has_cookie(&self, headers: &HeaderMap, port: u16) -> bool {
        let name = format!("hex_{port}");
        let mut found = false;
        for value in headers.get_all(COOKIE) {
            for pair in value.to_str().unwrap_or("").split(';') {
                if let Some((key, val)) = pair.trim().split_once('=')
                    && key == name
                {
                    found |= constant_time_eq(val, &self.cookie);
                }
            }
        }
        found
    }

    /// Whether the request carries the hook secret.
    pub(super) fn has_hook_secret(&self, headers: &HeaderMap) -> bool {
        let mut found = false;
        for value in headers.get_all(HOOK_HEADER) {
            found |= constant_time_eq(value.to_str().unwrap_or(""), &self.hook_secret);
        }
        found
    }
}

/// The refusal of a missing or wrong credential, with the advice of S-001.
pub(super) fn unauthorized(what: &str) -> Response {
    failure(
        Error::unauthorized(format!("{what} is missing, spent or expired")).with_hint(
            "Call the session's `hex_console_link` tool for a first-hop link and open it in this browser.",
        ),
    )
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'%' {
            let pair = text.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(pair, 16).ok()?);
            index += 3;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Whether the decoded `next` stays on this origin: an absolute path, no
/// scheme, no authority (`//`, `/\`), and only visible ASCII (no control byte,
/// space or CR/LF), so it is also a legal header value.
fn next_is_local(decoded: &str) -> bool {
    decoded.starts_with('/')
        && !decoded.starts_with("//")
        && !decoded.contains('\\')
        && decoded.bytes().all(|byte| byte.is_ascii_graphic())
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query
        .split('&')
        .find_map(|pair| pair.split_once('=').filter(|(name, _)| *name == key))
        .map(|(_, value)| value)
}

/// `GET /auth?t=<token>&next=<path>`: spends the token, sets the session
/// cookie and redirects to `next` (default `/`). `next` is percent-decoded
/// exactly once and the result checked, so `%23` becomes the fragment `#` and
/// `%2523` stays a literal `%23`. A bad `next` never spends the token.
pub(super) fn exchange(credentials: &Credentials, query: Option<&str>, port: u16) -> Response {
    let query = query.unwrap_or("");
    let next = query_param(query, "next").unwrap_or("/");
    let Some(location) = percent_decode(next)
        .filter(|target| next_is_local(target))
        .and_then(|target| HeaderValue::from_str(&target).ok())
    else {
        return failure(Error::invalid_input(
            "`next` must be a path on this console",
        ));
    };
    if !credentials.spend(query_param(query, "t").unwrap_or("")) {
        return unauthorized("the first-hop token");
    }
    let cookie = format!(
        "hex_{port}={}; HttpOnly; SameSite=Strict; Path=/",
        credentials.cookie
    );
    let Ok(cookie) = HeaderValue::from_str(&cookie) else {
        return failure(Error::internal("the session cookie is not a header value"));
    };
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::SEE_OTHER;
    response.headers_mut().insert(LOCATION, location);
    response.headers_mut().insert(SET_COOKIE, cookie);
    response
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    fn clocked() -> (Credentials, Arc<AtomicU64>) {
        let base = Instant::now();
        let offset = Arc::new(AtomicU64::new(0));
        let seen = Arc::clone(&offset);
        let clock: Clock =
            Arc::new(move || base + Duration::from_secs(seen.load(Ordering::SeqCst)));
        (Credentials::with_clock(clock), offset)
    }

    #[test]
    fn a_token_is_spent_once() {
        let (creds, _) = clocked();
        let token = creds.mint_first_hop();
        assert!(creds.spend(&token));
        assert!(!creds.spend(&token));
    }

    #[test]
    fn a_token_expires_after_120_seconds() {
        let (creds, offset) = clocked();
        let live = creds.mint_first_hop();
        let late = creds.mint_first_hop();
        offset.store(119, Ordering::SeqCst);
        assert!(creds.spend(&live), "119 s is inside the window");
        offset.store(120, Ordering::SeqCst);
        assert!(!creds.spend(&late), "120 s is expired");
    }

    #[test]
    fn a_token_minted_for_longer_outlives_the_default() {
        let (creds, offset) = clocked();
        let long = creds.mint_first_hop_for(Duration::from_secs(300));
        let short = creds.mint_first_hop();
        offset.store(200, Ordering::SeqCst);
        assert!(!creds.spend(&short), "the default lifetime is unchanged");
        assert!(creds.spend(&long), "200 s is inside 300 s");
        let again = creds.mint_first_hop_for(Duration::from_secs(300));
        offset.store(500, Ordering::SeqCst);
        assert!(!creds.spend(&again), "300 s after minting is expired");
    }

    #[cfg(feature = "test-seams")]
    #[test]
    fn the_test_seam_shortens_the_token_lifetime() {
        assert_eq!(ttl_from(None), TOKEN_TTL);
        assert_eq!(ttl_from(Some("junk")), TOKEN_TTL);
        assert_eq!(ttl_from(Some(" 250 ")), Duration::from_millis(250));
        let (mut creds, offset) = clocked();
        creds.ttl = ttl_from(Some("2000"));
        let token = creds.mint_first_hop();
        offset.store(2, Ordering::SeqCst);
        assert!(!creds.spend(&token), "2 s is past a 2000 ms lifetime");
    }

    #[cfg(not(feature = "test-seams"))]
    #[test]
    fn a_default_build_keeps_the_120_second_lifetime() {
        assert_eq!(token_ttl(), TOKEN_TTL);
    }

    #[test]
    fn unknown_and_near_miss_tokens_are_refused() {
        let (creds, _) = clocked();
        let token = creds.mint_first_hop();
        assert!(!creds.spend(""));
        assert!(!creds.spend(&token.chars().take(token.len() - 1).collect::<String>()));
        assert!(!creds.spend(&format!("{token}0")));
        assert!(creds.spend(&token), "refusals leave the token alive");
    }

    #[test]
    fn constant_time_eq_compares_whole_values() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "abcd"));
        assert!(!constant_time_eq("", "a"));
        assert!(constant_time_eq("", ""));
    }

    #[test]
    fn next_accepts_only_local_paths() {
        for good in ["/", "/r/docs/a.md#anchor", "/inbox?x=1", "/a%20b", "/#//x"] {
            assert!(next_is_local(good), "{good}");
        }
        for bad in [
            "",
            "//evil.example/x",
            "https://evil.example/",
            "javascript:alert(1)",
            "/\\evil.example",
            "/a\r\nSet-Cookie:x=1",
            "/a\0",
            "/a b",
            "/\u{e9}",
            "relative",
        ] {
            assert!(!next_is_local(bad), "{bad}");
        }
    }

    fn location_of(next: &str) -> Option<String> {
        let creds = Credentials::new();
        let token = creds.mint_first_hop();
        let response = exchange(&creds, Some(&format!("t={token}&next={next}")), 7);
        response
            .headers()
            .get(LOCATION)
            .map(|value| value.to_str().unwrap().to_owned())
    }

    #[test]
    fn next_is_decoded_once_before_it_is_checked() {
        for (next, location) in [
            ("%2Finbox", "/inbox"),
            ("/inbox", "/inbox"),
            ("%2Fr%2Fa%2520b.md%23sec", "/r/a%20b.md#sec"),
            ("/r/a.md%23sec%2523x", "/r/a.md#sec%23x"),
            ("%2F%2523x", "/%23x"),
        ] {
            assert_eq!(location_of(next).as_deref(), Some(location), "{next}");
        }
    }

    #[test]
    fn a_hostile_next_is_refused_after_decoding() {
        for next in [
            "%2F%2Fevil.example",
            "%2f%2fevil.example%23x",
            "/%2F/evil.example",
            "%2F%5Cevil.example",
            "/%5Cevil.example",
            "/a%0D%0ASet-Cookie:x=1",
            "/a%00",
            "/a%20b",
            "https%3A%2F%2Fevil.example",
            "%252F%252Fevil.example",
            "/%zz",
        ] {
            assert_eq!(location_of(next), None, "{next}");
        }
    }

    #[test]
    fn cookie_needs_the_exact_name_and_value() {
        let (creds, _) = clocked();
        let good = format!("hex_7={}", creds.cookie);
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_str(&format!("a=b; {good}; c=d")).unwrap(),
        );
        assert!(creds.has_cookie(&headers, 7));
        assert!(!creds.has_cookie(&headers, 8), "another port's name");
        for bad in [
            format!("hex_7={}x", creds.cookie),
            "hex_7=".to_owned(),
            format!("xhex_7={}", creds.cookie),
            creds.cookie.clone(),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(COOKIE, HeaderValue::from_str(&bad).unwrap());
            assert!(!creds.has_cookie(&headers, 7), "{bad}");
        }
        assert!(!creds.has_cookie(&HeaderMap::new(), 7));
    }

    #[test]
    fn hook_secret_must_match_exactly() {
        let (creds, _) = clocked();
        let mut headers = HeaderMap::new();
        assert!(!creds.has_hook_secret(&headers));
        headers.insert(HOOK_HEADER, HeaderValue::from_static("wrong"));
        assert!(!creds.has_hook_secret(&headers));
        headers.insert(
            HOOK_HEADER,
            HeaderValue::from_str(creds.hook_secret()).unwrap(),
        );
        assert!(creds.has_hook_secret(&headers));
        assert_ne!(creds.hook_secret(), creds.cookie);
    }
}
