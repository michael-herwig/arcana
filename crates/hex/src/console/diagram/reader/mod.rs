//! The source reader (C-3588): one lenient module per family that turns the
//! preflighted text into an `Outline` and never lays anything out. A source
//! without a known header keeps every statement as unread.
//!
//! The text is untrusted: each collection keeps at most one entry past its
//! cap, enough for the checks to refuse the source, so hostile text cannot
//! grow the outline beyond that.

mod boxes;
mod class;
mod er;
mod flowchart;
mod sequence;
mod state;

use std::sync::LazyLock;

use regex::Regex;

use super::model::{Outline, Preflighted, Unread};
use super::types::{self, CAPS, Key};
use crate::py::re;

/// A label line break, as Mermaid and the text alternative read it.
static BREAK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)<br\s*/?>"));

/// One statement: a line's text between `;` separators, trimmed, never empty.
#[derive(Debug, Clone, Copy)]
struct Statement<'a> {
    /// The diagram line, from 1.
    line: u32,
    text: &'a str,
}

/// The outline of `preflighted`, with every statement it cannot read counted
/// as unread. It relies on preflight to bound the text (16 KiB, 300 lines),
/// so it walks every line without a limit of its own.
#[must_use]
pub fn read(preflighted: &Preflighted) -> Outline {
    let text = preflighted.text.as_str();
    let found = types::read_header(text);
    // Mermaid's state, class and ER lexers have no `;` separator: there a
    // `;` belongs to an id, ends a label or stops the parse, so splitting
    // would read statements Mermaid never draws. Its sequence lexer ends a
    // statement at every `;`, inside quotes and brackets too, so honouring
    // them there would hide a statement inside one.
    let split = match &found {
        Ok(header) if matches!(header.key, Key::State | Key::Class | Key::Er) => Split::Never,
        Ok(header) if header.key == Key::Sequence => Split::Always,
        _ => Split::Outside,
    };
    let mut statements = statements(text, split).into_iter();
    let Some(header) = statements.next() else {
        return Outline::default();
    };
    let key = match found {
        Ok(found) => found.key,
        Err(_) => return unread_all(std::iter::once(header).chain(statements)),
    };
    // Mermaid parses what follows the header word on its line; dropped, it
    // would reach Mermaid unchecked. A flowchart's is its direction, which
    // `read_header` vets.
    let rest = (key != Key::Flowchart).then(|| after_header(header));
    let statements = rest.flatten().into_iter().chain(statements);
    match key {
        Key::Flowchart => flowchart::read(statements),
        Key::Sequence => sequence::read(statements),
        Key::State => state::read(statements),
        Key::Class => class::read(statements),
        Key::Er => er::read(statements),
    }
}

/// The text of the header statement after its first word, as a statement
/// of the header's line; none when only a comment or nothing follows.
fn after_header(header: Statement<'_>) -> Option<Statement<'_>> {
    let len = header
        .text
        .find(|c: char| c.is_whitespace() || c == ';')
        .unwrap_or(header.text.len());
    let text = header.text.get(len..)?.trim();
    let comment = text.is_empty() || text.starts_with("%%");
    (!comment).then_some(Statement {
        line: header.line,
        text,
    })
}

/// The outline of a source without a known header: every statement unread.
fn unread_all<'a>(statements: impl Iterator<Item = Statement<'a>>) -> Outline {
    let mut outline = Outline::default();
    for statement in statements {
        unread(&mut outline, statement);
    }
    outline
}

/// Keeps `statement` as unread, within the bound.
fn unread(outline: &mut Outline, statement: Statement<'_>) {
    // Each unread statement counts as a node against the caps.
    if within(outline.unread.len(), CAPS.nodes) {
        outline.unread.push(Unread {
            line: statement.line,
            text: statement.text.to_owned(),
        });
    }
}

/// Whether a collection of `len` entries takes one more: it keeps one past
/// `cap` and no more.
fn within(len: usize, cap: u32) -> bool {
    u32::try_from(len).is_ok_and(|len| len <= cap)
}

