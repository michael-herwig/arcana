//! The ADR slot table (C-3444) and the five slot rules built on it. The
//! table drives the lint here; the slot ruler and the "Not filled" placeholder
//! read [`analyze`]'s report. `option-effect-missing` lives in `choice.rs`.

use std::sync::LazyLock;

use comrak::nodes::{Node, NodeValue};
use jiff::civil::Date;

use super::super::choice::is_preview;
use super::super::directive::found_at;
use super::{Level, Rule};
use crate::console::model::FindingClass::{Misplaced, MissingAttribute};
use crate::console::model::{Finding, Severity};
use crate::embedded;

const SLOT_MISSING: Rule = Rule::new("slot-missing", MissingAttribute, Level::Dated);
const SLOT_EMPTY: Rule = Rule::new("slot-empty", MissingAttribute, Level::Dated);
const SLOT_ORDER: Rule = Rule::new("slot-order", Misplaced, Level::Warning);
const SLOT_LONG: Rule = Rule::new("slot-long", Misplaced, Level::Warning);
const SLOT_SHORT: Rule = Rule::new("slot-short", Misplaced, Level::Warning);

/// The record's tier (`**Tier:**`); a record without one counts as medium.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Tier {
    fn parse(value: &str) -> Option<Self> {
        match value
            .split_whitespace()
            .next()?
            .to_ascii_lowercase()
            .as_str()
        {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "xhigh" => Some(Self::Xhigh),
            "max" => Some(Self::Max),
            _ => None,
        }
    }
}

/// When a slot is required.
#[derive(Debug, Clone, Copy)]
enum Need {
    Required,
    Optional,
    /// `**Conventions:**` says `deviates`.
    Deviates,
    /// Any option holds a preview.
    Preview,
    /// The Contracts slot exists.
    Contracts,
    /// At this tier and above.
    Tier(Tier),
}

/// What a slot's body may hold.
#[derive(Debug, Clone, Copy)]
enum Bound {
    None,
    /// The heading text has at most this many characters.
    Title(usize),
    /// At most this many source lines, blanks and comments left out.
    Lines(usize),
    /// 3 to 7 bullets of at most 2 lines each.
    Drivers,
    /// Each option holds at most this many lines.
    Options(usize),
    /// A table of at most this many data rows.
    MaxRows(usize),
    /// A table of at least this many data rows.
    MinRows(usize),
    /// Each `**C-<n> …**` contract holds at most this many lines.
    Contracts(usize),
    /// At most this many `[NEEDS CLARIFICATION` markers.
    Markers(usize),
}

/// One row of C-3444's table.
#[derive(Debug)]
pub(in crate::console::render) struct Slot {
    /// The id the `slot-<slug>` target carries.
    pub(in crate::console::render) slug: &'static str,
    /// The template heading, `#` marks included.
    pub(in crate::console::render) heading: &'static str,
    need: Need,
    bound: Bound,
    /// The line the placeholder prefills the composer with.
    pub(in crate::console::render) instruction: &'static str,
}

const fn slot(
    slug: &'static str,
    heading: &'static str,
    need: Need,
    bound: Bound,
    instruction: &'static str,
) -> Slot {
    Slot {
        slug,
        heading,
        need,
        bound,
        instruction,
    }
}

const TITLE: usize = 0;
const METADATA: usize = 1;
const OPTIONS: usize = 5;
const OUTCOME: usize = 6;
const CONSEQUENCES: usize = 7;
const CONTRACTS: usize = 12;

