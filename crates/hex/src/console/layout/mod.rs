//! Server-side layout: the layered plan DAG, written as SVG through the same
//! allowlist as the renderer. The same input always gives the same bytes.

use serde::Serialize;

use super::model::{PlanGraph, WorkState};

mod dag;
mod grid;
mod svg;

/// A DAG node placed on the grid `hex-dag` positions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DagNode {
    /// The node id.
    pub id: String,
    /// The title shown on the node.
    pub title: String,
    /// The node's state.
    pub state: WorkState,
    /// Grid column (the layer).
    pub col: u32,
    /// Grid row inside the layer.
    pub row: u32,
    /// True on the critical path.
    pub critical: bool,
}

/// A laid-out DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Dag {
    /// The edge layer as SVG; `None` over 200 nodes, where only the table shows.
    pub svg: Option<String>,
    /// The nodes in topological order.
    pub nodes: Vec<DagNode>,
}

/// Whether [`dag`] draws the edge layer of a graph of `nodes` nodes.
#[must_use]
pub const fn draws(nodes: usize) -> bool {
    dag::draws(nodes)
}

/// Lays out `graph` in layers with the critical path marked.
///
/// The same graph always gives the same bytes. Over 200 nodes the edge layer
/// is left out and only the nodes come back.
#[must_use]
pub fn dag(graph: &PlanGraph) -> Dag {
    dag::lay_out(graph)
}
