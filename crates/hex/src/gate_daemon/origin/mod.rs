//! The browser-facing origins: which hosts the daemon answers to, the checks
//! every request passes, the headers every response carries and the
//! listener's limits.

mod bind;
mod limits;
mod probe;
mod serve;
mod shell;

use std::sync::Arc;

use axum::Router;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

pub use bind::{BindError, Listeners, bind};
pub use limits::{Limits, WS_SLOW_CONSUMER};
pub use probe::{PROBE_INTERVAL, ProbeVerdict, self_probe};
pub use serve::serve;
pub use shell::{Credentials, NoCredentials, checked};

use crate::gate_daemon::state::{Config, GateState, HostKind, Hosts};

/// The gate host every browser origin is built from.
pub const GATE_HOST: &str = "hex-gate.localhost";

/// Classifies `Host` headers against the configured port and allowed hosts.
#[derive(Clone)]
pub struct ConfiguredHosts {
    config: Arc<dyn Config>,
}

impl ConfiguredHosts {
    /// Hosts for `config`.
    #[must_use]
    pub fn new(config: Arc<dyn Config>) -> Self {
        Self { config }
    }
}

impl Hosts for ConfiguredHosts {
    fn classify(&self, host: &str) -> HostKind {
        let host = host.to_ascii_lowercase();
        if self
            .config
            .allowed_hosts()
            .iter()
            .any(|allowed| allowed.to_ascii_lowercase() == host)
        {
            return HostKind::Allowed;
        }
        let Some((name, port)) = host.rsplit_once(':') else {
            return HostKind::Unknown;
        };
        if port != self.config.port().to_string() {
            return HostKind::Unknown;
        }
        if name == GATE_HOST {
            return HostKind::Gate;
        }
        if name == "localhost" {
            return HostKind::Localhost;
        }
        match name
            .strip_prefix("s-")
            .and_then(|rest| rest.strip_suffix(GATE_HOST))
            .and_then(|label| label.strip_suffix('.'))
        {
            Some(label)
                if !label.is_empty()
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') =>
            {
                HostKind::Session(label.to_owned())
            }
            _ => HostKind::Unknown,
        }
    }
}

async fn not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}

fn asset_type(file: &str) -> &'static str {
    match file.rsplit('.').next().unwrap_or("") {
        "js" => "text/javascript",
        "css" => "text/css",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// `/assets/<hash>/<file>`: only the hash `hex_ui::asset_url` gives the
/// embedded file answers, so a stale hash is a 404 and a hit may be cached
/// for ever.
async fn asset(Path(path): Path<String>) -> Response {
    let Some((_, file)) = path.split_once('/') else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if hex_ui::asset_url(file).as_deref() != Some(format!("/assets/{path}").as_str()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(embedded) = hex_ui::Assets::get(file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, asset_type(file)),
            (CACHE_CONTROL, "public, max-age=31536000, immutable"),
            (X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        embedded.data.into_owned(),
    )
        .into_response()
}

/// The gate host's shell: the daemon's own assets and the self-probe, and a
/// 404 for every path no module claims.
pub fn router(_state: Arc<GateState>) -> Router {
    Router::new()
        .route("/assets/{*path}", get(asset))
        .route(probe::PROBE_PATH, get(probe::route))
        .fallback(not_found)
}

/// The origin listener's whole application: the host dispatch of every
/// module's routes, behind the checks and headers of [`checked`].
pub fn app(state: &Arc<GateState>, credentials: Arc<dyn Credentials>) -> Router {
    checked(crate::gate_daemon::router::build(state), state, credentials)
}

#[cfg(test)]
mod tests {
    use crate::gate_daemon::state::{HostMode, StaticConfig};

    use super::*;

    fn hosts(allowed: &[&str]) -> ConfiguredHosts {
        ConfiguredHosts::new(Arc::new(StaticConfig {
            port: 7741,
            host_mode: HostMode::Auto,
            allowed_hosts: allowed.iter().map(|host| (*host).to_owned()).collect(),
        }))
    }

    #[test]
    fn the_hosts_of_the_origins_are_told_apart() {
        let hosts = hosts(&["forward.example:9000"]);
        assert_eq!(hosts.classify("hex-gate.localhost:7741"), HostKind::Gate);
        assert_eq!(hosts.classify("localhost:7741"), HostKind::Localhost);
        assert_eq!(hosts.classify("Forward.Example:9000"), HostKind::Allowed);
        assert_eq!(
            hosts.classify("s-01abc-d.hex-gate.localhost:7741"),
            HostKind::Session("01abc-d".to_owned())
        );
    }

    #[test]
    fn a_wrong_port_or_name_names_no_origin() {
        let hosts = hosts(&[]);
        for host in [
            "hex-gate.localhost",
            "hex-gate.localhost:07741",
            "hex-gate.localhost:7742",
            "forward.example:9000",
            "s-.hex-gate.localhost:7741",
            "s-a.b.hex-gate.localhost:7741",
            "s-a_b.hex-gate.localhost:7741",
            "xs-a.hex-gate.localhost:7741",
            "localhost.evil.example:7741",
        ] {
            assert_eq!(hosts.classify(host), HostKind::Unknown, "{host}");
        }
    }
}
