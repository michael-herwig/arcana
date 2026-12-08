//! The timeline: amendment headings and Changelog rows, newest first.

use super::Unparsed;
use super::scan::{Src, cells, contract_ids, is_rule};

/// One timeline row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) date: String,
    pub(crate) title: String,
    pub(crate) author: String,
    /// An `## Amendment <date>: <title>` heading rather than a Changelog row.
    pub(crate) amendment: bool,
    /// The ids the amendment's section names.
    pub(crate) ids: Vec<String>,
    /// The 1-based line.
    pub(crate) line: u32,
}

/// The `YYYY-MM-DD` that opens `text`.
fn date_of(text: &str) -> Option<&str> {
    let date = text.trim_start().get(..10)?;
    let shaped = date.char_indices().all(|(at, c)| {
        if matches!(at, 4 | 7) {
            c == '-'
        } else {
            c.is_ascii_digit()
        }
    });
    shaped.then_some(date)
}

fn title_of(rest: &str) -> String {
    rest.trim_start_matches([':', '-', ' ', '\u{2014}'])
        .replace("**", "")
        .trim()
        .to_owned()
}

pub(super) fn parse(src: &Src<'_>, out: &mut Vec<Unparsed>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for index in 0..src.len() {
        let Some((2, text)) = src.heading(index) else {
            continue;
        };
        let Some(rest) = text
            .get(..10)
            .filter(|head| head.eq_ignore_ascii_case("amendment "))
            .and_then(|_| text.get(10..))
        else {
            continue;
        };
        let Some(date) = date_of(rest) else {
            out.push(Unparsed {
                line: Src::number(index),
                part: "timeline",
                reason: "the Amendment heading names no YYYY-MM-DD date".to_owned(),
                heading: text.to_owned(),
            });
            continue;
        };
        let body: Vec<&str> = src.prose(src.body(index)).map(|(_, line)| line).collect();
        rows.push(Row {
            date: date.to_owned(),
            title: title_of(rest.trim_start().get(10..).unwrap_or_default()),
            author: String::new(),
            amendment: true,
            ids: contract_ids(&body.join("\n")),
            line: Src::number(index),
        });
    }
    if let Some(at) = src.find(2, &["changelog"]) {
        let before = rows.len();
        let mut last_bullet = false;
        for (index, raw) in src.prose(src.body(at)) {
            let line = raw.trim();
            if let Some(row) = cells(line) {
                last_bullet = false;
                let date = row.first().map(|cell| cell.replace("**", ""));
                let Some(date) = date.as_deref().and_then(date_of).filter(|_| !is_rule(&row))
                else {
                    continue;
                };
                let change_from = if row.len() >= 3 { 2 } else { 1 };
                rows.push(Row {
                    date: date.to_owned(),
                    author: if row.len() >= 3 {
                        row.get(1).cloned().unwrap_or_default()
                    } else {
                        String::new()
                    },
                    title: row
                        .get(change_from..)
                        .map_or_else(String::new, |tail| title_of(&tail.join(" | "))),
                    amendment: false,
                    ids: Vec::new(),
                    line: Src::number(index),
                });
            } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                last_bullet = false;
                if let Some(date) = date_of(item) {
                    rows.push(Row {
                        date: date.to_owned(),
                        author: String::new(),
                        title: title_of(item.trim_start().get(10..).unwrap_or_default()),
                        amendment: false,
                        ids: Vec::new(),
                        line: Src::number(index),
                    });
                    last_bullet = true;
                }
            } else if last_bullet && !line.is_empty() {
                if let Some(row) = rows.last_mut() {
                    row.title.push(' ');
                    row.title.push_str(line);
                }
            } else if line.is_empty() {
                last_bullet = false;
            }
        }
        let has_text = src
            .prose(src.body(at))
            .any(|(_, line)| !line.trim().is_empty());
        if rows.len() == before && has_text {
            out.push(Unparsed {
                line: Src::number(at),
                part: "timeline",
                reason: "no dated table row or list item".to_owned(),
                heading: src.heading(at).map_or_default(|(_, text)| text.to_owned()),
            });
        }
    }
    rows.sort_by(|a, b| b.date.cmp(&a.date));
    rows
}
