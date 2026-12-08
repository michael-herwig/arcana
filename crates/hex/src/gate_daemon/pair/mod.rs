//! Pairing: how a browser becomes the human's browser. The pairing page, the
//! cookie, the device key proof, the pairings file and its limits.
//!
//! The routes assume the request already passed the origin layer; they check
//! only that the `Host` names an origin of the gate, because the pairing they
//! record is made on it.

mod clock;
mod crypto;
mod files;
mod manual;
mod page;
pub mod platform;
pub mod proof;
mod routes;
mod stores;
mod system;
pub(crate) mod terminal;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::gate::proto::{
    DecisionClass, PairEntry, PairMethod, RevokeEntry, RevokeReason, SessionSummary,
};
use axum::Router;
use serde::Serialize;
use serde_json::Value;

use crate::gate_daemon::origin::GATE_HOST;
use crate::gate_daemon::state::{AuditLog, Config, GateState, HostMode, Hosts, Pairings};

pub use clock::{SystemWallClock, WallClock};
pub use crypto::RandomError;
pub use files::FileError;
pub use manual::ManualError;
pub use platform::{Blocked, Os, Platform};
pub use proof::ProofError;
pub use stores::PendingBrowser;
pub use system::{
    CLOSE_PAIRING_REVOKED, NoRevoke, Opener, Revoke, ScriptOpener, Settings, SystemOpener,
};
pub use terminal::ask_terminal;

pub(crate) use routes::with_cookie;

use files::{OfferClock, Record};
use stores::{Expiring, Finish, Limiter, Manual, PageCode};

/// The most pairings at once.
pub const MAX_PAIRINGS: usize = 32;

const CODE_TTL_MS: u64 = 300_000;
const TOKEN_TTL_MS: u64 = 60_000;
const CHALLENGE_TTL_MS: u64 = 60_000;
const DAY_MS: u64 = 86_400_000;
const CLICK_GAP_MS: u64 = 60_000;
const REPAIR_GAP_MS: u64 = 300_000;
const STALL_MS: u64 = 60_000;
const EXPIRY_MS: u64 = 400 * DAY_MS;
const SEEN_SAVE_MS: u64 = 3_600_000;

/// No pairing exists: the state before the pairings file is read.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPairings;

impl Pairings for NoPairings {
    fn paired(&self) -> bool {
        false
    }
}

/// Why the pairing module could not start.
#[derive(Debug, thiserror::Error)]
pub enum PairError {
    /// A pairing file could not be read.
    #[error(transparent)]
    File(#[from] FileError),
    /// The operating system gave no random bytes.
    #[error(transparent)]
    Random(#[from] RandomError),
}

/// Why a pairing page was or was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// A pairing is live.
    Paired,
    /// An offer was made too recently for this trigger.
    Recent,
    /// This session cannot open a browser.
    Platform(Blocked),
    /// The opener failed or the page could not be written.
    OpenFailed,
}

/// What caused an offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    /// A session reports an open `one_way` decision.
    OpenDecision,
    /// The human clicked "Pair this browser".
    Click,
    /// `pair` at the command line.
    Cli,
    /// A paired browser lost its key; the new pairing replaces `replaces`.
    Repair {
        /// The pairing whose key is gone.
        replaces: String,
    },
}

/// The outcome of an offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    /// The page `file` was opened.
    Opened {
        /// The page in the runtime directory.
        file: PathBuf,
    },
    /// Nothing was opened.
    Skipped(Skip),
}

/// A pairing as `pairings` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingInfo {
    /// The pairing id.
    pub id: String,
    /// The origin it was made on.
    pub origin: String,
    /// When it was made.
    pub created: String,
    /// When it was last used.
    pub last_seen: String,
    /// The browser's user agent.
    pub ua: String,
}

/// A manual code and the addresses to type it at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualOffer {
    /// Eight characters of `A-Z2-7`, valid 300 s.
    pub code: String,
    /// `/pair` on each host of the gate.
    pub urls: Vec<String>,
}

/// What a request changed that the caller must announce: audit lines and
/// sockets to close. They run after the state lock is released.
#[derive(Default)]
pub(crate) struct Effects {
    audit: Vec<(&'static str, Value)>,
    revoke: Vec<String>,
}

impl Effects {
    fn pair(&mut self, id: &str, origin: &str, method: PairMethod) {
        self.audit.push((
            "pair",
            fields(&PairEntry {
                pairing: id.to_owned(),
                origin: origin.to_owned(),
                method,
            }),
        ));
    }

