//! Resolution of an element anchor: the seven-step ladder over the parts index.

use std::time::{Duration, Instant};

use super::parts::{PartEntry, RECORD_TOP, is_stable};
use super::{Indexed, Resolved, exact_text, fuzzy};
use crate::console::model::{Anchor, AnchorPart, AnchorState};

/// Label or text likeness at which step 5 accepts a part of the same kind.
const LIKE: f32 = 0.8;

fn placed(entry: &PartEntry, state: AnchorState) -> Resolved {
    Resolved {
        state,
        block: (!entry.block.is_empty()).then(|| entry.block.clone()),
        // An element has no span of its own: the page marks it as a whole.
        start: 0,
        end: 0,
        part: Some(entry.key.clone()),
        lines: entry.lines,
    }
}

/// Time step 5 may spend diffing all its candidates together.
const LIKE_BUDGET: Duration = Duration::from_millis(50);

/// How alike `a` and `b` are, 0 to 1. The ratio is twice the common length over
/// both lengths and the common part is at most the shorter text, so a pair too
/// uneven to reach [`LIKE`] scores 0 without a diff; the diff gives up at `deadline`.
fn likeness(a: &str, b: &str, deadline: Instant) -> f32 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let (la, lb) = (a.chars().count(), b.chars().count());
    // 2 * shorter / (la + lb) < 0.8, in integers.
    if 5 * la.min(lb) < 2 * (la + lb) {
        return 0.0;
    }
    similar::TextDiff::configure()
        .deadline(deadline)
        .diff_chars(a, b)
        .ratio()
}

/// Of `candidates` the ones closest to the stored place: same parent, then
/// nearest old ordinal, then nearest old lines. The flag is true when one is left.
fn tie_break<'a>(
    mut candidates: Vec<&'a PartEntry>,
    stored: &AnchorPart,
) -> Option<(&'a PartEntry, bool)> {
    if let Some(parent) = stored.trail.last().map(|t| t.key.as_str()) {
        let same: Vec<&PartEntry> = candidates
            .iter()
            .copied()
            .filter(|e| e.parent.as_deref() == Some(parent))
            .collect();
        if !same.is_empty() {
            candidates = same;
        }
    }
    let nearest = |candidates: Vec<&'a PartEntry>, score: &dyn Fn(&PartEntry) -> Option<u32>| {
        let best = candidates.iter().filter_map(|e| score(e)).min();
        match best {
            Some(best) => candidates
                .into_iter()
                .filter(|e| score(e) == Some(best))
                .collect(),
            None => candidates,
        }
    };
    if candidates.len() > 1
        && let Some(old) = stored.ord
    {
        candidates = nearest(candidates, &|e| {
            e.ordinal
                .map(|(n, _)| u32::try_from(n).unwrap_or(u32::MAX).abs_diff(old))
        });
    }
    if candidates.len() > 1
        && let Some((old, _)) = stored.lines
    {
        candidates = nearest(candidates, &|e| {
            e.lines
                .map(|(a, _)| u32::try_from(a).unwrap_or(u32::MAX).abs_diff(old))
        });
    }
    let sure = candidates.len() == 1;
    candidates.first().map(|entry| (*entry, sure))
}

/// Places `anchor`, whose `part` is `stored`, in `projection`.
pub(super) fn resolve_part(anchor: &Anchor, stored: &AnchorPart, indexed: &Indexed) -> Resolved {
    let entries = &indexed.parts;
    let projection = &indexed.projection;
    let by_key = entries.iter().find(|e| e.key == stored.key);
    let same_revision = !anchor.rev.is_empty()
        && anchor.rev == projection.rev
        && anchor.proj_version == projection.proj_version;
    // 1 and 2: the key is still there.
    if let Some(entry) = by_key {
        if same_revision {
            return placed(entry, AnchorState::Anchored);
        }
        if is_stable(&stored.key) {
            let state = if entry.fp() == stored.fp {
                AnchorState::Anchored
            } else {
                AnchorState::Fuzzy
            };
            return placed(entry, state);
        }
        if entry.fp() == stored.fp {
            return placed(entry, AnchorState::Anchored);
        }
    }
    // 3: the same kind and text under another key.
    let same: Vec<&PartEntry> = entries
        .iter()
        .filter(|e| e.kind == stored.kind && e.fp() == stored.fp && e.key != stored.key)
        // A slot has no text, so its fingerprint names no one.
        .filter(|_| stored.kind != "slot")
        .collect();
    if let Some((entry, sure)) = tie_break(same, stored) {
        let state = if sure {
            AnchorState::Anchored
        } else {
            AnchorState::Fuzzy
        };
        return placed(entry, state);
    }
    // 4: a slot that was filled now has its section.
    if let Some(slug) = stored.key.strip_prefix("slot-")
        && let Some(section) = entries
            .iter()
            .find(|e| e.kind == "section" && e.key == slug)
    {
        return placed(section, AnchorState::Fuzzy);
    }
    // 5: a part of the same kind under the deepest surviving ancestor, alike enough.
    let surviving = stored
        .trail
        .iter()
        .rev()
        .find_map(|t| entries.iter().find(|e| e.key == t.key));
    if let Some(parent) = surviving {
        let quote = anchor.quote.exact.as_str();
        let deadline = Instant::now() + LIKE_BUDGET;
        let best = entries
            .iter()
            .filter(|e| e.kind == stored.kind && e.parent.as_deref() == Some(parent.key.as_str()))
            .map(|e| {
                let score = if quote.is_empty() {
                    0.0
                } else {
                    likeness(&e.text, quote, deadline).max(likeness(&e.label, quote, deadline))
                };
                (score, e)
            })
            .filter(|(score, _)| *score >= LIKE)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, entry)) = best {
            return placed(entry, AnchorState::Fuzzy);
        }
    }
    // 6: the fallback quote through the selection stages.
    if let Some(mut found) = exact_text(anchor, projection).or_else(|| fuzzy(anchor, projection)) {
        found.state = AnchorState::Fuzzy;
        return found;
    }
    // 7: orphaned, on the deepest part that survives.
    let host = surviving.filter(|e| e.key != RECORD_TOP);
    Resolved {
        state: AnchorState::Orphaned,
        block: host.map(|e| e.block.clone()).filter(|b| !b.is_empty()),
        start: 0,
        end: 0,
        part: Some(surviving.map_or_else(|| RECORD_TOP.to_owned(), |e| e.key.clone())),
        lines: surviving.and_then(|e| e.lines),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_uneven_pair_scores_zero_and_a_close_pair_passes() {
        let later = Instant::now() + Duration::from_secs(5);
        assert!(likeness("short", &"long ".repeat(50), later).abs() < f32::EPSILON);
        assert!(likeness("the quick brown fox", "the quick brown fax", later) >= LIKE);
        assert!((likeness("", "", later) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_big_diff_gives_up_at_its_deadline() {
        let a = "ab".repeat(100_000);
        let b = "ba".repeat(100_000);
        let started = Instant::now();
        likeness(&a, &b, started);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }
}
