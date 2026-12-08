//! Anchors: the projection of a rendered record to text, and the four-stage
//! resolution of a stored anchor against it (same revision, exact text, fuzzy
//! match, orphaned). Offsets are UTF-16 code units of a block's projection.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use diff_match_patch_rs::{Compat, DiffMatchPatch};

use super::model::{Anchor, AnchorState, PROJ_VERSION};
use super::render::{Block, Rendered};

mod ladder;
mod parts;

pub(crate) use parts::projection;
pub use parts::{
    PartEntry, RECORD_TOP, anchor_part, fingerprint, head, is_stable, kind_word, trail as trail_of,
};

/// Projections kept before the cache starts over; a record has few live revisions.
const CACHE_CAP: usize = 32;
/// Bitap threshold and distance of stage 3.
const BITAP_THRESHOLD: f32 = 0.4;
const BITAP_DISTANCE: usize = 1_000;

/// One block's projection text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedBlock {
    /// The block key.
    pub key: String,
    /// The block's text nodes joined.
    pub text: String,
}

/// A record's projection: its blocks' text in document order, blocks joined
/// by a blank line, with a version naming the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Projection {
    /// SHA-256 of the record bytes this projection was made from; empty when
    /// unknown, which never equals an anchor's revision.
    pub rev: String,
    /// Version of the projection rules.
    pub proj_version: u32,
    /// The blocks.
    pub blocks: Vec<ProjectedBlock>,
}

impl Projection {
    /// An empty projection of the current rules.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            rev: String::new(),
            proj_version: PROJ_VERSION,
            blocks: Vec::new(),
        }
    }

    /// This projection stamped with the revision of its record.
    #[must_use]
    pub fn with_rev(mut self, rev: impl Into<String>) -> Self {
        self.rev = rev.into();
        self
    }
}

/// Where an anchor ended up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// Anchored, fuzzy or orphaned.
    pub state: AnchorState,
    /// The block holding the span; the stored block for an orphan, `None`
    /// when that block is gone (the record top).
    pub block: Option<String>,
    /// First UTF-16 code unit of the span in the block's text.
    pub start: u32,
    /// One past the last code unit.
    pub end: u32,
    /// The key of the element the anchor sits on, for an element anchor and
    /// for a selection whose part is known.
    pub part: Option<String>,
    /// That element's source lines at the resolving revision.
    pub lines: Option<(usize, usize)>,
}

/// A projection with the parts index of the same render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indexed {
    /// The blocks' text.
    pub projection: Projection,
    /// Every comment target, the record first, in document order.
    pub parts: Vec<PartEntry>,
}

impl Indexed {
    /// The entry with `key`.
    #[must_use]
    pub fn part(&self, key: &str) -> Option<&PartEntry> {
        self.parts.iter().find(|entry| entry.key == key)
    }
}

/// Projections by `(rev, proj_version)`, so a record viewed again at the same
/// revision is not rendered or projected twice; parts indexes by
/// `(rev, path, proj_version)`, because review parts depend on the record's
/// path and git root as well as its bytes.
#[derive(Debug, Default)]
pub struct ProjectionCache {
    entries: Mutex<HashMap<(String, u32), Arc<Projection>>>,
    indexed: Mutex<IndexCache>,
}

type IndexKey = (String, String, u32);

/// Parts indexes with the tick of their last use; the least recently used goes first at the cap.
#[derive(Debug, Default)]
struct IndexCache {
    tick: u64,
    slots: HashMap<IndexKey, (u64, Arc<Indexed>)>,
}

impl ProjectionCache {
    /// The projection of the record at `rev`; `blocks` runs only on a miss.
    pub fn get_or_project(
        &self,
        rev: &str,
        blocks: impl FnOnce() -> Vec<Block>,
    ) -> Arc<Projection> {
        let key = (rev.to_owned(), PROJ_VERSION);
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(hit) = entries.get(&key) {
            return Arc::clone(hit);
        }
        let built = Arc::new(project(&blocks()).with_rev(rev));
        // Dropping everything at the cap keeps memory bounded without an LRU.
        if entries.len() >= CACHE_CAP {
            entries.clear();
        }
        entries.insert(key, Arc::clone(&built));
        built
    }

