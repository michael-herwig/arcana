//! The decisions overview: one row per question a record holds, from
//! the six sources in order. The queue folds (Picked, Sending, Stale,
//! Expired) belong to the client; the source alone gives Needs you, Answered,
//! Agent default and Decided.

use crate::console::render::ids::slug;
use crate::console::render::{Chosen, OptionRef, resolve_chosen};

use super::scan::{Src, cells, is_rule};
use super::{Clarify, Outcome};

/// How a row stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    NeedsYou,
    Answered,
    AgentDefault,
    Decided,
}

impl State {
    /// The word and its mark: colour is never the only cue.
    pub(crate) const fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::NeedsYou => ("\u{25c6}", "Needs you"),
            Self::Answered => ("\u{2713}", "Answered"),
            Self::AgentDefault => ("\u{25cb}", "Agent default"),
            Self::Decided => ("\u{2713}", "Decided"),
        }
    }

    /// Rows in these states always show.
    pub(crate) const fn is_open(self) -> bool {
        matches!(self, Self::NeedsYou)
    }
}

/// One question of the record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) question: String,
    pub(crate) state: State,
    pub(crate) answer: String,
    /// The element id the question links to.
    pub(crate) target: Option<String>,
}

/// An id the page adds to a source row or item, so a row can link to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceId {
    /// The block key of the heading above the table or list.
    pub(crate) heading: String,
    /// `tr` or `li`.
    pub(crate) tag: &'static str,
    /// Counted among the body rows or the items of the section, from 0.
    pub(crate) nth: usize,
    pub(crate) id: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Overview {
    pub(crate) rows: Vec<Row>,
    /// Clarification markers still in the text.
    pub(crate) markers: usize,
    pub(crate) ids: Vec<SourceId>,
    /// Row 1 is the title and Status word, not a `choice`.
    pub(crate) titled: bool,
}

/// An authored `choice` with the options it lists.
struct Choice {
    id: String,
    label: String,
    line: usize,
    /// `(value, label, recommended)`.
    options: Vec<(String, String, bool)>,
}

fn attr(line: &str, name: &str) -> Option<String> {
    let rest = line.split_once(&format!("{name}="))?.1;
    let value: String = rest
        .trim_start_matches('"')
        .chars()
        .take_while(|c| !matches!(c, ' ' | '}' | '"'))
        .collect();
    (!value.is_empty()).then_some(value)
}

fn choices(src: &Src<'_>) -> Vec<Choice> {
    let mut found: Vec<Choice> = Vec::new();
    let mut open = false;
    for (index, raw) in src.prose(0..src.len()) {
        let line = raw.trim();
        if line.starts_with("::::choice") {
            open = true;
            let id = line.split_once("{#").map(|(_, rest)| {
                rest.chars()
                    .take_while(|c| !matches!(c, ' ' | '}'))
                    .collect()
            });
            let label = line
                .split_once('[')
                .and_then(|(_, rest)| rest.split_once(']'))
                .map(|(label, _)| label.to_owned());
            if let Some(id) = id {
                found.push(Choice {
                    id,
                    label: label.unwrap_or_default(),
                    line: index,
                    options: Vec::new(),
                });
            } else {
                open = false;
            }
        } else if open && line.starts_with(":::option[") {
            let label = line
                .strip_prefix(":::option[")
                .and_then(|rest| rest.split_once(']'))
                .map_or_else(String::new, |(label, _)| label.to_owned());
            if let Some(last) = found.last_mut() {
                last.options.push((
                    attr(line, "value").unwrap_or_default(),
                    label,
                    attr(line, "recommended").as_deref() == Some("true"),
                ));
            }
        } else if line == "::::" {
            open = false;
        }
    }
    found
}

