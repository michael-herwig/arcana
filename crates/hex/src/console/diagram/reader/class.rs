//! The class reader: `classDiagram`. A line reads as Mermaid's class lexer
//! reads it: no `;` separator, keywords in their exact case. A statement is
//! parsed whole before any of it enters the outline, a `class X { ... }`
//! block with all its lines, so one it cannot read leaves nothing behind.

use std::sync::LazyLock;

use regex::Regex;

use super::boxes::{Boxes, Link};
use super::{Statement, unread};
use crate::console::diagram::model::{Head, LineStyle, MemberKind, NodeKind, Outline};
use crate::console::diagram::types::Key;
use crate::py::re;

/// A line naming a direction anywhere is that direction and nothing else,
/// as Mermaid's lexer reads it.
static DIRECTION: LazyLock<Regex> = LazyLock::new(|| re(r"direction\s+(?:TB|BT|RL|LR)"));

/// The ends a relation may start with, in the order the lexer tries them;
/// `o` is matched apart, since it must touch the line.
const LEFT: [(&str, Head); 4] = [
    ("<|", Head::Triangle),
    ("()", Head::Circle),
    ("*", Head::DiamondFilled),
    ("<", Head::Arrow),
];

/// The ends a relation may finish with; `o` is matched apart.
const RIGHT: [(&str, Head); 4] = [
    ("|>", Head::Triangle),
    ("()", Head::Circle),
    ("*", Head::DiamondFilled),
    (">", Head::Arrow),
];

/// Styling and link statements, which the reader leaves unread.
const STYLING: [&str; 6] = ["classDef", "style", "cssClass", "click", "link", "callback"];

/// One statement of a line.
enum Line<'a> {
    /// Read, and adds nothing: a bare name, a note, a direction.
    Nothing,
    /// `class` and its rows; `open` when its block goes on past the line.
    Class {
        id: &'a str,
        label: Option<&'a str>,
        rows: Vec<&'a str>,
        open: bool,
    },
    /// A relation; an end that is a lollipop interface adds no class.
    Relation {
        link: Link<'a>,
        from_class: bool,
        to_class: bool,
    },
    /// `Class : row`.
    Member { owner: &'a str, row: &'a str },
    /// `<<annotation>> Class`, for a class already read.
    Annotation { owner: &'a str },
    /// `namespace name {`.
    Namespace {
        name: &'a str,
        label: Option<&'a str>,
    },
    /// The `}` that closes the innermost namespace.
    Close,
}

/// A class block whose `}` is still to come.
struct Body<'a> {
    id: &'a str,
    label: Option<&'a str>,
    rows: Vec<(u32, &'a str)>,
    lines: Vec<Statement<'a>>,
}

/// Reads the statements after the header, one line each.
pub(super) fn read<'a>(statements: impl Iterator<Item = Statement<'a>>) -> Outline {
    let mut boxes = Boxes::new(Key::Class, NodeKind::Class);
    let mut body: Option<Body<'a>> = None;
    for statement in statements {
        if let Some(open) = body.as_mut() {
            open.lines.push(statement);
            match body_line(statement.text) {
                Some((row, closed)) => {
                    if !row.is_empty() {
                        open.rows.push((statement.line, row));
                    }
                    if closed && let Some(done) = body.take() {
                        let line = done.lines.first().map_or(statement.line, |s| s.line);
                        class(&mut boxes, done.id, done.label, &done.rows, line);
                    }
                }
                None => unread_body(&mut boxes, body.take()),
            }
            continue;
        }
        let line = statement.line;
        match parse(statement.text, boxes.depth()) {
            Some(Line::Class {
                id,
                label,
                rows,
                open: true,
            }) => {
                let rows = rows.into_iter().map(|row| (line, row)).collect();
                let lines = vec![statement];
                body = Some(Body {
                    id,
                    label,
                    rows,
                    lines,
                });
            }
            Some(parsed) => {
                if !commit(&mut boxes, parsed, line) {
                    unread(&mut boxes.outline, statement);
                }
            }
            None => unread(&mut boxes.outline, statement),
        }
    }
    unread_body(&mut boxes, body);
    boxes.outline
}

/// Keeps every line of a block that cannot be read as unread.
fn unread_body(boxes: &mut Boxes, body: Option<Body<'_>>) {
    for statement in body.into_iter().flat_map(|body| body.lines) {
        unread(&mut boxes.outline, statement);
    }
}

