//! What the class and ER readers share: boxes with member rows, relations
//! between them and the groups that hold them, each collection within its
//! bound.

use std::collections::BTreeMap;

use super::{label_lines, ordinal, within};
use crate::console::diagram::model::{
    Accent, Edge, Group, Head, LineStyle, Member, MemberKind, Node, NodeKind, Outline,
};
use crate::console::diagram::types::{CAPS, Key};

/// An edge before it is numbered.
pub(super) struct Link<'a> {
    pub(super) from: &'a str,
    pub(super) to: &'a str,
    pub(super) label: Option<&'a str>,
    pub(super) style: LineStyle,
    pub(super) tail: Head,
    pub(super) head: Head,
    pub(super) from_count: Option<&'a str>,
    pub(super) to_count: Option<&'a str>,
}

/// An outline under construction.
pub(super) struct Boxes {
    pub(super) outline: Outline,
    kind: NodeKind,
    /// Node id to its entry in `Outline::nodes`.
    index: BTreeMap<String, usize>,
    /// Rows kept per owner.
    rows: BTreeMap<String, usize>,
    /// Open groups, outermost first: id and entry, none past the bound.
    open: Vec<(String, Option<usize>)>,
}

impl Boxes {
    pub(super) fn new(family: Key, kind: NodeKind) -> Self {
        Self {
            outline: Outline {
                family,
                ..Outline::default()
            },
            kind,
            index: BTreeMap::new(),
            rows: BTreeMap::new(),
            open: Vec::new(),
        }
    }

    pub(super) fn has(&self, id: &str) -> bool {
        self.index.contains_key(id)
    }

    /// Adds `id` when new, to the innermost open group; false past the bound.
    pub(super) fn node(&mut self, id: &str, line: u32) -> bool {
        if self.has(id) {
            return true;
        }
        let nodes = &mut self.outline.nodes;
        if !within(nodes.len(), CAPS.nodes) {
            return false;
        }
        nodes.push(Node {
            ordinal: ordinal(nodes.len()),
            id: id.to_owned(),
            label: vec![id.to_owned()],
            kind: self.kind,
            accent: Accent::None,
            line,
        });
        self.index.insert(id.to_owned(), nodes.len() - 1);
        let group = self.open.last().and_then(|(_, slot)| *slot);
        if let Some(group) = group.and_then(|slot| self.outline.groups.get_mut(slot)) {
            group.members.push(id.to_owned());
        }
        true
    }

    pub(super) fn label(&mut self, id: &str, label: &str) {
        let slot = self.index.get(id).copied();
        if let Some(node) = slot.and_then(|slot| self.outline.nodes.get_mut(slot)) {
            node.label = label_lines(label);
        }
    }

    /// Adds a row to `owner`, a node already added; at most one past the
    /// per-box cap.
    pub(super) fn member(
        &mut self,
        owner: &str,
        kind: MemberKind,
        text: &str,
        keys: Vec<String>,
        line: u32,
    ) {
        if !self.has(owner) {
            return;
        }
        let kept = self.rows.entry(owner.to_owned()).or_default();
        if !within(*kept, CAPS.members) {
            return;
        }
        *kept += 1;
        let members = &mut self.outline.members;
        members.push(Member {
            ordinal: ordinal(members.len()),
            owner: owner.to_owned(),
            kind,
            text: text.to_owned(),
            keys,
            line,
        });
    }

    pub(super) fn edge(&mut self, link: &Link<'_>, at: u32) {
        let edges = &mut self.outline.edges;
        if !within(edges.len(), CAPS.edges) {
            return;
        }
        edges.push(Edge {
            ordinal: ordinal(edges.len()),
            from: link.from.to_owned(),
            to: link.to.to_owned(),
            label: link
                .label
                .filter(|label| !label.is_empty())
                .map(str::to_owned),
            style: link.style,
            tail: link.tail,
            head: link.head,
            from_count: link.from_count.map(str::to_owned),
            to_count: link.to_count.map(str::to_owned),
            line: at,
        });
    }

    /// The id of the innermost open group.
    pub(super) fn parent(&self) -> Option<&str> {
        self.open.last().map(|(id, _)| id.as_str())
    }

    pub(super) fn open(&mut self, id: &str, title: &str, line: u32) {
        let depth = ordinal(self.open.len());
        let groups = &mut self.outline.groups;
        let slot = within(groups.len(), CAPS.groups).then(|| {
            groups.push(Group {
                ordinal: ordinal(groups.len()),
                id: id.to_owned(),
                title: title.to_owned(),
                members: Vec::new(),
                depth,
                line,
            });
            groups.len() - 1
        });
        self.open.push((id.to_owned(), slot));
    }

    /// Closes the innermost group; false when none is open.
    pub(super) fn close(&mut self) -> bool {
        self.open.pop().is_some()
    }

    pub(super) fn depth(&self) -> usize {
        self.open.len()
    }
}
