//! `pair` and `unpair`: both ask the running daemon, which owns the
//! pairings, and neither works without one.

use std::io::{self, BufRead, IsTerminal, Write};
use std::time::Duration;

use crate::gate::invocation;
use crate::gate::proto::{self, StatusPairing};
use clap::Args;
use serde::Deserialize;
use serde_json::json;

use super::home::{Answer, Home};
use super::report::{Done, Failure, Hint, push_line};
use crate::gate_daemon::pair::{PendingBrowser, ask_terminal};

/// How long one `pair/pending` request may take: the daemon holds it for 25 s.
const PENDING_WAIT: Duration = Duration::from_secs(30);

/// Requests that cover the 5 minutes a manual code lives.
const PENDING_POLLS: usize = 13;

/// Arguments of `unpair`.
#[derive(Debug, Args)]
pub(super) struct Unpair {
    /// The pairings to end, as `status` lists them.
    #[arg(
        value_name = "ID",
        required_unless_present = "all",
        conflicts_with = "all"
    )]
    ids: Vec<String>,
    /// End every pairing.
    #[arg(long)]
    all: bool,
}

/// What the daemon answers to `POST /control/v1/pair`.
#[derive(Debug, Default, Deserialize)]
struct Offer {
    #[serde(default)]
    opened: bool,
    code: Option<String>,
    #[serde(default)]
    urls: Vec<String>,
}

/// What the daemon answers to `POST /control/v1/unpair`.
#[derive(Debug, Deserialize)]
struct Removed {
    removed: Vec<StatusPairing>,
}

/// What the daemon answers to `GET /control/v1/pair/pending` when a browser typed the code.
#[derive(Debug, Deserialize)]
struct Pending {
    ua: String,
    origin: String,
}

/// The answer's body when the daemon said 200, else the failure.
fn ok_body(answer: &Answer, what: &str) -> Result<(), Failure> {
    if answer.status == 200 {
        Ok(())
    } else {
        Err(Failure::unavailable(format!(
            "the daemon answered {what} with {}",
            answer.status
        )))
    }
}

pub(super) fn pair(home: &Home, manual: bool, json_mode: bool) -> Result<Done, Failure> {
    if manual && home.lock_held() && !std::io::stdin().is_terminal() {
        return Err(Failure::usage(
            "pair --manual asks you to confirm each browser at the terminal, and there is none",
        )
        .hinted(Hint::help(format!(
            "run `{} pair` for the automatic page, or run this command in a terminal",
            invocation::prefix()
        ))));
    }
    let body = json!({"mode": if manual { "manual" } else { "auto" }}).to_string();
    let answer = home.control("POST", "/control/v1/pair", body.as_bytes())?;
    ok_body(&answer, "the pairing request")?;
    let offer: Offer = proto::from_slice(&answer.body).map_err(|error| {
        Failure::unavailable(format!("the daemon's offer does not parse: {error}"))
    })?;
    let mut text = String::new();
    if manual {
        return manual_pairing(home, &offer, json_mode);
    }
    if offer.opened {
        push_line(
            &mut text,
            format_args!("opened the pairing page in the browser"),
        );
    } else {
        push_line(
            &mut text,
            format_args!(
                "no browser could be opened; run `{} pair --manual` to pair with a code",
                invocation::prefix()
            ),
        );
    }
    Ok(Done::new(
        text,
        json!({"mode": "auto", "opened": offer.opened, "code": offer.code, "urls": offer.urls}),
    ))
}

/// Shows the code and the addresses, then stays until a browser types the
/// code and the terminal says yes or no. The offer goes to stdout in text
/// mode and to stderr under `--json`, where stdout holds the result only.
fn manual_pairing(home: &Home, offer: &Offer, json_mode: bool) -> Result<Done, Failure> {
    let Some(code) = offer.code.as_deref() else {
        return Err(Failure::unavailable(
            "the daemon's offer holds no pairing code",
        ));
    };
    let mut shown = String::new();
    push_line(
        &mut shown,
        format_args!("pairing code {code}, valid for 5 minutes"),
    );
    for url in &offer.urls {
        push_line(
            &mut shown,
            format_args!("open {url} in the browser and type the code"),
        );
    }
    let said = if json_mode {
        io::stderr().write_all(shown.as_bytes())
    } else {
        io::stdout()
            .write_all(shown.as_bytes())
            .and_then(|()| io::stdout().flush())
    };
    said.map_err(|error| Failure::unavailable(format!("cannot print the code: {error}")))?;

    let waiting = answer_browser(
        || next_browser(home, code),
        |accept| confirm(home, code, accept),
        PENDING_POLLS,
        &mut io::stdin().lock(),
        &mut io::stderr(),
    )?;
    let line = match waiting {
        Some(true) => "confirmed; the browser finishes the pairing\n",
        Some(false) => {
            return Err(Failure::refused(
                "policy",
                "the pairing was refused at the terminal and the code is burned",
            ));
        }
        None => {
            return Err(Failure::environment(
                "timeout",
                "no browser typed the code before it expired",
            )
            .hinted(Hint::help(format!(
                "run `{} pair --manual` for a new code",
                invocation::prefix()
            ))));
        }
    };
    Ok(Done::new(
        line,
        json!({"mode": "manual", "opened": offer.opened, "code": offer.code, "urls": offer.urls}),
    ))
}

