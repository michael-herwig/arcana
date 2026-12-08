//! Contract tests of the server-side layout: the layered plan DAG, written as
//! SVG through the C-3084 allowlist. Each test names the contract it covers.

use hex::console::layout;
use hex::console::model::{PlanGraph, PlanNode, WorkState};
use regex::Regex;

fn node(id: &str, wave: u32, state: WorkState) -> PlanNode {
    PlanNode {
        id: id.to_owned(),
        title: format!("Title of {id}"),
        state,
        wave,
    }
}

fn edge(from: &str, to: &str) -> [String; 2] {
    [from.to_owned(), to.to_owned()]
}

/// P1 and P2 feed P3; P1 to P3 is the critical path.
fn small_graph() -> PlanGraph {
    PlanGraph {
        nodes: vec![
            node("P1", 1, WorkState::Done),
            node("P2", 1, WorkState::Active),
            node("P3", 2, WorkState::Pending),
        ],
        edges: vec![edge("P1", "P3"), edge("P2", "P3")],
        critical_path: vec!["P1".to_owned(), "P3".to_owned()],
    }
}

/// A chain of `count` nodes, one per wave.
fn chain(count: usize) -> PlanGraph {
    let ids: Vec<String> = (0..count).map(|n| format!("N{n}")).collect();
    PlanGraph {
        nodes: ids
            .iter()
            .enumerate()
            .map(|(n, id)| node(id, u32::try_from(n).unwrap_or(0), WorkState::Pending))
            .collect(),
        edges: ids
            .iter()
            .zip(ids.iter().skip(1))
            .map(|(from, to)| edge(from, to))
            .collect(),
        critical_path: ids,
    }
}

fn forbidden_in_svg(svg: &str) {
    for token in [
        "<text",
        "<tspan",
        "foreignObject",
        "<script",
        "<style",
        "href",
        "onclick",
    ] {
        assert!(!svg.contains(token), "{token} in {svg}");
    }
}

// --- C-3016: the DAG --------------------------------------------------------------

/// C-3016: nodes come in topological order and sit in layers: a node's
/// column is greater than every dependency's, nodes of one layer have
/// distinct rows.
#[test]
fn c3016_dag_nodes_are_in_topological_order_in_layers() {
    let dag = layout::dag(&small_graph());
    let ids: Vec<&str> = dag.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids.len(), 3, "{ids:?}");
    let pos = |id: &str| {
        ids.iter()
            .position(|x| *x == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    assert!(pos("P1") < pos("P3") && pos("P2") < pos("P3"), "{ids:?}");
    let by = |id: &str| {
        dag.nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    assert!(by("P3").col > by("P1").col && by("P3").col > by("P2").col);
    assert_eq!(by("P1").col, by("P2").col);
    assert_ne!(by("P1").row, by("P2").row);
}

/// C-3016: titles and states pass through; the critical path is marked on
/// its nodes, and only on them.
#[test]
fn c3016_dag_carries_titles_states_and_the_critical_path() {
    let dag = layout::dag(&small_graph());
    let by = |id: &str| {
        dag.nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    assert_eq!(by("P2").title, "Title of P2");
    assert_eq!(by("P2").state, WorkState::Active);
    assert!(by("P1").critical && by("P3").critical);
    assert!(!by("P2").critical);
}

/// C-3016: the same input gives the same bytes, every time.
#[test]
fn c3016_dag_is_deterministic() {
    let first = layout::dag(&small_graph());
    for _ in 0..5 {
        assert_eq!(layout::dag(&small_graph()), first);
    }
    assert_eq!(first.svg, layout::dag(&small_graph()).svg);
}

/// C-3016, C-3084: the edge layer is SVG paths from node to node, marks the
/// critical edge, and carries no text, script, style or link.
#[test]
fn c3016_dag_svg_has_edges_and_no_forbidden_markup() {
    let dag = layout::dag(&small_graph());
    let svg = dag.svg.unwrap_or_else(|| panic!("a 3 node DAG has an svg"));
    assert!(svg.contains("<svg"), "{svg}");
    assert_eq!(svg.matches("<path").count(), 2, "{svg}");
    assert!(
        svg.contains("data-from=\"P1\"") && svg.contains("data-to=\"P3\""),
        "{svg}"
    );
    assert!(svg.contains("data-from=\"P2\""), "{svg}");
    let critical = Regex::new(
        r#"<path[^>]*data-from="P1"[^>]*data-critical|<path[^>]*data-critical[^>]*data-from="P1""#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(critical.is_match(&svg), "{svg}");
    forbidden_in_svg(&svg);
}

/// C-3084: hostile node ids and titles never reach the SVG as markup.
#[test]
fn c3084_dag_svg_escapes_hostile_ids() {
    let graph = PlanGraph {
        nodes: vec![
            node("A\"><script>x()</script>", 1, WorkState::Pending),
            node("B", 2, WorkState::Pending),
        ],
        edges: vec![edge("A\"><script>x()</script>", "B")],
        critical_path: Vec::new(),
    };
    let svg = layout::dag(&graph).svg.unwrap_or_else(|| panic!("an svg"));
    assert!(!svg.contains("<script"), "{svg}");
    assert!(!svg.contains("\"><script"), "{svg}");
}

/// C-3016: at 200 nodes the SVG is still drawn; over 200 only the table
/// (no SVG) remains, and the nodes are still returned.
#[test]
fn c3016_dag_over_200_nodes_has_no_svg() {
    assert!(layout::dag(&chain(200)).svg.is_some());
    let big = layout::dag(&chain(201));
    assert!(big.svg.is_none());
    assert_eq!(big.nodes.len(), 201);
}

/// C-3016: an empty graph lays out to no nodes without a fault.
#[test]
fn c3016_an_empty_graph_has_no_nodes() {
    let dag = layout::dag(&PlanGraph::default());
    assert_eq!(dag.nodes, []);
}
