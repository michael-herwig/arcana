//! The flowchart reader: `flowchart` and `graph` in every direction. A
//! statement is parsed whole before any of it enters the outline, so one it
//! cannot read leaves no partial nodes behind.

use std::collections::{BTreeMap, BTreeSet};

use super::{Statement, label_lines, ordinal, unquote, unread, within};
use crate::console::diagram::model::{
    Accent, Edge, Group, Head, LineStyle, Node, NodeKind, Outline,
};
use crate::console::diagram::types::{CAPS, Key};

/// Words that are never a node id; a statement starting with one that the
/// reader does not handle is unread.
const RESERVED: [&str; 8] = [
    "end",
    "subgraph",
    "style",
    "classDef",
    "class",
    "click",
    "linkStyle",
    "direction",
];

/// The directions a `direction` statement may name.
const DIRECTIONS: [&str; 5] = ["TB", "TD", "BT", "RL", "LR"];

/// The bracket forms: opener, closers, kind. Longer openers come first, so
/// `((` is tried before `(`.
const SHAPES: [(&str, &[&str], NodeKind); 12] = [
    ("(((", &[")))"], NodeKind::Circle),
    ("((", &["))"], NodeKind::Circle),
    ("([", &["])"], NodeKind::Stadium),
    ("[[", &["]]"], NodeKind::Process),
    ("[(", &[")]"], NodeKind::Database),
    ("{{", &["}}"], NodeKind::Process),
    ("[/", &["/]", "\\]"], NodeKind::Process),
    ("[\\", &["\\]", "/]"], NodeKind::Process),
    ("(", &[")"], NodeKind::Rounded),
    ("[", &["]"], NodeKind::Process),
    ("{", &["}"], NodeKind::Decision),
    (">", &["]"], NodeKind::Process),
];

/// A node as one statement writes it.
struct Vertex<'a> {
    id: &'a str,
    shape: Option<(NodeKind, &'a str)>,
    accent: Option<Accent>,
}

/// A link between two vertex lists.
struct Link<'a> {
    style: LineStyle,
    tail: Head,
    head: Head,
    label: Option<&'a str>,
}

/// A statement of vertex lists joined by links; `links[i]` joins
/// `lists[i]` to `lists[i + 1]`.
struct Chain<'a> {
    lists: Vec<Vec<Vertex<'a>>>,
    links: Vec<Link<'a>>,
}

/// An open subgraph.
struct Open {
    /// Its entry in `Outline::groups`, unless the groups were past the bound.
    slot: Option<usize>,
    /// The node ids its own statements name, first mention first.
    mentioned: Vec<String>,
}

#[derive(Default)]
struct Reader {
    outline: Outline,
    /// Node id to its entry in `Outline::nodes`.
    index: BTreeMap<String, usize>,
    open: Vec<Open>,
    /// Ids a closed subgraph holds; a node belongs to the first that closes.
    claimed: BTreeSet<String>,
    /// Subgraphs opened, for Mermaid's generated `subGraph<n>` ids.
    subgraphs: u32,
}

/// Reads the statements after the header.
pub(super) fn read<'a>(statements: impl Iterator<Item = Statement<'a>>) -> Outline {
    let mut reader = Reader::default();
    reader.outline.family = Key::Flowchart;
    for statement in statements {
        if !reader.statement(statement) {
            unread(&mut reader.outline, statement);
        }
    }
    while !reader.open.is_empty() {
        reader.close();
    }
    reader.outline
}

impl Reader {
    /// Reads one statement; false when it is not one the reader knows.
    fn statement(&mut self, statement: Statement<'_>) -> bool {
        let text = statement.text;
        if let Some(rest) = keyword(text, "subgraph") {
            return self.subgraph(rest, statement.line);
        }
        if text == "end" && !self.open.is_empty() {
            self.close();
            return true;
        }
        if let Some(rest) = keyword(text, "direction") {
            return DIRECTIONS.contains(&rest);
        }
        let Some(chain) = chain(text) else {
            return false;
        };
        self.commit(&chain, statement.line);
        true
    }

