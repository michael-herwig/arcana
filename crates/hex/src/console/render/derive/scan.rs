//! A line scanner shared by the derived parts: headings and sections outside
//! code fences, `**Key:** value` fields, table rows and a small inline formatter.

use std::ops::Range;

use super::super::walk::esc;

/// The lines of a record, each marked when it sits in a code fence.
pub(super) struct Src<'a> {
    lines: Vec<&'a str>,
    code: Vec<bool>,
}

impl<'a> Src<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        let mut fenced = false;
        let (mut lines, mut code) = (Vec::new(), Vec::new());
        for line in source.lines() {
            let trimmed = line.trim_start();
            let fence = trimmed.starts_with("```") || trimmed.starts_with("~~~");
            code.push(fenced || fence);
            lines.push(line);
            if fence {
                fenced = !fenced;
            }
        }
        Self { lines, code }
    }

    pub(super) fn len(&self) -> usize {
        self.lines.len()
    }

    /// Line `at` (0-based), empty past the end.
    pub(super) fn line(&self, at: usize) -> &'a str {
        self.lines.get(at).copied().unwrap_or_default()
    }

    /// True when line `at` is a code fence or inside one.
    pub(super) fn is_code(&self, at: usize) -> bool {
        self.code.get(at).copied().unwrap_or(true)
    }

    /// The 1-based line number of index `at`.
    pub(super) fn number(at: usize) -> u32 {
        u32::try_from(at + 1).unwrap_or(u32::MAX)
    }

    /// The level and text of the heading on line `at`.
    pub(super) fn heading(&self, at: usize) -> Option<(usize, &'a str)> {
        if self.is_code(at) {
            return None;
        }
        let line = self.line(at);
        let level = line.chars().take_while(|c| *c == '#').count();
        let rest = line.get(level..)?;
        ((1..=6).contains(&level) && rest.starts_with(' ')).then(|| (level, rest.trim()))
    }

    /// The first heading of `level` whose text, without a leading number such
    /// as `7. `, equals one of `names` in any case.
    pub(super) fn find(&self, level: usize, names: &[&str]) -> Option<usize> {
        (0..self.len()).find(|&at| {
            self.heading(at).is_some_and(|(found, text)| {
                found == level && {
                    let plain = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
                    let plain = plain.trim().to_ascii_lowercase();
                    names.iter().any(|name| plain == *name)
                }
            })
        })
    }

    /// The lines under the heading at `at`, up to the next heading of its level or higher.
    pub(super) fn body(&self, at: usize) -> Range<usize> {
        let level = self.heading(at).map_or(6, |(level, _)| level);
        let end = (at + 1..self.len())
            .find(|&next| self.heading(next).is_some_and(|(found, _)| found <= level))
            .unwrap_or(self.len());
        at + 1..end
    }

    /// The non-code lines of `range`, with their indexes.
    pub(super) fn prose(&self, range: Range<usize>) -> impl Iterator<Item = (usize, &'a str)> + '_ {
        range
            .filter(|&at| !self.is_code(at))
            .map(|at| (at, self.line(at)))
    }
}

/// The cells of a table row, trimmed, or `None` for a line that is no row.
pub(super) fn cells(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    Some(inner.split('|').map(|c| c.trim().to_owned()).collect())
}

/// True for the `|---|:--:|` line under a table header.
pub(super) fn is_rule(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells
            .iter()
            .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

/// The `**Key:** value` fields of lines `range`, a value running on over the
/// plain lines after it.
pub(super) fn fields(src: &Src<'_>, range: Range<usize>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut open = false;
    for (_, line) in src.prose(range) {
        let field = line
            .strip_prefix("**")
            .and_then(|rest| rest.split_once(":**"))
            .or_else(|| {
                line.strip_prefix("**")
                    .and_then(|rest| rest.split_once("**:"))
            });
        if let Some((key, value)) = field {
            out.push((key.trim().to_owned(), value.trim().to_owned()));
            open = true;
        } else if open && !line.trim().is_empty() && !line.starts_with(['-', '#', '<', '|']) {
            if let Some((_, value)) = out.last_mut() {
                value.push(' ');
                value.push_str(line.trim());
            }
        } else {
            open = false;
        }
    }
    out
}

/// The first alphanumeric word of `value`.
pub(super) fn first_word(value: &str) -> &str {
    value
        .split(|c: char| !c.is_alphanumeric())
        .find(|word| !word.is_empty())
        .unwrap_or_default()
}

/// `text` with each `[label](target)` link cut down to its label.
fn link_labels(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(mid) = rest.find("](") {
        let (head, tail) = rest.split_at(mid);
        let after = tail.get(2..).unwrap_or_default();
        if let (Some(open), Some(close)) = (head.rfind('['), after.find(')')) {
            out.push_str(head.get(..open).unwrap_or_default());
            out.push_str(head.get(open + 1..).unwrap_or_default());
            rest = after.get(close + 1..).unwrap_or_default();
        } else {
            out.push_str(head);
            out.push_str("](");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// `text` as safe inline HTML: escaped, with backtick spans as `code`,
/// `**bold**` dropped to plain text and a Markdown link shown as its label.
pub(super) fn inline(text: &str) -> String {
    let plain = link_labels(&text.replace("**", ""));
    let mut out = String::new();
    for (index, part) in plain.split('`').enumerate() {
        if index % 2 == 1 {
            out.push_str("<code>");
            out.push_str(&esc(part));
            out.push_str("</code>");
        } else {
            out.push_str(&esc(part));
        }
    }
    out
}

/// The `C-<digits>` ids named in `text`, in order, each once.
pub(super) fn contract_ids(text: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for (at, _) in text.match_indices("C-") {
        let boundary = text
            .get(..at)
            .and_then(|head| head.chars().next_back())
            .is_none_or(|c| !c.is_alphanumeric());
        let digits: String = text
            .get(at + 2..)
            .unwrap_or_default()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        let id = format!("C-{digits}");
        if boundary && !digits.is_empty() && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}
