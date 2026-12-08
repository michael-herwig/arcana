//! The route table: which path is which view, and which credential class
//! guards it. [`classify`] is the one place that decides; the HTTP router and
//! the tests read it, so a route cannot be served under a weaker class.

use super::proto::{ActionClass, ClientAction};

/// The credential a route needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteClass {
    /// Hashed static assets: no credential, the `Host` check only.
    Asset,
    /// The diagram frame's files under `/d/`: no credential, the `Host` check only.
    Frame,
    /// The first-hop token exchange.
    Auth,
    /// Read: the session cookie.
    Read,
    /// Input: the session cookie at upgrade.
    Input,
    /// Ratify: a consent envelope relayed through the gate.
    Ratify,
    /// Hook: the `X-Hex-Hook` secret.
    Hook,
    /// Gate: the daemon's identity challenge and bearer secret.
    Gate,
}

impl RouteClass {
    /// The class of a client action; `ratify` says the decision it answers is ratify-class.
    #[must_use]
    pub const fn for_action(action: &ClientAction, ratify: bool) -> Self {
        match action.class() {
            ActionClass::Read => Self::Read,
            ActionClass::Input => Self::Input,
            ActionClass::InputOrRatify => {
                if ratify {
                    Self::Ratify
                } else {
                    Self::Input
                }
            }
        }
    }
}

/// A recognised path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// `/`: the session home.
    Home,
    /// `/auth`: the first-hop exchange; `t` and `next` come from the query.
    Auth,
    /// `/r/<path>`: a record. The path is as sent, still percent-encoded.
    Record {
        /// The record path.
        path: String,
    },
    /// `/r/<path>/dag`: the full DAG.
    RecordDag {
        /// The record path.
        path: String,
    },
    /// `/r/<path>/step/<id>`: one step.
    RecordStep {
        /// The record path.
        path: String,
        /// The step id.
        step: String,
    },
    /// `/r/<path>/threads`: the record's threads.
    RecordThreads {
        /// The record path.
        path: String,
    },
    /// `/r/<path>/review`: the black-box review of a record.
    RecordReview {
        /// The record path.
        path: String,
    },
    /// `/records`: the records overview. [`parse`] cannot see the query, so
    /// the HTTP layer fills it in, as it does for the gallery.
    Records {
        /// The raw query string, still percent-encoded; empty for none.
        query: String,
    },
    /// `/t/<thread id>`: a redirect to the thread in its record.
    Thread {
        /// The thread id.
        id: String,
    },
    /// `/inbox`.
    Inbox,
    /// `/inbox/<item id>`.
    InboxItem {
        /// The item id.
        id: String,
    },
    /// `/activity`: the session lane.
    Activity,
    /// `/gallery`: every component and state.
    Gallery {
        /// Wire the page to the socket; only the query `ws=1` sets it, and
        /// [`parse`] cannot see the query, so the HTTP layer fills it in.
        ws: bool,
    },
    /// `/f/<path>`: a repository image.
    File {
        /// The file path.
        path: String,
    },
    /// `/assets/<hash>/<file>`.
    Asset {
        /// The content hash.
        hash: String,
        /// The file name.
        file: String,
    },
    /// `/d/<hash>/<file>`: one of [`FRAME_FILES`]. [`parse`] checks the shape
    /// only; the handler compares the hash with the served frame's.
    Frame {
        /// The path's hash segment, as sent.
        hash: String,
        /// The file name.
        file: String,
    },
    /// `/ws/v1`: the socket upgrade.
    Ws,
    /// `/hook/v1/*`.
    Hook {
        /// The path after `/hook/v1/`.
        rest: String,
    },
    /// `/gate/v1/*`.
    Gate {
        /// The path after `/gate/v1/`.
        rest: String,
    },
    /// `/healthz`.
    Healthz,
}

impl Route {
    /// The credential class that guards the route. The socket upgrade is
    /// `Input`: it needs the cookie, and a read action then needs nothing more.
    #[must_use]
    pub const fn class(&self) -> RouteClass {
        match self {
            Self::Home
            | Self::Record { .. }
            | Self::RecordDag { .. }
            | Self::RecordStep { .. }
            | Self::RecordThreads { .. }
            | Self::RecordReview { .. }
            | Self::Records { .. }
            | Self::Thread { .. }
            | Self::Inbox
            | Self::InboxItem { .. }
            | Self::Activity
            | Self::Gallery { .. }
            | Self::File { .. }
            | Self::Healthz => RouteClass::Read,
            Self::Auth => RouteClass::Auth,
            Self::Asset { .. } => RouteClass::Asset,
            Self::Frame { .. } => RouteClass::Frame,
            Self::Ws => RouteClass::Input,
            Self::Hook { .. } => RouteClass::Hook,
            Self::Gate { .. } => RouteClass::Gate,
        }
    }
}