    fn subgraph(&mut self, rest: &str, line: u32) -> bool {
        let Some((id, title)) = subgraph_names(rest, self.subgraphs) else {
            return false;
        };
        self.subgraphs = self.subgraphs.saturating_add(1);
        let depth = u32::try_from(self.open.len()).map_or(u32::MAX, |open| open.saturating_add(1));
        let groups = &mut self.outline.groups;
        let slot = within(groups.len(), CAPS.groups).then(|| {
            groups.push(Group {
                ordinal: ordinal(groups.len()),
                id,
                title,
                members: Vec::new(),
                depth,
                line,
            });
            groups.len() - 1
        });
        self.open.push(Open {
            slot,
            mentioned: Vec::new(),
        });
        true
    }

    /// Closes the innermost subgraph: it holds the ids its statements named
    /// that no subgraph closed before it holds.
    fn close(&mut self) {
        let Some(open) = self.open.pop() else {
            return;
        };
        let members: Vec<String> = open
            .mentioned
            .into_iter()
            .filter(|id| !self.claimed.contains(id))
            .collect();
        self.claimed.extend(members.iter().cloned());
        if let Some(group) = open.slot.and_then(|slot| self.outline.groups.get_mut(slot)) {
            group.members = members;
        }
    }

    fn commit(&mut self, chain: &Chain<'_>, line: u32) {
        let mut previous: Vec<&str> = Vec::new();
        for (step, list) in chain.lists.iter().enumerate() {
            for vertex in list {
                self.vertex(vertex, line);
            }
            let ids: Vec<&str> = list.iter().map(|vertex| vertex.id).collect();
            if let Some(link) = step.checked_sub(1).and_then(|at| chain.links.get(at)) {
                // An `&` product grows quadratically; past the bound nothing is kept.
                let pairs = previous
                    .iter()
                    .flat_map(|from| ids.iter().map(move |to| (*from, *to)));
                for (from, to) in pairs {
                    if !within(self.outline.edges.len(), CAPS.edges) {
                        break;
                    }
                    self.edge(from, to, link, line);
                }
            }
            previous = ids;
        }
    }

    fn vertex(&mut self, vertex: &Vertex<'_>, line: u32) {
        let nodes = &mut self.outline.nodes;
        let slot = if let Some(&slot) = self.index.get(vertex.id) {
            slot
        } else {
            if !within(nodes.len(), CAPS.nodes) {
                return;
            }
            nodes.push(Node {
                ordinal: ordinal(nodes.len()),
                id: vertex.id.to_owned(),
                label: vec![vertex.id.to_owned()],
                kind: NodeKind::Process,
                accent: Accent::None,
                line,
            });
            self.index.insert(vertex.id.to_owned(), nodes.len() - 1);
            nodes.len() - 1
        };
        if let Some(node) = nodes.get_mut(slot) {
            if let Some((kind, label)) = vertex.shape {
                node.kind = kind;
                node.label = label_lines(label);
            }
            if let Some(accent) = vertex.accent {
                node.accent = accent;
            }
        }
        if let Some(open) = self.open.last_mut()
            && !open.mentioned.iter().any(|id| id == vertex.id)
        {
            open.mentioned.push(vertex.id.to_owned());
        }
    }

    fn edge(&mut self, from: &str, to: &str, via: &Link<'_>, line: u32) {
        let label = via.label.map(unquote).filter(|label| !label.is_empty());
        self.outline.edges.push(Edge {
            ordinal: ordinal(self.outline.edges.len()),
            from: from.to_owned(),
            to: to.to_owned(),
            label: label.map(str::to_owned),
            style: via.style,
            tail: via.tail,
            head: via.head,
            from_count: None,
            to_count: None,
            line,
        });
    }
}

/// The rest of `text` after `word` and white space, when `text` starts with
/// that word.
fn keyword<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(word)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

/// The id and title of `subgraph <rest>`. A title with white space and no
/// id of its own gets Mermaid's generated id, `subGraph<n>`.
fn subgraph_names(rest: &str, opened: u32) -> Option<(String, String)> {
    if let Some((id, title)) = rest.split_once('[')
        && let Some(title) = title.trim_end().strip_suffix(']')
    {
        let id = unquote(id);
        return (!id.is_empty()).then(|| (id.to_owned(), unquote(title).to_owned()));
    }
    let title = unquote(rest);
    if title.is_empty() {
        return None;
    }
    let id = if title.contains(char::is_whitespace) {
        format!("subGraph{opened}")
    } else {
        title.to_owned()
    };
    Some((id, title.to_owned()))
}