    fn revoked(&mut self, id: &str, reason: RevokeReason) {
        self.audit.push((
            "revoke",
            fields(&RevokeEntry {
                pairing: id.to_owned(),
                reason,
            }),
        ));
        self.revoke.push(id.to_owned());
    }
}

fn fields<T: Serialize>(entry: &T) -> Value {
    serde_json::to_value(entry).unwrap_or(Value::Null)
}

struct Inner {
    records: Vec<Record>,
    offers: OfferClock,
    last_click: Option<u64>,
    last_repair: Option<u64>,
    seen_saved_at: u64,
    pages: Expiring<PageCode>,
    tokens: Expiring<Finish>,
    challenges: Expiring<String>,
    manual: Option<Manual>,
    limiter: Limiter,
}

/// The pairing module of one daemon.
pub struct Pairing {
    settings: Settings,
    audit: Arc<dyn AuditLog>,
    config: Arc<dyn Config>,
    hosts: Arc<dyn Hosts>,
    inner: Mutex<Inner>,
}

impl Pairing {
    /// Reads the pairings file and the offer clock, and removes the pairing
    /// pages an earlier run left in the runtime directory.
    ///
    /// # Errors
    /// [`PairError`] when `pairings.json` exists and cannot be trusted.
    pub fn new(settings: Settings, state: &GateState) -> Result<Arc<Self>, PairError> {
        let records = files::load(&settings.state_dir)?;
        let offers = files::load_offer(&settings.state_dir);
        files::sweep(&settings.run_dir);
        let now = settings.clock.now_ms();
        Ok(Arc::new(Self {
            audit: Arc::clone(&state.audit),
            config: Arc::clone(&state.config),
            hosts: Arc::clone(&state.hosts),
            inner: Mutex::new(Inner {
                records,
                offers,
                last_click: None,
                last_repair: None,
                seen_saved_at: now,
                pages: Expiring::new(8),
                tokens: Expiring::new(16),
                challenges: Expiring::new(256),
                manual: None,
                limiter: Limiter::default(),
            }),
            settings,
        }))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self) -> u64 {
        self.settings.clock.now_ms()
    }

    /// Writes the audit lines and closes the sockets of what a call did. A
    /// line that cannot be written is logged: the pairing it records has
    /// happened and the state file already says so.
    fn announce(&self, effects: Effects) {
        for (event, line) in effects.audit {
            if let Err(error) = self.audit.append(event, line) {
                tracing::error!(event, %error, "an audit line was not written");
            }
        }
        for id in effects.revoke {
            self.settings.revoke.revoke(&id, CLOSE_PAIRING_REVOKED);
        }
    }

    /// `/pair` on every host of the gate.
    fn gate_urls(&self) -> Vec<String> {
        let port = self.config.port();
        let mut urls = Vec::new();
        if self.config.host_mode() == HostMode::Auto {
            urls.push(format!("http://{GATE_HOST}:{port}/pair"));
        }
        urls.push(format!("http://localhost:{port}/pair"));
        urls.extend(
            self.config
                .allowed_hosts()
                .iter()
                .map(|host| format!("http://{host}/pair")),
        );
        urls
    }

    /// Offers a pairing: mints a code, writes its page and opens it.
    pub fn offer(&self, trigger: Trigger) -> Offer {
        let now = self.now();
        let (click, repair) = (
            trigger == Trigger::Click,
            matches!(trigger, Trigger::Repair { .. }),
        );
        let mut inner = self.lock();
        if trigger == Trigger::OpenDecision && live(&inner, now) {
            return Offer::Skipped(Skip::Paired);
        }
        if let Err(why) = self.settings.platform.browser_allowed() {
            return Offer::Skipped(Skip::Platform(why));
        }
        let recent =
            |last: Option<u64>, gap: u64| last.is_some_and(|at| now.saturating_sub(at) < gap);
        let held_back = match &trigger {
            Trigger::OpenDecision => recent(inner.offers.last_offer_at, DAY_MS),
            Trigger::Click => recent(inner.last_click, CLICK_GAP_MS),
            Trigger::Repair { .. } => recent(inner.last_repair, REPAIR_GAP_MS),
            Trigger::Cli => false,
        };
        if held_back {
            return Offer::Skipped(Skip::Recent);
        }
        let replaces = match trigger {
            Trigger::Repair { replaces } => Some(replaces),
            _ => None,
        };
        let Ok(file) = self.write_page(&mut inner, now, replaces) else {
            return Offer::Skipped(Skip::OpenFailed);
        };
        if click {
            inner.last_click = Some(now);
        }
        if repair {
            inner.last_repair = Some(now);
        }
        inner.offers.last_offer_at = Some(now);
        files::save_offer(&self.settings.state_dir, inner.offers);
        drop(inner);
        match self.settings.opener.open(&file) {
            Ok(()) => Offer::Opened { file },
            Err(error) => {
                tracing::warn!(%error, "the pairing page was not opened");
                Offer::Skipped(Skip::OpenFailed)
            }
        }
    }

