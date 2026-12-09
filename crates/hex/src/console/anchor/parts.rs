//! The parts index: every comment target of a record with its block, text,
//! fingerprint, parent and place among its siblings. The renderer lists the
//! targets; the index adds what resolution needs, read from the server HTML
//! the renderer wrote, so it holds only text the page shows.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

use sha2::{Digest, Sha256};
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc, is_nfc_quick};

use super::ProjectedBlock;
use crate::console::model::{AnchorPart, TrailEntry};
use crate::console::render::{Part, Rendered, TargetKind, valid_key};

/// The key of the record itself, a target on every page.
pub const RECORD_TOP: &str = "record-top";
/// Entries a trail keeps: the record and the nearest ancestors.
const MAX_TRAIL: usize = 8;
/// Elements the renderer writes without a closing tag.
const VOID: [&str; 8] = ["br", "hr", "img", "input", "meta", "link", "source", "wbr"];

/// One comment target in the index.
#[derive(Debug, Clone)]
pub struct PartEntry {
    /// The `data-c` key.
    pub key: String,
    /// The kind word (`option`, `row`, …).
    pub kind: String,
    /// At most 80 characters.
    pub label: String,
    /// First and last source line, 1-based.
    pub lines: Option<(usize, usize)>,
    /// The text the page shows for the part.
    pub text: String,
    /// H8 of that text after NFC, whitespace collapse and trim; see [`Self::fp`].
    fp: Fp,
    /// The block holding the element; empty for the record and a slot.
    pub block: String,
    /// First UTF-16 unit of the text in the block's projection, when found there; see [`Self::offset`].
    offset: Offset,
    /// The key of the enclosing part; `None` only for the record.
    pub parent: Option<String>,
    /// Place among the parent's parts of the same kind, 1-based, and their count.
    pub ordinal: Option<(usize, usize)>,
}

impl PartEntry {
    /// A target with no block and no parents yet, whose fingerprint and offset are found on first ask.
    #[must_use]
    pub fn new(key: String, kind: String, label: String, lines: Option<(usize, usize)>) -> Self {
        Self {
            key,
            kind,
            label,
            lines,
            text: String::new(),
            fp: Fp::default(),
            block: String::new(),
            offset: Offset::default(),
            parent: None,
            ordinal: None,
        }
    }

    /// The fingerprint of the part's text, taken when first asked: a page view
    /// with no comment on it never asks.
    #[must_use]
    pub fn fp(&self) -> &str {
        self.fp.0.get_or_init(|| fingerprint(&self.text))
    }

    /// First UTF-16 unit of the text in the block's projection, when found there.
    #[must_use]
    pub fn offset(&self) -> Option<u32> {
        *self.offset.value.get_or_init(|| {
            let place = self.offset.place.as_ref()?;
            place.whole.offset(&self.text, (place.start, place.end))
        })
    }

    /// This entry with the offset `other` has, for a row the page writes under
    /// it; found now, so it never depends on which entry was asked first.
    #[must_use]
    pub fn with_offset_of(mut self, other: &Self) -> Self {
        self.offset = Offset {
            value: OnceLock::from(other.offset()),
            place: None,
        };
        self
    }
}

impl PartialEq for PartEntry {
    fn eq(&self, other: &Self) -> bool {
        (&self.key, &self.kind, &self.label, self.lines, &self.text)
            == (
                &other.key,
                &other.kind,
                &other.label,
                other.lines,
                &other.text,
            )
            && self.fp() == other.fp()
            && self.offset() == other.offset()
            && (&self.block, &self.parent, self.ordinal)
                == (&other.block, &other.parent, other.ordinal)
    }
}

impl Eq for PartEntry {}

/// A fingerprint found when first asked.
#[derive(Debug, Clone, Default)]
struct Fp(OnceLock<String>);

/// An offset found when first asked; searching a block's text for every part
/// of a page that nobody comments on is work the page does not need.
#[derive(Debug, Clone, Default)]
struct Offset {
    value: OnceLock<Option<u32>>,
    place: Option<Place>,
}

/// Where in a block's projection the scan put a part's text.
#[derive(Clone)]
struct Place {
    whole: Arc<Whole>,
    start: usize,
    end: usize,
}

impl std::fmt::Debug for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Place({}..{})", self.start, self.end)
    }
}

/// The first 8 hex digits of the SHA-256 of `text`.
pub(super) fn h8(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(4)
        .fold(String::new(), |mut out, byte| {
            // Writing to a String cannot fail.
            let _ = write!(out, "{byte:02x}");
            out
        })
}

/// The fingerprint of a part's text.
#[must_use]
pub fn fingerprint(text: &str) -> String {
    fingerprint_with(text, &mut String::new(), &mut Inert::default())
}

/// The non-ASCII characters seen so far that NFC leaves alone wherever they stand.
#[derive(Default)]
struct Inert {
    yes: Vec<char>,
    no: Vec<char>,
}

impl Inert {
    /// Whether `c` has combining class 0 and is NFC quick-check Yes: such a character
    /// neither moves nor composes, so a text made only of them is its own NFC.
    fn holds(&mut self, c: char) -> bool {
        if self.yes.contains(&c) {
            return true;
        }
        if self.no.contains(&c) {
            return false;
        }
        let inert = canonical_combining_class(c) == 0
            && matches!(is_nfc_quick(std::iter::once(c)), IsNormalized::Yes);
        if inert { &mut self.yes } else { &mut self.no }.push(c);
        inert
    }
}