/// The ordinal of the entry pushed after `len` others.
fn ordinal(len: usize) -> u32 {
    u32::try_from(len).map_or(u32::MAX, |len| len.saturating_add(1))
}

/// Where a family's lexer ends a statement at `;`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Split {
    /// Nowhere: a line is one statement.
    Never,
    /// Outside quotes and brackets.
    Outside,
    /// At every `;`.
    Always,
}

/// The statements of `text` in source order, without blank lines, `%%`
/// comments and the `accTitle` and `accDescr` text preflight lifts; each
/// line split at `;` as `split` says. Text after the `}` that closes an
/// `accDescr {` block is a statement, as Mermaid parses it.
fn statements(text: &str, split: Split) -> Vec<Statement<'_>> {
    let mut found = Vec::new();
    let mut in_descr = false;
    for (raw, line) in text.lines().zip(1u32..) {
        let mut trimmed = raw.trim();
        if in_descr {
            let Some((_, after)) = trimmed.split_once('}') else {
                continue;
            };
            in_descr = false;
            trimmed = after.trim_start();
        }
        if let Some(rest) = accessibility(trimmed) {
            let Some(block) = rest.strip_prefix('{') else {
                continue;
            };
            let Some((_, after)) = block.split_once('}') else {
                in_descr = true;
                continue;
            };
            trimmed = after.trim_start();
        }
        if trimmed.is_empty() || trimmed.starts_with("%%") {
            continue;
        }
        if split == Split::Never {
            found.push(Statement {
                line,
                text: trimmed,
            });
        } else {
            let pieces = pieces(trimmed, split == Split::Always);
            found.extend(pieces.map(|text| Statement { line, text }));
        }
    }
    found
}

/// The rest of `text` after `word`, matched without regard to case, and
/// white space, when `text` starts with that word.
fn keyword<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text
        .get(..word.len())
        .filter(|head| head.eq_ignore_ascii_case(word))
        .and_then(|_| text.get(word.len()..))?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

/// Whether `text` starts with a `#name;` entity code, which Mermaid encodes
/// before it lexes (`#\w+;`, ASCII word characters).
fn entity_code(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('#') else {
        return false;
    };
    let len = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    len > 0 && rest.get(len..).is_some_and(|after| after.starts_with(';'))
}

/// What follows `accTitle` or `accDescr` when the line is one.
fn accessibility(line: &str) -> Option<&str> {
    ["accTitle", "accDescr"].iter().find_map(|word| {
        let rest = line.strip_prefix(word)?.trim_start();
        rest.starts_with([':', '{']).then_some(rest)
    })
}

/// The pieces of `line` between the `;` that end no `#name;` entity code,
/// which Mermaid encodes before it parses, and stand outside quotes and
/// brackets unless `every`.
fn pieces(line: &str, every: bool) -> impl Iterator<Item = &str> {
    let mut pieces = Vec::new();
    let (mut start, mut depth, mut quoted) = (0, 0u32, false);
    // The word characters since a `#`, while nothing else came after it.
    let mut entity: Option<usize> = None;
    for (at, c) in line.char_indices() {
        let in_entity = entity.is_some_and(|len| len > 0);
        entity = match (c, entity) {
            ('#', _) => Some(0),
            (c, Some(len)) if c.is_ascii_alphanumeric() || c == '_' => Some(len + 1),
            _ => None,
        };
        match c {
            '"' => quoted = !quoted,
            '[' | '(' | '{' if !quoted => depth = depth.saturating_add(1),
            ']' | ')' | '}' if !quoted => depth = depth.saturating_sub(1),
            ';' if (every || (!quoted && depth == 0)) && !in_entity => {
                pieces.push(line.get(start..at).unwrap_or_default());
                start = at + 1;
            }
            _ => {}
        }
    }
    pieces.push(line.get(start..).unwrap_or_default());
    pieces
        .into_iter()
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
}

/// `text` without one pair of enclosing double quotes, trimmed.
fn unquote(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(text)
}

/// The lines of a label, split at `(?i)<br\s*/?>` and trimmed.
fn label_lines(label: &str) -> Vec<String> {
    BREAK
        .split(label)
        .map(|line| line.trim().to_owned())
        .collect()
}