/// The slots in template order. The Decisions part between Metadata and
/// Context is derived and never written, so it has no row.
pub(in crate::console::render) const SLOTS: [Slot; 18] = [
    slot(
        "title",
        "# ADR:",
        Need::Required,
        Bound::Title(90),
        "Name the decision as a question or a short noun phrase.",
    ),
    slot(
        "metadata",
        "## Metadata",
        Need::Required,
        Bound::Lines(15),
        "Status word first; the note goes on `**Status note:**`.",
    ),
    slot(
        "context",
        "## Context",
        Need::Required,
        Bound::Lines(30),
        "What forces this decision now, with sources. No option names.",
    ),
    slot(
        "decision-drivers",
        "## Decision Drivers",
        Need::Required,
        Bound::Drivers,
        "What a good answer must do, most important first.",
    ),
    slot(
        "industry-context-research",
        "## Industry Context & Research",
        Need::Optional,
        Bound::Lines(20),
        "Link the research note and state the one finding that matters.",
    ),
    slot(
        "considered-options",
        "## Considered Options",
        Need::Required,
        Bound::Options(40),
        "Each option: summary, `Effect:`, trade-offs, a preview when shapes differ.",
    ),
    slot(
        "decision-outcome",
        "## Decision Outcome",
        Need::Required,
        Bound::Lines(15),
        "`**Recommended Option:**` while Proposed, `**Chosen Option:**` once Accepted, then `**Rationale:**`.",
    ),
    slot(
        "consequences",
        "### Consequences",
        Need::Required,
        Bound::Lines(25),
        "`**Positive:**`, `**Negative:**`, `**Risks:**`; optional `**Confirmation:**` and `Reversibility:`.",
    ),
    slot(
        "sub-choices",
        "## Sub-choices",
        Need::Optional,
        Bound::MaxRows(15),
        "Smaller decisions you took; the owner may overturn each by a comment.",
    ),
    slot(
        "architectural-deviations",
        "## Architectural deviations",
        Need::Deviates,
        Bound::Lines(15),
        "Which convention, why, and the simpler alternative rejected.",
    ),
    slot(
        "interface-changes",
        "## Interface changes",
        Need::Preview,
        Bound::None,
        "One `interface-change` per changed surface.",
    ),
    slot(
        "non-functional-requirements",
        "## Non-Functional Requirements",
        Need::Tier(Tier::Medium),
        Bound::MinRows(6),
        "Fill every axis or write \"not affected\".",
    ),
    slot(
        "contracts",
        "## Contracts",
        Need::Tier(Tier::High),
        Bound::Contracts(12),
        "`**C-<n> <Name>.**` paragraphs under `###` groups.",
    ),
    slot(
        "scenarios",
        "## Scenarios",
        Need::Contracts,
        Bound::None,
        "`ID | Given | When | Then | Contracts | Test`.",
    ),
    slot(
        "validation",
        "## Validation",
        Need::Required,
        Bound::None,
        "Each item names a test, a command or a scenario id.",
    ),
    slot(
        "open-questions",
        "## Open questions",
        Need::Required,
        Bound::Markers(3),
        "Markers with a recommended answer, or \"None.\"",
    ),
    slot(
        "links",
        "## Links",
        Need::Optional,
        Bound::None,
        "Records, research, plans.",
    ),
    slot(
        "changelog",
        "## Changelog",
        Need::Required,
        Bound::None,
        "`Date | Author | Change`; rendered as the timeline.",
    ),
];

/// How a slot stands in a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::console::render) enum State {
    Filled,
    /// The heading is there; the body is blank, template placeholders, or a
    /// required slot's "N/A".
    Empty,
    /// Required and absent.
    Missing,
    /// An optional slot written "N/A".
    NotApplicable,
    /// Not required and absent.
    Absent,
}

/// One table slot of a record.
#[derive(Debug)]
pub(in crate::console::render) struct SlotState {
    pub(in crate::console::render) slot: &'static Slot,
    pub(in crate::console::render) state: State,
    /// The heading's 1-based line; 0 when the slot is absent.
    pub(in crate::console::render) line: u32,
}

/// What the slot table finds in one ADR.
#[derive(Debug)]
pub(in crate::console::render) struct Report {
    /// The severity of `slot-missing` and `slot-empty` in this record.
    pub(in crate::console::render) severity: Severity,
    /// Every table slot, in template order.
    pub(in crate::console::render) slots: Vec<SlotState>,
    /// The `##` headings no slot names, in authored order, with their lines.
    pub(in crate::console::render) extras: Vec<(String, u32)>,
    pub(in crate::console::render) findings: Vec<Finding>,
}

