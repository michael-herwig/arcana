//! Clarification markers: `[NEEDS CLARIFICATION: <q>] Recommended:
//! <a> — <reason>`, numbered in source order. The overview rows and the
//! `clarify-<n>` controls read the same list, so their numbers agree.

use super::scan::Src;

const OPEN: &str = "[NEEDS CLARIFICATION:";

/// One marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Clarify {
    /// From 1, in source order.
    pub(crate) n: usize,
    pub(crate) question: String,
    /// The text after `Recommended:`, empty when the marker has none.
    pub(crate) recommended: String,
    /// What follows the dash after the recommendation.
    pub(crate) reason: String,
    pub(crate) line: u32,
    /// The marker opens its line, after at most a list bullet: its paragraph
    /// or list item can be replaced by the control.
    pub(crate) leading: bool,
}

impl Clarify {
    /// Changes whenever the marker text changes, so the client can tell a
    /// stale answer from a current one.
    pub(crate) fn sig(&self) -> String {
        let hash = [&self.question, &self.recommended, &self.reason]
            .iter()
            .flat_map(|part| part.bytes().chain([0]))
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
        format!("{hash:016x}")
    }
}

/// True when only a list bullet (`-`, `*`, `+`, `1.` or `1)`) precedes the marker.
fn opens_line(before: &str) -> bool {
    let bullet = before.trim();
    let number = bullet
        .strip_suffix(['.', ')'])
        .is_some_and(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()));
    bullet.is_empty() || matches!(bullet, "-" | "*" | "+") || number
}

pub(super) fn parse(src: &Src<'_>) -> Vec<Clarify> {
    let mut found = Vec::new();
    for (index, line) in src.prose(0..src.len()) {
        let Some((before, rest)) = line.split_once(OPEN) else {
            continue;
        };
        let Some((question, after)) = rest.split_once(']') else {
            continue;
        };
        let text = after
            .split_once("Recommended:")
            .map_or("", |(_, text)| text.trim());
        let (recommended, reason) = match text.find(" \u{2014} ").or_else(|| text.find(" - ")) {
            Some(at) => (
                text.get(..at).unwrap_or(text),
                text.get(at..)
                    .map_or("", |tail| tail.trim_start_matches([' ', '\u{2014}', '-'])),
            ),
            None => (text, ""),
        };
        found.push(Clarify {
            n: found.len() + 1,
            question: question.trim().to_owned(),
            recommended: recommended.trim().to_owned(),
            reason: reason.trim().to_owned(),
            line: Src::number(index),
            leading: opens_line(before),
        });
    }
    found
}
