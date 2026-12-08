//! Anchor ids (C-3012): every id this module returns matches `[a-z][a-z0-9-]*`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::Serialize;
use sha2::{Digest, Sha256};

/// The GFM slug of `text`, kept to the id form: lowercase ASCII letters and
/// digits, `-` for a space or `_`, everything else dropped.
pub(crate) fn slug(text: &str) -> String {
    let mut out: String = text
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            'a'..='z' | '0'..='9' | '-' => Some(c),
            ' ' | '_' => Some('-'),
            _ => None,
        })
        .collect();
    if out.is_empty() {
        out.push('h');
    } else if !out.starts_with(|c: char| c.is_ascii_lowercase()) {
        out.insert_str(0, "h-");
    }
    out
}

/// Ids the page shell and the views emit beside a record's own. A record id
/// equal to one would make `getElementById` and `#fragment` hit the record's
/// element instead of the shell's.
const RESERVED: [&str; 12] = [
    "main",
    "status",
    "keys",
    "keys-title",
    "composer",
    "composer-body",
    "margin",
    "record",
    "record-header",
    "plan-dag",
    "plan-graph",
    "inbox",
];

/// Prefixes of ids the views build from a thread id.
const RESERVED_PREFIXES: [&str; 2] = ["thread-", "anchor-"];

/// Claims `base` in `used`, or `base-1`, `base-2`, … when it is taken or reserved
/// for the page shell. A base under a reserved prefix moves behind `h-` first: a
/// numeric suffix would stay under the prefix for ever.
pub(super) fn unique(used: &mut BTreeSet<String>, base: String) -> String {
    let base = if RESERVED_PREFIXES
        .iter()
        .any(|prefix| base.starts_with(prefix))
    {
        format!("h-{base}")
    } else {
        base
    };
    if !RESERVED.contains(&base.as_str()) && used.insert(base.clone()) {
        return base;
    }
    let mut n = 1_u32;
    loop {
        let candidate = format!("{base}-{n}");
        if !RESERVED.contains(&candidate.as_str()) && used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

/// The key of a page block (`data-block`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ElementKey {
    pub(super) key: String,
}

/// The key of a block with no anchor id: `b-` and the hash of its line range.
pub(super) fn anon_key(lines: (usize, usize)) -> String {
    format!("b-{}", h8(&format!("{}-{}", lines.0, lines.1)))
}

/// Claims `base` in `used` as the key of a block over source `lines`; with no
/// `base` it is [`anon_key`].
pub(super) fn element_key(
    used: &mut BTreeSet<String>,
    base: Option<String>,
    lines: (usize, usize),
) -> ElementKey {
    ElementKey {
        key: unique(used, base.unwrap_or_else(|| anon_key(lines))),
    }
}

impl ElementKey {
    /// The `data-block` attribute, led by a space.
    pub(super) fn attrs(&self) -> String {
        format!(" data-block=\"{}\"", super::walk::esc(&self.key))
    }
}

/// What a comment can target: the closed list of C-3434's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetKind {
    Record,
    Section,
    Paragraph,
    Quote,
    List,
    Table,
    Image,
    Html,
    Item,
    Row,
    Cell,
    Code,
    Lines,
    Tree,
    Diagram,
    Callout,
    Choice,
    #[serde(rename = "option")]
    OptionCard,
    Facet,
    Decision,
    Dag,
    Step,
    Tabs,
    Tab,
    Formats,
    Compare,
    Side,
    Matrix,
    MatrixRow,
    MatrixCell,
    InterfaceChange,
    Example,
    Evidence,
    NotVerified,
    Relations,
    Relation,
    RecordsRow,
    RecordsCell,
    Header,
    Outcome,
    Ledger,
    LedgerItem,
    Contract,
    Scenario,
    Clarify,
    Amendment,
    Overview,
    Slot,
    ReviewHeader,
    ReviewSentence,
    ReviewGrid,
    ReviewFile,
}

/// One comment target of a record, as the parts index lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    /// The target's key: an element id, or `<base>/<path>`.
    pub key: String,
    pub kind: TargetKind,
    /// At most 80 characters.
    pub label: String,
    /// The `data-c` value: empty for an element with an id and for a block's root.
    pub path: String,
    /// First and last source line, 1-based.
    pub lines: Option<(usize, usize)>,
    /// Byte range of those lines in the source.
    pub span: Option<(usize, usize)>,
}