fn choice_row(choice: &Choice, outcome: Option<&Outcome>) -> Row {
    let refs: Vec<OptionRef> = choice
        .options
        .iter()
        .enumerate()
        .map(|(at, (value, label, _))| OptionRef {
            value: value.clone(),
            id: String::new(),
            label: label.clone(),
            number: u32::try_from(at + 1).ok(),
        })
        .collect();
    let answered: Vec<usize> = outcome
        .filter(|o| o.word == "Chosen")
        .map_or_default(|o| resolve_chosen(&o.value, &refs))
        .into_iter()
        .filter_map(|found| match found {
            Chosen::Option(at) => Some(at),
            Chosen::Unresolved(_) => None,
        })
        .collect();
    let labels = |positions: &[usize]| {
        positions
            .iter()
            .filter_map(|at| choice.options.get(*at).map(|(_, label, _)| label.as_str()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (state, answer) = if answered.is_empty() {
        let recommended = choice
            .options
            .iter()
            .find(|(_, _, recommended)| *recommended)
            .map_or_default(|(_, label, _)| format!("rec. {label}"));
        (State::NeedsYou, recommended)
    } else {
        (State::Answered, labels(&answered))
    };
    Row {
        question: choice.label.clone(),
        state,
        answer,
        target: Some(format!("x-{}", choice.id)),
    }
}

/// One row per clarification marker.
fn markers(found: &[Clarify]) -> Vec<Row> {
    found
        .iter()
        .map(|marker| Row {
            question: format!("Clarify: {}", marker.question),
            state: State::NeedsYou,
            answer: if marker.recommended.is_empty() {
                String::new()
            } else {
                format!("rec. {}", marker.recommended)
            },
            target: Some(format!("clarify-{}", marker.n)),
        })
        .collect()
}

/// The `decision` fences: ```` ```hex-decision {#id ref=q-1} ````.
fn decisions(src: &Src<'_>) -> Vec<Row> {
    (0..src.len())
        .filter_map(|index| {
            let line = src.line(index).trim_start();
            let attrs = line.strip_prefix("```hex-decision")?;
            let id = attrs.split_once('#').map(|(_, rest)| {
                rest.chars()
                    .take_while(|c| !matches!(c, ' ' | '}'))
                    .collect()
            });
            Some(Row {
                question: format!("Decision {}", attr(attrs, "ref").unwrap_or_default())
                    .trim()
                    .to_owned(),
                state: State::NeedsYou,
                answer: String::new(),
                target: id.map(|id: String| format!("x-{id}")),
            })
        })
        .collect()
}

/// A table cell without emphasis marks and code ticks.
fn plain(cell: &str) -> String {
    cell.replace("**", "").replace('`', "").trim().to_owned()
}

/// The first heading at level 2 or 3 whose text starts with `prefix`.
fn heading_starting(src: &Src<'_>, prefix: &str) -> Option<usize> {
    (0..src.len()).find(|&at| {
        src.heading(at).is_some_and(|(level, text)| {
            (2..=3).contains(&level) && text.to_ascii_lowercase().starts_with(prefix)
        })
    })
}

/// Rows of `## Sub-choices` and items of `## Decisions for the owner`.
fn defaults(src: &Src<'_>, ids: &mut Vec<SourceId>) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(at) = heading_starting(src, "sub-choices") {
        let key = src.heading(at).map_or_default(|(_, text)| slug(text));
        let mut taken: Vec<String> = Vec::new();
        let mut nth = 0;
        let mut header_seen = false;
        for (_, line) in src.prose(src.body(at)) {
            let Some(row) = cells(line) else {
                continue;
            };
            if is_rule(&row) {
                continue;
            }
            if !header_seen {
                header_seen = true;
                continue;
            }
            let axis = plain(row.first().map_or("", String::as_str));
            let mut id = format!("sub-{}", slug(&axis));
            let mut again = 1;
            while taken.contains(&id) {
                again += 1;
                id = format!("sub-{}-{again}", slug(&axis));
            }
            taken.push(id.clone());
            rows.push(Row {
                question: axis,
                state: State::AgentDefault,
                answer: plain(row.get(1).map_or("", String::as_str)),
                target: Some(id.clone()),
            });
            ids.push(SourceId {
                heading: key.clone(),
                tag: "tr",
                nth,
                id,
            });
            nth += 1;
        }
    }
    let owner = (0..src.len()).find(|&at| {
        src.heading(at)
            .is_some_and(|(_, text)| text.eq_ignore_ascii_case("decisions for the owner"))
    });
    if let Some(at) = owner {
        let key = src.heading(at).map_or_default(|(_, text)| slug(text));
        let items = src.prose(src.body(at)).filter_map(|(_, line)| {
            let line = line.trim();
            line.strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))
                .or_else(|| {
                    let digits = line.chars().take_while(char::is_ascii_digit).count();
                    line.get(digits..)
                        .filter(|_| digits > 0)
                        .and_then(|rest| rest.strip_prefix(". "))
                })
        });
        for (nth, item) in items.enumerate() {
            let (question, answer) = item.split_once(':').unwrap_or((item, "see text"));
            let id = format!("owner-{}", nth + 1);
            rows.push(Row {
                question: plain(question),
                state: State::AgentDefault,
                answer: plain(answer),
                target: Some(id.clone()),
            });
            ids.push(SourceId {
                heading: key.clone(),
                tag: "li",
                nth,
                id,
            });
        }
    }
    rows
}

/// Row 1 without a choice: the first Status word decides.
fn status_row(title: &str, status: &str, outcome: Option<&Outcome>) -> Row {
    let word = status.to_ascii_lowercase();
    let (state, answer) = match word.as_str() {
        "proposed" | "draft" => (State::NeedsYou, String::new()),
        "rejected" | "deprecated" | "superseded" => (State::Decided, status.to_owned()),
        _ => (State::Decided, outcome.map_or_default(|o| o.value.clone())),
    };
    Row {
        question: title.to_owned(),
        state,
        answer,
        target: Some("decision-outcome".to_owned()),
    }
}

pub(super) fn parse(
    src: &Src<'_>,
    title: &str,
    status: &str,
    outcome: Option<&Outcome>,
    clarify: &[Clarify],
) -> Overview {
    let all = choices(src);
    let options_range = src
        .find(2, &["considered options", "options considered"])
        .map(|at| src.body(at));
    let first = all
        .iter()
        .position(|c| options_range.as_ref().is_some_and(|r| r.contains(&c.line)));
    let mut rows = Vec::new();
    match first {
        Some(at) => rows.extend(all.get(at).map(|c| choice_row(c, outcome))),
        None => rows.push(status_row(title, status, outcome)),
    }
    rows.extend(
        all.iter()
            .enumerate()
            .filter(|(at, _)| Some(*at) != first)
            .map(|(_, choice)| choice_row(choice, outcome)),
    );
    rows.extend(decisions(src));
    let open_markers = clarify.len();
    rows.extend(markers(clarify));
    let mut ids = Vec::new();
    rows.extend(defaults(src, &mut ids));
    Overview {
        rows,
        markers: open_markers,
        ids,
        titled: first.is_none(),
    }
}
