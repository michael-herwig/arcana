//! The state reader: `stateDiagram-v2` and `stateDiagram`. A line reads as
//! Mermaid's state lexer reads it: no `;` separator, any number of
//! statements, keywords in any case. A line is parsed whole before any of it
//! enters the outline, so one it cannot read leaves nothing behind.
//!
//! Every state at every depth is a node; Mermaid's own model counts those of
//! the root document only.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use super::{Statement, entity_code, keyword, label_lines, ordinal, unread, within};
use crate::console::diagram::model::{
    Accent, Edge, Group, Head, LineStyle, Node, NodeKind, Outline,
};
use crate::console::diagram::types::{CAPS, Key};
use crate::py::re;

/// A line naming a direction anywhere is that direction and nothing else,
/// as Mermaid's lexer reads it.
static DIRECTION: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)direction\s+(?:tb|bt|rl|lr)"));

/// `state a b {`, which Mermaid refuses: a composite's name is one word.
static TWO_WORDS: LazyLock<Regex> = LazyLock::new(|| re(r"^[A-Za-z0-9_]+\s+[A-Za-z0-9_]+.*\{"));

/// The pseudostate markers, lower case, in the order Mermaid's lexer tries
/// them.
const MARKERS: [(&str, NodeKind); 6] = [
    ("<<fork>>", NodeKind::Fork),
    ("<<join>>", NodeKind::Join),
    ("<<choice>>", NodeKind::Choice),
    ("[[fork]]", NodeKind::Fork),
    ("[[join]]", NodeKind::Join),
    ("[[choice]]", NodeKind::Choice),
];

/// A state as a statement names it; `[*]` for a start or end.
struct Name<'a> {
    id: &'a str,
    accent: Option<Accent>,
}

/// One statement of a line.
enum Stmt<'a> {
    /// A state, alone or with a description.
    State {
        name: Name<'a>,
        descr: Option<&'a str>,
    },
    /// A transition.
    Relation {
        from: Name<'a>,
        to: Name<'a>,
        label: Option<&'a str>,
    },
    /// `state id <<fork>>` and its kin.
    Pseudo { id: &'a str, kind: NodeKind },
    /// `state id {`, or `state "title" as id {`.
    Open { id: &'a str, title: Option<&'a str> },
    /// The `}` that closes the innermost composite.
    Close,
    /// A note beside a state, which Mermaid adds when it is new.
    Noted(&'a str),
}

/// Where a line goes on after a `note`.
enum After<'a> {
    /// The rest of the line after an inline note.
    Line(&'a str),
    /// Nowhere: a floating note takes the rest of the line.
    Done,
    /// Nowhere: a note of several lines opens and lasts until `end note`.
    Note,
}

/// A line's statements, and whether a note of several lines opens after them.
#[derive(Default)]
struct Parsed<'a> {
    stmts: Vec<Stmt<'a>>,
    note: bool,
}

/// An open composite.
struct Scope {
    id: String,
    /// Its entry in `Outline::groups`, unless the groups were past the bound.
    slot: Option<usize>,
}

#[derive(Default)]
struct Reader {
    outline: Outline,
    /// Node id to its entry in `Outline::nodes`.
    index: BTreeMap<String, usize>,
    /// Ids whose label a description set; a later one does not replace it.
    described: BTreeSet<String>,
    open: Vec<Scope>,
    /// Inside a note of several lines.
    note: bool,
}

/// Reads the statements after the header, one line each.
pub(super) fn read<'a>(statements: impl Iterator<Item = Statement<'a>>) -> Outline {
    let mut reader = Reader::default();
    reader.outline.family = Key::State;
    for statement in statements {
        let mut text = statement.text;
        if reader.note {
            let Some(after) = end_note(text) else {
                continue;
            };
            reader.note = false;
            text = after;
        }
        match parse(text, reader.open.len()) {
            Some(parsed) => reader.commit(parsed, statement.line),
            None => unread(&mut reader.outline, statement),
        }
    }
    reader.finish();
    reader.outline
}

impl Reader {
    fn commit(&mut self, parsed: Parsed<'_>, line: u32) {
        for stmt in parsed.stmts {
            match stmt {
                Stmt::State { name, descr } => {
                    let id = self.name(&name, true, line);
                    if let Some(descr) = descr {
                        self.describe(&id, descr);
                    }
                }
                Stmt::Relation { from, to, label } => {
                    let from = self.name(&from, true, line);
                    let to = self.name(&to, false, line);
                    self.edge(from, to, label, line);
                }
                Stmt::Pseudo { id, kind } => self.kind(id, kind, line),
                Stmt::Open { id, title } => {
                    self.kind(id, NodeKind::Composite, line);
                    if let Some(title) = title {
                        self.describe(id, title);
                    }
                    self.open_group(id, line);
                }
                Stmt::Close => {
                    self.open.pop();
                }
                Stmt::Noted(id) => {
                    self.node(id, line);
                }
            }
        }
        self.note = parsed.note;
    }

