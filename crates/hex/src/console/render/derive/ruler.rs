//! The slot ruler and the "Not filled" placeholders, read from the
//! slot table's report.

use comrak::nodes::Node;

use crate::console::render::ids::slug;
use crate::console::render::rules::slots::{State, analyze};

use super::scan::Src;

/// One template slot as the ruler shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) slug: &'static str,
    pub(crate) name: String,
    pub(in crate::console::render) state: State,
    /// The block key of the record's own heading, when the slot has one.
    pub(crate) anchor: Option<String>,
    /// Where a missing slot's placeholder goes: before the block of the next
    /// slot that exists.
    pub(crate) before: Option<String>,
    pub(crate) instruction: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ruler {
    /// `slot-missing` and `slot-empty` are errors in this record: placeholders show.
    pub(crate) error: bool,
    pub(crate) entries: Vec<Entry>,
    /// `(heading text, block key)` of each `##` heading no slot names.
    pub(crate) extras: Vec<(String, String)>,
}

pub(super) fn parse(src: &Src<'_>, root: Node<'_>, source: &str) -> Option<Ruler> {
    let report = analyze(root, source)?;
    let anchor_of = |line: u32| -> Option<String> {
        let at = usize::try_from(line).ok()?.checked_sub(1)?;
        src.heading(at).map(|(_, text)| slug(text))
    };
    let anchors: Vec<Option<String>> = report
        .slots
        .iter()
        .map(|slot| (slot.line > 0).then(|| anchor_of(slot.line)).flatten())
        .collect();
    let entries = report
        .slots
        .iter()
        .enumerate()
        .map(|(at, slot)| Entry {
            slug: slot.slot.slug,
            name: if slot.slot.slug == "title" {
                "Title".to_owned()
            } else {
                slot.slot.heading.trim_start_matches('#').trim().to_owned()
            },
            state: slot.state,
            anchor: anchors.get(at).cloned().flatten(),
            before: anchors.iter().skip(at + 1).flatten().next().cloned(),
            instruction: slot.slot.instruction,
        })
        .collect();
    let extras = report
        .extras
        .iter()
        .map(|(text, line)| (text.clone(), anchor_of(*line).unwrap_or_default()))
        .collect();
    Some(Ruler {
        error: report.severity == crate::console::model::Severity::Error,
        entries,
        extras,
    })
}
