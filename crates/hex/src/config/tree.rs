//! The key tree the sections read: dotted keys normalised into nested maps,
//! each leaf carrying its value, line and the keys as written, and
//! the legacy renames of vocabularies v1 to v4 applied on the way in.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::ctx::{Level, Resolver};
use super::int::Int;
use super::vocab::{renamed_model, shifted_tier};
use super::yaml::{Dup, Lines, Seg, YMap, Yaml};

/// A scalar or list value with the line and the key path it was written at.
#[derive(Debug, Clone)]
pub(super) struct Leaf {
    pub(super) value: Yaml,
    pub(super) line: usize,
    /// The keys as written (a dotted key stays one segment).
    pub(super) raw: Vec<Seg>,
}

/// A map node; `line` is its own key's line, `None` for a map made from an empty value.
#[derive(Debug, Clone, Default)]
pub(super) struct MapNode {
    entries: Vec<(String, Node)>,
    pub(super) line: Option<usize>,
}

#[derive(Debug, Clone)]
pub(super) enum Node {
    Leaf(Leaf),
    Map(MapNode),
}

impl MapNode {
    pub(super) fn new(line: Option<usize>) -> Self {
        Self {
            entries: Vec::new(),
            line,
        }
    }

    pub(super) fn get(&self, key: &str) -> Option<&Node> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, n)| n)
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut Node> {
        self.entries
            .iter_mut()
            .find(|(k, _)| k == key)
            .map(|(_, n)| n)
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&str, &Node)> {
        self.entries.iter().map(|(k, n)| (k.as_str(), n))
    }

    /// Replaces the node in place, or appends it.
    pub(super) fn set(&mut self, key: &str, node: Node) {
        match self.get_mut(key) {
            Some(slot) => *slot = node,
            None => self.entries.push((key.to_string(), node)),
        }
    }
}

impl Node {
    pub(super) fn line(&self) -> Option<usize> {
        match self {
            Self::Leaf(leaf) => Some(leaf.line),
            Self::Map(map) => map.line,
        }
    }
}

impl Leaf {
    /// A leaf holding nothing: `{}` or an empty value.
    pub(super) fn is_empty_value(&self) -> bool {
        is_empty_value(&self.value)
    }
}

/// Python's `value in ({}, None)`.
pub(super) fn is_empty_value(value: &Yaml) -> bool {
    match value {
        Yaml::Null => true,
        Yaml::Map(map) => map.is_empty(),
        _ => false,
    }
}

/// Python's `_dot`: the path joined by dots.
pub(super) fn dot<S: AsRef<str>>(path: &[S]) -> String {
    path.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(".")
}

/// Python's `_first_leaf`: the path and line of the first leaf below `node`.
pub(super) fn first_leaf(node: &Node, mut path: Vec<String>) -> (Vec<String>, Option<usize>) {
    match node {
        Node::Leaf(leaf) => (path, Some(leaf.line)),
        Node::Map(map) => match map.iter().next() {
            Some((key, child)) => {
                path.push(key.to_string());
                first_leaf(child, path)
            }
            None => (path, map.line),
        },
    }
}

/// Files `value` at `segs`, as Python's `_insert`: a scalar and a map under one key keep the map, a leaf written twice keeps the later.
fn insert(ctx: &mut Resolver, tree: &mut MapNode, segs: &[String], leaf: Leaf) {
    let Some((last, parents)) = segs.split_last() else {
        return;
    };
    let line = leaf.line;
    let mut node = tree;
    for (i, seg) in parents.iter().enumerate() {
        match node.get(seg) {
            Some(Node::Leaf(stale)) => {
                let at = dot(segs.get(..=i).unwrap_or_default());
                ctx.bad(
                    &at,
                    Some(stale.line),
                    &format!("key '{at}' is declared as both a scalar and a map"),
                    &format!(
                        "keep one shape; the map (line {line}) was kept and the scalar dropped."
                    ),
                );
                node.set(seg, Node::Map(MapNode::new(Some(line))));
            }
            None => node.set(seg, Node::Map(MapNode::new(Some(line)))),
            Some(Node::Map(_)) => {}
        }
        node = match node.get_mut(seg) {
            Some(Node::Map(next)) => next,
            _ => return,
        };
    }
    let at = dot(segs);
    match node.get(last) {
        Some(Node::Map(_)) => {
            ctx.bad(
                &at,
                Some(line),
                &format!("key '{at}' is declared as both a scalar and a map"),
                &format!("keep one shape; the map was kept and the scalar (line {line}) dropped."),
            );
            return;
        }
        Some(Node::Leaf(cur)) if cur.value != leaf.value => {
            let how = if cur.raw == leaf.raw {
                "twice"
            } else {
                "both nested and flat"
            };
            ctx.warn(
                "config-key",
                &at,
                Some(line),
                format!(
                    "Error: duplicate key '{at}' declared as {how}. Fix: keep one spelling; the later one (line {line}) was used."
                ),
                Level::Error,
            );
        }
        _ => {}
    }
    node.set(last, Node::Leaf(leaf));
}

