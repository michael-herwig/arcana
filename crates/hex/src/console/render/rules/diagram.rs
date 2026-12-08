//! The diagram rules (C-3551 as amended): the seven rows `hex lint` reports
//! for a `mermaid` fence or a `diagram` container, under the existing finding
//! classes, read from preflight and the reader's `Outline` (C-3589).
//! `diagram-no-alt` fires for a block that draws without a caption source or
//! without a takeaway source (C-3550: caption = `title` or `caption`, else
//! `accTitle`; takeaway = `desc`, else `accDescr`).

use std::collections::BTreeSet;
use std::sync::LazyLock;

use comrak::nodes::{Node, NodeValue};
use regex::Regex;

use super::super::directive::{self, Attrs, parse_info};
use super::super::ids::slug;
use super::super::walk::value_of;
use super::{Level, Rule};
use crate::console::diagram::Linted;
use crate::console::diagram::model::{Outline, Preflighted, Refusal, RefusalKind};
use crate::console::diagram::preflight::{line_label, resolve_forms};
use crate::console::diagram::types::{Key, MAX_BLOCKS};
use crate::console::diagram::{self, link};
use crate::console::model::FindingClass::{BadType, ForbiddenKey, Misplaced, MissingAttribute};
use crate::console::model::{Finding, Severity};
use crate::py::re;

pub(in crate::console::render) const GATE: Rule =
    Rule::new("diagram-gate", ForbiddenKey, Level::Error);
pub(in crate::console::render) const PARSE: Rule =
    Rule::new("diagram-parse", BadType, Level::Warning);
pub(in crate::console::render) const SEMANTIC: Rule =
    Rule::new("diagram-semantic", BadType, Level::Error);
pub(in crate::console::render) const NO_ALT: Rule =
    Rule::new("diagram-no-alt", MissingAttribute, Level::Error);
pub(in crate::console::render) const SIZE: Rule =
    Rule::new("diagram-size", Misplaced, Level::PerFinding);
pub(in crate::console::render) const LINK: Rule = Rule::new("diagram-link", BadType, Level::Error);
pub(in crate::console::render) const UNSUPPORTED_TYPE: Rule =
    Rule::new("diagram-unsupported-type", BadType, Level::Warning);

/// Soft limits (C-3563): a diagram over one earns a `diagram-size` warning.
const SOFT_NODES: usize = 20;
const SOFT_EDGES: usize = 30;
const SOFT_PARTICIPANTS: usize = 6;
const SOFT_MESSAGES: usize = 15;
const SOFT_COLUMNS: usize = 40;