    /// The node id of `name`, added when new: `[*]` is the start of the
    /// innermost scope where it leaves (`first`), its end where it arrives.
    fn name(&mut self, name: &Name<'_>, first: bool, line: u32) -> String {
        let id = if name.id == "[*]" {
            let scope = self.open.last().map_or("root", |scope| scope.id.as_str());
            let (end, kind) = if first {
                ("start", NodeKind::Start)
            } else {
                ("end", NodeKind::End)
            };
            let id = format!("{scope}_{end}");
            if !self.index.contains_key(&id) {
                self.kind(&id, kind, line);
            }
            id
        } else {
            name.id.to_owned()
        };
        let slot = self.node(&id, line);
        if let Some(accent) = name.accent
            && let Some(node) = slot.and_then(|slot| self.outline.nodes.get_mut(slot))
        {
            node.accent = accent;
        }
        id
    }

    /// The entry of `id` in `Outline::nodes`, added in the innermost scope
    /// when new; none past the bound.
    fn node(&mut self, id: &str, line: u32) -> Option<usize> {
        if let Some(&slot) = self.index.get(id) {
            return Some(slot);
        }
        let nodes = &mut self.outline.nodes;
        if !within(nodes.len(), CAPS.nodes) {
            return None;
        }
        nodes.push(Node {
            ordinal: ordinal(nodes.len()),
            id: id.to_owned(),
            label: vec![id.to_owned()],
            kind: NodeKind::Rounded,
            accent: Accent::None,
            line,
        });
        self.index.insert(id.to_owned(), nodes.len() - 1);
        let group = self.open.last().and_then(|scope| scope.slot);
        if let Some(group) = group.and_then(|slot| self.outline.groups.get_mut(slot)) {
            group.members.push(id.to_owned());
        }
        Some(nodes.len() - 1)
    }

    fn kind(&mut self, id: &str, kind: NodeKind, line: u32) {
        let slot = self.node(id, line);
        if let Some(node) = slot.and_then(|slot| self.outline.nodes.get_mut(slot)) {
            node.kind = kind;
        }
    }

    /// Sets the label of `id` from its first description, as Mermaid's
    /// model labels a state.
    fn describe(&mut self, id: &str, descr: &str) {
        if descr.is_empty() || self.described.contains(id) {
            return;
        }
        let Some(node) = self
            .index
            .get(id)
            .and_then(|&slot| self.outline.nodes.get_mut(slot))
        else {
            return;
        };
        node.label = label_lines(descr);
        self.described.insert(id.to_owned());
    }

    fn edge(&mut self, from: String, to: String, label: Option<&str>, line: u32) {
        let edges = &mut self.outline.edges;
        if !within(edges.len(), CAPS.edges) {
            return;
        }
        edges.push(Edge {
            ordinal: ordinal(edges.len()),
            from,
            to,
            label: label.filter(|label| !label.is_empty()).map(str::to_owned),
            style: LineStyle::Solid,
            tail: Head::None,
            head: Head::Arrow,
            from_count: None,
            to_count: None,
            line,
        });
    }

    fn open_group(&mut self, id: &str, line: u32) {
        let depth = ordinal(self.open.len());
        let groups = &mut self.outline.groups;
        let slot = within(groups.len(), CAPS.groups).then(|| {
            groups.push(Group {
                ordinal: ordinal(groups.len()),
                id: id.to_owned(),
                title: id.to_owned(),
                members: Vec::new(),
                depth,
                line,
            });
            groups.len() - 1
        });
        self.open.push(Scope {
            id: id.to_owned(),
            slot,
        });
    }

    /// Titles each group with its state's label, which a description may
    /// have set after the group opened.
    fn finish(&mut self) {
        self.open.clear();
        for group in &mut self.outline.groups {
            if let Some(node) = self
                .index
                .get(&group.id)
                .and_then(|&slot| self.outline.nodes.get(slot))
            {
                group.title = node.label.join(" ");
            }
        }
    }
}

/// The rest of a line inside a note of several lines, when it ends the note.
fn end_note(text: &str) -> Option<&str> {
    let rest = keyword(text, "end")?;
    let after = rest
        .get(..4)
        .filter(|word| word.eq_ignore_ascii_case("note"))?;
    let rest = rest.get(after.len()..)?;
    let bounded = !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    bounded.then_some(rest)
}