/// Parses a statement of vertex lists joined by links, or nothing.
fn chain(text: &str) -> Option<Chain<'_>> {
    let (first, mut rest) = vertices(text)?;
    let mut chain = Chain {
        lists: vec![first],
        links: Vec::new(),
    };
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Some(chain);
        }
        let (link, after) = link(rest)?;
        let (list, after) = vertices(after.trim_start())?;
        chain.links.push(link);
        chain.lists.push(list);
        rest = after;
    }
}

/// `vertex (& vertex)*`.
fn vertices(text: &str) -> Option<(Vec<Vertex<'_>>, &str)> {
    let (first, mut rest) = vertex(text)?;
    let mut list = vec![first];
    while let Some(after) = rest.trim_start().strip_prefix('&') {
        let (next, after) = vertex(after.trim_start())?;
        list.push(next);
        rest = after;
    }
    Some((list, rest))
}

/// `id`, then a bracket form with its label, then `:::human` or `:::agent`.
fn vertex(text: &str) -> Option<(Vertex<'_>, &str)> {
    let (id, rest) = text.split_at_checked(id_len(text))?;
    if id.is_empty() || RESERVED.contains(&id) {
        return None;
    }
    let (shape, rest) = match SHAPES.iter().find(|(open, ..)| rest.starts_with(open)) {
        Some((open, closers, kind)) => {
            let (label, after) = enclosed(rest.get(open.len()..)?, closers)?;
            (Some((*kind, label)), after)
        }
        None => (None, rest),
    };
    let (accent, rest) = match rest.strip_prefix(":::") {
        Some(class) => {
            let (class, after) = class.split_at_checked(id_len(class))?;
            // Mermaid's class name runs on through `&`, `!`, `,` and the like
            // and stops only at white space or a link; read past one, an
            // `A:::human&B` would pass as `human`.
            let ends = after.is_empty() || after.starts_with(char::is_whitespace);
            (ends || link(after).is_some()).then_some(())?;
            let accent = match class {
                "human" => Accent::Human,
                "agent" => Accent::Agent,
                _ => return None,
            };
            (Some(accent), after)
        }
        None => (None, rest),
    };
    Some((Vertex { id, shape, accent }, rest))
}

/// The byte length of the node id `text` starts with. `-` and `.` belong to
/// an id unless a link starts with them.
fn id_len(text: &str) -> usize {
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map(|&(_, next)| next);
        let joiner = matches!(c, '-' | '.')
            && next.is_some_and(|next| next.is_alphanumeric() || next == '_');
        if !(c.is_alphanumeric() || c == '_' || joiner) {
            return at;
        }
    }
    text.len()
}

/// A label up to the first of `closers`: quoted, or plain up to the closer.
fn enclosed<'a>(text: &'a str, closers: &[&str]) -> Option<(&'a str, &'a str)> {
    if let Some(quoted) = text.trim_start().strip_prefix('"') {
        let (label, after) = quoted.split_once('"')?;
        let after = after.trim_start();
        let closer = closers.iter().find(|closer| after.starts_with(*closer))?;
        return Some((label, after.get(closer.len()..)?));
    }
    let (at, closer) = closers
        .iter()
        .filter_map(|closer| text.find(closer).map(|at| (at, closer)))
        .min_by_key(|&(at, _)| at)?;
    Some((text.get(..at)?.trim(), text.get(at + closer.len()..)?))
}

/// A link with its label: `-->`, `---`, `-.->`, `==>`, `~~~`, their longer
/// forms, heads `>`, `x`, `o` at either end, `-- text -->` and `-->|text|`.
fn link(text: &str) -> Option<(Link<'_>, &str)> {
    let text = skip_edge_id(text);
    let (tail, body) = tail(text);
    let (style, head, label, after) = if body.starts_with("-.") {
        dotted(body.get(1..)?)?
    } else if body.starts_with('-') {
        solid(body, '-', LineStyle::Solid)?
    } else if body.starts_with('=') {
        solid(body, '=', LineStyle::Thick)?
    } else {
        let after = body.trim_start_matches('~');
        // `~~~` links invisibly; nothing draws an end on it.
        (body.len() - after.len() >= 3 && tail == Head::None).then_some((
            LineStyle::Solid,
            Head::None,
            None,
            after,
        ))?
    };
    let (label, after) = match after.trim_start().strip_prefix('|') {
        Some(piped) => {
            let (label, after) = piped.split_once('|')?;
            (Some(label), after)
        }
        None => (label, after),
    };
    Some((
        Link {
            style,
            tail,
            head,
            label,
        },
        after,
    ))
}