/// An edge into `end`, which Mermaid reads as the closer of a `subgraph`.
static END_TARGET: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)(?:-->|---|==>|-\.->|--[ox])\s*(?:\|[^|]*\|\s*)?end\s*(?:$|[;&])"));
/// An unquoted bracket label that is `end`.
static END_LABEL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)[\[({]\s*end\s*[\])}]"));
/// A quoted string, blanked before `end` is looked for: `A["go (end)"]` is fine.
static QUOTED: LazyLock<Regex> = LazyLock::new(|| re(r#""[^"]*""#));

/// The record's path when the caller gives none: two levels under the
/// worktree root (`.agents/<home>/x.md`). Only text with no path (`lint`,
/// `check`, inline markdown of `hex_record_check`) takes it.
const RECORD_PATH: &str = ".agents/plans/record.md";

fn warning(rule: &Rule, line: u32, message: String) -> Finding {
    Finding {
        severity: Severity::Warning,
        ..rule.finding(line, "diagram", message)
    }
}

/// One diagram source of the record and where it stands.
struct Block {
    /// The line of the fence opener or container opener.
    opener: u32,
    /// The file line the source's first line stands on.
    first: u32,
    source: String,
    /// The `title` or `caption` attribute, and the `desc` attribute.
    caption: Option<String>,
    takeaway: Option<String>,
}

/// Every diagram finding of the parsed record `root`.
pub(in crate::console::render) fn findings(
    root: Node<'_>,
    source: &str,
    record: Option<&str>,
) -> Vec<Finding> {
    let lines: Vec<&str> = source.lines().collect();
    let mut anchors = None;
    let mut out = Vec::new();
    let mut rendered = 0_usize;
    for node in root.descendants() {
        let Some(block) = block_of(node, &lines) else {
            continue;
        };
        let linted = diagram::lint_at(&block.source, block.first);
        // The renderer counts a block once it passes preflight and the checks.
        if linted.refusals.is_empty() {
            rendered += 1;
        }
        if linted.refusals.is_empty() && rendered == MAX_BLOCKS + 1 {
            let message = format!(
                "More than {MAX_BLOCKS} diagrams in this record; this one and the rest show as source."
            );
            out.push(warning(&SIZE, block.opener, message));
        }
        let anchors = anchors.get_or_insert_with(|| anchors_of(root, source));
        block_findings(
            &block,
            linted,
            anchors,
            record.unwrap_or(RECORD_PATH),
            rendered <= MAX_BLOCKS,
            &mut out,
        );
    }
    out
}

/// The diagram `node` holds, unless it is not one or is `render=false`.
fn block_of(node: Node<'_>, lines: &[&str]) -> Option<Block> {
    let ast = node.data();
    let opener = u32::try_from(ast.sourcepos.start.line).ok()?;
    match &ast.value {
        NodeValue::CodeBlock(cb) if cb.fenced => {
            let raw = lines.get(ast.sourcepos.start.line.checked_sub(1)?)?;
            let info = directive::fence_info(raw).unwrap_or_default();
            // A malformed attribute string keeps the language: the walker draws the fence.
            let (lang, attrs) = parse_info(info).unwrap_or_else(|_| {
                let end = info.find(|c: char| c.is_whitespace() || c == '{');
                let lang = info.get(..end.unwrap_or(info.len()));
                (lang.filter(|l| !l.is_empty()), Attrs::default())
            });
            let off = value_of(&attrs.pairs, "render") == Some("false");
            (lang == Some("mermaid") && !off).then(|| Block {
                opener,
                first: opener + 1,
                source: cb.literal.clone(),
                caption: attr(&attrs.pairs, &["title", "caption"]),
                takeaway: attr(&attrs.pairs, &["desc"]),
            })
        }
        NodeValue::BlockDirective(_) => {
            let found = directive::found_at(node, lines).filter(|f| f.name == "diagram")?;
            let last = ast.sourcepos.end.line;
            let closes = lines
                .get(last.checked_sub(1)?)
                .is_some_and(|line| line.trim_start().starts_with(":::"));
            let to = if closes { last - 1 } else { last };
            let from = usize::try_from(found.line).ok()?;
            let pairs = found.attrs.as_ref().map_or(&[][..], |a| a.pairs.as_slice());
            Some(Block {
                caption: attr(pairs, &["caption", "title"]),
                // C-3550: a container has no `desc`; its takeaway is `accDescr` only.
                takeaway: None,
                opener,
                first: found.line + 1,
                source: lines.get(from..to).unwrap_or_default().join("\n"),
            })
        }
        _ => None,
    }
}

fn attr(pairs: &[(String, String)], keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value_of(pairs, key))
        .map(str::to_owned)
}

/// The ids a `%% link` target `#anchor` may name: heading slugs and every
/// `{#id}` of the record.
/// shortcut: an id written in prose after `{#` counts as one; upgrade with
/// the walker's own target table when lint renders.
fn anchors_of(root: Node<'_>, source: &str) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = source
        .split("{#")
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .collect()
        })
        .collect();
    for node in root.descendants() {
        if matches!(node.data().value, NodeValue::Heading(_)) {
            let text: String = node
                .descendants()
                .filter_map(|n| match &n.data().value {
                    NodeValue::Text(t) => Some(t.to_string()),
                    NodeValue::Code(c) => Some(c.literal.clone()),
                    _ => None,
                })
                .collect();
            found.insert(slug(text.split("{#").next().unwrap_or_default().trim()));
        }
    }
    found
}