    /// [`Self::get_or_project`] with the parts index of the record at `path`;
    /// `render` runs only on a miss, outside the lock, so one slow render does
    /// not hold up every other lookup. Two misses of one key may both render;
    /// the first to finish is kept.
    pub fn get_or_index(
        &self,
        rev: &str,
        path: &str,
        render: impl FnOnce() -> Rendered,
    ) -> Arc<Indexed> {
        let key = (rev.to_owned(), path.to_owned(), PROJ_VERSION);
        if let Some(hit) = self.touch(&key) {
            return hit;
        }
        let built = Arc::new(index(&render(), rev));
        let mut cache = self.indexed.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, raced)) = cache.slots.get(&key) {
            return Arc::clone(raced);
        }
        if cache.slots.len() >= CACHE_CAP {
            let oldest = cache
                .slots
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                cache.slots.remove(&oldest);
            }
        }
        cache.tick += 1;
        let tick = cache.tick;
        cache.slots.insert(key, (tick, Arc::clone(&built)));
        built
    }

    fn touch(&self, key: &IndexKey) -> Option<Arc<Indexed>> {
        let mut cache = self.indexed.lock().unwrap_or_else(PoisonError::into_inner);
        cache.tick += 1;
        let tick = cache.tick;
        let (used, hit) = cache.slots.get_mut(key)?;
        *used = tick;
        Some(Arc::clone(hit))
    }
}

/// The projection and parts index of a render, stamped with `rev`.
#[must_use]
pub fn index(rendered: &Rendered, rev: &str) -> Indexed {
    let projection = project(&rendered.blocks).with_rev(rev);
    let parts = parts::index(rendered, &projection.blocks);
    Indexed { projection, parts }
}

/// Places `anchor`: an element anchor by the ladder, a selection by the
/// four stages, an orphaned selection on the part it was made in.
#[must_use]
pub fn resolve_indexed(anchor: &Anchor, indexed: &Indexed) -> Resolved {
    let Some(stored) = anchor.part.as_ref() else {
        return resolve(anchor, &indexed.projection);
    };
    if stored.whole {
        return ladder::resolve_part(anchor, stored, indexed);
    }
    let mut found = resolve(anchor, &indexed.projection);
    let host = indexed.part(&stored.key);
    if found.state == AnchorState::Orphaned {
        let placed = ladder::resolve_part(anchor, stored, indexed);
        found.block = placed.block;
        found.part = placed.part;
        found.lines = placed.lines;
    } else {
        found.part = host.map(|entry| entry.key.clone());
        found.lines = host.and_then(|entry| entry.lines);
    }
    found
}

/// The projection of `blocks`, not yet stamped with a revision.
#[must_use]
pub fn project(blocks: &[Block]) -> Projection {
    Projection {
        rev: String::new(),
        proj_version: PROJ_VERSION,
        blocks: blocks
            .iter()
            .map(|block| ProjectedBlock {
                key: block.key.clone(),
                text: block.text_nodes.concat(),
            })
            .collect(),
    }
}

/// Places `anchor` in `projection`.
#[must_use]
pub fn resolve(anchor: &Anchor, projection: &Projection) -> Resolved {
    same_revision(anchor, projection)
        .or_else(|| exact_text(anchor, projection))
        .or_else(|| fuzzy(anchor, projection))
        .unwrap_or_else(|| orphan(anchor, projection))
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn to_usize(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// Stage 1: the record is the one the anchor was made on, so the stored
/// position holds, provided it still spans the quote.
fn same_revision(anchor: &Anchor, projection: &Projection) -> Option<Resolved> {
    if anchor.rev.is_empty()
        || anchor.rev != projection.rev
        || anchor.proj_version != projection.proj_version
    {
        return None;
    }
    let block = projection.blocks.iter().find(|b| b.key == anchor.block)?;
    let text = units(&block.text);
    let span = text.get(to_usize(anchor.pos.start)..to_usize(anchor.pos.end))?;
    (span == units(&anchor.quote.exact).as_slice()).then(|| Resolved {
        state: AnchorState::Anchored,
        block: Some(block.key.clone()),
        start: anchor.pos.start,
        end: anchor.pos.end,
        part: None,
        lines: None,
    })
}

/// Matching units of `a` and `b` read outward from one end.
fn agreement<'a>(a: impl Iterator<Item = &'a u16>, b: impl Iterator<Item = &'a u16>) -> usize {
    a.zip(b).take_while(|(x, y)| x == y).count()
}

/// Stage 2: `exact` in the stored block, else in the record. Several hits go
/// to the best prefix and suffix agreement, then the one nearest `pos`.
fn exact_text(anchor: &Anchor, projection: &Projection) -> Option<Resolved> {
    let exact = units(&anchor.quote.exact);
    if exact.is_empty() {
        return None;
    }
    let prefix = units(&anchor.quote.prefix);
    let suffix = units(&anchor.quote.suffix);
    let stored = to_usize(anchor.pos.start);
    let hits_in = |blocks: &mut dyn Iterator<Item = &ProjectedBlock>| {
        let mut hits = Vec::new();
        for block in blocks {
            let text = units(&block.text);
            for (start, window) in text.windows(exact.len()).enumerate() {
                if window != exact.as_slice() {
                    continue;
                }
                let end = start + exact.len();
                let before = text.get(..start).unwrap_or_default();
                let after = text.get(end..).unwrap_or_default();
                let score = agreement(before.iter().rev(), prefix.iter().rev())
                    + agreement(after.iter(), suffix.iter());
                hits.push((
                    Reverse(score),
                    start.abs_diff(stored),
                    block.key.clone(),
                    start,
                ));
            }
        }
        hits
    };
    let mut hits = hits_in(&mut projection.blocks.iter().filter(|b| b.key == anchor.block));
    if hits.is_empty() {
        hits = hits_in(&mut projection.blocks.iter());
    }
    let (_, _, block, start) = hits
        .into_iter()
        .min_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)))?;
    Some(Resolved {
        state: AnchorState::Anchored,
        block: Some(block),
        start: to_u32(start),
        end: to_u32(start + exact.len()),
        part: None,
        lines: None,
    })
}