/// The date from the first comment line of the embedded ADR template,
/// `slot-errors-from: YYYY-MM-DD`; a value that is no date reads as absent.
fn errors_from(template: &str) -> Option<Date> {
    let comment = template.split_once("<!--")?.1;
    let first = comment.lines().find(|line| !line.trim().is_empty())?;
    first
        .trim()
        .strip_prefix("slot-errors-from:")?
        .trim_end_matches("-->")
        .trim()
        .parse()
        .ok()
}

static ERRORS_FROM: LazyLock<Option<Date>> =
    LazyLock::new(|| embedded::get(embedded::ADR_TEMPLATE).and_then(errors_from));

/// The severity of `slot-missing` and `slot-empty` (C-3444): an error on a
/// Proposed record dated on or after `from`, a warning on every other. With
/// no `from`, or a record whose date is no date, only warnings.
pub(in crate::console::render) fn slot_severity(
    status: Option<&str>,
    date: Option<&str>,
    from: Option<Date>,
) -> Severity {
    let proposed = status
        .and_then(|value| value.split_whitespace().next())
        .is_some_and(|word| {
            word.trim_matches(|c: char| !c.is_alphanumeric())
                .eq_ignore_ascii_case("proposed")
        });
    let dated = date
        .and_then(|value| value.split_whitespace().next())
        .and_then(|value| value.parse::<Date>().ok());
    match (proposed, dated, from) {
        (true, Some(date), Some(from)) if date >= from => Severity::Error,
        _ => Severity::Warning,
    }
}

/// The value of a `**Label:**` line.
fn field<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let rest = line.trim().trim_start_matches('*');
    let head = rest.get(..label.len())?;
    let rest = rest
        .get(label.len()..)?
        .trim_start_matches('*')
        .strip_prefix(':')?;
    head.eq_ignore_ascii_case(label)
        .then(|| rest.trim_start_matches('*').trim())
}

struct Heading {
    level: usize,
    text: String,
    line: usize,
}

/// The record's lines, comment lines and headings.
struct Doc<'s> {
    lines: Vec<&'s str>,
    comment: Vec<bool>,
    heads: Vec<Heading>,
}

fn text_of(node: Node<'_>) -> String {
    let mut text = String::new();
    for child in node.descendants().skip(1) {
        match &child.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(c) => text.push_str(&c.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push(' '),
            _ => {}
        }
    }
    text
}

impl<'s> Doc<'s> {
    fn new(root: Node<'_>, source: &'s str) -> Self {
        let lines: Vec<&str> = source.lines().collect();
        let mut comment = vec![false; lines.len()];
        let mut heads = Vec::new();
        for node in root.children() {
            let ast = node.data();
            match &ast.value {
                NodeValue::Heading(heading) => heads.push(Heading {
                    level: usize::from(heading.level),
                    text: text_of(node).trim().to_owned(),
                    line: ast.sourcepos.start.line,
                }),
                NodeValue::HtmlBlock(html) if html.literal.trim_start().starts_with("<!--") => {
                    for flag in comment
                        .iter_mut()
                        .take(ast.sourcepos.end.line)
                        .skip(ast.sourcepos.start.line.saturating_sub(1))
                    {
                        *flag = true;
                    }
                }
                _ => {}
            }
        }
        Self {
            lines,
            comment,
            heads,
        }
    }

    /// The non-blank, non-comment lines in `from..=to` with their numbers.
    fn counted(&self, from: usize, to: usize) -> Vec<(usize, &'s str)> {
        (from..=to)
            .filter_map(|no| {
                let text = *self.lines.get(no.checked_sub(1)?)?;
                let skip = text.trim().is_empty() || self.comment.get(no - 1) == Some(&true);
                (!skip).then_some((no, text))
            })
            .collect()
    }

    /// The last line of the body of the heading at `at`: up to the next
    /// heading of `level` or above.
    fn body_end(&self, at: usize, level: usize) -> usize {
        self.heads
            .iter()
            .skip(at + 1)
            .find(|head| head.level <= level)
            .map_or(self.lines.len(), |head| head.line - 1)
    }
}