/// `text` with its whitespace runs collapsed to one space and trimmed, appended to
/// `words`; `false` when a character is not inert, which leaves `words` unusable.
fn collapse_inert(text: &str, words: &mut String, inert: &mut Inert) -> bool {
    let bytes = text.as_bytes();
    // `word` is where the word being read starts; `gap` that whitespace came since the last one.
    let (mut at, mut word, mut gap) = (0, None::<usize>, false);
    while let Some(&byte) = bytes.get(at) {
        let (width, space) = if byte < 0x80 {
            (1, matches!(byte, 9..=13 | 32))
        } else {
            let Some(c) = text.get(at..).and_then(|rest| rest.chars().next()) else {
                return false;
            };
            if !inert.holds(c) {
                return false;
            }
            (c.len_utf8(), c.is_whitespace())
        };
        if space {
            if let Some(from) = word.take() {
                words.push_str(text.get(from..at).unwrap_or_default());
            }
            gap = true;
        } else if word.is_none() {
            if gap && !words.is_empty() {
                words.push(' ');
            }
            gap = false;
            word = Some(at);
        }
        at += width;
    }
    if let Some(from) = word {
        words.push_str(text.get(from..).unwrap_or_default());
    }
    true
}

/// [`fingerprint`] building the collapsed words in `words`, which a caller reuses across parts.
fn fingerprint_with(text: &str, words: &mut String, inert: &mut Inert) -> String {
    words.clear();
    if !collapse_inert(text, words, inert) {
        let composed = if is_nfc(text) {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(text.nfc().collect::<String>())
        };
        words.clear();
        for word in composed.split_whitespace() {
            if !words.is_empty() {
                words.push(' ');
            }
            words.push_str(word);
        }
    }
    h8(words)
}

/// The word of a kind.
#[must_use]
pub fn kind_word(kind: TargetKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The key of the diagram block that holds the node `key` names
/// (`<block key>/n-<node id>`, C-3545), or `None` for any other key.
fn node_owner(key: &str) -> Option<&str> {
    let (owner, last) = key.rsplit_once('/')?;
    last.starts_with("n-").then_some(owner)
}

/// A key the author or the renderer derived from an id, which names the element
/// across edits; the others (`b-<h8>`, `<block>/<path>`) name a place.
#[must_use]
pub fn is_stable(key: &str) -> bool {
    if node_owner(key).is_some() {
        return true;
    }
    let anonymous = key
        .strip_prefix("b-")
        .is_some_and(|rest| rest.len() == 8 && rest.bytes().all(|b| b.is_ascii_hexdigit()));
    !key.contains('/') && !anonymous
}

#[cfg(test)]
fn utf16_len(text: &str) -> u32 {
    // One unit per scalar, two for the 4-byte ones; counted on bytes so it vectorises.
    let scalars = text.bytes().filter(|b| (b & 0xC0) != 0x80).count();
    let astral = text.bytes().filter(|b| *b >= 0xF0).count();
    u32::try_from(scalars + astral).unwrap_or(u32::MAX)
}

fn unescape(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(rest.get(..at).unwrap_or_default());
        let tail = rest.get(at..).unwrap_or_default();
        let decoded = tail.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = tail.get(1..end)?;
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let digits = name.strip_prefix('#')?;
                    let code = match digits.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => digits.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end + 1))
        });
        if let Some((c, used)) = decoded {
            out.push(c);
            rest = tail.get(used..).unwrap_or_default();
        } else {
            out.push('&');
            rest = tail.get(1..).unwrap_or_default();
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// The value of attribute `name` in the text of a tag after its name.
#[cfg(test)]
fn attribute<'a>(attrs: &'a str, name: &str) -> Option<Cow<'a, str>> {
    // `name="` found without building it: one scan per tag attribute is the scan's hot loop.
    for (at, _) in attrs.match_indices(name) {
        let after = attrs.get(at + name.len()..)?;
        let boundary = at == 0 || attrs.as_bytes().get(at - 1) == Some(&b' ');
        if boundary && let Some(value) = after.strip_prefix("=\"") {
            return value.split_once('"').map(|(v, _)| unescape(v));
        }
    }
    None
}

/// The four attributes the scan reads, each as [`attribute`] finds it: at the
/// first place the name starts the text or follows a space and opens a quoted value.
#[derive(Default)]
struct Attrs<'a> {
    id: Option<Cow<'a, str>>,
    path: Option<Cow<'a, str>>,
    proj: Option<Cow<'a, str>>,
    label: Option<Cow<'a, str>>,
}

/// What the four names are called in `attrs`, found in one pass over it.
fn attributes(attrs: &str) -> Attrs<'_> {
    let mut found = Attrs::default();
    // A name already decided, even to nothing, is not looked for again.
    let mut done = [false; 4];
    let names = ["id=\"", "data-c=\"", "data-proj=\"", "data-label=\""];
    let mut at = 0;
    loop {
        let rest = attrs.get(at..).unwrap_or_default();
        for (slot, name) in names.iter().enumerate() {
            if done.get(slot) == Some(&false)
                && let Some(value) = rest.strip_prefix(name)
            {
                let value = value.split_once('"').map(|(v, _)| unescape(v));
                match slot {
                    0 => found.id = value,
                    1 => found.path = value,
                    2 => found.proj = value,
                    _ => found.label = value,
                }
                if let Some(seen) = done.get_mut(slot) {
                    *seen = true;
                }
            }
        }
        if done.iter().all(|d| *d) {
            break;
        }
        match rest.find(' ') {
            Some(space) => at += space + 1,
            None => break,
        }
    }
    found
}