/// Index in `text` of the first character starting at or after `units` code units.
fn utf16_to_char(text: &[char], units: u32) -> usize {
    let mut seen = 0_usize;
    for (index, c) in text.iter().enumerate() {
        if seen >= to_usize(units) {
            return index;
        }
        seen += c.len_utf16();
    }
    text.len()
}

fn char_to_utf16(text: &[char], index: usize) -> u32 {
    to_u32(text.iter().take(index).map(|c| c.len_utf16()).sum())
}

/// Stage 3: Bitap finds the prefix near `start` and the suffix near `end`; the
/// span between them is accepted at similarity 0.8 or more to `exact`.
fn fuzzy(anchor: &Anchor, projection: &Projection) -> Option<Resolved> {
    let block = projection.blocks.iter().find(|b| b.key == anchor.block)?;
    let text: Vec<char> = block.text.chars().collect();
    let (exact, prefix, suffix) = (
        &anchor.quote.exact,
        &anchor.quote.prefix,
        &anchor.quote.suffix,
    );
    let mut dmp = DiffMatchPatch::new();
    dmp.set_match_threshold(BITAP_THRESHOLD);
    dmp.set_match_distance(BITAP_DISTANCE);

    let prefix_len = prefix.chars().count();
    let start = if prefix.is_empty() {
        utf16_to_char(&text, anchor.pos.start)
    } else {
        let loc = utf16_to_char(&text, anchor.pos.start).saturating_sub(prefix_len);
        dmp.match_main::<Compat>(&block.text, prefix, loc)? + prefix_len
    };
    let end = if suffix.is_empty() {
        utf16_to_char(&text, anchor.pos.end)
    } else {
        dmp.match_main::<Compat>(&block.text, suffix, utf16_to_char(&text, anchor.pos.end))?
    }
    .min(text.len());
    if start >= end {
        return None;
    }
    let span: String = text.get(start..end)?.iter().collect();
    let diffs = dmp.diff_main::<Compat>(exact, &span).ok()?;
    let distance = dmp.diff_levenshtein(&diffs);
    // Similarity 1 - distance/longer >= 0.8, kept in integers.
    if distance * 5 > exact.chars().count().max(end - start) {
        return None;
    }
    Some(Resolved {
        state: AnchorState::Fuzzy,
        block: Some(block.key.clone()),
        start: char_to_utf16(&text, start),
        end: char_to_utf16(&text, end),
        part: None,
        lines: None,
    })
}