/// The statements of a line `depth` composites deep; none when Mermaid's
/// lexer or parser would stop on it.
fn parse(text: &str, mut depth: usize) -> Option<Parsed<'_>> {
    let mut parsed = Parsed::default();
    if DIRECTION.is_match(text) {
        return Some(parsed);
    }
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        // Mermaid encodes `#name;` before it lexes, so that `#` starts no
        // comment; read as one, it would hide what follows from the gates.
        if entity_code(rest) {
            return None;
        }
        if rest.is_empty() || rest.starts_with('#') || rest.starts_with("%%") {
            return Some(parsed);
        }
        if let Some(after) = keyword(rest, "state") {
            rest = state(after, &mut parsed.stmts, &mut depth)?;
        } else if let Some(after) = keyword(rest, "note") {
            match note(after, &mut parsed.stmts)? {
                After::Line(after) => rest = after,
                After::Done => return Some(parsed),
                After::Note => {
                    parsed.note = true;
                    return Some(parsed);
                }
            }
        } else if styling(rest) {
            return None;
        } else if let Some(after) = keyword(rest, "scale") {
            rest = scale(after)?;
        } else if let Some(after) = hide(rest) {
            rest = after;
        } else if let Some(after) = rest.strip_prefix('}').filter(|_| depth > 0) {
            parsed.stmts.push(Stmt::Close);
            depth -= 1;
            rest = after;
        } else if let Some(after) = rest
            .strip_prefix("--")
            .filter(|after| !after.starts_with('>'))
        {
            // A divider between concurrent regions; Mermaid refuses one at the top.
            (depth > 0).then_some(())?;
            rest = after;
        } else {
            rest = id_statement(rest, &mut parsed.stmts)?;
        }
    }
}

/// Whether `text` starts a styling or link statement, which the reader
/// leaves unread.
fn styling(text: &str) -> bool {
    let words = ["classDef", "class", "style", "click", "href", "default"];
    words.iter().any(|word| keyword(text, word).is_some()) || text.starts_with('"')
}

/// The rest after `scale <n> width`, given what follows `scale`.
fn scale(rest: &str) -> Option<&str> {
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    rest.get(digits..)
        .filter(|after| digits > 0 && after.starts_with(char::is_whitespace))
        .and_then(|after| keyword(after.trim_start(), "width"))
}

/// The rest after `hide empty description`, which adds nothing.
fn hide(text: &str) -> Option<&str> {
    keyword(text, "hide")
        .and_then(|rest| keyword(rest, "empty"))
        .and_then(|rest| keyword(rest, "description"))
}

/// `state` and what follows it, up to where Mermaid's lexer leaves its
/// state mode; the rest of the line.
fn state<'a>(text: &'a str, stmts: &mut Vec<Stmt<'a>>, depth: &mut usize) -> Option<&'a str> {
    let lower = text.to_ascii_lowercase();
    for (marker, kind) in MARKERS {
        if let Some(at) = lower.rfind(marker) {
            let id = text.get(..at)?.trim();
            (!id.is_empty()).then_some(())?;
            stmts.push(Stmt::Pseudo { id, kind });
            return text.get(at + marker.len()..);
        }
    }
    if let Some(quoted) = text.strip_prefix('"') {
        let (title, after) = quoted.split_once('"')?;
        let raw = keyword(after.trim_start(), "as")?;
        let (raw, brace) = match raw.split_once('{') {
            Some((raw, after)) => (raw, Some(after)),
            None => (raw, None),
        };
        let (raw, brace) = match raw.split_once("%%") {
            Some((raw, _)) => (raw, None),
            None => (raw, brace),
        };
        // `as id: text` gives the state a further description after the title.
        let id = raw.split(':').next()?.trim();
        (!id.is_empty()).then_some(())?;
        let title = Some(title.trim()).filter(|title| !title.is_empty());
        let Some(after) = brace else {
            let name = Name { id, accent: None };
            stmts.push(Stmt::State { name, descr: title });
            return Some("");
        };
        stmts.push(Stmt::Open { id, title });
        *depth += 1;
        return Some(after);
    }
    if TWO_WORDS.is_match(text) {
        return None;
    }
    // Names without a brace after them declare nothing, as in Mermaid's model.
    let (mut rest, mut last) = (text, None);
    loop {
        rest = rest.trim_start();
        // An entity code is no comment, as in `parse`.
        if entity_code(rest) {
            return None;
        }
        if rest.is_empty() || rest.starts_with('#') || rest.starts_with("%%") {
            return Some("");
        }
        if let Some(after) = rest.strip_prefix('{') {
            stmts.push(Stmt::Open {
                id: last?,
                title: None,
            });
            *depth += 1;
            return Some(after);
        }
        let len = rest
            .find(|c: char| c.is_whitespace() || c == '{')
            .unwrap_or(rest.len());
        let (word, after) = rest.split_at_checked(len)?;
        (last, rest) = (Some(word), after);
    }
}