/// The files served under `/d/<hash>/`; any other name there is a 404.
pub const FRAME_FILES: [&str; 3] = ["frame.html", "mermaid.js", "boot.js"];

/// The base URL of a console on `port`. The host is always the IPv4 loopback address.
#[must_use]
pub fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// Reads a request path (no query, no fragment) into a route; `None` is a 404.
///
/// In `/r/<path>[/<suffix>]` the path ends at the first segment ending in
/// `.md`; the suffix is `dag`, `review`, `step/<step id>` or `threads`, else `None`.
/// Nothing is decoded here: path safety decides what an encoded path means.
#[must_use]
pub fn parse(path: &str) -> Option<Route> {
    let rest = path.strip_prefix('/')?;
    if rest.is_empty() {
        return Some(Route::Home);
    }
    let segments: Vec<&str> = rest.split('/').collect();
    let (head, tail) = segments.split_first()?;
    match (*head, tail) {
        ("auth", []) => Some(Route::Auth),
        ("inbox", []) => Some(Route::Inbox),
        ("inbox", [id]) if !id.is_empty() => Some(Route::InboxItem {
            id: (*id).to_owned(),
        }),
        ("activity", []) => Some(Route::Activity),
        ("records", []) => Some(Route::Records {
            query: String::new(),
        }),
        ("gallery", []) => Some(Route::Gallery { ws: false }),
        ("healthz", []) => Some(Route::Healthz),
        ("ws", ["v1"]) => Some(Route::Ws),
        ("t", [id]) if !id.is_empty() => Some(Route::Thread {
            id: (*id).to_owned(),
        }),
        ("f", tail) if !tail.is_empty() && !tail.join("/").is_empty() => Some(Route::File {
            path: tail.join("/"),
        }),
        ("assets", [hash, file @ ..]) if !hash.is_empty() && !file.is_empty() => {
            Some(Route::Asset {
                hash: (*hash).to_owned(),
                file: file.join("/"),
            })
        }
        ("d", [hash, file]) if !hash.is_empty() && FRAME_FILES.contains(file) => {
            Some(Route::Frame {
                hash: (*hash).to_owned(),
                file: (*file).to_owned(),
            })
        }
        ("hook", ["v1", rest @ ..]) if !rest.join("/").is_empty() => Some(Route::Hook {
            rest: rest.join("/"),
        }),
        ("gate", ["v1", rest @ ..]) if !rest.join("/").is_empty() => Some(Route::Gate {
            rest: rest.join("/"),
        }),
        ("r", tail) => record(tail),
        _ => None,
    }
}

fn record(segments: &[&str]) -> Option<Route> {
    let end = segments.iter().position(|part| {
        std::path::Path::new(part)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
    })?;
    let (path_parts, suffix) = segments.split_at(end + 1);
    let path = path_parts.join("/");
    match suffix {
        [] => Some(Route::Record { path }),
        ["dag"] => Some(Route::RecordDag { path }),
        ["threads"] => Some(Route::RecordThreads { path }),
        ["review"] => Some(Route::RecordReview { path }),
        ["step", id] if !id.is_empty() => Some(Route::RecordStep {
            path,
            step: (*id).to_owned(),
        }),
        _ => None,
    }
}

/// The credential class of a request path; `None` is a 404.
#[must_use]
pub fn classify(path: &str) -> Option<RouteClass> {
    parse(path).map(|route| route.class())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_records_and_review_routes_are_read_class() {
        assert_eq!(
            parse("/records"),
            Some(Route::Records {
                query: String::new()
            })
        );
        assert_eq!(
            parse("/r/.agents/adrs/a.md/review"),
            Some(Route::RecordReview {
                path: ".agents/adrs/a.md".to_owned()
            })
        );
        assert_eq!(classify("/records"), Some(RouteClass::Read));
        assert_eq!(classify("/r/a.md/review"), Some(RouteClass::Read));
        assert_eq!(parse("/records/x"), None);
        assert_eq!(parse("/r/a.md/review/x"), None);
    }

    #[test]
    fn the_frame_route_is_its_own_class_and_takes_only_the_three_files() {
        assert_eq!(
            parse("/d/0123456789abcdef/mermaid.js"),
            Some(Route::Frame {
                hash: "0123456789abcdef".to_owned(),
                file: "mermaid.js".to_owned()
            })
        );
        assert_eq!(
            classify("/d/0123456789abcdef/boot.js"),
            Some(RouteClass::Frame)
        );
        for path in [
            "/d",
            "/d/",
            "/d/0123456789abcdef",
            "/d/0123456789abcdef/",
            "/d/0123456789abcdef/other.js",
            "/d/0123456789abcdef/frame.html/x",
            "/d//frame.html",
        ] {
            assert_eq!(parse(path), None, "{path}");
        }
    }
}