/// Why a key is no comment target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyError {
    /// More than 6 segments.
    Segments,
    /// A segment outside `[a-z0-9][a-z0-9-]*`.
    Segment,
    /// Over 160 characters.
    Length,
    /// Another target has the key.
    Taken,
}

const MAX_SEGMENTS: usize = 6;
const MAX_KEY_CHARS: usize = 160;
const MAX_LABEL_CHARS: usize = 80;
/// Quoted record text in a label is cut to this many characters.
const MAX_QUOTED_CHARS: usize = 40;

/// Checks the C-3434 key grammar. The last segment of a key of two or more may
/// instead be a node segment (C-007): `n-` and a diagram node's id.
pub(super) fn check_key(key: &str) -> Result<(), KeyError> {
    if key.chars().count() > MAX_KEY_CHARS {
        return Err(KeyError::Length);
    }
    let total = key.split('/').count();
    let mut segments = 0;
    for segment in key.split('/') {
        segments += 1;
        if segments == total && segments > 1 && node_segment(segment) {
            continue;
        }
        let mut chars = segment.chars();
        let head = chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
        if !head || !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return Err(KeyError::Segment);
        }
    }
    if segments > MAX_SEGMENTS {
        return Err(KeyError::Segments);
    }
    Ok(())
}

/// `n-` and at least one character that is no whitespace or control character
/// (the `/` is the segment separator, so it cannot occur).
fn node_segment(segment: &str) -> bool {
    segment.strip_prefix("n-").is_some_and(|id| {
        !id.is_empty() && !id.chars().any(|c| c.is_whitespace() || c.is_control())
    })
}

/// Whether `key` passes [`check_key`], for the diagram and anchor code.
pub(crate) fn valid_key(key: &str) -> bool {
    check_key(key).is_ok()
}

/// `text` with its whitespace collapsed, cut to 40 characters: the form of
/// quoted record text inside a label.
pub(super) fn quoted(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= MAX_QUOTED_CHARS {
        return flat;
    }
    let mut cut: String = flat.chars().take(MAX_QUOTED_CHARS - 1).collect();
    cut.push('\u{2026}');
    cut
}

/// The marker that leaves chrome out of comment mode, led by a space.
pub(super) const SKIP: &str = " data-c-skip";

/// `data-c-for`: the element stands for the target `key` elsewhere, led by a space.
pub(super) fn target_for(key: &str) -> Result<String, KeyError> {
    check_key(key)?;
    Ok(format!(" data-c-for=\"{}\"", super::walk::esc(key)))
}

/// One target to record; see [`Targets::target`].
pub(crate) struct Spec<'a> {
    /// The key of the block, or of the nearest ancestor target with an id.
    pub(crate) base: &'a str,
    /// The element's own id, which is then its key.
    pub(crate) id: Option<&'a str>,
    /// Relative to `base`; empty makes the base itself the target.
    pub(crate) path: &'a str,
    pub(crate) kind: TargetKind,
    pub(crate) label: &'a str,
    pub(crate) lines: Option<(usize, usize)>,
    pub(crate) span: Option<(usize, usize)>,
}

/// The ids and keys of one record, and the part index the targets fill. One
/// collector serves the walker, the derived parts and the decision card.
#[derive(Debug, Default)]
pub(crate) struct Targets {
    used: BTreeSet<String>,
    keys: BTreeSet<String>,
    parts: Vec<Part>,
}

impl Targets {
    /// Claims `base`, or `base-1`, `base-2`, … in document order (C-3012).
    pub(super) fn claim(&mut self, base: String) -> String {
        unique(&mut self.used, base)
    }

    /// Takes `id` for an element when no other holds it: one id per page.
    pub(super) fn take(&mut self, id: &str) -> bool {
        self.used.insert(id.to_owned())
    }

    /// Marks an id the record wrote itself as taken.
    pub(super) fn reserve(&mut self, id: &str) {
        self.used.insert(id.to_owned());
    }

