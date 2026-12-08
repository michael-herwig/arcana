//! Contract and scenario cards.

use super::Unparsed;
use super::scan::{Src, cells, contract_ids, is_rule};

/// A paragraph opening `**C-<n> <Name>.**` or a list item `- **C-<n>** …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Contract {
    /// `C-3440`.
    pub(crate) id: String,
    pub(crate) name: String,
    /// The nearest `###` group above it.
    pub(crate) group: String,
    /// The 1-based line.
    pub(crate) line: u32,
}

/// A row of a table whose first header is `ID` and whose ids read `S-<n>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scenario {
    /// `S-3419`.
    pub(crate) id: String,
    pub(crate) given: String,
    pub(crate) when: String,
    pub(crate) then: String,
    pub(crate) contracts: Vec<String>,
    pub(crate) test: String,
    pub(crate) line: u32,
}

/// The id of a contract opener on `line`, with the text after its digits.
fn opener(line: &str) -> Option<(String, &str)> {
    let rest = line.strip_prefix("- ").map_or(line, str::trim);
    let after = rest.strip_prefix("**C-")?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    let tail = after.get(digits.len()..)?;
    (!digits.is_empty()).then(|| (format!("C-{digits}"), tail))
}

pub(super) fn parse_contracts(src: &Src<'_>, out: &mut Vec<Unparsed>) -> Vec<Contract> {
    let (mut group, mut section) = (String::new(), String::new());
    let mut found: Vec<Contract> = Vec::new();
    for index in 0..src.len() {
        if src.is_code(index) {
            continue;
        }
        if let Some((level, text)) = src.heading(index) {
            if level == 2 {
                text.clone_into(&mut section);
                group.clear();
            } else if level == 3 {
                text.clone_into(&mut group);
            }
            continue;
        }
        let Some((id, tail)) = opener(src.line(index).trim()) else {
            continue;
        };
        let Some((name, _)) = tail.split_once("**") else {
            out.push(Unparsed {
                line: Src::number(index),
                part: "contract",
                reason: format!("{id} has no closing ** on its line"),
                heading: section.clone(),
            });
            continue;
        };
        if found.iter().all(|contract| contract.id != id) {
            found.push(Contract {
                id,
                name: name.trim().trim_end_matches(['.', ':']).trim().to_owned(),
                group: group.clone(),
                line: Src::number(index),
            });
        }
    }
    found
}

/// A table cell without emphasis marks and code ticks.
fn plain(cell: &str) -> String {
    cell.replace("**", "").replace('`', "").trim().to_owned()
}

pub(super) fn parse_scenarios(src: &Src<'_>) -> Vec<Scenario> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < src.len() {
        let header = (!src.is_code(index))
            .then(|| cells(src.line(index)))
            .flatten()
            .filter(|row| {
                row.first()
                    .is_some_and(|first| plain(first).eq_ignore_ascii_case("id"))
            })
            .filter(|_| cells(src.line(index + 1)).is_some_and(|next| is_rule(&next)));
        let Some(header) = header else {
            index += 1;
            continue;
        };
        let column = |names: &[&str]| {
            header.iter().position(|cell| {
                names
                    .iter()
                    .any(|name| plain(cell).eq_ignore_ascii_case(name))
            })
        };
        let (given, when, then) = (column(&["given"]), column(&["when"]), column(&["then"]));
        let (covers, test) = (column(&["contracts", "covers"]), column(&["test"]));
        index += 2;
        while let Some(row) = cells(src.line(index)).filter(|_| !src.is_code(index)) {
            let cell = |at: Option<usize>| {
                at.and_then(|at| row.get(at))
                    .map_or_default(|text| plain(text))
            };
            let id = plain(row.first().map_or("", String::as_str));
            let digits = id.strip_prefix("S-").unwrap_or_default();
            if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
                found.push(Scenario {
                    id,
                    given: cell(given),
                    when: cell(when),
                    then: cell(then),
                    contracts: contract_ids(&cell(covers)),
                    test: cell(test),
                    line: Src::number(index),
                });
            }
            index += 1;
        }
    }
    found
}
