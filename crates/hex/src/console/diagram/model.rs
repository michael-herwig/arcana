//! The data the diagram pipeline passes between its stages: the preflighted
//! source, the `Outline` the reader makes of it, a refusal, and the facts the
//! caps and the draw budget read. Plain data, no behaviour beyond counting.
//!
//! Ordinals count from 1, per collection, in source order; `sorted` puts a
//! collection back in that order.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::types::Key;

/// A diagram source after preflight (C-3513): the text Mermaid is given and
/// what preflight lifted out of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preflighted {
    /// Line ends normalised, lifted lines blanked, so line numbers stay true.
    pub text: String,
    /// The `accTitle` line.
    pub title: Option<String>,
    /// The `accDescr` line or block.
    pub descr: Option<String>,
    /// The authored caption.
    pub caption: Option<String>,
    /// The authored takeaway.
    pub takeaway: Option<String>,
    /// The `%% link` lines, unchecked.
    pub links: Vec<Link>,
    /// The record's file line of each line of `text`; entry 0 is line 1.
    pub line_map: Vec<u32>,
}

impl Preflighted {
    /// The record's file line of a line of `text`, counted from 1.
    #[must_use]
    pub fn file_line(&self, diagram_line: u32) -> Option<u32> {
        let index = usize::try_from(diagram_line.checked_sub(1)?).ok()?;
        self.line_map.get(index).copied()
    }
}

/// A `%% link <id> <target>` line (C-3527).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    /// The node id it names.
    pub node: String,
    /// The target as written.
    pub target: String,
    /// The record's file line.
    pub line: u32,
}

/// Which gate refused a source (C-3505).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalKind {
    /// A statement, byte or structure the console does not allow.
    Gate,
    /// A cap exceeded.
    Size,
    /// A type outside `TABLE`.
    Unsupported,
}

/// A source the pipeline stopped on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refusal {
    /// The gate.
    pub kind: RefusalKind,
    /// The record's file line, when the refusal has one.
    pub line: Option<u32>,
    /// What is not allowed, as the pill words it.
    pub what: String,
}

/// How a node is drawn, as far as the text alternative needs to tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// A plain box.
    Process,
    /// Rounded corners.
    Rounded,
    /// A stadium; start and end of an activity.
    Stadium,
    /// A rhombus: a question.
    Decision,
    /// A cylinder.
    Database,
    /// A circle.
    Circle,
    /// A state diagram's `[*]` as the start.
    Start,
    /// A state diagram's `[*]` as the end.
    End,
    /// A fork bar.
    Fork,
    /// A join bar.
    Join,
    /// A choice pseudostate.
    Choice,
    /// A composite state that holds others.
    Composite,
    /// A note.
    Note,
    /// A class box.
    Class,
    /// An ER entity.
    Entity,
}

/// The class a node carries (`:::human`, `:::agent`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    /// No class.
    #[default]
    None,
    /// `human`.
    Human,
    /// `agent`.
    Agent,
}

/// An edge's line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    /// `-->`, `---`.
    Solid,
    /// `-.->`.
    Dotted,
    /// `==>`.
    Thick,
}

/// What an edge, message or relation ends in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Head {
    /// Nothing.
    None,
    /// An arrow.
    Arrow,
    /// An open arrow.
    Open,
    /// A circle.
    Circle,
    /// A cross.
    Cross,
    /// A hollow triangle: inheritance, realisation.
    Triangle,
    /// A filled diamond: composition.
    DiamondFilled,
    /// A hollow diamond: aggregation.
    DiamondOpen,
    /// ER: zero or one.
    ZeroOrOne,
    /// ER: exactly one.
    ExactlyOne,
    /// ER: zero or more.
    ZeroOrMore,
    /// ER: one or more.
    OneOrMore,
}

/// A node: a flowchart node, a state, a class or an ER entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// Position in source order.
    pub ordinal: u32,
    /// The id as the source writes it.
    pub id: String,
    /// The label, split at `<br>`.
    pub label: Vec<String>,
    /// How it is drawn.
    pub kind: NodeKind,
    /// Its class.
    pub accent: Accent,
    /// The diagram line it stands on.
    pub line: u32,
}

/// An edge or relation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    /// Position in source order.
    pub ordinal: u32,
    /// The id it leaves.
    pub from: String,
    /// The id it reaches.
    pub to: String,
    /// Its label.
    pub label: Option<String>,
    /// Its line.
    pub style: LineStyle,
    /// What it ends in at `from`.
    pub tail: Head,
    /// What it ends in at `to`.
    pub head: Head,
    /// A class relation's cardinality at `from`, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_count: Option<String>,
    /// A class relation's cardinality at `to`, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_count: Option<String>,
    /// The diagram line it stands on.
    pub line: u32,
}

/// A subgraph or composite state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// Position in source order.
    pub ordinal: u32,
    /// Its id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// The ids of the nodes it holds directly.
    pub members: Vec<String>,
    /// Nesting level; 1 is outermost.
    pub depth: u32,
    /// The diagram line it opens on.
    pub line: u32,
}

/// A sequence diagram's participant or actor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Participant {
    /// Position in source order.
    pub ordinal: u32,
    /// Its id.
    pub id: String,
    /// Its label (`as`).
    pub label: String,
    /// `actor` rather than `participant`.
    pub actor: bool,
    /// The diagram line it stands on.
    pub line: u32,
}

/// Where a sequence note stands against its participants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteSide {
    /// `left of`.
    Left,
    /// `right of`.
    Right,
    /// `over`.
    Over,
}