/// Asks `pending` for a browser up to `polls` times; the first one found is
/// shown to the person at `input` and `output`, and `confirm` gets the answer.
/// `None` means no browser came.
fn answer_browser(
    mut pending: impl FnMut() -> Result<Option<PendingBrowser>, Failure>,
    confirm: impl FnOnce(bool) -> Result<(), Failure>,
    polls: usize,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> Result<Option<bool>, Failure> {
    for _ in 0..polls {
        let Some(browser) = pending()? else {
            continue;
        };
        let accepted = ask_terminal(&browser, input, output)
            .map_err(|error| Failure::unavailable(format!("the terminal failed: {error}")))?;
        confirm(accepted)?;
        return Ok(Some(accepted));
    }
    Ok(None)
}

/// One long-poll of `pair/pending`: the browser that typed `code`, or `None`
/// when the daemon's hold ran out first.
fn next_browser(home: &Home, code: &str) -> Result<Option<PendingBrowser>, Failure> {
    let path = format!("/control/v1/pair/pending?code={code}");
    let answer = home.control_within("GET", &path, b"", PENDING_WAIT)?;
    match answer.status {
        204 => Ok(None),
        200 => {
            let found: Pending = proto::from_slice(&answer.body).map_err(|error| {
                Failure::unavailable(format!("the daemon's answer does not parse: {error}"))
            })?;
            Ok(Some(PendingBrowser {
                ua: found.ua,
                origin: found.origin,
            }))
        }
        other => Err(Failure::unavailable(format!(
            "the daemon answered the pending request with {other}"
        ))),
    }
}

/// Tells the daemon what the terminal answered.
fn confirm(home: &Home, code: &str, accept: bool) -> Result<(), Failure> {
    let body = json!({"code": code, "accept": accept}).to_string();
    let answer = home.control("POST", "/control/v1/pair/confirm", body.as_bytes())?;
    match answer.status {
        200 => Ok(()),
        404 => Err(Failure::refused(
            "conflict",
            "the code is no longer waiting for an answer",
        )),
        other => Err(Failure::unavailable(format!(
            "the daemon answered the confirmation with {other}"
        ))),
    }
}

pub(super) fn unpair(home: &Home, args: &Unpair) -> Result<Done, Failure> {
    let body = if args.all {
        json!({"all": true})
    } else {
        json!({"ids": args.ids})
    }
    .to_string();
    let answer = home.control("POST", "/control/v1/unpair", body.as_bytes())?;
    ok_body(&answer, "the unpair request")?;
    let done: Removed = proto::from_slice(&answer.body).map_err(|error| {
        Failure::unavailable(format!("the daemon's answer does not parse: {error}"))
    })?;
    let mut text = String::new();
    for pairing in &done.removed {
        push_line(
            &mut text,
            format_args!("unpaired {} ({})", pairing.id, pairing.origin),
        );
    }
    if done.removed.is_empty() {
        push_line(&mut text, format_args!("no such pairing"));
    }
    push_line(
        &mut text,
        format_args!("pair a browser again with `{} pair`", invocation::prefix()),
    );
    Ok(Done::new(text, json!({"removed": done.removed})))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn browser() -> PendingBrowser {
        PendingBrowser {
            ua: "Test Browser".to_owned(),
            origin: "http://localhost:7741".to_owned(),
        }
    }

    /// Answers `None` for `empty` polls, then the browser.
    fn arrives_after(empty: usize) -> impl FnMut() -> Result<Option<PendingBrowser>, Failure> {
        let mut left = empty;
        move || {
            if left == 0 {
                Ok(Some(browser()))
            } else {
                left -= 1;
                Ok(None)
            }
        }
    }

    fn ran(typed: &str, empty: usize, polls: usize) -> (Option<bool>, Vec<bool>, String) {
        let mut sent = Vec::new();
        let mut shown = Vec::new();
        let said = answer_browser(
            arrives_after(empty),
            |accept| {
                sent.push(accept);
                Ok(())
            },
            polls,
            &mut Cursor::new(typed.to_owned()),
            &mut shown,
        )
        .map_err(|failure| failure.message.clone())
        .expect("no failure");
        (said, sent, String::from_utf8(shown).expect("text"))
    }

    #[test]
    fn a_y_at_the_terminal_confirms_the_browser_that_came_on_a_later_poll() {
        let (said, sent, shown) = ran("y\n", 2, 5);
        assert_eq!((said, sent), (Some(true), vec![true]));
        assert_eq!(
            shown,
            "Pair browser \"Test Browser\" on http://localhost:7741? [y/N] "
        );
    }

    #[test]
    fn anything_but_y_refuses_and_still_tells_the_daemon() {
        for typed in ["n\n", "\n", "yes\n", ""] {
            let (said, sent, _) = ran(typed, 0, 1);
            assert_eq!((said, sent), (Some(false), vec![false]), "{typed:?}");
        }
    }

    #[test]
    fn a_code_nobody_types_asks_nothing_and_confirms_nothing() {
        let (said, sent, shown) = ran("y\n", 3, 3);
        assert_eq!((said, sent.len(), shown.as_str()), (None, 0, ""));
    }

    #[test]
    fn a_failed_poll_ends_the_wait_with_its_failure() {
        let mut shown = Vec::new();
        let failed = answer_browser(
            || Err(Failure::unavailable("the daemon is gone")),
            |_| Ok(()),
            3,
            &mut Cursor::new("y\n"),
            &mut shown,
        );
        assert!(failed.is_err_and(|failure| failure.message == "the daemon is gone"));
        assert_eq!(shown, Vec::<u8>::new());
    }
}
