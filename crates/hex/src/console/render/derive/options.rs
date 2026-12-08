//! The options of `## Considered Options` and the outcome that names them
//!: `### Option <n>` headings, an `Option` table or a `choice`.

use crate::console::render::{Chosen, OptionRef, chosen_option, resolve_chosen};

use super::Unparsed;
use super::scan::{Src, cells, fields, is_rule};

/// Which source shape the options came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    Choice,
    Headings,
    Table,
}

/// One option, numbered by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Opt {
    /// 1-based position; the anchor is `option-<position>`.
    pub(crate) position: usize,
    /// The token an outcome uses (`O3`, `a`, `2`, the `value` of a choice option).
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) summary: String,
}

/// The options of a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) form: Form,
    /// The `## Considered Options` heading text, for placing the cards.
    pub(crate) heading: String,
    /// The id of the `choice`, in the `choice` form.
    pub(crate) choice_id: Option<String>,
    pub(crate) items: Vec<Opt>,
}

/// The outcome line and what it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outcome {
    /// The `## Decision Outcome` heading text, for placing the card.
    pub(crate) heading: String,
    /// The 1-based line of the `**Chosen Option:**` line.
    pub(crate) line: u32,
    /// `Chosen` or `Recommended`.
    pub(crate) word: &'static str,
    /// The value as written.
    pub(crate) value: String,
    /// Positions of the options it names.
    pub(crate) picked: Vec<usize>,
    /// The tokens no option answers to.
    pub(crate) unresolved: Vec<String>,
    pub(crate) rationale: String,
    /// The Status word is Proposed or the line says Recommended.
    pub(crate) proposed: bool,
}

/// `text` without emphasis marks and code ticks.
fn plain(text: &str) -> String {
    text.replace("**", "").replace('`', "").trim().to_owned()
}

/// The value of attribute `name` in the directive opener `line`.
fn attribute(line: &str, name: &str) -> Option<String> {
    let rest = line.split_once(&format!("{name}="))?.1;
    let value: String = rest
        .trim_start_matches('"')
        .chars()
        .take_while(|c| !matches!(c, ' ' | '}' | '"'))
        .collect();
    (!value.is_empty()).then_some(value)
}

/// The first prose line after `at` that is no marker, heading or list item.
fn summary_after(src: &Src<'_>, at: usize, end: usize) -> String {
    src.prose(at + 1..end)
        .map(|(_, line)| line.trim())
        .find(|line| !line.is_empty())
        .filter(|line| !line.starts_with([':', '#', '|', '-']))
        .map_or_default(plain)
}