struct Open<'a> {
    name: &'a str,
    slot: Option<usize>,
    skip: bool,
    /// Inside a `pre`: its whitespace-only text is code, not markup formatting.
    pre: bool,
    /// Index into the scan's base keys.
    base: usize,
}

/// What a scan of one block's markup found: the text it projects and, for
/// each `data-c` element, its key with the byte range of its text in `buf`.
struct Scanned {
    buf: String,
    items: Vec<(String, usize, usize)>,
}

/// Every `data-c` element in `html`, the block `block`'s markup, with its text.
/// Text under `data-proj="skip"` and formatting whitespace is left out.
/// It also gives into `labels` the `data-label` of each node row's comment
/// mark by the row's key.
///
/// Each open element sees every text piece written while it is open, so its
/// text is one range of `buf`; nothing is copied per ancestor.
fn scan(block: &str, html: &str, labels: &mut BTreeMap<String, String>) -> Scanned {
    let mut buf = String::with_capacity(html.len().div_ceil(2));
    let mut items: Vec<(String, usize, usize)> = Vec::new();
    let mut bases: Vec<String> = vec![block.to_owned()];
    let mut stack: Vec<Open<'_>> = Vec::new();
    let mut at = 0;
    while let Some(rest) = html.get(at..).filter(|rest| !rest.is_empty()) {
        if rest.starts_with("<!--") {
            at += rest.find("-->").map_or(rest.len(), |end| end + 3);
        } else if let Some(closing) = rest.strip_prefix("</") {
            let end = closing.find('>').map_or(closing.len(), |end| end + 1);
            let name = closing
                .get(..end)
                .unwrap_or_default()
                .trim_end_matches('>')
                .trim();
            if let Some(index) = stack.iter().rposition(|open| open.name == name) {
                for open in stack.iter().skip(index) {
                    if let Some(item) = open.slot.and_then(|slot| items.get_mut(slot)) {
                        item.2 = buf.len();
                    }
                }
                stack.truncate(index);
            }
            at += 2 + end;
        } else if rest.starts_with('<') {
            let end = tag_end(rest);
            let tag = rest.get(1..end.saturating_sub(1)).unwrap_or_default();
            let self_closing = tag.ends_with('/');
            let (name, attrs) = tag.split_once([' ', '\n']).unwrap_or((tag, ""));
            let name = name.trim_end_matches('/');
            let found = attributes(attrs);
            let parent = stack.last();
            let base = parent.map_or(0, |open| open.base);
            let skip =
                parent.is_some_and(|open| open.skip) || found.proj.as_deref() == Some("skip");
            let pre = parent.is_some_and(|open| open.pre) || name == "pre";
            if name == "br" && !skip {
                buf.push('\n');
            }
            if let Some(label) = found.label
                && let Some(row) = stack.iter().rev().find_map(|open| open.slot)
                && let Some((key, _, _)) = items.get(row)
            {
                labels.insert(key.clone(), label.into_owned());
            }
            let (id, path) = (found.id, found.path);
            let mut slot = None;
            let mut own_base = base;
            if let Some(path) = &path {
                let owner = bases.get(base).map_or("", String::as_str);
                // A node row has an id and a path: the path names the target.
                let key = match (&id, path.is_empty()) {
                    (_, false) => format!("{owner}/{path}"),
                    (Some(id), true) => id.to_string(),
                    (None, true) => owner.to_owned(),
                };
                if id.is_some() || path.is_empty() {
                    bases.push(key.clone());
                    own_base = bases.len() - 1;
                }
                items.push((key, buf.len(), buf.len()));
                slot = Some(items.len() - 1);
            }
            if !self_closing && !VOID.contains(&name) {
                stack.push(Open {
                    name,
                    slot,
                    skip,
                    pre,
                    base: own_base,
                });
            }
            at += end;
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            let text = unescape(rest.get(..end).unwrap_or_default());
            let (skip, pre) = stack.last().map_or((false, false), |o| (o.skip, o.pre));
            // A newline between highlighted tokens is code, not markup formatting: the projection keeps it.
            let formatting = text.trim().is_empty() && text.contains('\n') && !pre;
            if !formatting && !skip {
                buf.push_str(&text);
            }
            at += end;
        }
    }
    for open in &stack {
        if let Some(item) = open.slot.and_then(|slot| items.get_mut(slot)) {
            item.2 = buf.len();
        }
    }
    Scanned { buf, items }
}

/// The text the page shows for `html`, the markup the renderer wrote: what [`scan`]
/// projects for a block, so the renderer's own text and the index never differ.
pub(crate) fn projection(html: &str) -> String {
    scan("", html, &mut BTreeMap::new()).buf
}

/// Length in bytes of the tag at the start of `rest`, quoted `>` included.
fn tag_end(rest: &str) -> usize {
    let mut quoted = false;
    for (at, byte) in rest.bytes().enumerate() {
        match byte {
            b'"' => quoted = !quoted,
            b'>' if !quoted => return at + 1,
            _ => {}
        }
    }
    rest.len()
}

