//! The two secrets the overview mints: the single-use ticket that carries a
//! browser from the gate origin to a session origin, and the `hex_gs` value
//! that origin then sets. Both are random, held only as SHA-256 hashes, and
//! tied to the pairing that made them.

use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

/// How long a ticket opens a session origin.
pub(super) const TICKET_TTL: Duration = Duration::from_secs(30);

/// How long a `hex_gs` value grants a session.
pub(super) const GRANT_TTL: Duration = Duration::from_hours(12);

/// The `Max-Age` of the `hex_gs` cookie, the grant's lifetime in seconds.
pub(super) const GRANT_MAX_AGE: u64 = 43_200;

const MAX_TICKETS: usize = 256;
const MAX_GRANTS: usize = 1024;

/// A random 256-bit secret as lowercase hex, or `None` without OS randomness.
pub(super) fn secret() -> Option<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(hex_of(&bytes))
}

fn hex_of(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(64), |mut text, byte| {
            // Writing to a `String` cannot fail.
            let _ = write!(text, "{byte:02x}");
            text
        })
}

fn hash(secret: &str) -> String {
    hex_of(&Sha256::digest(secret.as_bytes()))
}

struct Ticket {
    hash: String,
    server_id: String,
    pairing: String,
    expires: Instant,
}

struct Row {
    hash: String,
    server_id: String,
    pairing: String,
    expires: Instant,
}

/// The live tickets and grants, oldest first.
#[derive(Default)]
pub(super) struct Store {
    tickets: Vec<Ticket>,
    grants: Vec<Row>,
}

impl Store {
    /// Remembers a ticket for `server_id` made by `pairing`.
    pub(super) fn put_ticket(
        &mut self,
        ticket: &str,
        server_id: &str,
        pairing: &str,
        now: Instant,
    ) {
        self.tickets.retain(|held| held.expires > now);
        if self.tickets.len() >= MAX_TICKETS {
            self.tickets.remove(0);
        }
        self.tickets.push(Ticket {
            hash: hash(ticket),
            server_id: server_id.to_owned(),
            pairing: pairing.to_owned(),
            expires: now + TICKET_TTL,
        });
    }

    /// Spends `ticket`: the pairing that made it, when it is live and was made
    /// for `server_id`. A ticket is spent by any attempt, so a ticket tried on
    /// the wrong session is gone.
    pub(super) fn take_ticket(
        &mut self,
        ticket: &str,
        server_id: &str,
        now: Instant,
    ) -> Option<String> {
        let wanted = hash(ticket);
        let at = self.tickets.iter().position(|held| held.hash == wanted)?;
        let held = self.tickets.remove(at);
        (held.expires > now && held.server_id == server_id).then_some(held.pairing)
    }

    /// Remembers a `hex_gs` value of `pairing` on `server_id`.
    pub(super) fn put_grant(&mut self, value: &str, server_id: &str, pairing: &str, now: Instant) {
        self.grants.retain(|held| held.expires > now);
        if self.grants.len() >= MAX_GRANTS {
            self.grants.remove(0);
        }
        self.grants.push(Row {
            hash: hash(value),
            server_id: server_id.to_owned(),
            pairing: pairing.to_owned(),
            expires: now + GRANT_TTL,
        });
    }

    /// The pairing `value` was minted under, when it is live on `server_id`.
    pub(super) fn grant(&self, server_id: &str, value: &str, now: Instant) -> Option<String> {
        let wanted = hash(value);
        self.grants
            .iter()
            .find(|held| held.hash == wanted && held.server_id == server_id && held.expires > now)
            .map(|held| held.pairing.clone())
    }

    /// Ends everything `pairing` holds.
    pub(super) fn forget(&mut self, pairing: &str) {
        self.tickets.retain(|held| held.pairing != pairing);
        self.grants.retain(|held| held.pairing != pairing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_64_hex_and_new_every_time() {
        let (a, b) = (secret().expect("a secret"), secret().expect("a secret"));
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn the_oldest_ticket_goes_when_the_store_is_full() {
        let (mut store, now) = (Store::default(), Instant::now());
        for n in 0..=MAX_TICKETS {
            store.put_ticket(&format!("t{n}"), "srv", "p1", now);
        }
        assert_eq!(store.tickets.len(), MAX_TICKETS);
        assert_eq!(store.take_ticket("t0", "srv", now), None);
        assert_eq!(
            store.take_ticket(&format!("t{MAX_TICKETS}"), "srv", now),
            Some("p1".to_owned())
        );
    }
}