/// Adds a parsed statement; false, adding nothing, when it names a class
/// that must exist and does not.
fn commit(boxes: &mut Boxes, parsed: Line<'_>, line: u32) -> bool {
    match parsed {
        Line::Nothing => {}
        Line::Class {
            id, label, rows, ..
        } => {
            let rows: Vec<(u32, &str)> = rows.into_iter().map(|row| (line, row)).collect();
            class(boxes, id, label, &rows, line);
        }
        Line::Relation {
            link,
            from_class,
            to_class,
        } => {
            if from_class {
                boxes.node(link.from, line);
            }
            if to_class {
                boxes.node(link.to, line);
            }
            boxes.edge(&link, line);
        }
        Line::Member { owner, row } => {
            boxes.node(owner, line);
            member(boxes, owner, row, line);
        }
        // Mermaid stops on an annotation of a class it has not met.
        Line::Annotation { owner } => return boxes.has(owner),
        Line::Namespace { name, label } => {
            let id = boxes
                .parent()
                .map_or_else(|| name.to_owned(), |parent| format!("{parent}.{name}"));
            boxes.open(&id, label.unwrap_or(name), line);
        }
        Line::Close => {
            boxes.close();
        }
    }
    true
}

fn class(boxes: &mut Boxes, id: &str, label: Option<&str>, rows: &[(u32, &str)], line: u32) {
    boxes.node(id, line);
    if let Some(label) = label {
        boxes.label(id, label);
    }
    for &(line, row) in rows {
        member(boxes, id, row, line);
    }
}

/// A row as Mermaid's model sorts it: `<<x>>` is an annotation, a row with
/// `)` past its start a method, any other a field.
fn member(boxes: &mut Boxes, owner: &str, row: &str, line: u32) {
    let row = row.trim();
    if row.is_empty() || (row.starts_with("<<") && row.ends_with(">>")) {
        return;
    }
    let kind = if row.find(')').is_some_and(|at| at > 0) {
        MemberKind::Method
    } else {
        MemberKind::Field
    };
    boxes.member(owner, kind, row, Vec::new(), line);
}

/// A line inside a class block: its row and whether it closes the block;
/// none when a brace makes it unreadable.
fn body_line(text: &str) -> Option<(&str, bool)> {
    match text.split_once('}') {
        Some((row, after)) => {
            (after.trim().is_empty() && !row.contains('{')).then_some((row.trim(), true))
        }
        None => (!text.contains('{')).then_some((text, false)),
    }
}

/// The rest of `text` after `word` in its exact case, when `text` starts
/// with that word.
fn word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(word)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

/// The statement of a line `depth` namespaces deep; none when Mermaid's
/// lexer or parser would stop on it, or when it is styling.
fn parse(text: &str, depth: usize) -> Option<Line<'_>> {
    if DIRECTION.is_match(text) {
        return Some(Line::Nothing);
    }
    if let Some(rest) = word(text, "class") {
        return class_statement(rest);
    }
    if let Some(rest) = word(text, "namespace") {
        return namespace(rest);
    }
    if let Some(rest) = word(text, "note") {
        return note(rest);
    }
    if text == "}" {
        return (depth > 0).then_some(Line::Close);
    }
    if let Some(rest) = text.strip_prefix("<<") {
        let (annotation, rest) = rest.split_once(">>")?;
        let (owner, rest) = name(rest.trim_start())?;
        let read = !annotation.trim().is_empty() && rest.trim().is_empty();
        return read.then_some(Line::Annotation { owner });
    }
    if STYLING.iter().any(|styling| word(text, styling).is_some()) {
        return None;
    }
    let (from, rest) = name(text)?;
    let rest = rest.trim_start();
    if rest.is_empty() {
        return Some(Line::Nothing);
    }
    if let Some(row) = rest.strip_prefix(':') {
        let row = label(row)?;
        return Some(Line::Member { owner: from, row });
    }
    relation(from, rest)
}

/// `class` and what follows it.
fn class_statement(text: &str) -> Option<Line<'_>> {
    let (id, rest) = name(text)?;
    let (label, rest) = class_label(rest.trim_start())?;
    let mut rest = rest.trim_start();
    if let Some(after) = rest.strip_prefix("<<") {
        let (annotation, after) = after.split_once(">>")?;
        (!annotation.trim().is_empty()).then_some(())?;
        rest = after.trim_start();
    }
    if rest.is_empty() {
        let rows = Vec::new();
        return Some(Line::Class {
            id,
            label,
            rows,
            open: false,
        });
    }
    let (row, closed) = body_line(rest.strip_prefix('{')?)?;
    let rows = Some(row.trim())
        .filter(|row| !row.is_empty())
        .into_iter()
        .collect();
    Some(Line::Class {
        id,
        label,
        rows,
        open: !closed,
    })
}