type Body<'a> = (LineStyle, Head, Option<&'a str>, &'a str);

/// `text` past an edge id (`e1@-->`).
fn skip_edge_id(text: &str) -> &str {
    let len = id_len(text);
    match text.get(len..).and_then(|rest| rest.strip_prefix('@')) {
        Some(rest) if len > 0 => rest,
        _ => text,
    }
}

/// The head a link ends in at its start, and the rest.
fn tail(text: &str) -> (Head, &str) {
    let mut chars = text.chars();
    let head = chars.next().and_then(head_of);
    let rest = chars.as_str();
    match head {
        Some(head) if rest.starts_with(['-', '=', '.']) => (head, rest),
        _ => (Head::None, text),
    }
}

fn head_of(c: char) -> Option<Head> {
    match c {
        '>' | '<' => Some(Head::Arrow),
        'x' => Some(Head::Cross),
        'o' => Some(Head::Circle),
        _ => None,
    }
}

/// A `--` or `==` link: a run of three or more, or of two or more ending
/// in a head; a run of exactly two opens the `-- text -->` form.
fn solid(body: &str, mark: char, style: LineStyle) -> Option<Body<'_>> {
    if let Some((head, len)) = run_closer(body, mark) {
        return Some((style, head, None, body.get(len..)?));
    }
    let after = body.strip_prefix(mark)?.strip_prefix(mark)?;
    let (label, head, after) = text_form(after, |rest| run_closer(rest, mark))?;
    Some((style, head, Some(label), after))
}

/// A `-.->` link, given what follows its first `-`; dots and no `-` open
/// the `-. text .->` form.
fn dotted(after_dash: &str) -> Option<Body<'_>> {
    if let Some((head, len)) = dot_closer(after_dash) {
        return Some((LineStyle::Dotted, head, None, after_dash.get(len..)?));
    }
    let after = after_dash.trim_start_matches('.');
    let (label, head, after) = text_form(after, dot_closer)?;
    Some((LineStyle::Dotted, head, Some(label), after))
}

/// Whether `text` starts with a closing run of `mark`: its head and length.
fn run_closer(text: &str, mark: char) -> Option<(Head, usize)> {
    let after = text.trim_start_matches(mark);
    let run = text.len() - after.len();
    match after.chars().next().filter(|&c| c != '<').and_then(head_of) {
        Some(head) if run >= 2 => Some((head, run + 1)),
        _ => (run >= 3).then_some((Head::None, run)),
    }
}

/// Whether `text` starts with dots, a `-` and an optional head.
fn dot_closer(text: &str) -> Option<(Head, usize)> {
    let after = text.trim_start_matches('.');
    let dots = text.len() - after.len();
    let after = after.strip_prefix('-').filter(|_| dots >= 1)?;
    match after.chars().next().filter(|&c| c != '<').and_then(head_of) {
        Some(head) => Some((head, dots + 2)),
        None => Some((Head::None, dots + 1)),
    }
}

/// The text of a `-- text -->` link up to its closer, quoted or plain, the
/// closer's head and what follows it. A closer is tried only where a run of
/// its first character starts, so a long run is scanned once.
fn text_form(
    text: &str,
    closer: impl Fn(&str) -> Option<(Head, usize)>,
) -> Option<(&str, Head, &str)> {
    let trimmed = text.trim_start();
    let (quoted, search) = match trimmed.strip_prefix('"') {
        Some(inner) => {
            let (label, after) = inner.split_once('"')?;
            (Some(label), after)
        }
        None => (None, trimmed),
    };
    let mut previous = None;
    for (at, c) in search.char_indices() {
        let starts_run = previous != Some(c);
        previous = Some(c);
        if !starts_run {
            continue;
        }
        let rest = search.get(at..)?;
        let Some((head, len)) = closer(rest) else {
            continue;
        };
        let before = search.get(..at)?;
        let label = match quoted {
            Some(label) if before.trim().is_empty() => label,
            Some(_) => return None,
            None => before.trim(),
        };
        return Some((label, head, rest.get(len..)?));
    }
    None
}
