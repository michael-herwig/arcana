//! The module handles of one daemon, built once: the pairing module, the
//! overview, the relay and the consent module share one [`GateState`] and
//! one session table, and the origin application mounts their routers.

use std::sync::{Arc, OnceLock};

use crate::paths::Dirs;
use axum::Router;
use axum::http::{HeaderMap, HeaderValue, header::COOKIE};

use super::Error;
use crate::gate_daemon::audit;
use crate::gate_daemon::consent::Consent;
use crate::gate_daemon::control::{SessionTable, SystemClock};
use crate::gate_daemon::origin::{ConfiguredHosts, Credentials};
use crate::gate_daemon::overview::{self, Browsers, Grants, Overview};
use crate::gate_daemon::pair::{self, FileError, NoPairings, PairError, Pairing, Revoke};
use crate::gate_daemon::relay::{self, Relay};
use crate::gate_daemon::router::{self, Mount};
use crate::gate_daemon::state::{Config, GateState, Registry, Signer};

/// Ends a pairing's sockets in the overview and the relay. The pairing
/// module is built before either exists, so the list is filled afterwards.
#[derive(Default)]
struct Revokers(OnceLock<Vec<Arc<dyn Revoke>>>);

impl Revoke for Revokers {
    fn revoke(&self, pairing: &str, close_code: u16) {
        for each in self.0.get().into_iter().flatten() {
            each.revoke(pairing, close_code);
        }
    }
}

/// The stored side of the credential cookies for the duplicate-cookie rule:
/// a `hex_gate` value must name a live pairing, and a `hex_gs` value a live
/// grant on one of the registered sessions.
struct Cookies {
    pairing: Arc<Pairing>,
    overview: Arc<Overview>,
    sessions: Arc<SessionTable>,
}

impl Credentials for Cookies {
    fn is_live(&self, name: &str, value: &str) -> bool {
        match name {
            "hex_gate" => {
                let mut headers = HeaderMap::new();
                let Ok(cookie) = HeaderValue::from_str(&format!("hex_gate={value}")) else {
                    return false;
                };
                headers.insert(COOKIE, cookie);
                self.pairing.authenticate(&headers).is_some()
            }
            "hex_gs" => self
                .sessions
                .rows()
                .iter()
                .any(|row| self.overview.grant(&row.server_id, value).is_some()),
            _ => false,
        }
    }
}

/// Everything the daemon's loops and listeners share.
pub(super) struct Modules {
    pub(super) state: Arc<GateState>,
    pub(super) sessions: Arc<SessionTable>,
    pub(super) pairing: Arc<Pairing>,
    pub(super) overview: Arc<Overview>,
    pub(super) relay: Arc<Relay>,
    consent: Arc<Consent>,
}

impl Modules {
    /// The origin listener's application: every module's routes behind the
    /// origin checks, the gate hosts and the session hosts told apart by `Host`.
    pub(super) fn origin_app(&self) -> Router {
        let credentials = Arc::new(Cookies {
            pairing: Arc::clone(&self.pairing),
            overview: Arc::clone(&self.overview),
            sessions: Arc::clone(&self.sessions),
        });
        router::mount(
            &self.state,
            Mount {
                pairing: self.pairing.router(),
                overview: self.overview.router(),
                enter: self.overview.enter_router(),
                consent: self.consent.router(),
                relay: self.relay.router(),
            },
            credentials,
        )
    }
}

/// Builds the modules over the daemon's configuration, signer and log.
///
/// # Errors
/// [`Error`] when the pairings file exists and cannot be trusted.
pub(super) fn build(
    dirs: &Dirs,
    config: Arc<dyn Config>,
    signer: Arc<dyn Signer>,
    log: &Arc<audit::Log>,
) -> Result<Modules, Error> {
    let sessions = Arc::new(SessionTable::new(Arc::new(SystemClock)));
    let registry: Arc<dyn Registry> = sessions.clone();
    // The pairing module reads the handles it logs and classifies hosts
    // through, never `pairings`, so it is built over a state that has none.
    let first = GateState {
        registry,
        pairings: Arc::new(NoPairings),
        signer,
        audit: log.clone(),
        hosts: Arc::new(ConfiguredHosts::new(config.clone())),
        config,
    };
    let revokers = Arc::new(Revokers::default());
    let mut settings =
        pair::Settings::from_env(dirs.state().to_owned(), dirs.run().to_owned(), |name| {
            std::env::var_os(name)
        });
    settings.revoke = revokers.clone();
    let pairing = Pairing::new(settings, &first).map_err(pair_error)?;

    let state = Arc::new(GateState {
        pairings: pairing.clone(),
        ..first
    });
    let browsers: Arc<dyn Browsers> = pairing.clone();
    let overview = Overview::new(
        state.clone(),
        sessions.clone(),
        browsers.clone(),
        overview::Settings::default(),
    );
    let relay = Relay::new(
        state.clone(),
        sessions.clone(),
        overview.clone(),
        relay::Settings::default(),
    );
    let consent = Consent::new(
        state.clone(),
        browsers,
        sessions.clone(),
        log.clone(),
        Arc::new(SystemClock),
    );
    let ends: Vec<Arc<dyn Revoke>> = vec![overview.clone(), relay.clone()];
    // The cell is empty until now, so the set cannot lose a race.
    let _ = revokers.0.set(ends);
    Ok(Modules {
        state,
        sessions,
        pairing,
        overview,
        relay,
        consent,
    })
}

fn pair_error(error: PairError) -> Error {
    match error {
        PairError::File(FileError::Paths(paths)) => Error::state(&paths),
        PairError::File(FileError::Invalid(path)) => Error::State {
            message: format!("{} is not a valid pairings file", path.display()),
            path,
            reason: "state_unusable",
        },
        PairError::Random(random) => Error::unavailable(random),
    }
}