/// A sequence message; a note is one from its first participant to its last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// Position in source order.
    pub ordinal: u32,
    /// The sender's id.
    pub from: String,
    /// The receiver's id.
    pub to: String,
    /// The message text.
    pub text: String,
    /// Its line.
    pub style: LineStyle,
    /// Its head.
    pub head: Head,
    /// Set when the statement is a note, with the side it names.
    #[serde(default)]
    pub note: Option<NoteSide>,
    /// The diagram line it stands on.
    pub line: u32,
}

/// The kind of a sequence frame; `else`, `and` and `option` open a further
/// branch of the frame before them, at the same depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameKind {
    /// `alt`.
    Alt,
    /// `opt`.
    Opt,
    /// `loop`.
    Loop,
    /// `par`.
    Par,
    /// `else`.
    Else,
    /// `and`.
    And,
    /// `critical`.
    Critical,
    /// `option`, a branch of `critical`.
    Option,
    /// `break`.
    Break,
}

/// A sequence frame or one of its branches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// Position in source order.
    pub ordinal: u32,
    /// Its kind.
    pub kind: FrameKind,
    /// Its text.
    pub label: String,
    /// Nesting level; 1 is outermost.
    pub depth: u32,
    /// The ordinal of its first message.
    pub first: u32,
    /// The ordinal of its last message.
    pub last: u32,
    /// The diagram line it opens on.
    pub line: u32,
}

/// What a member row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberKind {
    /// A class field.
    Field,
    /// A class method.
    Method,
    /// An ER attribute.
    Attribute,
}

/// A row inside a class or an entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    /// Position among all rows, in source order.
    pub ordinal: u32,
    /// The id of the class or entity.
    pub owner: String,
    /// What it is.
    pub kind: MemberKind,
    /// The row as written.
    pub text: String,
    /// ER keys: `PK`, `FK`, `UK`.
    pub keys: Vec<String>,
    /// The diagram line it stands on.
    pub line: u32,
}

/// A statement the reader did not recognise. It is kept, never guessed at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unread {
    /// The diagram line.
    pub line: u32,
    /// The statement.
    pub text: String,
}

/// What the reader makes of a preflighted source (C-3588).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outline {
    /// The family.
    pub family: Key,
    /// Nodes, states, classes, entities.
    pub nodes: Vec<Node>,
    /// Edges and relations.
    pub edges: Vec<Edge>,
    /// Subgraphs and composite states.
    pub groups: Vec<Group>,
    /// Sequence participants.
    pub participants: Vec<Participant>,
    /// Sequence messages.
    pub messages: Vec<Message>,
    /// Sequence frames.
    pub frames: Vec<Frame>,
    /// Class members and ER attributes.
    pub members: Vec<Member>,
    /// Statements not read.
    pub unread: Vec<Unread>,
}

impl Outline {
    /// The outline with every collection in source order.
    #[must_use]
    pub fn sorted(mut self) -> Self {
        self.nodes.sort_by_key(|item| item.ordinal);
        self.edges.sort_by_key(|item| item.ordinal);
        self.groups.sort_by_key(|item| item.ordinal);
        self.participants.sort_by_key(|item| item.ordinal);
        self.messages.sort_by_key(|item| item.ordinal);
        self.frames.sort_by_key(|item| item.ordinal);
        self.members.sort_by_key(|item| item.ordinal);
        self.unread.sort_by_key(|item| item.line);
        self
    }
}

/// The counts the caps and the draw budget read, from an `Outline`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockFacts {
    /// Mermaid's vertices, actors, states, classes or entities, plus one per unread statement.
    pub nodes: u32,
    /// Mermaid's edges, messages, relations or relationships, plus one per unread statement.
    pub edges: u32,
    /// The nodes the frame's `model` message counts: `nodes`, less what a state
    /// diagram's composites nest, which Mermaid's parsed model holds elsewhere.
    pub model_nodes: u32,
    /// The edges the frame's `model` message counts, as `model_nodes`.
    pub model_edges: u32,
    /// Class members and ER attributes.
    pub rows: u32,
    /// `nodes × edges`.
    pub cost: u64,
    /// `nodes + edges + rows`: what the draw budget is measured in.
    pub weight: u32,
}

fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// The states outside every composite and the relations between two of them:
/// what Mermaid's parsed model holds of a state diagram before it is drawn.
fn state_root_counts(outline: &Outline) -> (usize, usize) {
    let nested: HashSet<&str> = outline
        .groups
        .iter()
        .flat_map(|g| g.members.iter().map(String::as_str))
        .collect();
    let root = |id: &str| !nested.contains(id);
    let nodes = outline.nodes.iter().filter(|n| root(&n.id)).count();
    let edges = outline
        .edges
        .iter()
        .filter(|e| root(&e.from) && root(&e.to))
        .count();
    (nodes, edges)
}

impl BlockFacts {
    /// Counts an outline by the record's rule: a sequence diagram's nodes are
    /// its participants and its edges its messages, and each unread statement
    /// counts as one node and one edge so that skipping it cannot hide size.
    #[must_use]
    pub fn of(outline: &Outline) -> Self {
        let (nodes, edges) = if outline.family == Key::Sequence {
            (outline.participants.len(), outline.messages.len())
        } else {
            (outline.nodes.len(), outline.edges.len())
        };
        let unread = count(outline.unread.len());
        let nodes = count(nodes).saturating_add(unread);
        let edges = count(edges).saturating_add(unread);
        let rows = count(outline.members.len());
        let (model_nodes, model_edges) = if outline.family == Key::State {
            let (n, e) = state_root_counts(outline);
            (
                count(n).saturating_add(unread),
                count(e).saturating_add(unread),
            )
        } else {
            (nodes, edges)
        };
        Self {
            nodes,
            edges,
            model_nodes,
            model_edges,
            rows,
            cost: u64::from(nodes) * u64::from(edges),
            weight: nodes.saturating_add(edges).saturating_add(rows),
        }
    }
}