/// `note` and what follows it.
fn note<'a>(text: &'a str, stmts: &mut Vec<Stmt<'a>>) -> Option<After<'a>> {
    if let Some(quoted) = text.strip_prefix('"') {
        // A floating note: Mermaid's model keeps nothing of it.
        let (_, after) = quoted.split_once('"')?;
        let rest = after.trim_start();
        let id = rest
            .get(..2)
            .filter(|word| word.eq_ignore_ascii_case("as"))
            .and_then(|_| rest.get(2..))?;
        return (!id.trim().is_empty()).then_some(After::Done);
    }
    let side = ["left of", "right of"].iter().find_map(|side| {
        let after = text
            .get(..side.len())
            .filter(|head| head.eq_ignore_ascii_case(side))
            .and_then(|_| text.get(side.len()..))?;
        let bounded = !after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        bounded.then_some(after)
    })?;
    let side = side.trim_start();
    let len = side
        .find(|c: char| c == ':' || c == '-' || c.is_whitespace())
        .unwrap_or(side.len());
    let (id, after) = side.split_at_checked(len)?;
    (!id.is_empty()).then_some(())?;
    stmts.push(Stmt::Noted(id));
    // Inline text runs from `:` to the next `:` or `;`; anything else opens
    // a note that lasts until `end note`.
    let inline = after.trim_start().strip_prefix(':').and_then(|body| {
        let len = body.find([':', ';']).unwrap_or(body.len());
        (len > 0).then(|| body.get(len..)).flatten()
    });
    Some(inline.map_or(After::Note, After::Line))
}

/// A state, a state with a description, or a transition; the rest of the
/// line after it.
fn id_statement<'a>(text: &'a str, stmts: &mut Vec<Stmt<'a>>) -> Option<&'a str> {
    let (from, after) = name(text)?;
    let after = after.trim_start();
    if let Some(arrow) = after.strip_prefix("-->") {
        let (to, after) = name(arrow.trim_start())?;
        let (label, after) = descr(after.trim_start())?;
        stmts.push(Stmt::Relation { from, to, label });
        return Some(after);
    }
    let (descr, after) = descr(after)?;
    stmts.push(Stmt::State { name: from, descr });
    Some(after)
}

/// The byte length of the id `text` starts with, as Mermaid's lexer ends
/// one: at `:`, `-`, `{` or white space.
fn id_len(text: &str) -> usize {
    text.find(|c: char| matches!(c, ':' | '-' | '{') || c.is_whitespace())
        .unwrap_or(text.len())
}

/// `[*]` or an id, then `:::human` or `:::agent`.
fn name(text: &str) -> Option<(Name<'_>, &str)> {
    let (id, rest) = if let Some(rest) = text.strip_prefix("[*]") {
        ("[*]", rest)
    } else {
        let (id, rest) = text.split_at_checked(id_len(text))?;
        // `%%` inside an id starts a comment that runs to the end of the line.
        match id.split_once("%%") {
            Some((id, _)) => (id, ""),
            None => (id, rest),
        }
    };
    if id.is_empty() {
        return None;
    }
    let Some(class) = rest.strip_prefix(":::") else {
        return Some((Name { id, accent: None }, rest));
    };
    let (class, rest) = class.split_at_checked(id_len(class))?;
    let accent = match class {
        "human" => Accent::Human,
        "agent" => Accent::Agent,
        _ => return None,
    };
    let accent = Some(accent);
    Some((Name { id, accent }, rest))
}

/// A description: `:` and what follows up to a `;`, a `::` or the end of
/// the line, trimmed; none when `text` does not start with `:`. Fails on a
/// `:` that starts none, as Mermaid's lexer does.
fn descr(text: &str) -> Option<(Option<&str>, &str)> {
    let Some(body) = text.strip_prefix(':') else {
        return Some((None, text));
    };
    let stop = |byte: u8| byte == b':' || byte == b';';
    let bytes = body.as_bytes();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let next = bytes.get(at + 1).copied();
        if stop(byte) && !(byte == b':' && next.is_some_and(|next| !stop(next))) {
            break;
        }
        at += 1;
    }
    let (descr, rest) = body.split_at_checked(at).filter(|_| at > 0)?;
    Some((Some(descr.trim()), rest))
}