/// An optional `["label"]` and the rest after it.
fn class_label(text: &str) -> Option<(Option<&str>, &str)> {
    let Some(inner) = text.strip_prefix("[\"") else {
        return Some((None, text));
    };
    let (label, rest) = inner.split_once("\"]")?;
    Some((Some(label), rest))
}

/// `namespace name {` or `namespace name["label"] {`, given what follows
/// the keyword.
fn namespace(text: &str) -> Option<Line<'_>> {
    let (name, rest) = name(text)?;
    let (label, rest) = class_label(rest.trim_start())?;
    (rest.trim() == "{").then_some(Line::Namespace { name, label })
}

/// `note "text"` or `note for Class "text"`, given what follows `note`.
fn note(text: &str) -> Option<Line<'_>> {
    let text = match word(text, "for") {
        Some(rest) => name(rest)?.1.trim_start(),
        None => text,
    };
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains('"')).then_some(Line::Nothing)
}

/// A relation's text after its first class: cardinalities, the line and
/// its ends, the second class and a label.
fn relation<'a>(from: &'a str, text: &'a str) -> Option<Line<'a>> {
    let (from_count, rest) = cardinality(text)?;
    let (style, tail, head, rest) = arrow(rest.trim_start())?;
    let (to_count, rest) = cardinality(rest.trim_start())?;
    let (to, rest) = name(rest.trim_start())?;
    let rest = rest.trim_start();
    let label = if rest.is_empty() {
        None
    } else {
        Some(label(rest.strip_prefix(':')?)?)
    };
    let link = Link {
        from,
        to,
        label,
        style,
        tail,
        head,
        from_count,
        to_count,
    };
    Some(Line::Relation {
        link,
        from_class: !(tail == Head::Circle && head == Head::None),
        to_class: !(head == Head::Circle && tail == Head::None),
    })
}

/// An optional quoted cardinality and the rest after it.
fn cardinality(text: &str) -> Option<(Option<&str>, &str)> {
    match text.strip_prefix('"') {
        Some(quoted) => quoted
            .split_once('"')
            .map(|(count, rest)| (Some(count).filter(|c| !c.is_empty()), rest)),
        None => Some((None, text)),
    }
}

/// The relation arrow `text` starts with: its line, both ends and the rest.
fn arrow(text: &str) -> Option<(LineStyle, Head, Head, &str)> {
    let touches = |rest: &str| rest.starts_with("--") || rest.starts_with("..");
    let (tail, rest) = LEFT
        .iter()
        .find_map(|&(end, head)| text.strip_prefix(end).map(|rest| (head, rest)))
        .or_else(|| {
            let rest = text.strip_prefix('o').filter(|rest| touches(rest))?;
            Some((Head::DiamondOpen, rest))
        })
        .unwrap_or((Head::None, text));
    let (style, rest) = if let Some(rest) = rest.strip_prefix("--") {
        (LineStyle::Solid, rest)
    } else {
        (LineStyle::Dotted, rest.strip_prefix("..")?)
    };
    let bounded = |rest: &str| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let (head, rest) = RIGHT
        .iter()
        .find_map(|&(end, head)| rest.strip_prefix(end).map(|rest| (head, rest)))
        .or_else(|| {
            let rest = rest.strip_prefix('o').filter(|rest| bounded(rest))?;
            Some((Head::DiamondOpen, rest))
        })
        .unwrap_or((Head::None, rest));
    Some((style, tail, head, rest))
}

/// A label or row after `:`: what follows up to the end of the line,
/// trimmed; none when it is empty or holds a `:` or `;`, which end it in
/// Mermaid's lexer.
fn label(text: &str) -> Option<&str> {
    (!text.is_empty() && !text.contains([':', ';'])).then(|| text.trim())
}

/// The class name `text` starts with, a generic `~T~` after it dropped, and
/// the rest; a name between backticks may hold any character but one.
fn name(text: &str) -> Option<(&str, &str)> {
    if let Some(quoted) = text.strip_prefix('`') {
        let (id, rest) = quoted.split_once('`')?;
        return (!id.is_empty()).then_some((id, rest));
    }
    let mut end = 0;
    for (at, c) in text.char_indices() {
        let rest = text.get(at..).unwrap_or_default();
        // `--` and `..` are a relation's line, never part of a name.
        let line = rest.starts_with("--") || rest.starts_with("..");
        if line || !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) {
            break;
        }
        end = at + c.len_utf8();
    }
    let (id, mut rest) = text.split_at_checked(end)?;
    if let Some(generic) = rest.strip_prefix('~') {
        rest = generic.split_once('~')?.1;
    }
    (!id.is_empty()).then_some((id, rest))
}