/// The legacy readings of a block written in vocabulary v1 to v4.
struct Legacy {
    written: Option<Int>,
    /// A tier segment of `tiers.*` or `workflows.*` was shifted up.
    tiers: bool,
    /// New `models.*` name to the retired name it was written as.
    models: HashMap<String, String>,
}

impl Legacy {
    fn at_most(&self, version: i64) -> bool {
        self.written
            .as_ref()
            .is_some_and(|w| w.cmp_i64(version) != Ordering::Greater)
    }

    /// Python's `fix`: `segs` as the current vocabulary spells them.
    fn fix(&mut self, segs: &[String]) -> Vec<String> {
        let mut out = segs.to_vec();
        if self.at_most(3)
            && matches!(
                segs.first().map(String::as_str),
                Some("tiers" | "workflows")
            )
            && segs.len() > 2
            && let Some(shifted) = segs.get(2).and_then(|t| shifted_tier(t))
            && let Some(slot) = out.get_mut(2)
        {
            *slot = shifted.to_string();
            self.tiers = true;
        }
        if self.at_most(4)
            && segs.len() == 2
            && segs.first().map(String::as_str) == Some("models")
            && let Some(old) = segs.get(1)
            && let Some(new) = renamed_model(old)
            && let Some(slot) = out.get_mut(1)
        {
            self.models.insert(new.to_string(), old.clone());
            *slot = new.to_string();
        }
        out
    }
}

struct Decl {
    line: usize,
    raw: Vec<Seg>,
    segs: Vec<String>,
    value: Yaml,
}

/// Python's `walk_full`: every non-empty mapping becomes a container, every
/// other value a declaration at the dotted path it was written under.
fn walk(
    data: &YMap,
    lines: &Lines,
    raw: &[Seg],
    prefix: &[String],
    decls: &mut Vec<Decl>,
    conts: &mut Vec<(Vec<String>, usize)>,
) {
    for (key, value) in data.iter() {
        let mut rp = raw.to_vec();
        rp.push(Seg::Key(key.clone()));
        let mut segs = prefix.to_vec();
        segs.extend(key.split('.').map(str::to_string));
        let line = lines.get(rp.as_slice()).copied().unwrap_or(0);
        match value {
            Yaml::Map(inner) if !inner.is_empty() => {
                conts.push((segs.clone(), line));
                walk(inner, lines, &rp, &segs, decls, conts);
            }
            _ => decls.push(Decl {
                line,
                raw: rp,
                segs,
                value: value.clone(),
            }),
        }
    }
}

/// The tree and the legacy `models.*` renames of one parsed block.
pub(super) struct Built {
    pub(super) tree: MapNode,
    /// New name to the retired one.
    pub(super) legacy_models: HashMap<String, String>,
}

/// Python's `_build`: duplicate-key warnings, then the tree, then the
/// vocabulary announcement when a tier segment was shifted.
pub(super) fn build(ctx: &mut Resolver, data: &YMap, lines: &Lines, dups: &[Dup]) -> Built {
    for (path, line) in dups {
        let at = dot(&path.iter().map(ToString::to_string).collect::<Vec<_>>());
        ctx.warn(
            "config-key",
            &at,
            Some(*line),
            format!(
                "Error: duplicate key '{at}' declared twice. Fix: keep one; the later one (line {line}) was used."
            ),
            Level::Error,
        );
    }
    let mut legacy = Legacy {
        written: ctx.written.clone(),
        tiers: false,
        models: HashMap::new(),
    };
    let (mut decls, mut conts) = (Vec::new(), Vec::new());
    walk(data, lines, &[], &[], &mut decls, &mut conts);
    // sorted() is stable: the line, then the order of declaration.
    decls.sort_by_key(|d| d.line);
    let mut tree = MapNode::default();
    for decl in decls {
        let segs = legacy.fix(&decl.segs);
        insert(
            ctx,
            &mut tree,
            &segs,
            Leaf {
                value: decl.value,
                line: decl.line,
                raw: decl.raw,
            },
        );
    }
    for (segs, line) in conts {
        // a map's line is its own key's, not its first child's
        let mut node = Some(&mut tree);
        for seg in legacy.fix(&segs) {
            node = match node.and_then(|n| n.get_mut(&seg)) {
                Some(Node::Map(next)) => Some(next),
                _ => None,
            };
        }
        if let Some(map) = node {
            map.line = Some(line);
        }
    }
    if legacy.tiers {
        let written = ctx.written_text();
        ctx.announcements.push(format!(
            "hex.md config is vocabulary v{written}: every tier segment of tiers.* and workflows.* is read one step up (low -> medium, medium -> high, high -> xhigh); the block is not rewritten."
        ));
    }
    Built {
        tree,
        legacy_models: legacy.models,
    }
}