fn block_findings(
    block: &Block,
    mut linted: Linted,
    anchors: &BTreeSet<String>,
    record: &str,
    shown: bool,
    out: &mut Vec<Finding>,
) {
    for refusal in &linted.refusals {
        out.push(refusal_finding(refusal, block));
    }
    let drawn = shown && linted.refusals.is_empty();
    let too_large = linted.refusals.iter().any(|r| r.kind == RefusalKind::Size);
    let Some((preflighted, outline)) = &mut linted.read else {
        return;
    };
    resolve_forms(
        preflighted,
        block.caption.as_deref(),
        block.takeaway.as_deref(),
    );
    if drawn {
        no_alt(block, preflighted, out);
    }
    let (preflighted, outline) = (&*preflighted, &*outline);
    let file = |line: u32| preflighted.file_line(line).unwrap_or(block.opener);
    // `a --> b; c !!! d` yields one unread entry per statement, one line.
    let mut reported = BTreeSet::new();
    for unread in &outline.unread {
        if !reported.insert(unread.line) {
            continue;
        }
        let message = format!(
            "The console does not read `{}` (line {}); the text alternative leaves it out.",
            unread.text.trim(),
            file(unread.line)
        );
        out.push(warning(&PARSE, file(unread.line), message));
    }
    semantic(block, preflighted, outline, out);
    if !too_large {
        soft_limits(block, preflighted, outline, out);
    }
    for link in &preflighted.links {
        let has = |anchor: &str| anchors.contains(anchor);
        if let Some(refusal) = link::check(link, outline, record, has) {
            let message = format!("Diagram link refused: {}.", refusal.what);
            out.push(LINK.finding(refusal.line.unwrap_or(block.opener), "diagram", message));
        }
    }
}

/// A block that draws needs both a caption source and a takeaway source.
fn no_alt(block: &Block, p: &Preflighted, out: &mut Vec<Finding>) {
    let missing: Vec<&str> = [("caption", &p.caption), ("takeaway", &p.takeaway)]
        .into_iter()
        .filter(|(_, source)| source.is_none())
        .map(|(name, _)| name)
        .collect();
    if !missing.is_empty() {
        let message = format!(
            "The diagram has no {}; add `title` and `desc`, or `accTitle` and `accDescr`.",
            missing.join(" and no ")
        );
        out.push(NO_ALT.finding(block.opener, "diagram", message));
    }
}

fn refusal_finding(refusal: &Refusal, block: &Block) -> Finding {
    let line = refusal.line.unwrap_or(block.opener);
    // A refusal with no line of its own says no line: the opener is no diagram line.
    let at = refusal.line.map_or(String::new(), |l| {
        format!(", {}", line_label(l, block.first))
    });
    match refusal.kind {
        RefusalKind::Gate => GATE.finding(
            line,
            "diagram",
            format!("Diagram refused{at}: {} is not allowed.", refusal.what),
        ),
        RefusalKind::Size => SIZE.finding(
            line,
            "diagram",
            format!("Diagram too large{at}: {}.", refusal.what),
        ),
        RefusalKind::Unsupported => warning(
            &UNSUPPORTED_TYPE,
            line,
            format!("Diagram not rendered{at}: {}.", refusal.what),
        ),
    }
}

/// An empty diagram, `end` as an id or label, a message to an undeclared participant.
fn semantic(block: &Block, p: &Preflighted, outline: &Outline, out: &mut Vec<Finding>) {
    let file = |line: u32| p.file_line(line).unwrap_or(block.opener);
    let mut push =
        |line: u32, message: String| out.push(SEMANTIC.finding(line, "diagram", message));
    if outline.nodes.is_empty() && outline.messages.is_empty() && outline.unread.is_empty() {
        push(
            block.opener,
            "The diagram is empty: it has no node and no message.".to_owned(),
        );
    }
    if outline.family == Key::Flowchart {
        for (index, text) in p.text.lines().enumerate() {
            if text.trim_start().starts_with("%%") {
                continue;
            }
            let text = QUOTED.replace_all(text, "\"\"");
            if END_TARGET.is_match(&text) || END_LABEL.is_match(&text) {
                let line = file(u32::try_from(index + 1).unwrap_or(u32::MAX));
                push(line, "`end` as an unquoted id or label closes a subgraph in Mermaid; quote it or rename it.".to_owned());
            }
        }
    }
    for part in outline
        .participants
        .iter()
        .filter(|x| x.id.eq_ignore_ascii_case("end"))
    {
        push(
            file(part.line),
            "`end` as a participant id ends a block in Mermaid; rename it.".to_owned(),
        );
    }
    let declared = declared_ids(&p.text);
    if declared.is_empty() {
        return;
    }
    let mut told = BTreeSet::new();
    for message in &outline.messages {
        for end in [&message.from, &message.to] {
            if !declared.contains(end.as_str()) && told.insert((message.line, end.as_str())) {
                let text =
                    format!("Message to or from the undeclared participant `{end}`; declare it.");
                push(file(message.line), text);
            }
        }
    }
}

