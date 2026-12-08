//! Manual pairing: a code printed at the terminal, typed into a browser the
//! human cannot have the daemon open, and confirmed with `y` at the terminal.

use super::crypto::{self, RandomError};
use super::stores::{Finish, MANUAL_TRIES, Manual, PendingBrowser, Phase};
use super::{CODE_TTL_MS, Inner, ManualOffer, Pairing, TOKEN_TTL_MS};
use crate::gate::proto::PairMethod;

/// Why a manual answer was not taken.
#[derive(Debug, thiserror::Error)]
pub enum ManualError {
    /// No browser is waiting on that code.
    #[error("no browser is waiting on that code")]
    NotPending,
    /// The operating system gave no random bytes.
    #[error(transparent)]
    Random(#[from] RandomError),
}

/// What typing a code did.
pub(crate) enum Submitted {
    /// The browser waits for the terminal; it polls with this ticket.
    Waiting(String),
    /// The code is wrong, used or expired.
    Wrong,
}

/// What polling a ticket found.
pub(crate) enum Polled {
    Waiting,
    Approved(String),
    Refused,
    Unknown,
}

fn same_code(held: &str, typed: &str) -> bool {
    crypto::same(held, &typed.trim().to_ascii_uppercase())
}

/// A browser types `code`.
pub(crate) fn submit(
    inner: &mut Inner,
    code: &str,
    browser: PendingBrowser,
    now: u64,
) -> Result<Submitted, RandomError> {
    if inner
        .manual
        .as_ref()
        .is_some_and(|manual| now >= manual.expires_ms)
    {
        inner.manual = None;
    }
    let Some(manual) = inner.manual.as_mut() else {
        return Ok(Submitted::Wrong);
    };
    if !matches!(manual.phase, Phase::Live) {
        return Ok(Submitted::Wrong);
    }
    if !same_code(&manual.code, code) {
        manual.tries += 1;
        if manual.tries >= MANUAL_TRIES {
            inner.manual = None;
        }
        return Ok(Submitted::Wrong);
    }
    let ticket = crypto::secret::<32>()?;
    manual.phase = Phase::Pending {
        ticket: ticket.clone(),
        browser,
    };
    Ok(Submitted::Waiting(ticket))
}

/// A browser asks about its `ticket`.
pub(crate) fn poll(inner: &mut Inner, ticket: &str, now: u64) -> Polled {
    if inner
        .manual
        .as_ref()
        .is_some_and(|manual| now >= manual.expires_ms)
    {
        inner.manual = None;
    }
    let Some(manual) = inner.manual.as_mut() else {
        return Polled::Unknown;
    };
    let (Phase::Pending { ticket: held, .. }
    | Phase::Approved { ticket: held, .. }
    | Phase::Refused { ticket: held }) = &manual.phase
    else {
        return Polled::Unknown;
    };
    if !crypto::same(held, ticket) {
        return Polled::Unknown;
    }
    match std::mem::replace(&mut manual.phase, Phase::Live) {
        Phase::Pending { ticket, browser } => {
            manual.phase = Phase::Pending { ticket, browser };
            Polled::Waiting
        }
        Phase::Approved { token, .. } => {
            inner.manual = None;
            Polled::Approved(token)
        }
        Phase::Refused { .. } | Phase::Live => {
            inner.manual = None;
            Polled::Refused
        }
    }
}

impl Pairing {
    /// Makes the manual code, replacing any earlier one, and names the
    /// addresses to type it at.
    ///
    /// # Panics
    /// When the operating system's random source fails: there is then no
    /// safe code to hand out.
    #[expect(
        clippy::expect_used,
        reason = "a failing system random source leaves no safe code to print"
    )]
    pub fn manual_offer(&self) -> ManualOffer {
        let code = crypto::manual_code().expect("the operating system's random bytes");
        self.lock().manual = Some(Manual {
            code: code.clone(),
            expires_ms: self.now() + CODE_TTL_MS,
            tries: 0,
            phase: Phase::Live,
        });
        ManualOffer {
            code,
            urls: self.gate_urls(),
        }
    }

    /// The browser that typed `code`, while the terminal's answer is open.
    pub fn pending_manual(&self, code: &str) -> Option<PendingBrowser> {
        let now = self.now();
        let inner = self.lock();
        let manual = inner
            .manual
            .as_ref()
            .filter(|manual| now < manual.expires_ms)?;
        match &manual.phase {
            Phase::Pending { browser, .. } if same_code(&manual.code, code) => {
                Some(browser.clone())
            }
            _ => None,
        }
    }

    /// Records the terminal's answer for the browser that typed `code`. A
    /// refusal burns the code.
    ///
    /// # Errors
    /// [`ManualError::NotPending`] when no browser waits on `code`.
    pub fn confirm_manual(&self, code: &str, accepted: bool) -> Result<(), ManualError> {
        let now = self.now();
        let mut inner = self.lock();
        let Some(manual) = inner
            .manual
            .as_mut()
            .filter(|manual| now < manual.expires_ms)
        else {
            return Err(ManualError::NotPending);
        };
        let Phase::Pending { ticket, browser } = &manual.phase else {
            return Err(ManualError::NotPending);
        };
        if !same_code(&manual.code, code) {
            return Err(ManualError::NotPending);
        }
        let (ticket, origin) = (ticket.clone(), browser.origin.clone());
        if !accepted {
            manual.phase = Phase::Refused { ticket };
            return Ok(());
        }
        let token = crypto::secret::<32>()?;
        manual.phase = Phase::Approved {
            ticket,
            token: token.clone(),
        };
        let gone = inner.tokens.put(
            crypto::sha256_hex(&token),
            now + TOKEN_TTL_MS,
            Finish {
                origin,
                method: PairMethod::Manual,
                replaces: None,
            },
            now,
        );
        drop(gone);
        Ok(())
    }
}
