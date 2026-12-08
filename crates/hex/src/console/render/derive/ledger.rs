//! The consequences ledger: Gains, Costs and Risks columns.

use super::Unparsed;
use super::scan::{Src, first_word};

/// The consequences of a decision, by the MADR aliases.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Ledger {
    /// The `Consequences` heading text, for placing the part.
    pub(crate) heading: String,
    pub(crate) gains: Vec<String>,
    pub(crate) costs: Vec<String>,
    pub(crate) risks: Vec<String>,
    pub(crate) confirmation: Option<String>,
    pub(crate) reversibility: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Gains,
    Costs,
    Risks,
    Confirmation,
    Reversibility,
    /// A bold label that is no part of the ledger; its lines are dropped.
    Other,
}

fn group_of(label: &str) -> Group {
    match first_word(label).to_ascii_lowercase().as_str() {
        "positive" | "good" | "gains" | "benefits" | "pros" => Group::Gains,
        "negative" | "bad" | "costs" | "cons" | "drawbacks" => Group::Costs,
        "risks" | "risk" => Group::Risks,
        "confirmation" => Group::Confirmation,
        "reversibility" => Group::Reversibility,
        _ => Group::Other,
    }
}

/// The text after a list marker, if `line` opens an item.
fn bullet(line: &str) -> Option<&str> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some(rest.trim());
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = line.get(digits..).filter(|_| digits > 0)?;
    rest.strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))
        .map(str::trim)
}

/// A line opening with a bold label: the label and the text after it.
fn label(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("**")?;
    let (label, after) = rest.split_once("**")?;
    let tail = after.trim_start_matches([':', '.']).trim();
    let short = label.chars().count() <= 60;
    let whole = tail.is_empty() || label.ends_with([':', '.']) || after.starts_with([':', '.']);
    (short && whole).then_some((label, tail))
}

pub(super) fn parse(src: &Src<'_>, out: &mut Vec<Unparsed>) -> Option<Ledger> {
    let at = src
        .find(3, &["consequences"])
        .or_else(|| src.find(2, &["consequences"]))?;
    let heading = src.heading(at).map(|(_, text)| text.to_owned())?;
    let mut ledger = Ledger {
        heading,
        ..Ledger::default()
    };
    let mut group: Option<Group> = None;
    let mut item: Option<String> = None;
    let mut triggered = false;
    let flush = |ledger: &mut Ledger, group: Option<Group>, item: &mut Option<String>| {
        let Some(text) = item.take().filter(|text| !text.is_empty()) else {
            return;
        };
        match group {
            Some(Group::Gains) => ledger.gains.push(text),
            Some(Group::Costs) => ledger.costs.push(text),
            Some(Group::Risks) => ledger.risks.push(text),
            Some(Group::Confirmation) => ledger.confirmation = Some(text),
            Some(Group::Reversibility) => ledger.reversibility = Some(text),
            Some(Group::Other) | None => {}
        }
    };
    for (_, raw) in src.prose(src.body(at)) {
        let line = raw.trim();
        if line.is_empty() {
            flush(&mut ledger, group, &mut item);
        } else if let Some((name, tail)) = label(line) {
            flush(&mut ledger, group, &mut item);
            let next = group_of(name);
            triggered |= matches!(next, Group::Gains | Group::Costs | Group::Risks);
            group = Some(next);
            item = (!tail.is_empty()).then(|| tail.to_owned());
        } else if let Some(text) = bullet(line) {
            flush(&mut ledger, group, &mut item);
            item = Some(text.to_owned());
        } else if let Some(open) = item.as_mut() {
            open.push(' ');
            open.push_str(line);
        } else {
            item = Some(line.to_owned());
        }
    }
    flush(&mut ledger, group, &mut item);
    if !triggered {
        return None;
    }
    if ledger.gains.is_empty() && ledger.costs.is_empty() && ledger.risks.is_empty() {
        out.push(Unparsed {
            line: Src::number(at),
            part: "ledger",
            reason: "no item under Positive, Negative or Risks".to_owned(),
            heading: ledger.heading,
        });
        return None;
    }
    Some(ledger)
}
