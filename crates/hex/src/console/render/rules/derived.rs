//! `derived-unparsed` (C-3441): a derived part's trigger shape is in the
//! record and the part does not parse. The parsers are `render/derive/`'s.

use comrak::nodes::Node;

use super::super::derive;
use super::{Level, Rule};
use crate::console::model::{Finding, FindingClass};

const UNPARSED: Rule = Rule::new("derived-unparsed", FindingClass::Misplaced, Level::Warning);

/// One warning per part of `source` that did not parse.
pub(in crate::console::render) fn findings(root: Node<'_>, source: &str) -> Vec<Finding> {
    derive::parse_shared_in(root, source)
        .unparsed
        .iter()
        .map(|unparsed| {
            UNPARSED.finding(
                unparsed.line,
                "derived",
                format!("Not parsed as {}: {}", unparsed.part, unparsed.reason),
            )
        })
        .collect()
}