    /// Mints a code and writes the page that carries it.
    fn write_page(
        &self,
        inner: &mut Inner,
        now: u64,
        replaces: Option<String>,
    ) -> Result<PathBuf, PairError> {
        let code = crypto::secret::<32>()?;
        let id = crypto::random_hex::<8>()?;
        let port = self.config.port();
        let auto = self.config.host_mode() == HostMode::Auto;
        let localhost = format!("http://localhost:{port}/pair");
        let targets = page::Targets {
            primary: if auto {
                format!("http://{GATE_HOST}:{port}/pair")
            } else {
                localhost.clone()
            },
            safari: (auto && self.settings.platform.safari_uses_localhost()).then_some(localhost),
        };
        let file = files::write_page(
            &self.settings.run_dir,
            &id,
            &page::file_page(&code, &targets),
        )?;
        let gone = inner.pages.put(
            crypto::sha256_hex(&code),
            now + CODE_TTL_MS,
            PageCode {
                file: file.clone(),
                replaces,
            },
            now,
        );
        for old in &gone {
            files::remove_page(&old.file);
        }
        Ok(file)
    }

    /// An offer when `summaries` hold an open `one_way` decision, else `None`.
    pub fn on_summaries(&self, summaries: &[SessionSummary]) -> Option<Offer> {
        summaries
            .iter()
            .flat_map(|summary| &summary.decisions)
            .any(|decision| decision.class == DecisionClass::OneWay)
            .then(|| self.offer(Trigger::OpenDecision))
    }

    /// Housekeeping: drops expired codes, pages, tokens, challenges and the
    /// manual code, and ends the pairings unused for 400 days.
    pub fn maintain(&self) {
        let now = self.now();
        let mut effects = Effects::default();
        let mut inner = self.lock();
        inner
            .pages
            .purge(now)
            .iter()
            .for_each(|old| files::remove_page(&old.file));
        inner.tokens.purge(now);
        inner.challenges.purge(now);
        if inner
            .manual
            .as_ref()
            .is_some_and(|manual| now >= manual.expires_ms)
        {
            inner.manual = None;
        }
        let before = inner.records.len();
        let (live, expired): (Vec<_>, Vec<_>) = std::mem::take(&mut inner.records)
            .into_iter()
            .partition(|record| now.saturating_sub(record.last_seen_ms) < EXPIRY_MS);
        inner.records = live;
        for record in &expired {
            effects.revoked(&record.id, RevokeReason::Expired);
        }
        if inner.records.len() != before {
            self.save_records(&inner);
        }
        drop(inner);
        self.announce(effects);
    }

    fn save_records(&self, inner: &Inner) {
        if let Err(error) = files::save(&self.settings.state_dir, &inner.records) {
            tracing::error!(%error, "the pairings file was not written");
        }
    }

    /// True when a pairing page was offered over 60 s ago, still has a live
    /// code, and no `POST /pair` has come since.
    pub fn stalled(&self) -> bool {
        let now = self.now();
        let offers = self.lock().offers;
        let Some(offered) = offers.last_offer_at else {
            return false;
        };
        let age = now.saturating_sub(offered);
        (STALL_MS..CODE_TTL_MS).contains(&age)
            && offers.last_post_at.is_none_or(|post| post < offered)
    }

    /// What to tell the human when [`Pairing::stalled`] is true.
    #[must_use]
    pub fn stall_hint(&self) -> String {
        format!(
            "No browser has opened the pairing page in {}. A browser installed as a snap or a \
flatpak cannot read files there. `pair --manual` pairs without a file.",
            self.settings.run_dir.display()
        )
    }