pub(super) fn parse_options(src: &Src<'_>, out: &mut Vec<Unparsed>) -> Option<Options> {
    let at = src.find(2, &["considered options", "options considered"])?;
    let heading = src.heading(at).map(|(_, text)| text.to_owned())?;
    let body = src.body(at);
    let end = body.end;
    let mut options = Options {
        form: Form::Choice,
        heading: heading.clone(),
        choice_id: None,
        items: Vec::new(),
    };
    for (index, line) in src.prose(body.clone()) {
        let line = line.trim();
        if line.starts_with("::::choice") {
            options.choice_id = line.split_once("{#").map(|(_, rest)| {
                rest.chars()
                    .take_while(|c| !matches!(c, ' ' | '}'))
                    .collect()
            });
        } else if let Some(rest) = line.strip_prefix(":::option[") {
            let label = rest.split_once(']').map_or(rest, |(label, _)| label);
            options.items.push(Opt {
                position: options.items.len() + 1,
                key: attribute(line, "value").unwrap_or_default(),
                label: plain(label),
                summary: summary_after(src, index, end),
            });
        }
    }
    if !options.items.is_empty() {
        return Some(options);
    }
    options.form = Form::Headings;
    for (index, _) in src.prose(body.clone()) {
        let Some((level, text)) = src.heading(index) else {
            continue;
        };
        let number: String = text
            .get(7..)
            .unwrap_or_default()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        let is_option = (3..=4).contains(&level)
            && text
                .get(..7)
                .is_some_and(|head| head.eq_ignore_ascii_case("option "))
            && !number.is_empty();
        if is_option {
            options.items.push(Opt {
                position: options.items.len() + 1,
                key: number,
                label: plain(text),
                summary: summary_after(src, index, end),
            });
        }
    }
    if !options.items.is_empty() {
        return Some(options);
    }
    options.form = Form::Table;
    let header = src.prose(body.clone()).find_map(|(index, line)| {
        let first = cells(line)?.into_iter().next()?;
        let next = cells(src.line(index + 1))?;
        (plain(&first).eq_ignore_ascii_case("option") && is_rule(&next)).then_some(index)
    })?;
    for index in header + 2..end {
        let Some(row) = cells(src.line(index)).filter(|_| !src.is_code(index)) else {
            break;
        };
        let label = plain(row.first().map_or("", String::as_str));
        let key: String = label
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_matches(|c: char| "()[].:,;".contains(c))
            .to_owned();
        if key.is_empty() {
            continue;
        }
        options.items.push(Opt {
            position: options.items.len() + 1,
            key,
            label,
            summary: plain(row.get(1).map_or("", String::as_str)),
        });
    }
    if options.items.is_empty() {
        out.push(Unparsed {
            line: Src::number(header),
            part: "options",
            reason: "the Option table has no rows".to_owned(),
            heading,
        });
        return None;
    }
    Some(options)
}

pub(super) fn parse_outcome(
    src: &Src<'_>,
    options: Option<&Options>,
    status: &str,
    out: &mut Vec<Unparsed>,
) -> Option<Outcome> {
    let at = src.find(2, &["decision outcome", "decision"])?;
    let heading = src.heading(at).map(|(_, text)| text.to_owned())?;
    let body = src.body(at);
    let lead_end = (body.start..body.end)
        .find(|&index| src.heading(index).is_some())
        .unwrap_or(body.end);
    let lines: Vec<(usize, &str)> = src.prose(body.start..lead_end).collect();
    let text = lines
        .iter()
        .map(|(_, line)| *line)
        .collect::<Vec<_>>()
        .join("\n");
    let value = chosen_option(&text)?;
    let (index, line) = lines.iter().find(|(_, line)| {
        let lower = line.trim().trim_start_matches('*').to_ascii_lowercase();
        lower.starts_with("chosen option") || lower.starts_with("recommended option")
    })?;
    let word = if line
        .trim()
        .trim_start_matches('*')
        .to_ascii_lowercase()
        .starts_with("chosen")
    {
        "Chosen"
    } else {
        "Recommended"
    };
    let (mut picked, mut unresolved) = (Vec::new(), Vec::new());
    if let Some(options) = options {
        let refs: Vec<OptionRef> = options
            .items
            .iter()
            .map(|opt| OptionRef {
                value: opt.key.clone(),
                id: format!("option-{}", opt.position),
                label: opt.label.clone(),
                number: opt.key.parse().ok(),
            })
            .collect();
        for found in resolve_chosen(&value, &refs) {
            match found {
                Chosen::Option(at) => picked.push(at + 1),
                Chosen::Unresolved(token) => unresolved.push(token),
            }
        }
        if picked.is_empty() && !unresolved.is_empty() {
            out.push(Unparsed {
                line: Src::number(*index),
                part: "outcome",
                reason: format!(
                    "`{value}` names none of the {} options",
                    options.items.len()
                ),
                heading: heading.clone(),
            });
        }
    }
    let rationale = fields(src, body.start..lead_end)
        .into_iter()
        .find(|(key, _)| key == "Rationale")
        .map_or_default(|(_, value)| value);
    Some(Outcome {
        heading,
        line: Src::number(*index),
        word,
        value,
        picked,
        unresolved,
        rationale,
        proposed: word == "Recommended" || status.eq_ignore_ascii_case("proposed"),
    })
}