/// The ids a sequence source declares anywhere: `participant X`, `actor X` and
/// `create participant X`, one per `;`-separated statement. A later
/// declaration still covers an earlier message.
fn declared_ids(text: &str) -> BTreeSet<&str> {
    text.lines()
        .flat_map(|line| line.split(';'))
        .filter_map(|statement| {
            let statement = statement.trim();
            let statement = statement.strip_prefix("create").map_or(statement, |rest| {
                if rest.starts_with(char::is_whitespace) {
                    rest.trim_start()
                } else {
                    statement
                }
            });
            ["participant", "actor"].iter().find_map(|keyword| {
                let rest = statement.strip_prefix(keyword)?;
                rest.starts_with(char::is_whitespace).then_some(())?;
                let rest = rest.trim_start();
                let end = rest
                    .find(|c: char| c.is_whitespace() || c == '@')
                    .unwrap_or(rest.len());
                rest.get(..end).filter(|id| !id.is_empty())
            })
        })
        .collect()
}

/// Columns of a label line: wide glyphs take two.
fn columns(text: &str) -> usize {
    text.chars()
        .map(|c| {
            let wide = matches!(c as u32, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3
                | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6
                | 0x1F300..=0x1FAFF);
            1 + usize::from(wide)
        })
        .sum()
}

/// Warnings over a soft limit (C-3563).
fn soft_limits(block: &Block, p: &Preflighted, outline: &Outline, out: &mut Vec<Finding>) {
    let file = |line: u32| p.file_line(line).unwrap_or(block.opener);
    let counts: [(usize, usize, &str); 4] = if outline.family == Key::Sequence {
        [
            (
                outline.participants.len(),
                SOFT_PARTICIPANTS,
                "participants",
            ),
            (outline.messages.len(), SOFT_MESSAGES, "messages"),
            (0, 0, ""),
            (0, 0, ""),
        ]
    } else {
        [
            (outline.nodes.len(), SOFT_NODES, "nodes"),
            (outline.edges.len(), SOFT_EDGES, "edges"),
            (0, 0, ""),
            (0, 0, ""),
        ]
    };
    for (count, limit, unit) in counts.into_iter().filter(|(c, l, _)| c > l) {
        let message = format!("The diagram has {count} {unit}; more than {limit} is hard to read.");
        out.push(warning(&SIZE, block.opener, message));
    }
    let texts = outline
        .nodes
        .iter()
        .flat_map(|n| n.label.iter().map(move |l| (n.line, l.as_str())))
        .chain(
            outline
                .edges
                .iter()
                .filter_map(|e| Some((e.line, e.label.as_deref()?))),
        )
        .chain(outline.groups.iter().map(|g| (g.line, g.title.as_str())))
        .chain(
            outline
                .participants
                .iter()
                .map(|x| (x.line, x.label.as_str())),
        )
        .chain(outline.messages.iter().map(|m| (m.line, m.text.as_str())))
        .chain(outline.frames.iter().map(|f| (f.line, f.label.as_str())))
        .chain(outline.members.iter().map(|m| (m.line, m.text.as_str())));
    let mut seen = BTreeSet::new();
    for (line, text) in texts {
        let wide = split_breaks(text).map(columns).max().unwrap_or(0);
        if wide > SOFT_COLUMNS && seen.insert(line) {
            let message = format!(
                "A label line is {wide} columns wide; more than {SOFT_COLUMNS} is clipped in the drawing."
            );
            out.push(warning(&SIZE, file(line), message));
        }
    }
}

/// The lines of a label, split at `<br>`.
fn split_breaks(text: &str) -> impl Iterator<Item = &str> {
    static BREAK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)<br\s*/?>"));
    BREAK.split(text).map(str::trim)
}