/// Positions of a text by the 8 bytes at each, so the first place a text starts is a
/// chain walk and not a scan of everything before it.
struct Grams {
    /// The smallest position in each bucket; `u32::MAX` for none.
    head: Vec<u32>,
    /// The next larger position in the same bucket.
    next: Vec<u32>,
    shift: u32,
}

/// Texts shorter than this are found by a scan; it is the width of the key.
const GRAM: usize = 8;
/// A block this long, holding this many targets, is worth a [`Grams`].
const GRAMS_FROM: (usize, usize) = (4_096, 8);

impl Grams {
    fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let bits = (bytes.len().bit_width() + 1).clamp(10, 20);
        let shift = 64 - bits;
        let mut head = vec![u32::MAX; 1 << bits];
        let mut next = vec![u32::MAX; bytes.len()];
        for at in (0..bytes.len().saturating_sub(GRAM - 1)).rev() {
            let bucket = Self::bucket(bytes.get(at..at + GRAM).unwrap_or_default(), shift);
            if let (Some(slot), Some(link)) = (head.get_mut(bucket), next.get_mut(at)) {
                *link = *slot;
                *slot = u32::try_from(at).unwrap_or(u32::MAX);
            }
        }
        Self { head, next, shift }
    }

    fn bucket(key: &[u8], shift: u32) -> usize {
        let word = key
            .iter()
            .fold(0_u64, |acc, byte| (acc << 8) | u64::from(*byte));
        usize::try_from(word.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift).unwrap_or(0)
    }

    /// The first position at or before `at` where `text` starts in `whole`, `at` itself
    /// when `whole` holds it there and nowhere sooner.
    fn first(&self, whole: &[u8], text: &[u8], at: usize) -> usize {
        let mut link = text
            .get(..GRAM)
            .and_then(|key| self.head.get(Self::bucket(key, self.shift)))
            .copied()
            .unwrap_or(u32::MAX);
        while link != u32::MAX {
            let found = usize::try_from(link).unwrap_or(usize::MAX);
            if found >= at {
                break;
            }
            if whole.get(found..found + text.len()) == Some(text) {
                return found;
            }
            link = self.next.get(found).copied().unwrap_or(u32::MAX);
        }
        at
    }
}

/// A block's projection text with what finding a part in it needs.
struct Whole {
    text: String,
    /// The scan of the block's markup wrote exactly this text, so a part's
    /// scanned range is where its text sits here.
    same: bool,
    ascii: bool,
    /// Targets the block holds.
    targets: usize,
    grams: OnceLock<Grams>,
    /// UTF-16 units before each byte, built on first use for a text that is not ASCII.
    units: OnceLock<Vec<u32>>,
}

impl Whole {
    /// First UTF-16 unit of `text` in this block, which the scan placed at `scanned`.
    fn offset(&self, text: &str, scanned: (usize, usize)) -> Option<u32> {
        if text.is_empty() {
            return None;
        }
        let byte = if self.same {
            if text.len() >= GRAM && self.text.len() >= GRAMS_FROM.0 && self.targets >= GRAMS_FROM.1
            {
                let grams = self.grams.get_or_init(|| Grams::new(&self.text));
                grams.first(self.text.as_bytes(), text.as_bytes(), scanned.0)
            } else {
                // The first hit starts at or before the scanned one, so it ends before `scanned.1`.
                self.text.get(..scanned.1)?.find(text)?
            }
        } else {
            self.text.find(text)?
        };
        if self.ascii {
            return u32::try_from(byte).ok();
        }
        let units = self.units.get_or_init(|| {
            let mut total = 0_u32;
            let mut out = Vec::with_capacity(self.text.len() + 1);
            for b in self.text.bytes() {
                out.push(total);
                if (b & 0xC0) != 0x80 {
                    total = total.saturating_add(1 + u32::from(b >= 0xF0));
                }
            }
            out.push(total);
            out
        });
        units.get(byte).copied()
    }
}