/// Whether one cell or line is a bare label or template `[placeholder]`.
fn is_residue(text: &str) -> bool {
    let text = text.replace("**", "");
    let text = text.trim();
    let text = text
        .strip_prefix("- [ ] ")
        .or_else(|| text.strip_prefix("- "))
        .or_else(|| text.strip_prefix("* "))
        .unwrap_or(text)
        .trim();
    if text.is_empty() || text.ends_with(':') {
        return true;
    }
    let bracketed = |t: &str| t.starts_with('[') && t.ends_with(']');
    bracketed(text)
        || text
            .split_once(": ")
            .is_some_and(|(label, rest)| label.split_whitespace().count() <= 3 && bracketed(rest))
}

fn is_separator(text: &str) -> bool {
    let text = text.trim();
    text.starts_with('|') && text.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn cells(text: &str) -> Vec<&str> {
    text.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

/// Whether the lines hold anything but headers, labels and placeholders.
fn has_content(body: &[(usize, &str)]) -> bool {
    body.iter().enumerate().any(|(at, (_, text))| {
        let next_is_separator = body.get(at + 1).is_some_and(|(_, next)| is_separator(next));
        if is_separator(text) || (text.trim().starts_with('|') && next_is_separator) {
            return false;
        }
        if text.trim().starts_with('|') {
            let row = cells(text);
            return match row.split_first() {
                Some((_, rest)) if !rest.is_empty() => !rest.iter().all(|cell| is_residue(cell)),
                _ => !row.iter().all(|cell| is_residue(cell)),
            };
        }
        !is_residue(text)
    })
}

fn is_not_applicable(body: &[(usize, &str)]) -> bool {
    matches!(body, [(_, text)] if {
        let text = text.replace('*', "");
        let text = text.trim().trim_end_matches('.').trim();
        text.eq_ignore_ascii_case("n/a") || text.eq_ignore_ascii_case("not applicable")
    })
}

fn data_rows(body: &[(usize, &str)]) -> usize {
    let rows = body
        .iter()
        .filter(|(_, text)| text.trim().starts_with('|') && !is_separator(text))
        .count();
    rows.saturating_sub(usize::from(body.iter().any(|(_, text)| is_separator(text))))
}

fn is_bullet(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with("- ")
        || text.starts_with("* ")
        || text.split_once(['.', ')']).is_some_and(|(n, rest)| {
            !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && rest.starts_with(' ')
        })
}

fn is_contract_start(text: &str) -> bool {
    text.trim_start()
        .strip_prefix("**C-")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

fn line_u32(line: usize) -> u32 {
    u32::try_from(line).unwrap_or(u32::MAX)
}

/// The slot report of `source`, or `None` when it is no ADR (no `# ADR` title).
pub(in crate::console::render) fn analyze(root: Node<'_>, source: &str) -> Option<Report> {
    analyze_from(root, source, *ERRORS_FROM)
}

/// Where each table slot's heading sits in `Doc::heads`.
struct Located {
    title: usize,
    outcome: Option<usize>,
    /// One entry per table slot, template order.
    at: Vec<Option<usize>>,
}

fn locate(doc: &Doc<'_>) -> Option<Located> {
    let title = doc
        .heads
        .iter()
        .position(|head| head.level == 1 && head.text.starts_with("ADR"))?;
    let level_two = |slot: &Slot| {
        let name = slot.heading.trim_start_matches('#').trim();
        doc.heads
            .iter()
            .position(|head| head.level == 2 && head.text.eq_ignore_ascii_case(name))
    };
    let outcome = SLOTS.get(OUTCOME).and_then(level_two);
    let consequences = outcome.and_then(|outcome| {
        doc.heads
            .iter()
            .enumerate()
            .skip(outcome + 1)
            .take_while(|(_, head)| head.level > 2)
            .find(|(_, head)| head.text.eq_ignore_ascii_case("Consequences"))
            .map(|(at, _)| at)
    });
    let at = SLOTS
        .iter()
        .enumerate()
        .map(|(index, slot)| match index {
            TITLE => Some(title),
            CONSEQUENCES => consequences,
            _ => level_two(slot),
        })
        .collect();
    Some(Located { title, outcome, at })
}

/// The `option` directives of the Considered Options slot.
fn options_in<'a>(root: Node<'a>, doc: &Doc<'_>, head: Option<usize>) -> Vec<Node<'a>> {
    let Some((from, to)) = head.and_then(|h| Some((doc.heads.get(h)?.line, doc.body_end(h, 2))))
    else {
        return Vec::new();
    };
    root.descendants()
        .filter(|node| {
            let line = node.data().sourcepos.start.line;
            line > from
                && line <= to
                && matches!(node.data().value, NodeValue::BlockDirective(_))
                && found_at(node, &doc.lines).is_some_and(|found| found.name == "option")
        })
        .collect()
}

/// One slot's state; `required` is whether the record needs the slot.
fn state_of(index: usize, body: &[(usize, &str)], required: bool) -> State {
    if index == TITLE {
        State::Filled
    } else if !has_content(body) {
        State::Empty
    } else if !is_not_applicable(body) {
        State::Filled
    } else if required {
        State::Empty
    } else {
        State::NotApplicable
    }
}

/// `slot-order` for every slot that comes after a later slot of the template.
fn order_findings(mut by_line: Vec<(usize, usize)>, out: &mut Vec<Finding>) {
    by_line.sort_unstable();
    let mut highest = 0;
    for (line, index) in by_line {
        if index < highest {
            out.push(SLOT_ORDER.finding(
                line_u32(line),
                "slot",
                format!(
                    "The `{}` slot comes after a slot that follows it in the template.",
                    SLOTS.get(index).map_or("", |s| s.heading)
                ),
            ));
        }
        highest = highest.max(index);
    }
}

fn analyze_from(root: Node<'_>, source: &str, from: Option<Date>) -> Option<Report> {
    let doc = Doc::new(root, source);
    let found = locate(&doc)?;
    let head_of = |index: usize| found.at.get(index).copied().flatten();

    let metadata = head_of(METADATA).and_then(|head| {
        let line = doc.heads.get(head)?.line;
        Some(doc.counted(line + 1, doc.body_end(head, 2)))
    });
    let meta = |label: &str| {
        metadata
            .iter()
            .flatten()
            .find_map(|(_, text)| field(text, label))
    };
    let tier = meta("Tier").and_then(Tier::parse).unwrap_or(Tier::Medium);
    let deviates = meta("Conventions").is_some_and(|v| v.to_ascii_lowercase().contains("deviates"));
    let severity = slot_severity(meta("Status"), meta("Date"), from);

    let options = options_in(root, &doc, head_of(OPTIONS));
    let has_preview = options
        .iter()
        .any(|option| option.children().any(|child| is_preview(child, &doc.lines)));
    let required = |need: Need| match need {
        Need::Required => true,
        Need::Optional => false,
        Need::Deviates => deviates,
        Need::Preview => has_preview,
        Need::Contracts => head_of(CONTRACTS).is_some(),
        Need::Tier(least) => tier >= least,
    };

    let mut out = Vec::new();
    let mut states = Vec::new();
    let mut by_line: Vec<(usize, usize)> = Vec::new();
    for (index, slot) in SLOTS.iter().enumerate() {
        let Some((at_head, heading)) =
            head_of(index).and_then(|head| Some((head, doc.heads.get(head)?)))
        else {
            // Without a Decision Outcome there is nowhere for Consequences to sit.
            let missing =
                required(slot.need) && !(index == CONSEQUENCES && found.outcome.is_none());
            if missing {
                let title_line = doc.heads.get(found.title).map_or(1, |head| head.line);
                out.push(Finding {
                    severity,
                    ..SLOT_MISSING.finding(
                        line_u32(title_line),
                        "slot",
                        format!("The record has no `{}` slot.", slot.heading),
                    )
                });
            }
            let state = if missing {
                State::Missing
            } else {
                State::Absent
            };
            states.push(SlotState {
                slot,
                state,
                line: 0,
            });
            continue;
        };
        if index != CONSEQUENCES && index != TITLE {
            by_line.push((heading.line, index));
        }
        // Decision Outcome's own body stops at its `### Consequences`.
        let level = if index == OUTCOME { 3 } else { heading.level };
        let body = doc.counted(heading.line + 1, doc.body_end(at_head, level));
        let state = state_of(index, &body, required(slot.need));
        if state == State::Empty {
            out.push(Finding {
                severity,
                ..SLOT_EMPTY.finding(
                    line_u32(heading.line),
                    "slot",
                    format!("The `{}` slot holds no content.", slot.heading),
                )
            });
        }
        if state == State::Filled {
            let mut push = |rule: &Rule, at_line: usize, message: String| {
                out.push(rule.finding(line_u32(at_line), "slot", message));
            };
            bounds(slot, heading, &body, &options, &doc, &mut push);
        }
        let line = line_u32(heading.line);
        states.push(SlotState { slot, state, line });
    }
    order_findings(by_line, &mut out);
    out.sort_by_key(|f| f.line);

    let extras = doc
        .heads
        .iter()
        .enumerate()
        .filter(|(at, head)| head.level == 2 && !found.at.contains(&Some(*at)))
        .map(|(_, head)| (head.text.clone(), line_u32(head.line)))
        .collect();
    Some(Report {
        severity,
        slots: states,
        extras,
        findings: out,
    })
}

/// The `slot-long` and `slot-short` findings of one filled slot.
fn bounds(
    slot: &Slot,
    heading: &Heading,
    body: &[(usize, &str)],
    options: &[Node<'_>],
    doc: &Doc<'_>,
    push: &mut dyn FnMut(&Rule, usize, String),
) {
    let name = slot.heading;
    let line = heading.line;
    let over = |count: usize, bound: usize, what: &str| {
        format!("`{name}`: {what} is {count}; the bound is {bound}.")
    };
    match slot.bound {
        Bound::None => {}
        Bound::Title(max) => {
            let count = heading.text.chars().count();
            if count > max {
                push(
                    &SLOT_LONG,
                    line,
                    over(count, max, "the title in characters"),
                );
            }
        }
        Bound::Lines(max) => {
            if body.len() > max {
                push(&SLOT_LONG, line, over(body.len(), max, "the body in lines"));
            }
        }
        Bound::Drivers => drivers(name, line, body, push),
        Bound::Options(max) => {
            for option in options {
                let span = option.data().sourcepos;
                let size = doc.counted(span.start.line, span.end.line).len();
                if size > max {
                    push(
                        &SLOT_LONG,
                        span.start.line,
                        format!("An option runs {size} lines; at most {max}."),
                    );
                }
            }
        }
        Bound::MaxRows(max) => {
            let rows = data_rows(body);
            if rows > max {
                push(&SLOT_LONG, line, over(rows, max, "the table in rows"));
            }
        }
        Bound::MinRows(min) => {
            let rows = data_rows(body);
            if rows < min {
                push(
                    &SLOT_SHORT,
                    line,
                    format!("`{name}` holds {rows} rows; at least {min}."),
                );
            }
        }
        Bound::Contracts(max) => contracts(max, body, doc, push),
        Bound::Markers(max) => {
            let count: usize = body
                .iter()
                .map(|(_, t)| t.matches("[NEEDS CLARIFICATION").count())
                .sum();
            if count > max {
                push(&SLOT_LONG, line, over(count, max, "the number of markers"));
            }
        }
    }
}

/// 3 to 7 bullets of at most 2 lines each.
fn drivers(
    name: &str,
    line: usize,
    body: &[(usize, &str)],
    push: &mut dyn FnMut(&Rule, usize, String),
) {
    let mut bullets: Vec<(usize, usize)> = Vec::new();
    for (no, text) in body {
        match bullets.last_mut() {
            Some(last) if !is_bullet(text) => last.1 += 1,
            _ if is_bullet(text) => bullets.push((*no, 1)),
            _ => {}
        }
    }
    match bullets.len() {
        0..=2 => push(
            &SLOT_SHORT,
            line,
            format!("`{name}` holds {} bullets; at least 3.", bullets.len()),
        ),
        8.. => push(
            &SLOT_LONG,
            line,
            format!("`{name}` holds {} bullets; at most 7.", bullets.len()),
        ),
        _ => {}
    }
    for (no, size) in bullets.iter().filter(|(_, size)| *size > 2) {
        push(
            &SLOT_LONG,
            *no,
            format!("A driver runs {size} lines; at most 2."),
        );
    }
}

/// Each `**C-<n> …**` contract, up to the next contract or heading, holds at most `max` lines.
fn contracts(
    max: usize,
    body: &[(usize, &str)],
    doc: &Doc<'_>,
    push: &mut dyn FnMut(&Rule, usize, String),
) {
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut open = false;
    for (no, text) in body {
        if is_contract_start(text) {
            groups.push((*no, 1));
            open = true;
        } else if doc.heads.iter().any(|head| head.line == *no) {
            open = false;
        } else if open && let Some(last) = groups.last_mut() {
            last.1 += 1;
        }
    }
    for (no, size) in groups.iter().filter(|(_, size)| *size > max) {
        push(
            &SLOT_LONG,
            *no,
            format!("A contract runs {size} lines; at most {max}."),
        );
    }
}

/// The slot findings of an ADR (nothing for any other record).
pub(in crate::console::render) fn findings(root: Node<'_>, source: &str) -> Vec<Finding> {
    analyze(root, source).map_or_else(Vec::new, |report| report.findings)
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use comrak::{Arena, parse_document};

    use super::*;
    use crate::console::render::directive::options;

    fn report(source: &str, from: Option<&str>) -> Report {
        let arena = Arena::new();
        let root = parse_document(&arena, source, &options());
        analyze_from(root, source, from.map(|d| d.parse().expect("a date")))
            .expect("the source is an ADR")
    }

    fn rules(report: &Report) -> Vec<(&str, Severity)> {
        report
            .findings
            .iter()
            .filter_map(|f| Some((f.rule.as_deref()?, f.severity)))
            .collect()
    }

    const NO_VALIDATION: &str = include_str!("../../../../tests/fixtures/t10/adr/slots.md");

    fn proposed(date: &str) -> String {
        NO_VALIDATION
            .replace("@STATUS@", "Proposed")
            .replace("@DATE@", date)
    }

    #[test]
    fn the_severity_follows_status_and_date() {
        let from = Some("2026-12-06".parse().expect("a date"));
        let sev = |status, date, from| slot_severity(Some(status), Some(date), from);
        assert_eq!(sev("Proposed", "2026-12-06", from), Severity::Error);
        assert_eq!(sev("proposed (note)", "2027-01-01", from), Severity::Error);
        assert_eq!(sev("Proposed", "2026-12-05", from), Severity::Warning);
        assert_eq!(sev("Accepted", "2026-12-06", from), Severity::Warning);
        assert_eq!(sev("Proposed", "soon", from), Severity::Warning);
        assert_eq!(sev("Proposed", "2026-12-06", None), Severity::Warning);
        assert_eq!(slot_severity(None, None, from), Severity::Warning);
    }

    #[test]
    fn the_template_date_is_the_first_comment_line_and_must_be_a_date() {
        let date = |text| errors_from(text).map(|d| d.to_string());
        assert_eq!(
            date("# ADR: x\n\n<!--\nslot-errors-from: 2026-12-07\nmore\n-->"),
            Some("2026-12-07".to_owned())
        );
        assert_eq!(
            date("<!-- slot-errors-from: 2026-12-07 -->"),
            Some("2026-12-07".to_owned())
        );
        assert_eq!(
            date("<!--\nslot-errors-from: [YYYY-MM-DD, the date it merges]\n-->"),
            None
        );
        assert_eq!(date("<!--\nslot-errors-from: 2026-13-45\n-->"), None);
        assert_eq!(
            date("<!--\nOwner: x\nslot-errors-from: 2026-12-07\n-->"),
            None
        );
        assert_eq!(date("# ADR: x\n"), None);
        assert_eq!(
            *ERRORS_FROM,
            errors_from(embedded::get(embedded::ADR_TEMPLATE).unwrap_or_default())
        );
    }

    #[test]
    fn a_missing_slot_is_an_error_from_the_date_and_a_warning_before_it() {
        let on = report(&proposed("2026-12-06"), Some("2026-12-06"));
        assert_eq!(rules(&on), [("slot-missing", Severity::Error)]);
        let before = report(&proposed("2026-12-05"), Some("2026-12-06"));
        assert_eq!(rules(&before), [("slot-missing", Severity::Warning)]);
        let none = report(&proposed("2026-12-06"), None);
        assert_eq!(rules(&none), [("slot-missing", Severity::Warning)]);
        let state = |r: &Report, slug| {
            r.slots
                .iter()
                .find(|s| s.slot.slug == slug)
                .map(|s| s.state)
        };
        assert_eq!(state(&on, "validation"), Some(State::Missing));
        assert_eq!(state(&on, "links"), Some(State::Absent));
        assert_eq!(state(&on, "context"), Some(State::Filled));
        assert_eq!(on.extras, []);
        assert_eq!(on.severity, Severity::Error);
        assert_eq!(before.severity, Severity::Warning);
        let line = |slug| {
            on.slots
                .iter()
                .find(|s| s.slot.slug == slug)
                .map(|s| s.line)
        };
        assert_eq!(line("context"), Some(9));
        assert_eq!(line("validation"), Some(0));
        assert!(
            SLOTS
                .iter()
                .all(|slot| slot.instruction.ends_with(['.', '"']))
        );
    }

    #[test]
    fn placeholders_n_a_and_blank_bodies_are_empty() {
        let source = "# ADR: x\n\n## Metadata\n\n**Status:** Proposed\n**Date:** 2026-12-06\n**Tier:** low\n\n## Context\n\n[Context]\n\n## Decision Drivers\n\n- [Driver]\n- [Driver]\n- [Driver]\n\n## Industry Context & Research\n\nN/A\n\n## Validation\n\nN/A\n\n## Open questions\n\n## Extra thing\n\ntext\n";
        let found = report(source, Some("2026-12-06"));
        let empty: Vec<_> = found
            .findings
            .iter()
            .filter(|f| f.rule.as_deref() == Some("slot-empty"))
            .map(|f| f.line)
            .collect();
        assert_eq!(empty, [9, 13, 23, 27]);
        let na = found
            .slots
            .iter()
            .find(|s| s.slot.slug == "industry-context-research");
        assert_eq!(na.map(|s| s.state), Some(State::NotApplicable));
        assert_eq!(found.extras, [("Extra thing".to_owned(), 29)]);
        // Tier low: no requirements table is demanded.
        assert!(
            !found
                .findings
                .iter()
                .any(|f| f.message.contains("Non-Functional"))
        );
    }

    #[test]
    fn a_slot_out_of_order_and_an_overlong_body_warn() {
        let mut source = String::from("# ADR: x\n\n## Metadata\n\n**Status:** Accepted\n");
        for n in 0..16 {
            writeln!(source, "**Field{n}:** v").expect("a String takes writes");
        }
        source.push_str("\n## Validation\n\n- [ ] a test\n\n## Context\n\nwhy\n");
        let found = report(&source, None);
        let kinds: Vec<_> = found
            .findings
            .iter()
            .filter_map(|f| f.rule.as_deref())
            .collect();
        assert!(kinds.contains(&"slot-long"), "{kinds:?}");
        assert!(kinds.contains(&"slot-order"), "{kinds:?}");
    }

    #[test]
    fn other_records_have_no_slots() {
        let source = "# Plan: x\n\n## Context\n";
        let arena = Arena::new();
        let root = parse_document(&arena, source, &options());
        assert!(analyze_from(root, source, None).is_none());
    }
}
