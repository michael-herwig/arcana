//! The plan DAG: grid placement, critical path and the edge layer as SVG.

use std::collections::{BTreeMap, BTreeSet};

use super::grid::grid;
use super::svg::esc;
use super::{Dag, DagNode};
use crate::console::model::{PlanGraph, WorkState};

/// Above this many nodes only the table shows; the edge layer would be noise.
const MAX_DRAWN: usize = 200;

/// Whether a graph of `nodes` nodes gets its edge layer.
pub(super) const fn draws(nodes: usize) -> bool {
    nodes <= MAX_DRAWN
}

pub(super) fn lay_out(graph: &PlanGraph) -> Dag {
    let mut slot: BTreeMap<&str, usize> = BTreeMap::new();
    for (n, node) in graph.nodes.iter().enumerate() {
        slot.entry(node.id.as_str()).or_insert(n);
    }
    let links: Vec<(usize, usize)> = graph
        .edges
        .iter()
        .filter_map(|[from, to]| Some((*slot.get(from.as_str())?, *slot.get(to.as_str())?)))
        .collect();
    let cells = grid(graph.nodes.len(), &links);

    let on_path: BTreeSet<&str> = graph.critical_path.iter().map(String::as_str).collect();
    let mut nodes: Vec<DagNode> = graph
        .nodes
        .iter()
        .zip(&cells)
        .map(|(node, &(col, row))| DagNode {
            id: node.id.clone(),
            title: node.title.clone(),
            state: node.state,
            col,
            row,
            critical: on_path.contains(node.id.as_str()),
        })
        .collect();
    let svg = draws(nodes.len()).then(|| edge_layer(graph, &slot, &nodes));
    nodes.sort_by_key(|n| (n.col, n.row));
    Dag { svg, nodes }
}

/// The `hex-dag` rule for an edge's `data-s`, from its two end states.
fn edge_state(from: WorkState, to: WorkState) -> &'static str {
    match (from, to) {
        (WorkState::Failed, _) => "block",
        (WorkState::Merged | WorkState::Done, WorkState::Active) => "feed",
        (WorkState::Merged | WorkState::Done, WorkState::Pending | WorkState::Parked) => "wait",
        (WorkState::Merged | WorkState::Done, _) => "done",
        _ => "wait",
    }
}

/// `nodes` is in `graph.nodes` order here, so `slot` indexes it.
fn edge_layer(graph: &PlanGraph, slot: &BTreeMap<&str, usize>, nodes: &[DagNode]) -> String {
    let critical: BTreeSet<(&str, &str)> = graph
        .critical_path
        .iter()
        .zip(graph.critical_path.iter().skip(1))
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let cols = nodes.iter().map(|n| n.col + 1).max().unwrap_or(1);
    let rows = nodes.iter().map(|n| n.row + 1).max().unwrap_or(1);
    let paths = graph
        .edges
        .iter()
        .filter_map(|[from, to]| {
            let a = nodes.get(*slot.get(from.as_str())?)?;
            let b = nodes.get(*slot.get(to.as_str())?)?;
            // A self-edge has no line to draw.
            (a.id != b.id).then_some((a, b))
        })
        .map(|(a, b)| {
            let mark = if critical.contains(&(a.id.as_str(), b.id.as_str())) {
                " data-critical"
            } else {
                ""
            };
            let line = if a.row == b.row {
                format!("M{}.5 {}.5H{}.5", a.col, a.row, b.col)
            } else {
                format!("M{}.5 {}.5L{}.5 {}.5", a.col, a.row, b.col, b.row)
            };
            format!(
                "<path data-from=\"{}\" data-to=\"{}\" data-s=\"{}\"{mark} d=\"{line}\" fill=\"none\"/>",
                esc(&a.id),
                esc(&b.id),
                edge_state(a.state, b.state),
            )
        })
        .collect::<Vec<_>>()
        .concat();
    // shortcut: an edge over several layers is a straight line that may cross
    // the nodes between; upgrade to routed paths when plans get that deep.
    format!(
        "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 {cols} {rows}\" preserveAspectRatio=\"none\">{paths}</svg>"
    )
}

#[cfg(test)]
mod draws_tests {
    use super::*;
    use crate::console::model::PlanNode;

    #[test]
    fn draws_matches_whether_the_layout_returns_an_edge_layer() {
        for count in [1, 199, 200, 201] {
            let graph = PlanGraph {
                nodes: (0..count)
                    .map(|n| PlanNode {
                        id: format!("P{n}"),
                        title: String::new(),
                        state: WorkState::Pending,
                        wave: 0,
                    })
                    .collect(),
                ..PlanGraph::default()
            };
            assert_eq!(lay_out(&graph).svg.is_some(), draws(count), "{count}");
        }
    }
}