/// The index of `rendered`: the record and every target, in document order.
#[must_use]
pub(super) fn index(rendered: &Rendered, blocks: &[ProjectedBlock]) -> Vec<PartEntry> {
    let mut node_labels: BTreeMap<String, String> = BTreeMap::new();
    let scans: Vec<Scanned> = rendered
        .blocks
        .iter()
        .map(|block| scan(&block.key, &block.html, &mut node_labels))
        .collect();
    // Where each key's text sits: the first block that holds it, and its range there.
    let mut texts: HashMap<&str, (usize, usize, usize)> = HashMap::new();
    // Node keys by owner, in document order: the renderer lists the block, not its nodes.
    let part_keys: HashSet<&str> = rendered
        .parts
        .iter()
        .map(|part| part.key.as_str())
        .collect();
    let mut nodes: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut seen_nodes: HashSet<&str> = HashSet::new();
    for (at, found) in scans.iter().enumerate() {
        for (key, start, end) in &found.items {
            if let Some(owner) = node_owner(key)
                && valid_key(key)
                && !part_keys.contains(key.as_str())
                && seen_nodes.insert(key.as_str())
            {
                nodes.entry(owner).or_default().push(key.as_str());
            }
            texts.entry(key.as_str()).or_insert((at, *start, *end));
        }
    }
    let block_text: HashMap<&str, &str> = blocks
        .iter()
        .map(|block| (block.key.as_str(), block.text.as_str()))
        .collect();
    let wholes: Vec<Option<Arc<Whole>>> = rendered
        .blocks
        .iter()
        .zip(&scans)
        .map(|(block, found)| {
            block_text.get(block.key.as_str()).map(|text| {
                Arc::new(Whole {
                    text: (*text).to_owned(),
                    same: *text == found.buf,
                    ascii: text.is_ascii(),
                    targets: found.items.len(),
                    grams: OnceLock::new(),
                    units: OnceLock::new(),
                })
            })
        })
        .collect();
    let entry = |part: &Part| -> PartEntry {
        let mut made = PartEntry::new(
            part.key.clone(),
            kind_word(part.kind),
            part.label.clone(),
            part.lines,
        );
        if let Some(&(at, start, end)) = texts.get(part.key.as_str()) {
            if let Some(text) = scans.get(at).and_then(|found| found.buf.get(start..end)) {
                text.clone_into(&mut made.text);
            }
            if let Some(block) = rendered.blocks.get(at) {
                block.key.clone_into(&mut made.block);
            }
            if let Some(whole) = wholes.get(at).and_then(Option::as_ref) {
                made.offset.place = Some(Place {
                    whole: Arc::clone(whole),
                    start,
                    end,
                });
            }
        }
        made
    };
    let title = rendered
        .headings
        .iter()
        .find(|heading| heading.level == 1)
        .map_or_else(String::new, |heading| heading.text.clone());
    let mut top = PartEntry::new(
        RECORD_TOP.to_owned(),
        "record".to_owned(),
        title.chars().take(80).collect(),
        None,
    );
    top.text = title;
    let mut entries = vec![top];
    for part in &rendered.parts {
        entries.push(entry(part));
        for key in nodes.get(part.key.as_str()).into_iter().flatten() {
            let node = Part {
                key: (*key).to_owned(),
                kind: TargetKind::Diagram,
                label: head(node_labels.get(*key).map_or("", String::as_str), 80),
                path: String::new(),
                lines: None,
                span: None,
            };
            entries.push(entry(&node));
        }
    }
    link(&mut entries, rendered);
    entries
}

/// Sets every entry's parent and ordinal. A section's parent is the nearest
/// section above it of a lower level; any other part sits in the smallest
/// part that holds its lines, else the section above it, else the record.
fn link(entries: &mut [PartEntry], rendered: &Rendered) {
    let levels: BTreeMap<&str, u8> = rendered
        .headings
        .iter()
        .map(|heading| (heading.id.as_str(), heading.level))
        .collect();
    // The first entry of each key, as `position` finds it.
    let mut at_key: HashMap<String, usize> = HashMap::new();
    for (at, entry) in entries.iter().enumerate() {
        at_key.entry(entry.key.clone()).or_insert(at);
    }
    let mut sections: Vec<(usize, u8)> = Vec::new();
    let mut open: Vec<(usize, (usize, usize))> = Vec::new();
    for at in 1..entries.len() {
        let Some((kind, key, lines)) = entries
            .get(at)
            .map(|e| (e.kind.clone(), e.key.clone(), e.lines))
        else {
            continue;
        };
        let section_above = |sections: &[(usize, u8)]| sections.last().map_or(0, |(i, _)| *i);
        let owner = node_owner(&key).and_then(|owner| at_key.get(owner).copied());
        let parent = if let Some(owner) = owner {
            owner
        } else if kind == "section" {
            let level = levels.get(key.as_str()).copied().unwrap_or(2);
            while sections.last().is_some_and(|(_, l)| *l >= level) {
                sections.pop();
            }
            let parent = section_above(&sections);
            sections.push((at, level));
            parent
        } else if let Some((first, last)) = lines {
            while open.last().is_some_and(|(_, (_, end))| *end < first) {
                open.pop();
            }
            let held = open
                .iter()
                .rev()
                .find(|(_, (a, b))| *a <= first && last <= *b)
                .map(|(i, _)| *i);
            open.push((at, (first, last)));
            held.unwrap_or_else(|| section_above(&sections))
        } else {
            0
        };
        let parent_key = entries.get(parent).map(|e| e.key.clone());
        if let Some(e) = entries.get_mut(at) {
            e.parent = parent_key;
        }
    }
    let mut seen: BTreeMap<(Option<String>, String), usize> = BTreeMap::new();
    for e in entries.iter() {
        *seen.entry((e.parent.clone(), e.kind.clone())).or_default() += 1;
    }
    let mut counted: BTreeMap<(Option<String>, String), usize> = BTreeMap::new();
    for e in entries.iter_mut().skip(1) {
        let group = (e.parent.clone(), e.kind.clone());
        let n = counted.entry(group.clone()).or_default();
        *n += 1;
        e.ordinal = Some((*n, seen.get(&group).copied().unwrap_or(1)));
    }
}

/// The trail of `entry`: the record to its parent, at most 8, the middle dropped.
#[must_use]
pub fn trail(entries: &[PartEntry], entry: &PartEntry) -> Vec<TrailEntry> {
    let mut chain: Vec<&PartEntry> = Vec::new();
    let mut next = entry.parent.as_deref();
    while let Some(key) = next {
        let Some(found) = entries.iter().find(|e| e.key == key) else {
            break;
        };
        if chain.len() > 32 {
            break;
        }
        chain.push(found);
        next = found.parent.as_deref();
    }
    chain.reverse();
    if chain.len() > MAX_TRAIL {
        let tail = chain.split_off(chain.len() - (MAX_TRAIL - 1));
        chain.truncate(1);
        chain.extend(tail);
    }
    chain
        .into_iter()
        .map(|e| TrailEntry {
            key: e.key.clone(),
            kind: e.kind.clone(),
            label: e.label.clone(),
        })
        .collect()
}