    /// Records the target and returns its `data-c` attribute, led by a space.
    /// An element with an id carries `data-c=""`; so does a block's root
    /// (empty `path`, key = `base`); any other target carries its path.
    pub(crate) fn target(&mut self, spec: &Spec<'_>) -> Result<String, KeyError> {
        let (key, path) = match spec.id {
            Some(id) => (id.to_owned(), ""),
            None if spec.path.is_empty() => (spec.base.to_owned(), ""),
            None => (format!("{}/{}", spec.base, spec.path), spec.path),
        };
        check_key(&key)?;
        if !self.keys.insert(key.clone()) {
            return Err(KeyError::Taken);
        }
        let label: String = spec.label.chars().take(MAX_LABEL_CHARS).collect();
        self.parts.push(Part {
            key,
            kind: spec.kind,
            label,
            path: path.to_owned(),
            lines: spec.lines,
            span: spec.span,
        });
        Ok(format!(" data-c=\"{}\"", super::walk::esc(path)))
    }

    /// The parts in the order their targets were recorded.
    pub(super) fn into_parts(self) -> Vec<Part> {
        self.parts
    }
}

/// `pipe-<id>` for the first cell of a pipeline or legacy `WP` table row.
pub(super) fn pipeline_id(cell: &str) -> Option<String> {
    let lower = cell.trim().to_ascii_lowercase();
    if let Some(number) = lower.strip_prefix("wp") {
        let digits = number.trim_start_matches([' ', '-', '_']);
        if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
            return Some(format!("pipe-wp-{digits}"));
        }
    }
    let mut id = String::new();
    for c in lower.chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = id.trim_matches('-');
    id.starts_with(|c: char| c.is_ascii_lowercase())
        .then(|| format!("pipe-{id}"))
}

/// `step-<id>` for the label `Step P1.1:` that opens a step item.
pub(super) fn step_id(label: &str) -> Option<String> {
    let token = label.trim().strip_prefix("Step ")?.trim_end_matches(':');
    let valid = !token.is_empty() && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
    valid.then(|| format!("step-{}", token.to_ascii_lowercase().replace('.', "-")))
}

/// `c-<n>`, `s-<n>` or `option-<n>` for a heading that starts `C-<n>`,
/// `S-<n>` or `Option <n>`.
pub(super) fn heading_kind_id(text: &str) -> Option<String> {
    let text = text.trim_start();
    let (prefix, tail) = if let Some(tail) = text.strip_prefix("Option ") {
        ("option", tail.trim_start())
    } else if let Some(tail) = text.strip_prefix("C-") {
        ("c", tail)
    } else {
        ("s", text.strip_prefix("S-")?)
    };
    let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
    let boundary = tail
        .get(digits.len()..)
        .and_then(|rest| rest.chars().next())
        .is_none_or(|c| !c.is_alphanumeric());
    (!digits.is_empty() && boundary).then(|| format!("{prefix}-{digits}"))
}

/// `item-<section>-<h8>`: `h8` is the first 8 hex digits of the SHA-256 of
/// the item text without its `[state · origin]` tag, whitespace collapsed.
pub(super) fn item_id(section: &str, text: &str) -> String {
    let trimmed = text.trim_start();
    let body = match trimmed.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((tag, rest)) if tag.contains('·') => rest,
        _ => trimmed,
    };
    let collapsed = body.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("item-{section}-{}", h8(&collapsed))
}

