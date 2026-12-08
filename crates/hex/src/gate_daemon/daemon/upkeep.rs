//! The daemon's housekeeping tick: ask every session for its summary, tell
//! the overview, offer pairing when a decision wants a browser that is not
//! paired, and let the pairing module expire what is old.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::gate::proto::{GateFile, SessionSummary};
use tokio::time::{MissedTickBehavior, interval, timeout};

use super::keys::Late;
use super::run::{key_of, write_gate_file};
use crate::gate_daemon::control::SessionTable;
use crate::gate_daemon::overview::Overview;
use crate::gate_daemon::pair::{Offer, Pairing};
use crate::gate_daemon::state::{Pairings as _, Signer as _};

/// The longest one step of a pass may take. A step that overruns is given up
/// on and the next tick starts again.
const STEP: Duration = Duration::from_secs(10);

/// What a pass works on, and how often it runs.
pub(super) struct Upkeep {
    pub(super) every: Duration,
    pub(super) sessions: Arc<SessionTable>,
    pub(super) overview: Arc<Overview>,
    pub(super) pairing: Arc<Pairing>,
    pub(super) late: Arc<Late>,
    /// `gate.json` as it stands; `paired` and `kid` are rewritten when the pairings or the key change.
    pub(super) gate_path: PathBuf,
    pub(super) file: GateFile,
}

/// Runs a pass at once, which is the offer of the start order, then on every
/// tick for as long as the daemon serves.
pub(super) async fn run(mut work: Upkeep) {
    let mut ticks = interval(work.every);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut hinted = false;
    loop {
        ticks.tick().await;
        if timeout(STEP, work.sessions.poll()).await.is_err() {
            tracing::warn!("polling the sessions took over {} s", STEP.as_secs());
        }
        work.overview.changed();

        let (pairing, sessions) = (Arc::clone(&work.pairing), Arc::clone(&work.sessions));
        let pass = tokio::task::spawn_blocking(move || pairing_pass(&pairing, &sessions));
        match timeout(STEP, pass).await {
            Ok(Ok(hint)) => {
                // One report per stall: the hint would repeat on every tick.
                if let Some(hint) = &hint
                    && !hinted
                {
                    tracing::warn!("pairing_stalled: {hint}");
                }
                hinted = hint.is_some();
            }
            Ok(Err(error)) => tracing::warn!(%error, "the pairing upkeep failed"),
            Err(_) => tracing::warn!("the pairing upkeep took over {} s", STEP.as_secs()),
        }
        follow_pairings(&mut work).await;
    }
}

/// Rewrites `gate.json` when whether a pairing is live, or the served kid, has
/// changed since it was last written: a console reads `paired` from it and
/// must not see a stale answer until the next restart. A failed write is
/// retried next tick.
async fn follow_pairings(work: &mut Upkeep) {
    let paired = work.pairing.paired();
    // The kid comes from the served signer, never the start-up snapshot: a reset replaces it.
    let kid = work.late.kid();
    if paired == work.file.paired && kid == work.file.kid {
        return;
    }
    let (path, file) = (
        work.gate_path.clone(),
        GateFile {
            paired,
            key: key_of(kid.as_ref()),
            kid,
            ..work.file.clone()
        },
    );
    let written = tokio::task::spawn_blocking(move || write_gate_file(&path, &file).map(|()| file));
    match timeout(STEP, written).await {
        Ok(Ok(Ok(file))) => work.file = file,
        Ok(Ok(Err(error))) => tracing::warn!(%error, "gate.json was not updated"),
        Ok(Err(error)) => tracing::warn!(%error, "gate.json was not updated"),
        Err(_) => tracing::warn!("updating gate.json took over {} s", STEP.as_secs()),
    }
}

/// One pairing pass: the offer a summary calls for, the expiry, and the hint
/// to give while a page that was offered has not been opened.
fn pairing_pass(pairing: &Pairing, sessions: &SessionTable) -> Option<String> {
    let summaries: Vec<SessionSummary> = sessions
        .rows()
        .iter()
        .filter_map(|row| sessions.summary(&row.server_id))
        .collect();
    if let Some(Offer::Opened { file }) = pairing.on_summaries(&summaries) {
        tracing::info!(page = %file.display(), "a pairing page was opened");
    }
    pairing.maintain();
    pairing.stalled().then(|| pairing.stall_hint())
}