/// The stored form of `entry`.
#[must_use]
pub fn anchor_part(entries: &[PartEntry], entry: &PartEntry, whole: bool) -> AnchorPart {
    let line = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    AnchorPart {
        key: entry.key.clone(),
        kind: entry.kind.clone(),
        label: entry.label.clone(),
        fp: entry.fp().to_owned(),
        lines: entry.lines.map(|(a, b)| (line(a), line(b))),
        trail: trail(entries, entry),
        whole,
        ord: entry.ordinal.map(|(n, _)| line(n)),
    }
}

/// The first `max` characters of `text`.
#[must_use]
pub fn head(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(key, text)` of every target the scan found.
    fn pairs(block: &str, html: &str) -> Vec<(String, String)> {
        let found = scan(block, html, &mut BTreeMap::new());
        found
            .items
            .iter()
            .map(|(key, start, end)| {
                (
                    key.clone(),
                    found.buf.get(*start..*end).unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }

    fn markdown_under(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir)
            .expect("a fixture directory")
            .flatten()
        {
            let path = entry.path();
            // The link fixtures (`paths/link-*`) point at targets a host may lack, such as /etc/hostname.
            if entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
                continue;
            }
            if path.is_dir() {
                markdown_under(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "md") {
                out.push(path);
            }
        }
    }

    /// The index of the record `text` at `rel`, as the console builds it.
    fn indexed(rel: &str, text: &str) -> Vec<PartEntry> {
        let rendered = crate::console::comments::render_indexed(
            text,
            &crate::console::render::RenderCtx::new(rel),
        );
        let blocks = crate::console::anchor::project(&rendered.blocks).blocks;
        index(&rendered, &blocks)
    }

    /// What the fingerprint and the offset of every entry of `rendered` must be,
    /// computed the plain way: NFC, whitespace join, and the first `find` in the block's text.
    fn assert_plain_forms(rel: &str, text: &str) -> Vec<PartEntry> {
        let rendered = crate::console::comments::render_indexed(
            text,
            &crate::console::render::RenderCtx::new(rel),
        );
        let blocks = crate::console::anchor::project(&rendered.blocks).blocks;
        let entries = index(&rendered, &blocks);
        for e in &entries {
            let composed: String = e.text.nfc().collect();
            let words = composed.split_whitespace().collect::<Vec<_>>().join(" ");
            assert_eq!(e.fp(), h8(&words), "{rel} {} fingerprint", e.key);
            let whole = blocks
                .iter()
                .find(|b| b.key == e.block)
                .map(|b| b.text.as_str());
            let plain = match (e.text.is_empty(), whole) {
                (false, Some(whole)) => whole.find(&e.text).map(|at| {
                    u32::try_from(whole.get(..at).unwrap_or_default().encode_utf16().count())
                        .expect("a small block")
                }),
                _ => None,
            };
            assert_eq!(e.offset(), plain, "{rel} {} offset", e.key);
        }
        entries
    }

    /// Re-pinned when block text gained the task-box space, the line breaks and the skipped host chip.
    /// `(record, parts, digest)` of the fixtures whose whole index is pinned. The digest
    /// covers every field of every entry; it was taken from the implementation before
    /// the one-buffer scan, so a change that moves any text, key, offset or fingerprint fails it.
    const PINNED: [(&str, usize, &str); 4] = [
        (
            "console/.agents/plans/plan_largest_real.md",
            768,
            "6fa00e5b",
        ),
        (
            "console/.agents/plans/plan_reference_real.md",
            511,
            "68a3f559",
        ),
        ("console/hostile/big.md", 1, "a04e75ae"),
        // Re-pinned when the derived cards of an ADR entered the index.
        ("t10/adr/adr_long.md", 676, "b29e14c1"),
    ];

    #[test]
    fn the_index_of_the_pinned_fixtures_is_the_one_before_the_one_buffer_scan() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for (rel, parts, want) in PINNED {
            let text = std::fs::read_to_string(root.join(rel)).expect("a pinned fixture");
            let record = rel.strip_prefix("console/").unwrap_or(rel);
            let entries = indexed(record, &text);
            assert_eq!(
                (entries.len(), digest(&entries).as_str()),
                (parts, want),
                "{rel}"
            );
        }
    }

    #[test]
    fn every_fixture_gets_the_plain_fingerprint_and_offset() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut files = Vec::new();
        markdown_under(&root, &mut files);
        files.sort();
        let (mut parts, mut offsets, mut wide) = (0, 0, false);
        for file in &files {
            let text = std::fs::read_to_string(file).expect("a fixture");
            let rel = file
                .strip_prefix(&root)
                .unwrap_or(file)
                .to_string_lossy()
                .into_owned();
            let record = rel.strip_prefix("console/").unwrap_or(&rel);
            let entries = assert_plain_forms(record, &text);
            parts += entries.len();
            offsets += entries.iter().filter(|e| e.offset().is_some()).count();
            wide |= entries.iter().any(|e| !e.text.is_ascii());
        }
        assert!(
            files.len() > 20 && parts > 1_000 && offsets > 500,
            "{} {parts} {offsets}",
            files.len()
        );
        assert!(wide, "some fixture target holds text beyond ASCII");
    }

    #[test]
    fn a_repeated_text_and_wide_characters_place_at_the_first_hit() {
        let text = "# T\n\nSame line \u{e9} \u{1F600}\n\nSame line \u{e9} \u{1F600}\n\n\
- \u{e9} \u{1F600} item\n- \u{e9} \u{1F600} item\n\n| a | b |\n|---|---|\n| x | y |\n| x | y |\n\n```rust\nlet a = 1;\n\nlet a = 1;\n```\n";
        let entries = assert_plain_forms("docs/x.md", text);
        let paragraphs: Vec<Option<u32>> = entries
            .iter()
            .filter(|e| e.kind == "paragraph" && e.text.starts_with("Same line"))
            .map(PartEntry::offset)
            .collect();
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(
            paragraphs[0], paragraphs[1],
            "the second paragraph reads the first hit"
        );
    }

    #[test]
    fn the_gram_chain_finds_the_first_start_like_a_scan() {
        let mut text = String::new();
        for n in 0..400_u32 {
            let _ = writeln!(text, "row {} of {} alpha beta \u{e9}", n % 37, n % 11);
        }
        let grams = Grams::new(&text);
        let whole = text.as_bytes();
        let mut at = 0;
        let mut checked = 0;
        while at + 40 < text.len() {
            for len in [8, 9, 15, 24, 40] {
                let end = at + len;
                if !text.is_char_boundary(at) || !text.is_char_boundary(end) {
                    continue;
                }
                let sub = text.get(at..end).expect("a boundary");
                let first = text
                    .get(..end)
                    .and_then(|head| head.find(sub))
                    .expect("the text holds itself");
                assert_eq!(grams.first(whole, sub.as_bytes(), at), first, "{at} {len}");
                checked += 1;
            }
            at += 7;
        }
        assert!(checked > 1_000);
    }

    #[test]
    fn the_one_pass_attributes_equal_the_four_lookups() {
        for attrs in [
            "",
            r#"data-c="" id="x""#,
            r#"id="a&amp;b" data-c="p" data-proj="skip" data-label="L & M""#,
            r#"data-xid="1" xid="2" id="a&amp;b" data-c="" id="late""#,
            r#"title="x id=y" id="z" data-c"#,
            r#"id=a id="x"#,
            r#"class="a" data-label="open"#,
            r#"data-proj="skip" data-proj="no" data-c="1" data-c="2""#,
            r#"title="a" id="b"c" data-c="""#,
            "id=\"n\"\ndata-c=\"m\" data-proj=\"skip\"",
        ] {
            let all = attributes(attrs);
            assert_eq!(all.id, attribute(attrs, "id"), "{attrs}");
            assert_eq!(all.path, attribute(attrs, "data-c"), "{attrs}");
            assert_eq!(all.proj, attribute(attrs, "data-proj"), "{attrs}");
            assert_eq!(all.label, attribute(attrs, "data-label"), "{attrs}");
        }
    }

    /// A digest of every field of `entries`, offsets and fingerprints included.
    fn digest(entries: &[PartEntry]) -> String {
        let mut all = String::new();
        for e in entries {
            let _ = writeln!(
                all,
                "{}|{}|{}|{:?}|{}|{}|{}|{:?}|{:?}|{:?}",
                e.key,
                e.kind,
                e.label,
                e.lines,
                e.text,
                e.fp(),
                e.block,
                e.offset(),
                e.parent,
                e.ordinal
            );
        }
        h8(&all)
    }

    /// Markup the scan reads in odd ways, and what the scan before the one-buffer
    /// form made of each: breaks, code, entities, skips, an unclosed tag, a node row.
    #[test]
    fn the_scan_reads_odd_markup_as_it_always_did() {
        let odd: [(&str, &[(&str, &str)]); 5] = [
            (
                "<div data-block=\"b-1\" data-c=\"\"><p data-c=\"p\">a<br>b<br/>c</p><pre data-c=\"c1\"><span>x</span>\n<span>y</span></pre>\n<ul>\n<li data-c=\"i\">z &amp; &lt;&#x41;&bogus; &#999999999;</li></ul></div>",
                &[
                    ("b-1", "a\nb\ncx\nyz & <A&bogus; &#999999999;"),
                    ("b-1/p", "a\nb\nc"),
                    ("b-1/c1", "x\ny"),
                    ("b-1/i", "z & <A&bogus; &#999999999;"),
                ],
            ),
            (
                "<p data-c=\"u\">unclosed <b data-c=\"v\">bold <i data-proj=\"skip\">skipped <br> text</i> after",
                &[("b-1/u", "unclosed bold  after"), ("b-1/v", "bold  after")],
            ),
            (
                "<hex-diagram id=\"d\" data-c=\"\"><li id=\"d--g\" data-c=\"n-G\" data-label=\"Go\">One<a data-proj=\"skip\">Comment</a></li><li id=\"d--h\" data-c=\"n-H\">Two</li></hex-diagram>",
                &[("d", "OneTwo"), ("d/n-G", "One"), ("d/n-H", "Two")],
            ),
            (
                "<img data-c=\"im\"><input data-c=\"in\" /><p data-c=\"q\">t</p></span></p><!-- <p data-c=\"no\"> --><p data-c=\"q\">dup</p>",
                &[
                    ("b-1/im", ""),
                    ("b-1/in", ""),
                    ("b-1/q", "t"),
                    ("b-1/q", "dup"),
                ],
            ),
            (
                "<p data-c=\"a\" title=\"x > y\">quoted &quot;gt&quot;</p>",
                &[("b-1/a", "quoted \"gt\"")],
            ),
        ];
        for (html, want) in odd {
            let mut labels = BTreeMap::new();
            let found = scan("b-1", html, &mut labels);
            let got: Vec<(&str, &str)> = found
                .items
                .iter()
                .map(|(k, s, e)| (k.as_str(), found.buf.get(*s..*e).unwrap_or_default()))
                .collect();
            assert_eq!(got, want, "{html}");
            let expect_labels = usize::from(html.contains("data-label"));
            assert_eq!(labels.len(), expect_labels, "{html}");
        }
    }

    #[test]
    fn a_page_build_asks_for_no_fingerprint_and_no_offset() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/console");
        let rel = ".agents/plans/plan_largest_real.md";
        let text = std::fs::read_to_string(root.join(rel)).expect("the largest plan");
        let entries = indexed(rel, &text);
        assert!(entries.len() > 700);
        assert!(
            entries
                .iter()
                .all(|e| e.fp.0.get().is_none() && e.offset.value.get().is_none()),
            "only a comment or a resolution needs them"
        );
        let part = entries.get(entries.len().div_ceil(2)).expect("a part");
        assert_eq!(part.fp().len(), 8);
        assert!(part.fp.0.get().is_some());
    }

    #[test]
    fn a_scan_reads_keys_and_text_of_nested_targets() {
        let html = "<div data-block=\"b-1a2b3c4d\" data-c=\"\">\n\
            <table><tr data-c=\"tr1\"><td>a&amp;b</td><td data-proj=\"skip\">x</td></tr></table>\n\
            <p id=\"intro\" data-c=\"\">Hi <b data-c=\"w1\">there</b></p></div>";
        let found = pairs("b-1a2b3c4d", html);
        let keys: Vec<&str> = found.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["b-1a2b3c4d", "b-1a2b3c4d/tr1", "intro", "intro/w1"]);
        assert_eq!(found[0].1, "a&bHi there");
        assert_eq!(found[1].1, "a&b");
        assert_eq!(found[2].1, "Hi there");
        assert_eq!(found[3].1, "there");
    }

    #[test]
    fn a_node_row_with_an_id_is_keyed_by_its_path_and_is_stable() {
        let html = "<hex-diagram id=\"x-d\" data-c=\"\"><ul><li id=\"x-d--g\" data-n=\"1\" \
            data-c=\"n-G\">Step 1<a class=\"cm\" data-proj=\"skip\">Comment</a></li></ul></hex-diagram>";
        let found = pairs("x-d", html);
        let keys: Vec<&str> = found.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["x-d", "x-d/n-G"]);
        assert_eq!(found[1].1, "Step 1");
        assert!(is_stable("x-d/n-G"));
    }

    #[test]
    fn an_attribute_is_found_at_a_word_boundary_only() {
        let attrs = r#"data-xid="1" xid="2" id="a&amp;b" data-c="" id="late""#;
        assert_eq!(attribute(attrs, "id").as_deref(), Some("a&b"));
        assert_eq!(attribute(attrs, "data-c").as_deref(), Some(""));
        assert_eq!(attribute(attrs, "data-xid").as_deref(), Some("1"));
        assert_eq!(attribute(attrs, "label"), None);
        assert_eq!(attribute(r#"id=a id="x"#, "id"), None);
        assert_eq!(attribute("", "id"), None);
    }

    #[test]
    fn the_fast_fingerprint_and_utf16_length_match_the_plain_forms() {
        for text in [
            "",
            " a  b\n",
            "e\u{301}x  y",
            "\u{e9}",
            "plain ascii\ttext",
            "\u{1F600} smile \u{10348}",
            "a\u{a0}b\u{2003}c",
            "\u{1100}\u{1161}\u{11a8}",
            "a \u{2014} b\u{2003}\u{2003}c \u{2192} d ",
            "\u{a0} \u{2014}\n",
            "x\u{1F600}\t\u{1F600} \u{1e9b}\u{323}",
        ] {
            let composed: String = text.nfc().collect();
            let plain = h8(&composed.split_whitespace().collect::<Vec<_>>().join(" "));
            assert_eq!(fingerprint(text), plain, "{text:?}");
            assert_eq!(
                utf16_len(text),
                u32::try_from(text.encode_utf16().count()).unwrap(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn fingerprints_ignore_whitespace_and_compose() {
        assert_eq!(fingerprint(""), "e3b0c442");
        assert_eq!(fingerprint(" a  b\n"), fingerprint("a b"));
        assert_eq!(fingerprint("e\u{301}"), fingerprint("\u{e9}"));
        assert_ne!(fingerprint("a b"), fingerprint("ab"));
    }

    #[test]
    fn positional_keys_name_a_place_and_the_rest_name_an_element() {
        for stable in ["x-cfg", "step-p1-1", "intro", "option-2", "record-top"] {
            assert!(is_stable(stable), "{stable}");
        }
        for place in ["b-1a2b3c4d", "b-1a2b3c4d/tr2", "x-cfg/ex1"] {
            assert!(!is_stable(place), "{place}");
        }
    }
}