/// Stage 4: kept under the stored block, or the record top when it is gone.
fn orphan(anchor: &Anchor, projection: &Projection) -> Resolved {
    Resolved {
        state: AnchorState::Orphaned,
        block: projection
            .blocks
            .iter()
            .any(|b| b.key == anchor.block)
            .then(|| anchor.block.clone()),
        start: anchor.pos.start,
        end: anchor.pos.end,
        part: None,
        lines: None,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::console::model::{Pos, Quote};

    fn block(key: &str, nodes: &[&str]) -> Block {
        Block {
            key: key.to_owned(),
            html: String::new(),
            text_nodes: nodes.iter().map(|n| (*n).to_owned()).collect(),
            source_span: (0, 0),
        }
    }

    fn anchor(rev: &str, exact: &str, prefix: &str, suffix: &str, pos: (u32, u32)) -> Anchor {
        Anchor {
            rev: rev.to_owned(),
            proj_version: PROJ_VERSION,
            block: "b1".to_owned(),
            quote: Quote {
                exact: exact.to_owned(),
                prefix: prefix.to_owned(),
                suffix: suffix.to_owned(),
            },
            pos: Pos {
                start: pos.0,
                end: pos.1,
            },
            part: None,
        }
    }

    fn one_block(rev: &str, text: &str) -> Projection {
        project(&[block("b1", &[text])]).with_rev(rev)
    }

    #[test]
    fn stage_one_ignores_a_position_that_no_longer_spans_the_quote() {
        let found = resolve(
            &anchor("r", "beta", "alpha ", "", (0, 4)),
            &one_block("r", "alpha beta"),
        );
        assert_eq!(
            (found.state, found.start, found.end),
            (AnchorState::Anchored, 6, 10)
        );
    }

    #[test]
    fn stage_one_needs_the_same_projection_rules() {
        let mut stored = anchor("r", "beta", "x ", " y", (9, 13));
        stored.proj_version = PROJ_VERSION + 1;
        let found = resolve(&stored, &one_block("r", "x beta y beta z"));
        assert_eq!((found.start, found.end), (2, 6));
    }

    #[test]
    fn an_unstamped_projection_never_matches_an_empty_revision() {
        let found = resolve(
            &anchor("", "beta", "x ", " y", (9, 13)),
            &project(&[block("b1", &["x beta y beta z"])]),
        );
        assert_eq!((found.start, found.end), (2, 6));
    }

    #[test]
    fn fuzzy_offsets_count_utf16_after_an_astral_character() {
        let found = resolve(
            &anchor(
                "old",
                "the quick brown fox jumps",
                "Intro: ",
                " over",
                (7, 32),
            ),
            &one_block("new", "\u{1F600} Intro: the quick brown fax jumps over"),
        );
        assert_eq!(found.state, AnchorState::Fuzzy);
        assert_eq!((found.start, found.end), (10, 35));
    }

    #[test]
    fn an_anchor_whose_block_is_gone_is_orphaned_at_the_record_top() {
        let found = resolve(
            &anchor("old", "missing text", "a ", " b", (3, 15)),
            &project(&[block("other", &["nothing"])]),
        );
        assert_eq!(found.state, AnchorState::Orphaned);
        assert_eq!(found.block, None);
    }

    #[test]
    fn the_cache_projects_once_per_revision() {
        let cache = ProjectionCache::default();
        let runs = Cell::new(0);
        let build = || {
            runs.set(runs.get() + 1);
            vec![block("b1", &["a", "b"])]
        };
        let first = cache.get_or_project("r1", build);
        let again = cache.get_or_project("r1", build);
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(first.rev, "r1");
        assert_eq!(runs.get(), 1);
        let _other = cache.get_or_project("r2", build);
        assert_eq!(runs.get(), 2);
    }

    fn empty_render() -> Rendered {
        Rendered {
            blocks: Vec::new(),
            headings: Vec::new(),
            findings: Vec::new(),
            parts: Vec::new(),
            has_diagram: false,
        }
    }

    #[test]
    fn the_parts_index_is_cached_per_revision_and_path() {
        let cache = ProjectionCache::default();
        let runs = Cell::new(0);
        let render = || {
            runs.set(runs.get() + 1);
            empty_render()
        };
        let a = cache.get_or_index("r1", "docs/a.md", render);
        let again = cache.get_or_index("r1", "docs/a.md", render);
        assert!(Arc::ptr_eq(&a, &again));
        let _b = cache.get_or_index("r1", "docs/b.md", render);
        assert_eq!(
            runs.get(),
            2,
            "the same bytes at another path are indexed again"
        );
    }

    #[test]
    fn a_render_runs_outside_the_cache_lock() {
        let cache = ProjectionCache::default();
        let inner = Cell::new(false);
        let _ = cache.get_or_index("r1", "a.md", || {
            // A lookup from inside a render would deadlock if the lock were held.
            cache.get_or_index("r2", "a.md", empty_render);
            inner.set(true);
            empty_render()
        });
        assert!(inner.get());
    }

    #[test]
    fn the_least_recently_used_index_goes_first() {
        let cache = ProjectionCache::default();
        let runs = Cell::new(0);
        let render = || {
            runs.set(runs.get() + 1);
            empty_render()
        };
        for n in 0..CACHE_CAP {
            cache.get_or_index(&format!("r{n}"), "a.md", render);
        }
        // r0 is the oldest; using it makes r1 the one that goes.
        cache.get_or_index("r0", "a.md", render);
        cache.get_or_index("new", "a.md", render);
        assert_eq!(runs.get(), CACHE_CAP + 1);
        cache.get_or_index("r0", "a.md", render);
        assert_eq!(runs.get(), CACHE_CAP + 1, "the used entry stayed");
        cache.get_or_index("r1", "a.md", render);
        assert_eq!(runs.get(), CACHE_CAP + 2, "the unused entry went");
    }
}