/// The first 8 hex digits of the SHA-256 of `text`.
pub(super) fn h8(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(4)
        .fold(String::new(), |mut acc, byte| {
            // Writing to a String cannot fail.
            let _ = write!(acc, "{byte:02x}");
            acc
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_follow_gfm_and_the_id_form() {
        assert_eq!(slug("Decision Outcome"), "decision-outcome");
        assert_eq!(slug("C-3022 Anchor"), "c-3022-anchor");
        assert_eq!(slug("1. Intro (v2)"), "h-1-intro-v2");
        assert_eq!(slug("日本"), "h");
    }

    #[test]
    fn duplicates_take_numbered_suffixes() {
        let mut used = BTreeSet::new();
        let got: Vec<_> = (0..3).map(|_| unique(&mut used, "a".to_owned())).collect();
        assert_eq!(got, ["a", "a-1", "a-2"]);
    }

    #[test]
    fn shell_ids_are_never_claimed_by_a_record() {
        let mut used = BTreeSet::new();
        for (base, want) in [
            ("margin", "margin-1"),
            ("main", "main-1"),
            ("record", "record-1"),
            ("thread-abc", "h-thread-abc"),
            ("margin-2", "margin-2"),
        ] {
            assert_eq!(unique(&mut used, base.to_owned()), want);
        }
        assert_eq!(unique(&mut used, "margin".to_owned()), "margin-3");
    }

    #[test]
    fn a_block_key_claims_its_id_or_hashes_its_lines() {
        let mut used = BTreeSet::new();
        let first = element_key(&mut used, Some("row".to_owned()), (4, 6));
        let second = element_key(&mut used, Some("row".to_owned()), (7, 7));
        assert_eq!(first.attrs(), " data-block=\"row\"");
        assert_eq!(second.attrs(), " data-block=\"row-1\"");
        let anon = element_key(&mut used, None, (1, 2));
        assert_eq!(anon.key, format!("b-{}", h8("1-2")));
        assert_eq!(anon.key, anon_key((1, 2)));
    }

    #[test]
    fn the_key_grammar_bounds_segments_characters_and_length() {
        for ok in [
            "intro",
            "b-1a2b3c4d/tr4/td2",
            "a/b/c/d/e/f",
            "x-1/li2",
            "0a",
        ] {
            assert_eq!(check_key(ok), Ok(()), "{ok}");
        }
        let long = "a".repeat(161);
        let bad = [
            ("a/b/c/d/e/f/g", KeyError::Segments),
            ("A", KeyError::Segment),
            ("-a", KeyError::Segment),
            ("a//b", KeyError::Segment),
            ("a/b c", KeyError::Segment),
            ("", KeyError::Segment),
            (long.as_str(), KeyError::Length),
        ];
        for (key, want) in bad {
            assert_eq!(check_key(key), Err(want), "{key}");
        }
        assert_eq!(check_key(&"a".repeat(160)), Ok(()));
    }

    #[test]
    fn the_node_segment_is_accepted_last_and_nowhere_else() {
        for ok in [
            "x-pair/n-G",
            "x-pair/n-Größe",
            "x-pair/n-a\"b",
            "a/b/c/d/e/n-X",
        ] {
            assert_eq!(check_key(ok), Ok(()), "{ok}");
        }
        for key in ["n-G", "x-pair/n-a b", "x-pair/n-a\u{7}b", "x-pair/n-G/li1"] {
            assert_eq!(check_key(key), Err(KeyError::Segment), "{key}");
        }
        assert_eq!(check_key("a/b/c/d/e/f/n-X"), Err(KeyError::Segments));
        assert_eq!(
            check_key(&format!("x/n-{}", "a".repeat(160))),
            Err(KeyError::Length)
        );
        assert_eq!(
            target_for("x-pair/n-a\"b").as_deref(),
            Ok(" data-c-for=\"x-pair/n-a&quot;b\"")
        );
    }

    fn spec<'a>(id: Option<&'a str>, path: &'a str, kind: TargetKind) -> Spec<'a> {
        Spec {
            base: "b-1a2b3c4d",
            id,
            path,
            kind,
            label: "label",
            lines: Some((1, 2)),
            span: Some((0, 9)),
        }
    }

    /// A node segment takes any id without whitespace, so the written `data-c`
    /// is one attribute whatever the id holds.
    #[test]
    fn a_target_path_is_written_escaped() {
        let mut targets = Targets::default();
        let path = targets.target(&spec(None, "n-a\"b'c<d>e&f", TargetKind::Cell));
        assert_eq!(
            path.as_deref(),
            Ok(" data-c=\"n-a&quot;b&#39;c&lt;d&gt;e&amp;f\"")
        );
    }

    #[test]
    fn a_target_is_data_c_empty_with_an_id_and_a_path_without() {
        let mut targets = Targets::default();
        let id = targets.target(&spec(Some("intro"), "ignored", TargetKind::Section));
        assert_eq!(id.as_deref(), Ok(" data-c=\"\""));
        let root = targets.target(&spec(None, "", TargetKind::Paragraph));
        assert_eq!(root.as_deref(), Ok(" data-c=\"\""));
        let path = targets.target(&spec(None, "tr4/td2", TargetKind::Cell));
        assert_eq!(path.as_deref(), Ok(" data-c=\"tr4/td2\""));
        let keys = [
            ("intro", ""),
            ("b-1a2b3c4d", ""),
            ("b-1a2b3c4d/tr4/td2", "tr4/td2"),
        ];
        let parts = targets.into_parts();
        let got: Vec<(&str, &str)> = parts
            .iter()
            .map(|p| (p.key.as_str(), p.path.as_str()))
            .collect();
        assert_eq!(got, keys);
        assert_eq!(parts.first().map(|p| p.kind), Some(TargetKind::Section));
    }

    #[test]
    fn a_target_refuses_a_bad_or_repeated_key() {
        let mut targets = Targets::default();
        assert_eq!(
            targets.target(&spec(Some("Bad Id"), "", TargetKind::Item)),
            Err(KeyError::Segment)
        );
        assert_eq!(
            targets
                .target(&spec(None, "p1", TargetKind::Paragraph))
                .as_deref(),
            Ok(" data-c=\"p1\"")
        );
        assert_eq!(
            targets.target(&spec(None, "p1", TargetKind::Paragraph)),
            Err(KeyError::Taken)
        );
        let mut label = spec(None, "p2", TargetKind::Paragraph);
        let long = "x".repeat(200);
        label.label = &long;
        assert_eq!(targets.target(&label).as_deref(), Ok(" data-c=\"p2\""));
        let parts = targets.into_parts();
        assert_eq!(parts.last().map(|p| p.label.chars().count()), Some(80));
    }

    #[test]
    fn derived_ids_dedupe_in_document_order_and_labels_cut_quoted_text() {
        let mut targets = Targets::default();
        let got: Vec<_> = (0..3)
            .map(|_| targets.claim("sub-choices".to_owned()))
            .collect();
        assert_eq!(got, ["sub-choices", "sub-choices-1", "sub-choices-2"]);
        targets.reserve("written");
        assert_eq!(targets.claim("written".to_owned()), "written-1");
        assert_eq!(quoted("a  b\n c"), "a b c");
        assert_eq!(quoted(&"é".repeat(41)).chars().count(), 40);
        assert_eq!(target_for("a/b").as_deref(), Ok(" data-c-for=\"a/b\""));
        assert_eq!(target_for("A"), Err(KeyError::Segment));
    }

    #[test]
    fn the_kind_list_serialises_in_kebab_case() {
        let json = |kind| serde_json::to_string(&kind).unwrap_or_default();
        assert_eq!(json(TargetKind::MatrixCell), "\"matrix-cell\"");
        assert_eq!(json(TargetKind::OptionCard), "\"option\"");
        assert_eq!(json(TargetKind::InterfaceChange), "\"interface-change\"");
    }

    #[test]
    fn structural_ids() {
        assert_eq!(pipeline_id("P1").as_deref(), Some("pipe-p1"));
        assert_eq!(pipeline_id("WP-6").as_deref(), Some("pipe-wp-6"));
        assert_eq!(pipeline_id("WP3").as_deref(), Some("pipe-wp-3"));
        assert_eq!(pipeline_id("—"), None);
        assert_eq!(step_id("Step P1.2:").as_deref(), Some("step-p1-2"));
        assert_eq!(step_id("Note:"), None);
        assert_eq!(heading_kind_id("C-3022 Anchor").as_deref(), Some("c-3022"));
        assert_eq!(heading_kind_id("S-1").as_deref(), Some("s-1"));
        assert_eq!(
            heading_kind_id("Option 2: Push").as_deref(),
            Some("option-2")
        );
        assert_eq!(heading_kind_id("C-12x"), None);
        assert_eq!(heading_kind_id("Context"), None);
    }

    #[test]
    fn an_item_id_ignores_its_tag_and_spacing() {
        assert_eq!(
            item_id("decisions", "[settled · human]  Use a\nWebSocket."),
            item_id("decisions", "Use a WebSocket.")
        );
        assert!(item_id("x", "a").starts_with("item-x-"));
    }
}