    /// Every pairing, oldest first.
    pub fn list(&self) -> Vec<PairingInfo> {
        let inner = self.lock();
        let mut records: Vec<&Record> = inner.records.iter().collect();
        records.sort_by(|a, b| (a.created_ms, &a.id).cmp(&(b.created_ms, &b.id)));
        records
            .into_iter()
            .map(|record| PairingInfo {
                id: record.id.clone(),
                origin: record.origin.clone(),
                created: clock::iso(record.created_ms),
                last_seen: clock::iso(record.last_seen_ms),
                ua: record.ua.clone(),
            })
            .collect()
    }

    /// Ends the pairings named in `ids`, closes their sockets with 4103 and
    /// logs `revoke`. Returns how many existed.
    ///
    /// # Errors
    /// [`PairError::File`] when `pairings.json` cannot be written: nothing is
    /// ended then, in memory or on disk.
    pub fn unpair(&self, ids: &[String]) -> Result<usize, PairError> {
        self.end(|record| ids.contains(&record.id))
    }

    /// Ends every pairing.
    ///
    /// # Errors
    /// [`PairError::File`] when `pairings.json` cannot be written: nothing is
    /// ended then.
    pub fn unpair_all(&self) -> Result<usize, PairError> {
        self.end(|_| true)
    }

    fn end(&self, doomed: impl Fn(&Record) -> bool) -> Result<usize, PairError> {
        let mut effects = Effects::default();
        let mut inner = self.lock();
        let (gone, kept): (Vec<_>, Vec<_>) = inner
            .records
            .iter()
            .cloned()
            .partition(|record| doomed(record));
        if gone.is_empty() {
            return Ok(0);
        }
        // The file goes first: a pairing that survives a failed write must
        // still be live in memory, or the owner is told it ended while a
        // restart would bring it back.
        files::save(&self.settings.state_dir, &kept)?;
        inner.records = kept;
        for record in &gone {
            effects.revoked(&record.id, RevokeReason::Unpair);
        }
        drop(inner);
        self.announce(effects);
        Ok(gone.len())
    }

    /// Verifies the proof a paired browser made of its key: consumes the
    /// challenge `nonce` first, whatever the outcome, then checks the
    /// purpose and the signature over the proof message.
    ///
    /// # Errors
    /// [`ProofError`] for an unknown challenge, purpose or pairing, or a
    /// signature that does not verify.
    pub fn verify_proof(
        &self,
        pairing: &str,
        purpose: &str,
        binding: &str,
        nonce: &str,
        signature: &str,
    ) -> Result<(), ProofError> {
        use base64::Engine as _;
        let now = self.now();
        let mut inner = self.lock();
        match inner.challenges.take(nonce, now) {
            Some(owner) if owner == pairing => {}
            _ => return Err(ProofError::Challenge),
        }
        if !proof::known_purpose(purpose) {
            return Err(ProofError::Purpose);
        }
        let jwk = inner
            .records
            .iter()
            .find(|record| {
                record.id == pairing && now.saturating_sub(record.last_seen_ms) < EXPIRY_MS
            })
            .map(|record| record.jwk.clone())
            .ok_or(ProofError::Pairing)?;
        drop(inner);
        let signature = base64::prelude::BASE64_URL_SAFE_NO_PAD
            .decode(signature)
            .map_err(|_| ProofError::Signature)?;
        proof::verify(&jwk, &proof::message(purpose, nonce, binding), &signature)
    }

    /// The router of the pairing routes over this module.
    pub fn router(self: &Arc<Self>) -> Router {
        routes::router(Arc::clone(self))
    }
}

/// True when a pairing is live: used within the last 400 days.
fn live(inner: &Inner, now: u64) -> bool {
    inner
        .records
        .iter()
        .any(|record| now.saturating_sub(record.last_seen_ms) < EXPIRY_MS)
}

impl Pairings for Pairing {
    fn paired(&self) -> bool {
        let now = self.now();
        live(&self.lock(), now)
    }
}

/// The pairing routes of the gate host and the device-proof challenge, over
/// the daemon's own directories. A daemon that keeps the module itself
/// mounts [`Pairing::router`] instead.
pub fn router(state: &GateState) -> Router {
    let built = crate::paths::dirs()
        .map_err(|error| error.to_string())
        .and_then(|dirs| {
            dirs.prepare().map_err(|error| error.to_string())?;
            let settings =
                Settings::from_env(dirs.state().to_owned(), dirs.run().to_owned(), |name| {
                    std::env::var_os(name)
                });
            Pairing::new(settings, state).map_err(|error| error.to_string())
        });
    match built {
        Ok(pairing) => pairing.router(),
        Err(error) => {
            tracing::error!(%error, "the pairing module did not start");
            routes::unavailable_router()
        }
    }
}
