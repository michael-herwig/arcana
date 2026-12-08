//! Contract tests of the source reader and the checks on its outline, from
//! `adr_0035`: expected outlines over the corpus fixtures per family, the
//! caps and counts, and `reader_differential`, which compares the reader
//! with Mermaid's own parsed model through the oracle package.
//!
//! Contracts: C-3588, C-3589.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use hex::console::diagram::model::{
    Accent, BlockFacts, Head, LineStyle, MemberKind, Node, NodeKind, Outline, Preflighted, Refusal,
    RefusalKind,
};
use hex::console::diagram::types::{self, CAPS, DrawBudget, Key};
use hex::console::diagram::{self, check, reader};

fn preflighted(text: &str) -> Preflighted {
    Preflighted {
        text: text.to_owned(),
        line_map: (1..).take(text.lines().count()).collect(),
        ..Preflighted::default()
    }
}

fn read(text: &str) -> Outline {
    reader::read(&preflighted(text))
}

/// One past a cap: the most entries the reader keeps of one kind.
fn cap(limit: u32) -> usize {
    usize::try_from(limit).map_or(usize::MAX, |limit| limit + 1)
}

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/diagrams")
}

fn fixture(name: &str) -> Outline {
    let path = corpus().join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    read(&text)
}

/// One line per node, edge and group, so an expected outline reads as text.
fn sketch(outline: &Outline) -> Vec<String> {
    let mut lines = Vec::new();
    for node in &outline.nodes {
        lines.push(format!(
            "node {} {:?} {:?} {}",
            node.id,
            node.kind,
            node.accent,
            node.label.join("|")
        ));
    }
    for edge in &outline.edges {
        let mut line = format!(
            "edge {}>{} {:?} {:?} {:?}",
            edge.from, edge.to, edge.style, edge.tail, edge.head
        );
        if let Some(label) = &edge.label {
            line = format!("{line} {label}");
        }
        lines.push(line);
    }
    for group in &outline.groups {
        lines.push(format!(
            "group {} {} d{} [{}]",
            group.id,
            group.title,
            group.depth,
            group.members.join(",")
        ));
    }
    lines
}

/// C-3588: a flowchart of one edge reads as two nodes and one edge.
#[test]
fn flowchart_reads_nodes_and_edges() {
    let preflighted = Preflighted {
        text: "flowchart TD\n  A --> B\n".to_owned(),
        line_map: vec![1, 2, 3],
        ..Preflighted::default()
    };
    let outline = reader::read(&preflighted);
    assert_eq!((outline.nodes.len(), outline.edges.len()), (2, 1));
}

/// C-3588: both header words and every direction select the flowchart reader.
#[test]
fn flowchart_reads_every_header_and_direction() {
    for header in [
        "flowchart TD",
        "flowchart TB",
        "flowchart BT",
        "flowchart LR",
        "flowchart RL",
        "flowchart",
        "graph TD",
        "graph LR",
        "graph RL;",
    ] {
        let outline = read(&format!("{header}\n  A --> B\n"));
        assert_eq!(outline.family, Key::Flowchart, "{header}");
        assert_eq!(
            sketch(&outline),
            [
                "node A Process None A",
                "node B Process None B",
                "edge A>B Solid None Arrow",
            ],
            "{header}"
        );
    }
}

/// C-3588: each bracket shape gives its kind and its label, the id stays apart.
#[test]
fn flowchart_reads_each_bracket_shape() {
    for (file, kind, label) in [
        ("docs/flowchart-01.mmd", NodeKind::Process, "This ❤ Unicode"),
        (
            "docs/flowchart-05.mmd",
            NodeKind::Rounded,
            "This is the text in the box",
        ),
        (
            "docs/flowchart-06.mmd",
            NodeKind::Stadium,
            "This is the text in the box",
        ),
        (
            "docs/flowchart-07.mmd",
            NodeKind::Process,
            "This is the text in the box",
        ),
        ("docs/flowchart-08.mmd", NodeKind::Database, "Database"),
        (
            "docs/flowchart-09.mmd",
            NodeKind::Circle,
            "This is the text in the circle",
        ),
        (
            "docs/flowchart-10.mmd",
            NodeKind::Process,
            "This is the text in the box",
        ),
        (
            "docs/flowchart-11.mmd",
            NodeKind::Decision,
            "This is the text in the box",
        ),
        (
            "docs/flowchart-12.mmd",
            NodeKind::Process,
            "This is the text in the box",
        ),
        (
            "docs/flowchart-13.mmd",
            NodeKind::Process,
            "This is the text in the box",
        ),
        (
            "docs/flowchart-14.mmd",
            NodeKind::Process,
            "This is the text in the box",
        ),
        ("docs/flowchart-15.mmd", NodeKind::Process, "Christmas"),
        ("docs/flowchart-16.mmd", NodeKind::Process, "Go shopping"),
        (
            "docs/flowchart-17.mmd",
            NodeKind::Circle,
            "This is the text in the circle",
        ),
        (
            "docs/flowchart-39.mmd",
            NodeKind::Process,
            "This is the (text) in the box",
        ),
    ] {
        let outline = fixture(file);
        let [node] = outline.nodes.as_slice() else {
            panic!("{file}: {:?}", outline.nodes);
        };
        assert_eq!(
            (node.kind, node.label.as_slice(), outline.unread.len()),
            (kind, [label.to_owned()].as_slice(), 0),
            "{file}"
        );
        assert!(
            ["id", "id1", "A", "B"].contains(&node.id.as_str()),
            "{file}"
        );
        assert_eq!(node.line, 2, "{file}");
    }
}

/// C-3588: line styles, heads at both ends, and edge labels in both forms.
#[test]
fn flowchart_reads_line_styles_heads_and_labels() {
    use Head::{Arrow, Circle, Cross};
    use LineStyle::{Dotted, Solid, Thick};
    let none = Head::None;
    for (file, style, tail, head, label) in [
        ("docs/flowchart-18.mmd", Solid, none, Arrow, None),
        ("docs/flowchart-19.mmd", Solid, none, none, None),
        (
            "docs/flowchart-20.mmd",
            Solid,
            none,
            none,
            Some("This is the text!"),
        ),
        (
            "docs/flowchart-21.mmd",
            Solid,
            none,
            none,
            Some("This is the text"),
        ),
        ("docs/flowchart-22.mmd", Solid, none, Arrow, Some("text")),
        ("docs/flowchart-23.mmd", Solid, none, Arrow, Some("text")),
        ("docs/flowchart-24.mmd", Dotted, none, Arrow, None),
        ("docs/flowchart-25.mmd", Dotted, none, Arrow, Some("text")),
        ("docs/flowchart-26.mmd", Thick, none, Arrow, None),
        ("docs/flowchart-27.mmd", Thick, none, Arrow, Some("text")),
        ("docs/flowchart-28.mmd", Solid, none, none, None),
        ("docs/flowchart-33.mmd", Solid, none, Arrow, None),
        ("docs/flowchart-34.mmd", Solid, none, Circle, None),
        ("docs/flowchart-35.mmd", Solid, none, Cross, None),
    ] {
        let outline = fixture(file);
        let [edge] = outline.edges.as_slice() else {
            panic!("{file}: {:?}", outline.edges);
        };
        assert_eq!((edge.from.as_str(), edge.to.as_str()), ("A", "B"), "{file}");
        assert_eq!(
            (edge.style, edge.tail, edge.head, edge.label.as_deref()),
            (style, tail, head, label),
            "{file}"
        );
        assert_eq!(
            (outline.nodes.len(), outline.unread.len()),
            (2, 0),
            "{file}"
        );
    }
    assert_eq!(
        sketch(&fixture("docs/flowchart-36.mmd"))[4..],
        [
            "edge A>B Solid Circle Circle",
            "edge B>C Solid Arrow Arrow",
            "edge C>D Solid Cross Cross",
        ]
    );
}

/// C-3588: chains and `&` lists give one edge per pair, in source order.
#[test]
fn flowchart_reads_chains_and_ampersands() {
    assert_eq!(
        sketch(&fixture("docs/flowchart-29.mmd")),
        [
            "node A Process None A",
            "node B Process None B",
            "node C Process None C",
            "edge A>B Solid None Arrow text",
            "edge B>C Solid None Arrow text2",
        ]
    );
    let pairs = |file: &str| -> Vec<String> {
        fixture(file)
            .edges
            .iter()
            .map(|e| format!("{}>{}", e.from, e.to))
            .collect()
    };
    assert_eq!(pairs("docs/flowchart-30.mmd"), ["a>b", "a>c", "b>d", "c>d"]);
    assert_eq!(pairs("docs/flowchart-31.mmd"), ["A>C", "A>D", "B>C", "B>D"]);
    let outline = fixture("docs/flowchart-31.mmd");
    let ids: Vec<&str> = outline.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["A", "B", "C", "D"]);
}

/// C-3588: `adr_0009`'s chain keeps the pipe label on its first edge only,
/// and a later declaration names a node an earlier edge only referenced.
#[test]
fn flowchart_reads_adr_0009_chain() {
    let outline = fixture("repo/agents-adrs-adr-0009-system-design-351.mmd");
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    let at_13: Vec<String> = outline
        .edges
        .iter()
        .filter(|e| e.line == 13)
        .map(|e| format!("{}>{} {:?}", e.from, e.to, e.label))
        .collect();
    assert_eq!(at_13, ["RV>V2 Some(\"yes\")", "V2>G None"]);
    let node = |id: &str| outline.nodes.iter().find(|n| n.id == id).unwrap();
    assert_eq!(node("V2").label, ["Re-verify once"]);
    assert_eq!((node("G").kind, node("G").line), (NodeKind::Process, 13));
    assert_eq!(node("G").label, ["GATE — one approval, every rung"]);
    assert_eq!(node("RV").kind, NodeKind::Decision);
    assert_eq!(outline.edges.len(), 41);
    let ordinals: Vec<u32> = outline.edges.iter().map(|e| e.ordinal).collect();
    assert_eq!(ordinals, (1..=41).collect::<Vec<u32>>());
}

/// C-3588: subgraphs with id, title, depth and direct members.
#[test]
fn flowchart_reads_subgraphs() {
    let groups = sketch(&fixture("docs/flowchart-04.mmd"));
    assert_eq!(
        groups[groups.len() - 3..],
        [
            "group Client Client d1 [UI,Cache]",
            "group Services Services d1 [API,Auth,Orders]",
            "group Storage Storage d1 [DB]",
        ]
    );
    let outline = read(concat!(
        "flowchart TD\n",
        "  subgraph outer[\"Outer box\"]\n",
        "    A --> B\n",
        "    subgraph inner[Inner]\n",
        "      direction LR\n",
        "      C\n",
        "      B --> C\n",
        "    end\n",
        "    D\n",
        "  end\n",
        "  subgraph Two words\n",
        "    E\n",
        "  end\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sketch(&outline)[outline.nodes.len() + outline.edges.len()..],
        [
            "group outer Outer box d1 [A,D]",
            "group inner Inner d2 [C,B]",
            "group subGraph2 Two words d1 [E]",
        ]
    );
    let lines: Vec<u32> = outline.groups.iter().map(|g| g.line).collect();
    assert_eq!(lines, [2, 4, 11]);
}

/// C-3588: `:::human` and `:::agent` set the accent; label lines split at
/// `<br>` in every spelling; quotes around a label are not part of it.
#[test]
fn flowchart_reads_accents_and_label_lines() {
    assert_eq!(
        sketch(&fixture("note/flowchart-01.mmd")),
        [
            "node Q Process Human Decision card",
            "node G Decision None Signed?",
            "node A Process Agent Agent resumes",
            "edge Q>G Solid None Arrow answer",
            "edge G>A Solid None Arrow yes",
            "edge G>Q Dotted None Arrow no",
            "group console Console d1 [Q]",
        ]
    );
    let outline = read("flowchart LR\n  A[\"one<br>two<BR/>three<br />four\"] --> B[a<br/>b]\n");
    assert_eq!(outline.nodes[0].label, ["one", "two", "three", "four"]);
    assert_eq!(outline.nodes[1].label, ["a", "b"]);
    let quoted = fixture("note/flowchart-03.mmd");
    let labels: Vec<Option<&str>> = quoted.edges.iter().map(|e| e.label.as_deref()).collect();
    assert_eq!(
        labels,
        [
            Some("MCP over stdio"),
            Some("HTTP and WebSocket"),
            Some("reads, answers")
        ]
    );
    assert_eq!(quoted.nodes[0].label, ["Developer [Person]"]);
}

/// C-3588: a bare reference takes its id as its label until a declaration
/// names it; node lines are those of the first mention.
#[test]
fn flowchart_reads_ids_against_labels() {
    let outline = read("flowchart TD\n  A --> B\n  B[Later]\n  A\n");
    assert_eq!(
        sketch(&outline),
        [
            "node A Process None A",
            "node B Process None Later",
            "edge A>B Solid None Arrow",
        ]
    );
    let lines: Vec<u32> = outline.nodes.iter().map(|n| n.line).collect();
    assert_eq!(lines, [2, 2]);
}

/// C-3588, S-3568 (reader half): a statement the reader does not know is
/// unread with its line, never guessed at, and the rest still reads.
#[test]
fn flowchart_keeps_unknown_statements_unread() {
    let outline = read(concat!(
        "flowchart TD\n",
        "  A --> B\n",
        "  style A fill:#f00\n",
        "  B --> ??? what\n",
        "  C:::other\n",
        "  end\n",
        "  D; E ->> F\n",
    ));
    let unread: Vec<(u32, &str)> = outline
        .unread
        .iter()
        .map(|u| (u.line, u.text.as_str()))
        .collect();
    assert_eq!(
        unread,
        [
            (3, "style A fill:#f00"),
            (4, "B --> ??? what"),
            (5, "C:::other"),
            (6, "end"),
            (7, "E ->> F"),
        ]
    );
    let ids: Vec<&str> = outline.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["A", "B", "D"]);
}

/// C-3588: lifted and comment lines are no statements; `;` separates them.
#[test]
fn flowchart_skips_comments_and_accessibility_lines() {
    let outline = read(concat!(
        "%% leading comment\n",
        "graph LR; A --> B; B --> C\n",
        "  accTitle: Title\n",
        "  accDescr {\n",
        "    any --> text\n",
        "  }\n",
        "  %% link A https://example.invalid\n",
        "  C[\"semi; colon\"] --> D\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(outline.edges.len(), 3);
    assert_eq!(outline.nodes[2].label, ["semi; colon"]);
}

/// C-3588: every flowchart fixture of the corpus reads with nothing unread,
/// ordinals in source order and every edge endpoint a node.
#[test]
fn flowchart_reads_every_corpus_fixture() {
    let mut read_count = 0;
    for set in ["docs", "note", "repo"] {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(corpus().join(set))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        paths.sort();
        for path in paths {
            let text = std::fs::read_to_string(&path).unwrap();
            if types::read_header(&text).map(|h| h.key) != Ok(Key::Flowchart) {
                continue;
            }
            let outline = read(&text);
            let name = path.display();
            assert!(outline.unread.is_empty(), "{name}: {:?}", outline.unread);
            assert!(!outline.nodes.is_empty(), "{name}");
            let ids: Vec<&str> = outline.nodes.iter().map(|n| n.id.as_str()).collect();
            for edge in &outline.edges {
                assert!(ids.contains(&edge.from.as_str()), "{name}: {edge:?}");
                assert!(ids.contains(&edge.to.as_str()), "{name}: {edge:?}");
            }
            let mut unique = ids.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), ids.len(), "{name}");
            let ordinals: Vec<u32> = outline.nodes.iter().map(|n| n.ordinal).collect();
            assert_eq!(
                ordinals,
                (1..=u32::try_from(ids.len()).unwrap()).collect::<Vec<_>>()
            );
            assert!(
                outline
                    .nodes
                    .iter()
                    .all(|n| n.label.iter().all(|l| !l.is_empty())),
                "{name}"
            );
            read_count += 1;
        }
    }
    assert_eq!(read_count, 79);
}

/// C-3588: the counts of the small corpus fixtures, node and edge.
#[test]
fn flowchart_counts_match_the_corpus() {
    for (file, nodes, edges) in [
        ("docs/flowchart-02.mmd", 2, 1),
        ("docs/flowchart-04.mmd", 6, 6),
        ("docs/flowchart-32.mmd", 4, 4),
        ("docs/flowchart-37.mmd", 5, 5),
        ("docs/flowchart-38.mmd", 5, 5),
        ("docs/flowchart-40.mmd", 2, 1),
        ("note/flowchart-02.mmd", 8, 8),
        ("note/flowchart-03.mmd", 4, 3),
    ] {
        let outline = fixture(file);
        assert_eq!(
            (outline.nodes.len(), outline.edges.len()),
            (nodes, edges),
            "{file}"
        );
    }
    let labels = fixture("docs/flowchart-38.mmd");
    let labels: Vec<Option<&str>> = labels.edges.iter().map(|e| e.label.as_deref()).collect();
    assert_eq!(labels, [None, Some("Yes"), None, None, Some("No")]);
}

/// C-3588: the reader stays within the caps on hostile input: an `&` product
/// past the edge cap, a deep subgraph nest and a long unread run never grow
/// the outline beyond one past each cap.
#[test]
fn flowchart_reader_is_bounded() {
    let side: Vec<String> = (0..300).map(|n| format!("n{n}")).collect();
    let product = format!(
        "flowchart TD\n  {} --> {}\n",
        side.join(" & "),
        side.join(" & ")
    );
    let outline = read(&product);
    assert!(outline.edges.len() <= cap(CAPS.edges));
    assert!(outline.nodes.len() <= cap(CAPS.nodes));
    let mut nest = String::from("flowchart TD\n");
    for n in 0..1000 {
        writeln!(nest, "subgraph g{n}").unwrap();
    }
    nest.push_str("A --> B\n");
    let outline = read(&nest);
    assert!(outline.groups.len() <= cap(CAPS.groups));
    let unread = format!("flowchart TD\n{}", "?? ;".repeat(5000));
    assert!(read(&unread).unread.len() <= cap(CAPS.nodes));
    for name in ["nesting-1000-flowchart.mmd", "many-edges-4-nodes-flood.mmd"] {
        let bytes = std::fs::read(corpus().join("hostile").join(name)).unwrap();
        let outline = read(&String::from_utf8_lossy(&bytes));
        assert!(outline.edges.len() <= cap(CAPS.edges), "{name}");
    }
}

/// One line per participant, message and frame of a sequence outline.
fn sequence_sketch(outline: &Outline) -> Vec<String> {
    let mut lines = Vec::new();
    for part in &outline.participants {
        let kind = if part.actor { "actor" } else { "participant" };
        lines.push(format!("{kind} {} {}", part.id, part.label));
    }
    for message in &outline.messages {
        lines.push(format!(
            "msg {}>{} {:?} {:?} {}",
            message.from, message.to, message.style, message.head, message.text
        ));
    }
    for frame in &outline.frames {
        lines.push(format!(
            "frame {:?} {} d{} {}-{}",
            frame.kind, frame.label, frame.depth, frame.first, frame.last
        ));
    }
    lines
}

/// C-3588: declared participants and actors keep their alias as the label;
/// a note counts as a message from and to the participants it stands over.
#[test]
fn sequence_reads_participants_actors_and_aliases() {
    let outline = fixture("docs/sequence-02.mmd");
    assert_eq!(outline.family, Key::Sequence);
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sequence_sketch(&outline),
        [
            "actor Customer Customer",
            "participant Web Web app",
            "participant API API gateway",
            "participant Bank Bank",
            "msg Customer>Web Solid Arrow Place order",
            "msg Web>API Solid Arrow POST /orders",
            "msg API>Bank Solid Arrow Authorise payment",
            "msg Bank>API Dotted Arrow Approved",
            "msg API>Web Dotted Arrow 201 Created",
            "msg Web>Customer Dotted Arrow Order confirmed",
            "msg Customer>Bank Solid None One order, one transaction",
        ]
    );
    let ordinals: Vec<u32> = outline.messages.iter().map(|m| m.ordinal).collect();
    assert_eq!(ordinals, (1..=7).collect::<Vec<u32>>());
    let lines: Vec<u32> = outline.participants.iter().map(|p| p.line).collect();
    assert_eq!(lines, [3, 4, 5, 6]);
    let created = fixture("docs/sequence-06.mmd");
    assert!(created.unread.is_empty(), "{:?}", created.unread);
    assert_eq!(
        sequence_sketch(&created)[..4],
        [
            "participant Alice Alice",
            "participant Bob Bob",
            "participant Carl Carl",
            "actor D Donald",
        ]
    );
    let label = fixture("docs/sequence-14.mmd");
    assert_eq!(label.participants[0].label, "Alice<br/>Johnson");
}

/// C-3588: a participant named only by a message or note is added at its
/// first mention; a later declaration with an alias names it.
#[test]
fn sequence_reads_implicit_participants() {
    let outline = read(concat!(
        "sequenceDiagram\n",
        "  Alice->>John: Hi\n",
        "  Note left of Zed: aside\n",
        "  participant John as John Doe\n",
        "  actor Alice\n",
        "  my-service->>John: wrap:Hello\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sequence_sketch(&outline),
        [
            "participant Alice Alice",
            "participant John John Doe",
            "participant Zed Zed",
            "participant my-service my-service",
            "msg Alice>John Solid Arrow Hi",
            "msg Zed>Zed Solid None aside",
            "msg my-service>John Solid Arrow Hello",
        ]
    );
    let lines: Vec<u32> = outline.participants.iter().map(|p| p.line).collect();
    assert_eq!(lines, [2, 2, 3, 6]);
}

/// C-3588: each arrow Mermaid reads gives its line and head; activation
/// marks and central connections are not part of an id.
#[test]
fn sequence_reads_each_arrow() {
    let outline = read(concat!(
        "sequenceDiagram\n",
        "  A->B: open\n",
        "  A-->B: dotted open\n",
        "  A->>B: solid\n",
        "  A-->>B: dotted\n",
        "  A<<->>B: both\n",
        "  A<<-->>B: both dotted\n",
        "  A-xB: cross\n",
        "  A--xB: dotted cross\n",
        "  A-)B: async\n",
        "  A--)B: dotted async\n",
        "  A->>+B: on\n",
        "  B-->>-A: off\n",
        "  A()->>()B: central\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sequence_sketch(&outline)[2..],
        [
            "msg A>B Solid None open",
            "msg A>B Dotted None dotted open",
            "msg A>B Solid Arrow solid",
            "msg A>B Dotted Arrow dotted",
            "msg A>B Solid Arrow both",
            "msg A>B Dotted Arrow both dotted",
            "msg A>B Solid Cross cross",
            "msg A>B Dotted Cross dotted cross",
            "msg A>B Solid Open async",
            "msg A>B Dotted Open dotted async",
            "msg A>B Solid Arrow on",
            "msg B>A Dotted Arrow off",
            "msg A>B Solid Arrow central",
        ]
    );
    assert_eq!(outline.participants.len(), 2);
}

/// C-3588: activation lines and marks are read and add no message, as in
/// Mermaid's model; `autonumber`, `title` and `destroy` add nothing.
#[test]
fn sequence_reads_activations_without_counting_them() {
    for (file, messages) in [
        ("docs/sequence-08.mmd", 2),
        ("docs/sequence-09.mmd", 2),
        ("docs/sequence-10.mmd", 4),
    ] {
        let outline = fixture(file);
        assert!(outline.unread.is_empty(), "{file}: {:?}", outline.unread);
        assert_eq!(
            (outline.participants.len(), outline.messages.len()),
            (2, messages),
            "{file}"
        );
    }
    let outline = read(concat!(
        "sequenceDiagram\n",
        "  title: Calls\n",
        "  autonumber 10 5\n",
        "  A->>B: one\n",
        "  activate B\n",
        "  deactivate B\n",
        "  autonumber off\n",
        "  destroy B\n",
        "  A-xB: two\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(outline.messages.len(), 2);
}

/// C-3588: a note right of, left of or over one or two participants counts
/// as one message, as Mermaid's model counts it.
#[test]
fn sequence_reads_notes() {
    assert_eq!(
        sequence_sketch(&fixture("docs/sequence-11.mmd")),
        [
            "participant John John",
            "msg John>John Solid None Text in note"
        ]
    );
    let outline = fixture("docs/sequence-13.mmd");
    assert_eq!(
        sequence_sketch(&outline)[2..],
        [
            "msg Alice>John Solid None Hello John,<br/>how are you?",
            "msg Alice>John Solid None A typical interaction<br/>But now in two lines",
        ]
    );
    let outline = read("sequenceDiagram\n  NOTE OVER A: one\n  note over A, B : two\n");
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sequence_sketch(&outline)[2..],
        ["msg A>A Solid None one", "msg A>B Solid None two"]
    );
}

/// C-3588: `alt`, `else`, `opt`, `loop`, `par` and `and` read as frames in
/// source order, `else` and `and` as branches at their frame's depth, each
/// with the ordinals of its first and last message.
#[test]
fn sequence_reads_frames_as_nested_groups() {
    let outline = fixture("docs/sequence-16.mmd");
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sequence_sketch(&outline)[6..],
        [
            "frame Alt is sick d1 2-2",
            "frame Else is well d1 3-3",
            "frame Opt Extra response d1 4-4",
        ]
    );
    let outline = fixture("docs/sequence-18.mmd");
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sequence_sketch(&outline)[9..],
        [
            "frame Par Alice to Bob d1 1-1",
            "frame And Alice to John d1 2-4",
            "frame Par John to Charlie d2 3-3",
            "frame And John to Diana d2 4-4",
        ]
    );
    let lines: Vec<u32> = outline.frames.iter().map(|f| f.line).collect();
    assert_eq!(lines, [2, 4, 6, 8]);
    let outline = fixture("docs/sequence-24.mmd");
    assert_eq!(
        sequence_sketch(&outline)[9..],
        ["frame Loop HealthCheck d1 2-2"]
    );
    let outline = read(concat!(
        "sequenceDiagram\n",
        "  loop\n",
        "  end\n",
        "  par_over Both\n",
        "    A->>B: x\n",
        "  end\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sequence_sketch(&outline)[3..],
        ["frame Loop  d1 0-0", "frame Par Both d1 1-1"]
    );
}

/// C-3588: `critical` and `break` read as frames, `option` as a branch of
/// the `critical` before it, at that frame's depth.
#[test]
fn sequence_reads_critical_option_and_break() {
    let outline = fixture("docs/sequence-19.mmd");
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sequence_sketch(&outline)[5..],
        [
            "frame Critical Establish a connection to the DB d1 1-1",
            "frame Option Network timeout d1 2-2",
            "frame Option Credentials rejected d1 3-3",
        ]
    );
    let outline = read(concat!(
        "sequenceDiagram\n",
        "  alt ok\n",
        "    break stop\n",
        "      A->>B: x\n",
        "    end\n",
        "    A->>B: y\n",
        "  end\n",
        "  option outside\n",
    ));
    let unread: Vec<u32> = outline.unread.iter().map(|u| u.line).collect();
    assert_eq!(unread, [8]);
    assert_eq!(
        sequence_sketch(&outline)[2..],
        [
            "msg A>B Solid Arrow x",
            "msg A>B Solid Arrow y",
            "frame Alt ok d1 1-2",
            "frame Break stop d2 1-1"
        ]
    );
}

/// C-3588, S-3568 (reader half): `rect` and `box` have no frame kind in the
/// outline, so their lines are unread; the messages inside them still read
/// and their `end` closes them, not the frame around them.
#[test]
fn sequence_keeps_frames_without_a_kind_unread() {
    let outline = read(concat!(
        "sequenceDiagram\n",
        "  alt ok\n",
        "    rect rgb(0, 0, 0)\n",
        "      A->>B: x\n",
        "    end\n",
        "    A->>B: y\n",
        "  end\n",
    ));
    let unread: Vec<u32> = outline.unread.iter().map(|u| u.line).collect();
    assert_eq!(unread, [3]);
    assert_eq!(
        sequence_sketch(&outline)[2..],
        [
            "msg A>B Solid Arrow x",
            "msg A>B Solid Arrow y",
            "frame Alt ok d1 1-2"
        ]
    );
}

/// C-3588, S-3568 (reader half): a statement the reader does not know is
/// unread with its line, never guessed at, and the rest still reads.
#[test]
fn sequence_keeps_unknown_statements_unread() {
    let outline = read(concat!(
        "sequenceDiagram\n",
        "  A->>B: fine\n",
        "  A->>B\n",
        "  A-|\\B: half arrow\n",
        "  end\n",
        "  else nothing open\n",
        "  link A: Docs @ https://example.invalid\n",
        "  participant C@{ \"type\": \"database\" }\n",
        "  note over A,B,C: three\n",
        "  B->>A: also fine\n",
    ));
    let unread: Vec<u32> = outline.unread.iter().map(|u| u.line).collect();
    assert_eq!(unread, [3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(outline.messages.len(), 2);
    let ids: Vec<&str> = outline.participants.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["A", "B"]);
}

/// C-3588: every sequence fixture of the corpus reads with Mermaid's counts
/// of actors and messages (the oracle's `node_count` and `edge_count` at
/// the pinned version), and only the frames without a kind stay unread.
#[test]
fn sequence_counts_match_mermaid() {
    let expected: [(&str, usize, usize, usize); 25] = [
        ("note/sequence-01.mmd", 2, 5, 0),
        ("docs/sequence-01.mmd", 2, 3, 0),
        ("docs/sequence-02.mmd", 4, 7, 0),
        ("docs/sequence-03.mmd", 2, 2, 0),
        ("docs/sequence-04.mmd", 2, 2, 0),
        ("docs/sequence-05.mmd", 2, 2, 0),
        ("docs/sequence-06.mmd", 4, 6, 0),
        ("docs/sequence-07.mmd", 2, 3, 0),
        ("docs/sequence-08.mmd", 2, 2, 0),
        ("docs/sequence-09.mmd", 2, 2, 0),
        ("docs/sequence-10.mmd", 2, 4, 0),
        ("docs/sequence-11.mmd", 1, 1, 0),
        ("docs/sequence-12.mmd", 2, 2, 0),
        ("docs/sequence-13.mmd", 2, 2, 0),
        ("docs/sequence-14.mmd", 2, 2, 0),
        ("docs/sequence-15.mmd", 2, 2, 0),
        ("docs/sequence-16.mmd", 2, 4, 0),
        ("docs/sequence-17.mmd", 3, 4, 0),
        ("docs/sequence-18.mmd", 5, 4, 0),
        ("docs/sequence-19.mmd", 2, 3, 0),
        ("docs/sequence-20.mmd", 2, 1, 0),
        ("docs/sequence-21.mmd", 4, 4, 0),
        ("docs/sequence-22.mmd", 2, 2, 0),
        ("docs/sequence-23.mmd", 2, 2, 0),
        ("docs/sequence-24.mmd", 3, 6, 0),
    ];
    for (file, participants, messages, unread) in expected {
        let outline = fixture(file);
        assert_eq!(
            (
                outline.participants.len(),
                outline.messages.len(),
                outline.unread.len()
            ),
            (participants, messages, unread),
            "{file}: {:?}",
            outline.unread
        );
    }
    assert_eq!(
        sequence_sketch(&fixture("note/sequence-01.mmd"))[7..],
        [
            "frame Alt signature valid d1 4-4",
            "frame Else invalid d1 5-5"
        ]
    );
    let at_cap = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/t11/at-cap/sequence.mmd"),
    )
    .unwrap();
    let outline = read(&at_cap);
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        (outline.participants.len(), outline.messages.len()),
        (20, 150)
    );
}

/// C-3588: hostile sequence text never grows the outline past one beyond
/// each cap: participants, messages, frames and unread statements.
#[test]
fn sequence_reader_is_bounded() {
    let mut text = String::from("sequenceDiagram\n");
    for n in 0..1000 {
        writeln!(text, "  loop l{n}").unwrap();
        writeln!(text, "  P{n}->>Q{n}: m").unwrap();
        writeln!(text, "  note over P{n}: n").unwrap();
    }
    text.push_str(&"?? ;".repeat(5000));
    let outline = read(&text);
    assert!(outline.participants.len() <= cap(CAPS.participants));
    assert!(outline.messages.len() <= cap(CAPS.messages));
    assert!(outline.frames.len() <= cap(CAPS.groups));
    assert!(outline.unread.len() <= cap(CAPS.nodes));
    for name in [
        "one-token-16kib-sequence.mmd",
        "label-200-bytes-sequence.mmd",
    ] {
        let bytes = std::fs::read(corpus().join("hostile").join(name)).unwrap();
        let outline = read(&String::from_utf8_lossy(&bytes));
        assert!(outline.messages.len() <= cap(CAPS.messages), "{name}");
    }
}

/// C-3588: both headers read plain states, `s : text` and `state "text" as
/// s` descriptions, and transitions with and without a label; the first
/// description is the label, as in Mermaid's model.
#[test]
fn state_reads_states_descriptions_and_transitions() {
    for header in ["stateDiagram-v2", "stateDiagram"] {
        let outline = read(&format!(
            concat!(
                "{}\n",
                "  s1\n",
                "  s2 : The second<br>state\n",
                "  state \"Third state\" as s3\n",
                "  s1 --> s2\n",
                "  s2 --> s3 : go on\n",
                "  s3 --> s1: back\n",
                "  s2 : a later description\n",
            ),
            header
        ));
        assert_eq!(outline.family, Key::State, "{header}");
        assert!(outline.unread.is_empty(), "{header}: {:?}", outline.unread);
        assert_eq!(
            sketch(&outline),
            [
                "node s1 Rounded None s1",
                "node s2 Rounded None The second|state",
                "node s3 Rounded None Third state",
                "edge s1>s2 Solid None Arrow",
                "edge s2>s3 Solid None Arrow go on",
                "edge s3>s1 Solid None Arrow back",
            ],
            "{header}"
        );
        let lines: Vec<(u32, u32)> = outline.nodes.iter().map(|n| (n.ordinal, n.line)).collect();
        assert_eq!(lines, [(1, 2), (2, 3), (3, 4)], "{header}");
    }
}

/// C-3588: `[*]` is a start where it leaves and an end where it arrives,
/// one of each per scope, named as Mermaid names them: `root_start` at the
/// top, `<composite>_start` inside one.
#[test]
fn state_reads_start_and_end_by_kind() {
    let outline = read(concat!(
        "stateDiagram-v2\n",
        "  [*] --> a\n",
        "  a --> [*]\n",
        "  state c {\n",
        "    [*] --> d\n",
        "    d --> [*]\n",
        "  }\n",
        "  a --> c\n",
        "  c --> [*]\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sketch(&outline),
        [
            "node root_start Start None root_start",
            "node a Rounded None a",
            "node root_end End None root_end",
            "node c Composite None c",
            "node c_start Start None c_start",
            "node d Rounded None d",
            "node c_end End None c_end",
            "edge root_start>a Solid None Arrow",
            "edge a>root_end Solid None Arrow",
            "edge c_start>d Solid None Arrow",
            "edge d>c_end Solid None Arrow",
            "edge a>c Solid None Arrow",
            "edge c>root_end Solid None Arrow",
            "group c c d1 [c_start,d,c_end]",
        ]
    );
    let bare = read("stateDiagram-v2\n  [*]\n  A --> [*]\n");
    assert_eq!(
        sketch(&bare),
        [
            "node root_start Start None root_start",
            "node A Rounded None A",
            "node root_end End None root_end",
            "edge A>root_end Solid None Arrow",
        ]
    );
}

/// C-3588: a composite state is a node of its own and a group holding the
/// states first named inside it, with its depth; its title is its label.
#[test]
fn state_reads_composites_as_groups() {
    let nested = fixture("docs/state-10.mmd");
    assert!(nested.unread.is_empty(), "{:?}", nested.unread);
    let groups: Vec<String> = sketch(&nested)
        .into_iter()
        .filter(|line| line.starts_with("group"))
        .collect();
    assert_eq!(
        groups,
        [
            "group First First d1 [First_start,Second]",
            "group Second Second d2 [Second_start,second,Third]",
            "group Third Third d3 [Third_start,third,Third_end]",
        ]
    );
    let outline = read(concat!(
        "stateDiagram-v2\n",
        "  [*] --> X\n",
        "  X : Described first\n",
        "  state X {\n",
        "    x1 --> x2\n",
        "  }\n",
        "  state \"Long name\" as L {\n",
        "    l1\n",
        "  }\n",
        "  state Y { y1 --> y2 }\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sketch(&outline),
        [
            "node root_start Start None root_start",
            "node X Composite None Described first",
            "node x1 Rounded None x1",
            "node x2 Rounded None x2",
            "node L Composite None Long name",
            "node l1 Rounded None l1",
            "node Y Composite None Y",
            "node y1 Rounded None y1",
            "node y2 Rounded None y2",
            "edge root_start>X Solid None Arrow",
            "edge x1>x2 Solid None Arrow",
            "edge y1>y2 Solid None Arrow",
            "group X Described first d1 [x1,x2]",
            "group L Long name d1 [l1]",
            "group Y Y d1 [y1,y2]",
        ]
    );
    let lines: Vec<u32> = outline.groups.iter().map(|g| g.line).collect();
    assert_eq!(lines, [4, 7, 10]);
}

/// C-3588: `<<fork>>`, `<<join>>` and `<<choice>>`, and their `[[ ]]`
/// spellings, in any case, give their kinds.
#[test]
fn state_reads_fork_join_and_choice() {
    let outline = read(concat!(
        "stateDiagram-v2\n",
        "  state f <<fork>>\n",
        "  state j <<join>>\n",
        "  state c <<choice>>\n",
        "  STATE F2 <<FORK>>\n",
        "  state j2 [[join]]\n",
        "  [*] --> f\n",
        "  f --> c : if\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sketch(&outline),
        [
            "node f Fork None f",
            "node j Join None j",
            "node c Choice None c",
            "node F2 Fork None F2",
            "node j2 Join None j2",
            "node root_start Start None root_start",
            "edge root_start>f Solid None Arrow",
            "edge f>c Solid None Arrow if",
        ]
    );
}

/// C-3588: a note is read and counted as Mermaid's model counts it: no
/// state of its own, the state it stands beside added when new; a note of
/// several lines ends at `end note`; a floating note adds nothing.
#[test]
fn state_reads_notes() {
    let outline = read(concat!(
        "stateDiagram-v2\n",
        "  A --> B\n",
        "  note right of A : inline\n",
        "  note left of X : names X\n",
        "  note right of B\n",
        "    several\n",
        "    lines --> not read\n",
        "  end note\n",
        "  note \"floating\" as N1\n",
        "  NOTE LEFT OF B : upper case\n",
        "  B --> C\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!(
        sketch(&outline),
        [
            "node A Rounded None A",
            "node B Rounded None B",
            "node X Rounded None X",
            "node C Rounded None C",
            "edge A>B Solid None Arrow",
            "edge B>C Solid None Arrow",
        ]
    );
}

/// C-3588: a line reads as Mermaid's state lexer reads it: no `;`
/// separator (it belongs to an id or ends a label), several states on one
/// line, a line naming a direction anywhere read as that direction, `#`
/// and `%%` comments after a statement, `:::human` and `:::agent`.
#[test]
fn state_reads_lines_as_mermaid_lexes_them() {
    let outline = read(concat!(
        "stateDiagram-v2\n",
        "  direction LR\n",
        "  hide empty description\n",
        "  scale 350 width\n",
        "  A --> B; B --> C\n",
        "  D E\n",
        "  F --> G # comment\n",
        "  H --> I %% comment\n",
        "  J --> K : a label direction TB\n",
        "  L:::human --> M:::agent\n",
        "  M --> N : one; two\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    let nodes: Vec<String> = sketch(&outline)
        .into_iter()
        .filter(|line| line.starts_with("node"))
        .collect();
    assert_eq!(
        nodes,
        [
            "node A Rounded None A",
            "node B; Rounded None B;",
            "node B Rounded None B",
            "node C Rounded None C",
            "node D Rounded None D",
            "node E Rounded None E",
            "node F Rounded None F",
            "node G Rounded None G",
            "node H Rounded None H",
            "node I Rounded None I",
            "node L Rounded Human L",
            "node M Rounded Agent M",
            "node N Rounded None N",
            "node ; Rounded None ;",
            "node two Rounded None two",
        ]
    );
    let edges: Vec<String> = sketch(&outline)
        .into_iter()
        .filter(|line| line.starts_with("edge"))
        .collect();
    assert_eq!(
        edges,
        [
            "edge A>B; Solid None Arrow",
            "edge B>C Solid None Arrow",
            "edge F>G Solid None Arrow",
            "edge H>I Solid None Arrow",
            "edge L>M Solid None Arrow",
            "edge M>N Solid None Arrow one",
        ]
    );
}

/// C-3588, S-3568 (reader half): a line the reader does not know is unread
/// with its line, never guessed at, and leaves nothing of itself behind.
#[test]
fn state_keeps_unknown_statements_unread() {
    let outline = read(concat!(
        "stateDiagram-v2\n",
        "  A --> B\n",
        "  classDef bad fill:#f00\n",
        "  class A bad\n",
        "  style A fill:#f00\n",
        "  click A \"https://example.invalid\"\n",
        "  P:::other --> Q\n",
        "  P -> Q\n",
        "  P :\n",
        "  state \"unterminated\n",
        "  note above A : x\n",
        "  B --> C\n",
    ));
    let unread: Vec<u32> = outline.unread.iter().map(|u| u.line).collect();
    assert_eq!(unread, [3, 4, 5, 6, 7, 8, 9, 10, 11]);
    assert_eq!(outline.unread[0].text, "classDef bad fill:#f00");
    let ids: Vec<&str> = outline.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["A", "B", "C"]);
    assert_eq!(outline.edges.len(), 2);
}

/// The nodes outside every group and the edges between two of them: the
/// states and relations of Mermaid's root document.
fn state_root_counts(outline: &Outline) -> (usize, usize) {
    let nested: Vec<&str> = outline
        .groups
        .iter()
        .flat_map(|g| g.members.iter().map(String::as_str))
        .collect();
    let root = |id: &str| !nested.contains(&id);
    let nodes = outline.nodes.iter().filter(|n| root(&n.id)).count();
    let edges = outline
        .edges
        .iter()
        .filter(|e| root(&e.from) && root(&e.to))
        .count();
    (nodes, edges)
}

/// C-3588: every state fixture of the corpus reads with nothing unread and
/// with Mermaid's counts of states and relations (the oracle's
/// `node_count` and `edge_count` at the pinned version), which cover the
/// root document only; the outline also holds what composites nest.
#[test]
fn state_counts_match_mermaid() {
    // File, Mermaid's root states and relations, then the outline's nodes,
    // edges and groups.
    let expected: [(&str, usize, usize, usize, usize, usize); 19] = [
        ("note/state-01.mmd", 6, 6, 6, 6, 0),
        (
            "repo/agents-adrs-adr-0013-system-design-793.mmd",
            17,
            18,
            17,
            18,
            0,
        ),
        ("docs/state-01.mmd", 5, 6, 5, 6, 0),
        ("docs/state-02.mmd", 6, 6, 9, 8, 1),
        ("docs/state-03.mmd", 1, 0, 1, 0, 0),
        ("docs/state-04.mmd", 1, 0, 1, 0, 0),
        ("docs/state-05.mmd", 1, 0, 1, 0, 0),
        ("docs/state-06.mmd", 2, 1, 2, 1, 0),
        ("docs/state-07.mmd", 2, 1, 2, 1, 0),
        ("docs/state-08.mmd", 3, 2, 3, 2, 0),
        ("docs/state-09.mmd", 3, 2, 9, 6, 2),
        ("docs/state-10.mmd", 2, 1, 10, 6, 3),
        ("docs/state-11.mmd", 4, 3, 13, 9, 3),
        ("docs/state-12.mmd", 5, 4, 5, 4, 0),
        ("docs/state-13.mmd", 7, 7, 7, 7, 0),
        ("docs/state-14.mmd", 2, 1, 2, 1, 0),
        ("docs/state-15.mmd", 2, 1, 9, 10, 1),
        ("docs/state-16.mmd", 5, 4, 7, 5, 1),
        ("docs/state-17.mmd", 5, 6, 5, 6, 0),
    ];
    for (file, root_nodes, root_edges, nodes, edges, groups) in expected {
        let outline = fixture(file);
        assert!(outline.unread.is_empty(), "{file}: {:?}", outline.unread);
        assert_eq!(
            state_root_counts(&outline),
            (root_nodes, root_edges),
            "{file}"
        );
        assert_eq!(
            (
                outline.nodes.len(),
                outline.edges.len(),
                outline.groups.len()
            ),
            (nodes, edges, groups),
            "{file}"
        );
    }
    let labels = fixture("docs/state-04.mmd");
    assert_eq!(labels.nodes[0].label, ["This is a state description"]);
    let named = fixture("docs/state-09.mmd");
    let named: Vec<&str> = named.groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(named, ["First", "Another Composite"]);
    let at_cap = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/t11/at-cap/state.mmd"),
    )
    .unwrap();
    let outline = read(&at_cap);
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    assert_eq!((outline.nodes.len(), outline.edges.len()), (100, 200));
}

/// C-3588: hostile state text never grows the outline past one beyond each
/// cap: states, transitions, composites and unread lines.
#[test]
fn state_reader_is_bounded() {
    let mut text = String::from("stateDiagram-v2\n");
    for n in 0..1000 {
        writeln!(text, "  state g{n} {{").unwrap();
        writeln!(text, "  s{n} --> t{n} : e").unwrap();
        writeln!(text, "  note left of n{n} : n").unwrap();
    }
    text.push_str(&"  A -> B\n".repeat(5000));
    text.push_str(&"  a --> b\n".repeat(5000));
    let outline = read(&text);
    assert!(outline.nodes.len() <= cap(CAPS.nodes));
    assert!(outline.edges.len() <= cap(CAPS.edges));
    assert!(outline.groups.len() <= cap(CAPS.groups));
    assert!(outline.unread.len() <= cap(CAPS.nodes));
    let bytes = std::fs::read(corpus().join("hostile/ghsa-ghcm-xqfw-q4vr.mmd")).unwrap();
    let outline = read(&String::from_utf8_lossy(&bytes));
    assert!(outline.nodes.len() <= cap(CAPS.nodes));
}

/// One line per member row: owner, kind, the row as written, its keys.
fn member_sketch(outline: &Outline) -> Vec<String> {
    outline
        .members
        .iter()
        .map(|m| format!("{} {:?} {} [{}]", m.owner, m.kind, m.text, m.keys.join(",")))
        .collect()
}

/// Reads a fixture of the corpus and asserts nothing of it is unread.
fn fixture_read_whole(name: &str) -> Outline {
    let outline = fixture(name);
    assert!(outline.unread.is_empty(), "{name}: {:?}", outline.unread);
    outline
}

/// C-3588: a class's members read the same from `Class : member` lines and
/// from a `class X { ... }` block; a row with `)` is a method, as in
/// Mermaid's model.
#[test]
fn class_reads_members_in_both_forms() {
    let rows = [
        "BankAccount Field +String owner []",
        "BankAccount Field +BigDecimal balance []",
        "BankAccount Method +deposit(amount) []",
        "BankAccount Method +withdrawal(amount) []",
    ];
    for name in ["docs/class-05.mmd", "docs/class-06.mmd"] {
        let outline = fixture_read_whole(name);
        assert_eq!(outline.family, Key::Class, "{name}");
        assert_eq!(
            sketch(&outline),
            ["node BankAccount Class None BankAccount"],
            "{name}"
        );
        assert_eq!(member_sketch(&outline), rows, "{name}");
    }
    let outline = fixture_read_whole("docs/class-06.mmd");
    let lines: Vec<(u32, u32)> = outline
        .members
        .iter()
        .map(|m| (m.ordinal, m.line))
        .collect();
    assert_eq!(lines, [(1, 3), (2, 4), (3, 5), (4, 6)]);
    let one_line = read("classDiagram\n  class A { +x }\n  A : +y()\n");
    assert!(one_line.unread.is_empty(), "{:?}", one_line.unread);
    assert_eq!(
        member_sketch(&one_line),
        ["A Field +x []", "A Method +y() []"]
    );
}

/// C-3588: generics stay in the rows as written and leave the class id
/// bare; `<<interface>>` in each of its three forms is no member row.
#[test]
fn class_reads_generics_and_annotations() {
    let outline = fixture_read_whole("docs/class-08.mmd");
    assert_eq!(sketch(&outline), ["node Square Class None Square"]);
    assert_eq!(
        member_sketch(&outline),
        [
            "Square Field int id []",
            "Square Field List~int~ position []",
            "Square Method setPoints(List~int~ points) []",
            "Square Method getPoints() List~int~ []",
            "Square Field -List~string~ messages []",
            "Square Method +setMessages(List~string~ messages) []",
            "Square Method +getMessages() List~string~ []",
            "Square Method +getDistanceMatrix() List~List~int~~ []",
        ]
    );
    for name in [
        "docs/class-20.mmd",
        "docs/class-21.mmd",
        "docs/class-22.mmd",
    ] {
        let outline = fixture_read_whole(name);
        assert_eq!(sketch(&outline), ["node Shape Class None Shape"], "{name}");
        assert!(
            outline.members.iter().all(|m| !m.text.contains("<<")),
            "{name}"
        );
    }
    let outline = fixture_read_whole("docs/class-22.mmd");
    assert_eq!(
        member_sketch(&outline),
        ["Shape Field noOfVertices []", "Shape Method draw() []"]
    );
    let generic = read("classDiagram\n  Box~T~ <|-- Crate~T~\n  class Crate~T~[\"A crate\"]\n");
    assert!(generic.unread.is_empty(), "{:?}", generic.unread);
    assert_eq!(
        sketch(&generic),
        [
            "node Box Class None Box",
            "node Crate Class None A crate",
            "edge Box>Crate Solid Triangle None",
        ]
    );
}

/// C-3588: each relation type reads to its heads and line, on either side,
/// with its label; a lollipop names the interface as written and adds no
/// class, as in Mermaid's model.
#[test]
fn class_reads_relations_heads_and_labels() {
    use Head::{Arrow, Circle, DiamondFilled, DiamondOpen, Triangle};
    use LineStyle::{Dotted, Solid};
    let none = Head::None;
    let edges = |name: &str| -> Vec<(String, LineStyle, Head, Head, Option<String>)> {
        fixture_read_whole(name)
            .edges
            .into_iter()
            .map(|e| {
                (
                    format!("{}>{}", e.from, e.to),
                    e.style,
                    e.tail,
                    e.head,
                    e.label,
                )
            })
            .collect()
    };
    let pairs = ["AB", "CD", "EF", "GH", "IJ", "KL", "MN", "OP"].map(|p| {
        let (from, to) = p.split_at(1);
        format!("class{from}>class{to}")
    });
    let left = [
        (Solid, Triangle),
        (Solid, DiamondFilled),
        (Solid, DiamondOpen),
        (Solid, Arrow),
        (Solid, none),
        (Dotted, Arrow),
        (Dotted, Triangle),
        (Dotted, none),
    ];
    let found = edges("docs/class-09.mmd");
    for ((pair, (style, tail)), edge) in pairs.iter().zip(left).zip(&found) {
        assert_eq!(edge, &(pair.clone(), style, tail, none, None));
    }
    let labels = [
        "Inheritance",
        "Composition",
        "Aggregation",
        "Association",
        "Link(Solid)",
        "Dependency",
        "Realization",
        "Link(Dashed)",
    ];
    let found = edges("docs/class-10.mmd");
    for (((pair, (style, head)), label), edge) in pairs.iter().zip(left).zip(labels).zip(&found) {
        let expected = (pair.clone(), style, none, head, Some(label.to_owned()));
        assert_eq!(edge, &expected);
    }
    assert_eq!(
        edges("docs/class-12.mmd"),
        [("Animal>Zebra".to_owned(), Solid, Triangle, Triangle, None)]
    );
    let lollipop = fixture_read_whole("docs/class-14.mmd");
    let ids: Vec<&str> = lollipop.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["Class01", "Class02"]);
    assert_eq!(
        edges("docs/class-14.mmd"),
        [
            ("Class01>bar".to_owned(), Solid, none, Circle, None),
            ("Class02>bar".to_owned(), Solid, none, Circle, None),
            ("foo>Class01".to_owned(), Solid, Circle, none, None),
        ]
    );
}

/// C-3588: cardinality strings on either end are read and kept out of the
/// ids and the label.
#[test]
fn class_reads_cardinality_and_labels() {
    let outline = fixture_read_whole("docs/class-19.mmd");
    assert_eq!(
        sketch(&outline),
        [
            "node Customer Class None Customer",
            "node Ticket Class None Ticket",
            "node Student Class None Student",
            "node Course Class None Course",
            "node Galaxy Class None Galaxy",
            "node Star Class None Star",
            "edge Customer>Ticket Solid None Arrow",
            "edge Student>Course Solid None Arrow",
            "edge Galaxy>Star Solid None Arrow Contains",
        ]
    );
    let outline = fixture_read_whole("note/class-01.mmd");
    let edges: Vec<String> = sketch(&outline)
        .into_iter()
        .filter(|l| l.starts_with("edge"))
        .collect();
    assert_eq!(
        edges,
        [
            "edge Record>Block Solid DiamondFilled None",
            "edge Block>Decision Dotted Triangle None",
        ]
    );
}

/// C-3588: a `namespace` is a group holding the classes declared in it,
/// nested ones a level deeper, titled by its label when it has one.
#[test]
fn class_reads_namespaces_as_groups() {
    let groups = |name: &str| -> Vec<String> {
        sketch(&fixture_read_whole(name))
            .into_iter()
            .filter(|l| l.starts_with("group"))
            .collect()
    };
    assert_eq!(
        groups("docs/class-15.mmd"),
        ["group BaseShapes BaseShapes d1 [Triangle,Rectangle]"]
    );
    assert_eq!(
        groups("docs/class-16.mmd"),
        ["group Auth Authentication Service d1 [UserService]"]
    );
    assert_eq!(
        groups("docs/class-18.mmd"),
        [
            "group Platform Platform d1 [Gateway]",
            "group Platform.Auth Auth d2 [UserService]",
            "group Platform.Data Data d2 [Repository]",
        ]
    );
}

/// C-3588, S-3568 (reader half): a class line the reader does not know is
/// unread with its line and leaves nothing of itself behind; keywords are
/// case-sensitive and `;` separates nothing, as in Mermaid's class lexer.
#[test]
fn class_keeps_unknown_statements_unread() {
    let outline = read(concat!(
        "classDiagram\n",
        "  A --> B\n",
        "  classDef bad fill:#f00\n",
        "  style A fill:#f00\n",
        "  cssClass \"A\" bad\n",
        "  click A href \"https://example.invalid\"\n",
        "  A:::human\n",
        "  A --> C : a:b\n",
        "  A --> C; C --> D\n",
        "  Class X\n",
        "  A ~~> C\n",
        "  B --> D\n",
    ));
    let unread: Vec<u32> = outline.unread.iter().map(|u| u.line).collect();
    assert_eq!(unread, [3, 4, 5, 6, 7, 8, 9, 10, 11]);
    assert_eq!(outline.unread[0].text, "classDef bad fill:#f00");
    let ids: Vec<&str> = outline.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["A", "B", "D"]);
    assert_eq!(outline.edges.len(), 2);
    let open = read("classDiagram\n  class A {\n    +x\n");
    let unread: Vec<u32> = open.unread.iter().map(|u| u.line).collect();
    assert_eq!(unread, [2, 3]);
    assert!(open.nodes.is_empty() && open.members.is_empty());
}

/// C-3588: every class fixture reads whole, with Mermaid's counts of
/// classes, relations and member rows (members and methods) at the pinned
/// version, and the outline's groups.
#[test]
fn class_counts_match_mermaid() {
    // File, Mermaid's classes, relations and rows, then the outline's groups.
    let expected: [(&str, usize, usize, usize, usize); 25] = [
        ("note/class-01.mmd", 3, 2, 4, 0),
        ("docs/class-01.mmd", 4, 3, 7, 0),
        ("docs/class-02.mmd", 3, 1, 0, 0),
        ("docs/class-03.mmd", 2, 1, 0, 0),
        ("docs/class-04.mmd", 2, 1, 0, 0),
        ("docs/class-05.mmd", 1, 0, 4, 0),
        ("docs/class-06.mmd", 1, 0, 4, 0),
        ("docs/class-07.mmd", 1, 0, 4, 0),
        ("docs/class-08.mmd", 1, 0, 8, 0),
        ("docs/class-09.mmd", 16, 8, 0, 0),
        ("docs/class-10.mmd", 16, 8, 0, 0),
        ("docs/class-11.mmd", 6, 3, 0, 0),
        ("docs/class-12.mmd", 2, 1, 0, 0),
        ("docs/class-13.mmd", 1, 1, 0, 0),
        ("docs/class-14.mmd", 2, 3, 2, 0),
        ("docs/class-15.mmd", 2, 0, 2, 1),
        ("docs/class-16.mmd", 1, 0, 2, 1),
        ("docs/class-17.mmd", 3, 2, 3, 3),
        ("docs/class-18.mmd", 3, 2, 5, 3),
        ("docs/class-19.mmd", 6, 3, 0, 0),
        ("docs/class-20.mmd", 1, 0, 0, 0),
        ("docs/class-21.mmd", 1, 0, 2, 0),
        ("docs/class-22.mmd", 1, 0, 2, 0),
        ("docs/class-23.mmd", 3, 2, 5, 0),
        ("docs/class-24.mmd", 1, 0, 0, 0),
    ];
    for (file, nodes, edges, rows, groups) in expected {
        let outline = fixture_read_whole(file);
        assert_eq!(outline.family, Key::Class, "{file}");
        assert!(
            outline.nodes.iter().all(|n| n.kind == NodeKind::Class),
            "{file}"
        );
        let found = (
            outline.nodes.len(),
            outline.edges.len(),
            outline.members.len(),
            outline.groups.len(),
        );
        assert_eq!(found, (nodes, edges, rows, groups), "{file}");
    }
    let labels = fixture_read_whole("docs/class-04.mmd");
    let labels: Vec<&str> = labels.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(labels, ["Animal Class!", "Car Class"]);
    let outline = read(&at_cap("class"));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    let found = (
        outline.nodes.len(),
        outline.edges.len(),
        outline.members.len(),
    );
    assert_eq!(found, (100, 200, 50));
}

fn at_cap(family: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/t11/at-cap")
        .join(format!("{family}.mmd"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// C-3588: hostile class text never grows the outline past one beyond each
/// cap: classes, relations, rows per class, namespaces and unread lines.
#[test]
fn class_reader_is_bounded() {
    let mut text = String::from("classDiagram\n  class Big {\n");
    text.push_str(&"    +int x\n".repeat(500));
    text.push_str("  }\n");
    text.push_str(&"  Big : +y()\n".repeat(500));
    for n in 0..1000 {
        writeln!(text, "  namespace g{n} {{").unwrap();
        writeln!(text, "  class c{n}").unwrap();
    }
    for n in 0..1000 {
        writeln!(text, "  a{n} --> b{n}").unwrap();
    }
    text.push_str(&"  A ~~> B\n".repeat(5000));
    let outline = read(&text);
    assert!(outline.nodes.len() <= cap(CAPS.nodes));
    assert!(outline.edges.len() <= cap(CAPS.edges));
    assert!(outline.groups.len() <= cap(CAPS.groups));
    assert!(outline.unread.len() <= cap(CAPS.nodes));
    assert_eq!(outline.members.len(), cap(CAPS.members));
    let bytes = std::fs::read(corpus().join("hostile/nesting-64-class.mmd")).unwrap();
    let outline = read(&String::from_utf8_lossy(&bytes));
    assert!(outline.groups.len() <= cap(CAPS.groups));
}

/// C-3588: entities read with their attributes in source order: type,
/// name, `PK`, `FK` and `UK` keys in any case and the comment, and an
/// entity's alias is its label.
#[test]
fn er_reads_entities_attributes_and_keys() {
    let outline = fixture_read_whole("docs/er-10.mmd");
    assert_eq!(outline.family, Key::Er);
    let rows = member_sketch(&outline);
    assert_eq!(
        rows,
        [
            "CAR Attribute string registrationNumber PK [PK]",
            "CAR Attribute string make []",
            "CAR Attribute string model []",
            "CAR Attribute string[] parts []",
            "PERSON Attribute string driversLicense PK \"The license #\" [PK]",
            "PERSON Attribute string(99) firstName \"Only 99 characters are allowed\" []",
            "PERSON Attribute string lastName []",
            "PERSON Attribute string phone UK [UK]",
            "PERSON Attribute int age []",
            "NAMED-DRIVER Attribute string carRegistrationNumber PK, FK [PK,FK]",
            "NAMED-DRIVER Attribute string driverLicence PK, FK [PK,FK]",
        ]
    );
    assert!(
        outline
            .members
            .iter()
            .all(|m| m.kind == MemberKind::Attribute)
    );
    let optional = fixture_read_whole("docs/er-08.mmd");
    assert_eq!(optional.members[1].text, "string? middleName");
    let aliases = fixture_read_whole("docs/er-09.mmd");
    assert_eq!(
        sketch(&aliases),
        [
            "node p Entity None Person",
            "node a Entity None Customer Account",
            "edge p>a Solid ExactlyOne ZeroOrOne has",
        ]
    );
    let inline = read("erDiagram\n  A { string x pk string y }\n");
    assert!(inline.unread.is_empty(), "{:?}", inline.unread);
    assert_eq!(
        member_sketch(&inline),
        ["A Attribute string x pk [pk]", "A Attribute string y []"]
    );
    let lines: Vec<u32> = outline.members.iter().take(2).map(|m| m.line).collect();
    assert_eq!(lines, [4, 5]);
}

/// C-3588: each cardinality symbol reads to its end, the left one at `from`;
/// `--` is a solid line and `..` a dotted one; a quoted role is the label.
#[test]
fn er_reads_symbol_cardinalities() {
    let outline = read(concat!(
        "erDiagram\n",
        "  A |o--o| B : r1\n",
        "  B ||..|| C : r2\n",
        "  C }o--o{ D : r3\n",
        "  D }|..|{ E : \"four words\"\n",
    ));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    let edges: Vec<String> = sketch(&outline)
        .into_iter()
        .filter(|l| l.starts_with("edge"))
        .collect();
    assert_eq!(
        edges,
        [
            "edge A>B Solid ZeroOrOne ZeroOrOne r1",
            "edge B>C Dotted ExactlyOne ExactlyOne r2",
            "edge C>D Solid ZeroOrMore ZeroOrMore r3",
            "edge D>E Dotted OneOrMore OneOrMore four words",
        ]
    );
    assert_eq!(
        sketch(&fixture_read_whole("docs/er-05.mmd")),
        [
            "node CAR Entity None CAR",
            "node NAMED-DRIVER Entity None NAMED-DRIVER",
            "node PERSON Entity None PERSON",
            "edge CAR>NAMED-DRIVER Solid ExactlyOne ZeroOrMore allows",
            "edge PERSON>NAMED-DRIVER Dotted ZeroOrMore ZeroOrMore is",
        ]
    );
}

/// C-3588: cardinality words read as their symbols do, among them the
/// `only one to zero or more` relation another engine misread as an
/// entity: it is one relationship between two entities and no more.
#[test]
fn er_reads_word_cardinalities() {
    use Head::{ExactlyOne, OneOrMore, ZeroOrMore, ZeroOrOne};
    use LineStyle::{Dotted, Solid};
    assert_eq!(
        sketch(&fixture_read_whole("docs/er-06.mmd")),
        sketch(&fixture_read_whole("docs/er-05.mmd"))
    );
    let outline = fixture_read_whole("docs/er-10.mmd");
    let ids: Vec<&str> = outline.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["CAR", "NAMED-DRIVER", "PERSON", "MANUFACTURER"]);
    let last = outline.edges.last().unwrap();
    assert_eq!(
        (last.from.as_str(), last.to.as_str(), last.label.as_deref()),
        ("MANUFACTURER", "CAR", Some("makes"))
    );
    assert_eq!((last.tail, last.head), (Head::ExactlyOne, Head::ZeroOrMore));
    let words = read(concat!(
        "erDiagram\n",
        "  A one or zero to one or more B : r1\n",
        "  B zero or one optionally to many(1) C : r2\n",
        "  C 1+ to many D : r3\n",
        "  D 0+ to one E : r4\n",
        "  E ONLY ONE TO ZERO OR MANY F : r5\n",
    ));
    assert!(words.unread.is_empty(), "{:?}", words.unread);
    let ends: Vec<(Head, LineStyle, Head)> = words
        .edges
        .iter()
        .map(|e| (e.tail, e.style, e.head))
        .collect();
    assert_eq!(
        ends,
        [
            (ZeroOrOne, Solid, OneOrMore),
            (ZeroOrOne, Dotted, OneOrMore),
            (OneOrMore, Solid, ZeroOrMore),
            (ZeroOrMore, Solid, ExactlyOne),
            (ExactlyOne, Solid, ZeroOrMore),
        ]
    );
    assert_eq!(words.nodes.len(), 6);
}

/// C-3588: `subgraph` and `end` make groups, nested a level deeper, titled
/// by the bracket title when there is one; an entity belongs to the group
/// it is first named in.
#[test]
fn er_reads_subgraphs_as_groups() {
    let groups = |name: &str| -> Vec<String> {
        sketch(&fixture_read_whole(name))
            .into_iter()
            .filter(|l| l.starts_with("group"))
            .collect()
    };
    assert_eq!(
        groups("docs/er-13.mmd"),
        [
            "group title1 title1 d1 [CUSTOMER]",
            "group title2 title2 d1 [CAR,NAMED-DRIVER]",
            "group title3 title3 d2 [PERSON]",
        ]
    );
    assert_eq!(
        groups("docs/er-15.mmd"),
        ["group Customer Domain Customer Domain d1 [CUSTOMER]"]
    );
    assert_eq!(
        groups("docs/er-16.mmd"),
        ["group id1 title 1 d1 [CUSTOMER]"]
    );
}

/// C-3588, S-3568 (reader half): an ER line the reader does not know is
/// unread with its line and leaves nothing of itself behind, a block that
/// fails leaves each of its lines unread, and `;` separates nothing.
#[test]
fn er_keeps_unknown_statements_unread() {
    let outline = read(concat!(
        "erDiagram\n",
        "  A ||--o{ B : has\n",
        "  classDef bad fill:#f00\n",
        "  style A fill:#f00\n",
        "  A:::bad\n",
        "  A ||--o{ C\n",
        "  A ||--o{ C : two words\n",
        "  A ||--o{ C : r; C ||--|| D : s\n",
        "  A <> C : r\n",
        "  C {\n",
        "    string\n",
        "  }\n",
        "  B ||--|| D : ok\n",
    ));
    let unread: Vec<u32> = outline.unread.iter().map(|u| u.line).collect();
    assert_eq!(unread, [3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    assert_eq!(outline.unread[0].text, "classDef bad fill:#f00");
    let ids: Vec<&str> = outline.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["A", "B", "D"]);
    assert_eq!(outline.edges.len(), 2);
    assert!(outline.members.is_empty(), "{:?}", outline.members);
}

/// C-3588: every ER fixture reads whole, with Mermaid's counts of entities,
/// relationships and attributes at the pinned version, and the outline's
/// groups.
#[test]
fn er_counts_match_mermaid() {
    // File, Mermaid's entities, relationships and rows, then the outline's groups.
    let expected: [(&str, usize, usize, usize, usize); 19] = [
        ("note/er-01.mmd", 3, 2, 7, 0),
        ("docs/er-01.mmd", 3, 2, 8, 0),
        ("docs/er-02.mmd", 4, 3, 8, 0),
        ("docs/er-03.mmd", 1, 0, 0, 0),
        ("docs/er-04.mmd", 1, 0, 0, 0),
        ("docs/er-05.mmd", 3, 2, 0, 0),
        ("docs/er-06.mmd", 3, 2, 0, 0),
        ("docs/er-07.mmd", 3, 2, 6, 0),
        ("docs/er-08.mmd", 1, 0, 3, 0),
        ("docs/er-09.mmd", 2, 1, 3, 0),
        ("docs/er-10.mmd", 4, 3, 11, 0),
        ("docs/er-11.mmd", 3, 2, 8, 0),
        ("docs/er-12.mmd", 3, 2, 8, 0),
        ("docs/er-13.mmd", 4, 1, 6, 3),
        ("docs/er-14.mmd", 1, 0, 0, 1),
        ("docs/er-15.mmd", 1, 0, 0, 1),
        ("docs/er-16.mmd", 1, 0, 0, 1),
        ("docs/er-17.mmd", 9, 6, 0, 3),
        ("docs/er-18.mmd", 9, 5, 0, 3),
    ];
    for (file, nodes, edges, rows, groups) in expected {
        let outline = fixture_read_whole(file);
        assert_eq!(outline.family, Key::Er, "{file}");
        assert!(
            outline.nodes.iter().all(|n| n.kind == NodeKind::Entity),
            "{file}"
        );
        let found = (
            outline.nodes.len(),
            outline.edges.len(),
            outline.members.len(),
            outline.groups.len(),
        );
        assert_eq!(found, (nodes, edges, rows, groups), "{file}");
    }
    let quoted = fixture_read_whole("docs/er-03.mmd");
    assert_eq!(quoted.nodes[0].id, "This ❤ Unicode");
    let outline = read(&at_cap("er"));
    assert!(outline.unread.is_empty(), "{:?}", outline.unread);
    let found = (
        outline.nodes.len(),
        outline.edges.len(),
        outline.members.len(),
    );
    assert_eq!(found, (100, 200, 50));
}

/// C-3588: hostile ER text never grows the outline past one beyond each
/// cap: entities, relationships, rows per entity, subgraphs and unread
/// lines.
#[test]
fn er_reader_is_bounded() {
    let mut text = String::from("erDiagram\n  BIG {\n");
    text.push_str(&"    string x\n".repeat(500));
    text.push_str("  }\n");
    for n in 0..1000 {
        writeln!(text, "  subgraph g{n}").unwrap();
        writeln!(text, "  a{n} ||--|| b{n} : r").unwrap();
    }
    text.push_str(&"  A <> B : r\n".repeat(5000));
    let outline = read(&text);
    assert!(outline.nodes.len() <= cap(CAPS.nodes));
    assert!(outline.edges.len() <= cap(CAPS.edges));
    assert!(outline.groups.len() <= cap(CAPS.groups));
    assert!(outline.unread.len() <= cap(CAPS.nodes));
    assert_eq!(outline.members.len(), cap(CAPS.members));
    let bytes = std::fs::read(corpus().join("hostile/one-token-16kib-er.mmd")).unwrap();
    let outline = read(&String::from_utf8_lossy(&bytes));
    assert!(outline.nodes.len() <= cap(CAPS.nodes));
}

/// The refusals of `text`, read and checked, as `kind line what`.
fn refusals(text: &str) -> Vec<String> {
    check::check(&read(text))
        .iter()
        .map(|r| format!("{:?} {:?} {}", r.kind, r.line, r.what))
        .collect()
}

/// A flowchart of `nodes` nodes in a chain, plus `extra` edges `n0 --> n1`.
fn chain(nodes: usize, extra: usize) -> String {
    let links = (1..nodes)
        .map(|n| format!("  n{} --> n{n}\n", n - 1))
        .collect::<Vec<_>>()
        .concat();
    format!("flowchart TD\n{links}{}", "  n0 --> n1\n".repeat(extra))
}

/// A sequence diagram of `parts` participants and `messages` messages.
fn talk(parts: usize, messages: usize) -> String {
    let parts = (0..parts)
        .map(|n| format!("  participant P{n}\n"))
        .collect::<Vec<_>>()
        .concat();
    format!(
        "sequenceDiagram\n{parts}{}",
        "  P0->>P1: m\n".repeat(messages)
    )
}

/// `groups` subgraphs side by side, or nested when `nested`, each with a node.
fn subgraphs(groups: usize, nested: bool) -> String {
    let close = if nested { "" } else { "end\n" };
    let opened = (0..groups)
        .map(|n| format!("subgraph g{n}\n  x{n}\n{close}"))
        .collect::<Vec<_>>()
        .concat();
    let closed = if nested {
        "end\n".repeat(groups)
    } else {
        String::new()
    };
    format!("flowchart TD\n{opened}{closed}")
}

/// A box of `rows` rows: a class, or an ER entity.
fn rows(family: &str, rows: usize) -> String {
    if family == "class" {
        format!(
            "classDiagram\n  class K {{\n{}  }}\n",
            "    +int x\n".repeat(rows)
        )
    } else {
        format!("erDiagram\n  E {{\n{}  }}\n", "    string x\n".repeat(rows))
    }
}

/// C-3589, S-3506 (the `Outline` half): each cap one past its limit is a
/// size refusal naming its unit, and the same source at the limit passes;
/// an unread statement counts as one node and one edge, and the cost cap
/// (`nodes × edges` ≤ 20,000) fires beside the node cap it implies.
#[test]
fn caps_and_ir_check_outline() {
    let label = |bytes: usize| format!("flowchart TD\n  A[\"{}\"] --> B\n", "x".repeat(bytes));
    let edge_label = |bytes: usize| format!("flowchart TD\n  A -->|{}| B\n", "y".repeat(bytes));
    let cases: [(String, String, &str); 10] = [
        (
            chain(101, 0),
            chain(100, 0),
            "Size None more than 100 nodes",
        ),
        (
            chain(2, 200),
            chain(2, 199),
            "Size None more than 200 edges",
        ),
        (
            subgraphs(31, false),
            subgraphs(30, false),
            "Size None more than 30 groups",
        ),
        (
            subgraphs(4, true),
            subgraphs(3, true),
            "Size Some(8) more than 3 group levels",
        ),
        (
            label(201),
            label(200),
            "Size Some(2) more than 200 bytes in a label line",
        ),
        (
            edge_label(201),
            edge_label(200),
            "Size Some(2) more than 200 bytes in a label line",
        ),
        (
            talk(2, 151),
            talk(2, 150),
            "Size None more than 150 messages",
        ),
        (
            talk(21, 1),
            talk(20, 1),
            "Size None more than 20 participants",
        ),
        (
            rows("class", 51),
            rows("class", 50),
            "Size Some(53) more than 50 members in `K`",
        ),
        (
            rows("er", 51),
            rows("er", 50),
            "Size Some(53) more than 50 attributes in `E`",
        ),
    ];
    for (over, at, expected) in &cases {
        assert_eq!(refusals(over), [*expected], "{over}");
        assert_eq!(refusals(at), Vec::<String>::new(), "{at}");
    }
    // 101 nodes and 200 edges: the node cap, and the cost 20,200.
    assert_eq!(
        refusals(&chain(101, 100)),
        [
            "Size None more than 100 nodes",
            "Size None more than 20000 nodes × edges"
        ]
    );
    // 100 nodes and 201 edges: the edge cap, and the cost 20,100.
    assert_eq!(
        refusals(&chain(100, 102)),
        [
            "Size None more than 200 edges",
            "Size None more than 20000 nodes × edges"
        ]
    );
    // 100 nodes, 199 edges and one unread statement: 101 nodes, 200 edges.
    let unread = format!("{}  ?? what\n", chain(100, 100));
    assert_eq!(
        refusals(&unread),
        [
            "Size None more than 100 nodes",
            "Size None more than 20000 nodes × edges"
        ]
    );
    // Two `<br>` lines of 150 bytes each are within the label cap.
    let lines = format!("flowchart TD\n  A[\"{0}<br>{0}\"]\n", "z".repeat(150));
    assert_eq!(refusals(&lines), Vec::<String>::new());
}

/// C-3589: an id starting `__` and a class other than `human` and `agent`
/// are gate refusals at their diagram line; `human` and `agent` pass. The
/// outline cannot hold another class, so the reader leaves its statement
/// unread and the check refuses any `:::` or `class` in it.
#[test]
fn caps_and_ir_check_outline_gates() {
    let unread = |needle: &str| format!("`{needle}` in a statement the reader leaves unread");
    let text = concat!(
        "flowchart TD\n",
        "  A:::human --> B:::agent\n",
        "  __x --> A\n",
        "  C:::other\n",
        "  D[\"x:::y\"] --> E\n",
        "  B --> __x\n",
    );
    assert_eq!(
        refusals(text),
        [
            "Gate Some(3) id `__x`".to_owned(),
            format!("Gate Some(4) {}", unread(":::"))
        ]
    );
    assert_eq!(
        refusals("sequenceDiagram\n  participant __p\n  __p->>B: x\n"),
        ["Gate Some(2) id `__p`"]
    );
    // An ER `class` statement passes preflight and stays unread, refused
    // whatever class it names.
    assert_eq!(
        refusals("erDiagram\n  E {\n    string a\n  }\n  class E other\n  class E human\n"),
        [
            format!("Gate Some(5) {}", unread("class")),
            format!("Gate Some(6) {}", unread("class"))
        ]
    );
    assert_eq!(
        refusals("classDiagram\n  class K:::other\n  class L\n"),
        [format!("Gate Some(2) {}", unread(":::"))]
    );
    assert_eq!(
        refusals("stateDiagram-v2\n  [*] --> s:::human\n  s --> [*]\n"),
        Vec::<String>::new()
    );
    let hand = Outline {
        nodes: vec![Node {
            ordinal: 1,
            id: "__n".to_owned(),
            label: vec!["N".to_owned()],
            kind: NodeKind::Decision,
            accent: Accent::Human,
            line: 7,
        }],
        ..Outline::default()
    };
    let found = check::check(&hand);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].kind, found[0].line), (RefusalKind::Gate, Some(7)));
}

/// Every source here is one Mermaid 12.4.1 accepts and draws with a class
/// other than `human` and `agent`, styling, or an id starting `__`; each
/// earns a gate refusal at the given line. The header line's rest and the
/// text after an `accDescr { }` are read, a sequence line splits at every
/// `;`, and unread text is refused on any `__`, `:::`, `class` or styling
/// word in it, in any case and past quotes.
#[test]
fn gates_refuse_what_mermaid_applies() {
    let cases: [(&str, u32); 44] = [
        ("stateDiagram-v2 [*] --> A:::evil\n", 1),
        ("sequenceDiagram A->>__B: x\n", 1),
        ("flowchart TD\naccDescr { x } A:::evil\n", 2),
        ("flowchart TD\naccDescr { x } B --> __q\n", 2),
        ("flowchart TD\naccDescr {\nx } A:::evil\n", 3),
        ("stateDiagram-v2\nA --> B class B evil\n", 2),
        ("flowchart TD\nsubgraph s\nA\nend class A evil\n", 4),
        ("erDiagram\nA { string x } class A evil\n", 2),
        ("erDiagram\nA ||--o{ B : x class A evil\n", 2),
        ("stateDiagram-v2\nhide empty description class A evil\n", 2),
        ("stateDiagram-v2\nstate A {\n B\n}class A evil\n", 4),
        ("erDiagram\nA\nCLASS A evil\n", 3),
        ("stateDiagram-v2\nA --> B\nclass A human;evil\n", 3),
        ("flowchart TD\nA:::human.x\n", 2),
        ("flowchart TD\nA:::human!x\n", 2),
        ("flowchart TD\nA:::human$x\n", 2),
        ("flowchart TD\nA:::human,x\n", 2),
        ("flowchart TD\nA:::human&B\n", 2),
        ("erDiagram\nA:::human,x\n", 2),
        ("stateDiagram-v2\nA --> B:::human!x\n", 2),
        ("flowchart TD\nA[\"line1\nline2\"]:::evil\n", 3),
        ("flowchart TD\nA --> __x!\n", 2),
        ("flowchart TD\nA --> __x$y\n", 2),
        ("stateDiagram-v2\nA --> __x!\n", 2),
        ("stateDiagram-v2\nA --> __x$y\n", 2),
        ("sequenceDiagram\nA->>B: x [;participant __D\n", 2),
        ("sequenceDiagram\nA->>B: say \"hi; C->>__D: y\n", 2),
        (
            "sequenceDiagram\nparticipant A as say \"hi; participant __D\n",
            2,
        ),
        ("sequenceDiagram\nloop say \"hi; participant __D\nend\n", 2),
        (
            "sequenceDiagram\nNote over A: say \"hi; participant __D\n",
            2,
        ),
        ("flowchart TD\nA--x__B-->\nC\n", 2),
        ("flowchart TD\nA--o__B-->\nC\n", 2),
        ("flowchart TD\nA==x__B==>\nC\n", 2),
        ("flowchart TD\nA-.-x__B-.->\nC\n", 2),
        ("sequenceDiagram\nA-X__B: x\n", 2),
        ("erDiagram\n0__B\n", 2),
        ("erDiagram\n5__B:::evil\n", 2),
        ("erDiagram\nA ||--o{ B : \"x\"0__C\n", 2),
        ("erDiagram\nA\n0class A evil\n", 3),
        ("erDiagram\nA\n0class A,B evil\n", 3),
        ("stateDiagram-v2\nA --> B classDef human fill:red\n", 2),
        ("stateDiagram-v2\nA --> B style B fill:red\n", 2),
        ("erDiagram\nA ||--o{ B : x classDef human fill:red\n", 2),
        ("erDiagram\nA ||--o{ B : x style A fill:red\n", 2),
    ];
    let mut missed = Vec::new();
    for (text, line) in &cases {
        let found = refusals(text);
        if !found
            .iter()
            .any(|r| r.starts_with(&format!("Gate Some({line}) ")))
        {
            missed.push(format!("{text:?}: {found:?}"));
        }
    }
    assert!(
        missed.is_empty(),
        "{} missed:\n{}",
        missed.len(),
        missed.join("\n")
    );
    // The header line's rest reads as a statement of its own.
    let ids = |outline: &Outline| {
        outline
            .nodes
            .iter()
            .map(|n| n.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&read("erDiagram A\n")), ["A"]);
    assert_eq!(ids(&read("stateDiagram-v2 %% note\nA\n")), ["A"]);
    // A link or white space ends the class, as in Mermaid; these draw.
    for text in [
        "flowchart TD\nA:::human-->B\n",
        "flowchart TD\nA:::human & B\n",
    ] {
        let outline = read(text);
        assert!(outline.unread.is_empty(), "{text:?}");
        assert_eq!(outline.nodes[0].accent, Accent::Human, "{text:?}");
        assert_eq!(refusals(text), Vec::<String>::new(), "{text:?}");
    }
}

/// Two underscores in a row anywhere in a source refuse it at the first
/// such line, entity spellings Mermaid draws as `_` decoded first: every
/// way Mermaid 12.4.1 accepts an id drawn as `__x`, read or unread, ends
/// here. One underscore, or one entity, passes.
#[test]
fn source_gate_refuses_two_underscores() {
    let what = "two underscores in a row (`__`) are not allowed in a diagram";
    let cases: [(&str, u32); 17] = [
        ("flowchart TD\nsubgraph \"__x\" [T]\nA\nend\n", 2),
        ("flowchart TD\nsubgraph \"__x\"[T]\nA\nend\n", 2),
        ("flowchart TD\nA __proto__@--> B\n", 2),
        ("flowchart TD\nA __e@==> C\n", 2),
        ("stateDiagram-v2\n#95;#95;x --> B\n", 2),
        ("stateDiagram-v2\nA --> B #95;#95;x --> C\n", 2),
        ("sequenceDiagram\nparticipant #95;#95;x\n", 2),
        ("stateDiagram-v2\nA --> #95;#95;x\n", 2),
        ("stateDiagram-v2\nstate \"t\" as #95;#95;x\n", 2),
        ("erDiagram\n#95;#95;x ||--o{ B : r\n", 2),
        ("flowchart TD\nA --> B\nB --> _#95;x\n", 3),
        ("flowchart TD\nA --> #095;#0095;x\n", 2),
        ("flowchart TD\nA --> #lowbar;#UnderBar;x\n", 2),
        ("flowchart TD\nA --> #x5f;#X5F;x\n", 2),
        ("flowchart TD\nA --> &#95;_x\n", 2),
        ("sequenceDiagram\nA->>B: x\n%% __ in a comment\n", 3),
        ("flowchart TD\nA --> __x\nB --> __y\n", 2),
    ];
    let mut missed = Vec::new();
    for (text, line) in &cases {
        let found: Vec<String> = diagram::lint(text)
            .iter()
            .map(|r| format!("{:?} {:?} {}", r.kind, r.line, r.what))
            .collect();
        if found != [format!("Gate Some({line}) {what}")] {
            missed.push(format!("{text:?}: {found:?}"));
        }
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
    for text in [
        "flowchart TD\nA_B --> C_D\n",
        "flowchart TD\nA[\"x #95; y\"] --> B\n",
        "flowchart TD\nA[\"#LOWBAR;#LOWBAR;\"] --> B\n",
    ] {
        assert_eq!(diagram::lint(text), Vec::<Refusal>::new(), "{text:?}");
    }
}

/// The state reader takes `#name;` for an entity, as Mermaid does, never
/// for a comment: a line holding one stays unread for the gates. A `#`
/// that starts no entity code still starts a comment.
#[test]
fn state_entity_code_starts_no_comment() {
    for text in [
        "stateDiagram-v2\n#hello; X --> Y\n",
        "stateDiagram-v2\nA --> B #hello; X --> Y\n",
    ] {
        let lines: Vec<u32> = read(text).unread.iter().map(|u| u.line).collect();
        assert_eq!(lines, [2], "{text:?}");
    }
    for text in [
        "stateDiagram-v2\n# hello X --> Y\n",
        "stateDiagram-v2\n#a-b; X --> Y\n",
    ] {
        let outline = read(text);
        assert!(outline.unread.is_empty(), "{text:?}: {:?}", outline.unread);
        assert!(outline.edges.is_empty(), "{text:?}");
    }
}

/// No corpus fixture outside `hostile/` earns a gate refusal, from the
/// checks or from preflight: the gates refuse what Mermaid would apply, not
/// what the corpus writes.
#[test]
fn corpus_earns_no_gate_refusal() {
    let mut refused = Vec::new();
    for dir in ["docs", "note", "repo"] {
        for entry in std::fs::read_dir(corpus().join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let gates: Vec<Refusal> = check::check(&read(&text))
                .into_iter()
                .chain(diagram::lint(&text))
                .filter(|r| r.kind == RefusalKind::Gate)
                .collect();
            if !gates.is_empty() {
                refused.push(format!("{}: {gates:?}", path.display()));
            }
        }
    }
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}

/// C-3588, C-3589, S-3568 (reader half): a statement the reader does not
/// know is unread with its line and is no refusal, so the source still goes
/// to Mermaid, which accepts `rect` at the pinned version; it counts as one
/// node and one edge.
#[test]
fn reader_unread_lines() {
    let text = concat!(
        "sequenceDiagram\n",
        "  A->>B: x\n",
        "  rect rgb(0, 0, 0)\n",
        "    B->>A: y\n",
        "  end\n",
    );
    let outline = read(text);
    let unread: Vec<(u32, &str)> = outline
        .unread
        .iter()
        .map(|u| (u.line, u.text.as_str()))
        .collect();
    assert_eq!(unread, [(3, "rect rgb(0, 0, 0)")]);
    assert_eq!(check::check(&outline), Vec::<Refusal>::new());
    let facts = BlockFacts::of(&outline);
    assert_eq!((facts.nodes, facts.edges), (3, 3));
}

/// C-3574 item 1: weight is nodes + edges + member rows; a class of 3
/// members and 2 methods adds 5, an entity of 4 attributes adds 4, and an
/// unread line adds 2.
#[test]
fn block_weight_counts_rows() {
    let class = BlockFacts::of(&read(concat!(
        "classDiagram\n",
        "  class K {\n",
        "    +int a\n",
        "    +int b\n",
        "    +int c\n",
        "    +run()\n",
        "    +stop()\n",
        "  }\n",
    )));
    assert_eq!((class.nodes, class.edges, class.rows), (1, 0, 5));
    assert_eq!(class.weight, 6);
    let entity = BlockFacts::of(&read(concat!(
        "erDiagram\n",
        "  E {\n",
        "    string a\n",
        "    string b\n",
        "    string c\n",
        "    string d\n",
        "  }\n",
    )));
    assert_eq!((entity.nodes, entity.edges, entity.rows), (1, 0, 4));
    assert_eq!(entity.weight, 5);
    let plain = BlockFacts::of(&read("flowchart TD\n  A --> B\n"));
    let unread = BlockFacts::of(&read("flowchart TD\n  A --> B\n  ?? what\n"));
    assert_eq!(plain.weight, 3);
    assert_eq!(unread.weight, plain.weight + 2);
}

/// C-3574 item 2: every `Auto(w)` in `TABLE` is at least the smallest weight
/// among its family's corpus fixtures outside `hostile/`; a family that
/// cannot draw its smallest fixture must be `Click`.
#[test]
fn budget_not_below_smallest_fixture() {
    let mut smallest: Vec<(Key, u32)> = Vec::new();
    for set in ["docs", "note", "repo"] {
        for entry in std::fs::read_dir(corpus().join(set)).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            let Ok(header) = types::read_header(&text) else {
                continue;
            };
            let weight = BlockFacts::of(&read(&text)).weight;
            match smallest.iter_mut().find(|(key, _)| *key == header.key) {
                Some((_, least)) => *least = (*least).min(weight),
                None => smallest.push((header.key, weight)),
            }
        }
    }
    assert_eq!(smallest.len(), types::TABLE.len(), "{smallest:?}");
    for row in &types::TABLE {
        let least = smallest
            .iter()
            .find(|(key, _)| *key == row.key)
            .map(|(_, least)| *least)
            .unwrap();
        eprintln!(
            "{:?}: {:?}, smallest fixture weight {least}",
            row.key, row.budget
        );
        if let DrawBudget::Auto(Some(limit)) = row.budget {
            assert!(limit >= least, "{:?}: Auto({limit}) below {least}", row.key);
        }
    }
}

/// C-3589: each at-cap fixture reads and checks within 100 ms and earns no
/// refusal. Runs in the `console-timing` group, alone.
#[test]
fn timing_reader_at_caps() {
    for family in ["flowchart", "sequence", "state", "class", "er"] {
        let text = at_cap(family);
        let start = Instant::now();
        let outline = read(&text);
        let found = check::check(&outline);
        let elapsed = start.elapsed();
        assert!(found.is_empty(), "{family}: {found:?}");
        assert!(
            elapsed <= Duration::from_millis(100),
            "{family}: {elapsed:?}"
        );
    }
}

/// What the differential compares of one source, from either side.
#[derive(Debug, Default)]
struct Model {
    /// Node id to its label lines.
    labels: BTreeMap<String, Vec<String>>,
    /// Edge endpoints, sorted.
    edges: Vec<(String, String)>,
    /// Member rows per class or entity, for those with any.
    rows: BTreeMap<String, u64>,
    /// Node and edge counts.
    counts: (u64, u64),
}

/// Label lines as the reader splits them, so `a<br/>b` and `a <br> b`
/// compare equal to `["a", "b"]`.
fn label_lines(label: &str) -> Vec<String> {
    let br = regex::Regex::new(r"(?i)<br\s*/?>").unwrap_or_else(|e| panic!("{e}"));
    br.split(label).map(|line| line.trim().to_owned()).collect()
}

/// The reader's side: a sequence diagram's nodes are its participants and
/// its edges its messages; the counts are `BlockFacts`', unread lines in,
/// less the nested states and transitions left out of the compare.
fn reader_model(outline: &Outline) -> Model {
    let (labels, mut edges): (BTreeMap<_, _>, Vec<_>) = if outline.family == Key::Sequence {
        let labels = outline.participants.iter();
        let edges = outline.messages.iter();
        (
            labels
                .map(|p| (p.id.clone(), label_lines(&p.label)))
                .collect(),
            edges.map(|m| (m.from.clone(), m.to.clone())).collect(),
        )
    } else {
        // Mermaid's state model holds the root document only, so states
        // inside a composite and their transitions stay out of the compare.
        let nested: Vec<&String> = outline.groups.iter().flat_map(|g| &g.members).collect();
        let root = |id: &String| outline.family != Key::State || !nested.contains(&id);
        let labels = outline.nodes.iter().filter(|n| root(&n.id));
        let edges = outline
            .edges
            .iter()
            .filter(|e| root(&e.from) && root(&e.to));
        (
            labels
                .map(|n| (n.id.clone(), label_lines(&n.label.join("<br>"))))
                .collect(),
            edges.map(|e| (e.from.clone(), e.to.clone())).collect(),
        )
    };
    edges.sort();
    let mut rows = BTreeMap::new();
    for member in &outline.members {
        *rows.entry(member.owner.clone()).or_default() += 1;
    }
    let facts = BlockFacts::of(outline);
    let (all_nodes, all_edges) = if outline.family == Key::Sequence {
        (outline.participants.len(), outline.messages.len())
    } else {
        (outline.nodes.len(), outline.edges.len())
    };
    let dropped =
        |all: usize, kept: usize| u64::try_from(all - kept).unwrap_or_else(|e| panic!("{e}"));
    Model {
        counts: (
            u64::from(facts.nodes) - dropped(all_nodes, labels.len()),
            u64::from(facts.edges) - dropped(all_edges, edges.len()),
        ),
        labels,
        edges,
        rows,
    }
}

/// Mermaid's side, from one row of `oracle/model.mjs`.
fn oracle_model(row: &serde_json::Value) -> Model {
    let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_owned();
    let mut model = Model::default();
    for node in row["nodes"].as_array().into_iter().flatten() {
        let id = text(&node["id"]);
        if let Some(rows) = node["rows"].as_u64().filter(|&rows| rows > 0) {
            model.rows.insert(id.clone(), rows);
        }
        // Mermaid holds `#quot;` and `#9829;` as `ﬂ°quot¶ß` and
        // `ﬂ°°9829¶ß` until it draws; back to the source form.
        let label = text(&node["label"]).replace("ﬂ°°", "#").replace("ﬂ°", "#");
        model
            .labels
            .insert(id, label_lines(&label.replace("¶ß", ";")));
    }
    let edges = row["edges"].as_array().into_iter().flatten();
    model.edges = edges
        .map(|edge| (text(&edge["from"]), text(&edge["to"])))
        .collect();
    model.edges.sort();
    let count = |key: &str| row[key].as_u64().unwrap_or_else(|| panic!("no {key}"));
    model.counts = (count("node_count"), count("edge_count"));
    model
}

/// The entries of `ours` that `theirs` lacks, counted as a multiset; at
/// most six, so a report stays short.
fn missing<T: PartialEq + Clone + std::fmt::Debug>(ours: &[T], theirs: &[T]) -> Vec<T> {
    let mut left = theirs.to_vec();
    let mut found = Vec::new();
    for item in ours {
        match left.iter().position(|other| other == item) {
            Some(at) => {
                left.remove(at);
            }
            None => found.push(item.clone()),
        }
    }
    found.truncate(6);
    found
}

/// The aspects in which the reader differs from Mermaid, each with a sample.
fn differences(ours: &Model, theirs: &Model) -> BTreeMap<&'static str, String> {
    let mut found = BTreeMap::new();
    let ids = |model: &Model| model.labels.keys().cloned().collect::<Vec<_>>();
    if ids(ours) != ids(theirs) {
        let only = (
            missing(&ids(ours), &ids(theirs)),
            missing(&ids(theirs), &ids(ours)),
        );
        found.insert(
            "ids",
            format!("reader only {:?}, Mermaid only {:?}", only.0, only.1),
        );
    }
    let common = ours
        .labels
        .keys()
        .filter(|id| theirs.labels.contains_key(*id));
    let labels: Vec<String> = common
        .clone()
        .filter(|id| ours.labels.get(*id) != theirs.labels.get(*id))
        .take(6)
        .map(|id| {
            let (ours, theirs) = (ours.labels.get(id), theirs.labels.get(id));
            format!("{id}: {ours:?} vs {theirs:?}")
        })
        .collect();
    if !labels.is_empty() {
        found.insert("labels", labels.join("; "));
    }
    if ours.edges != theirs.edges {
        let only = (
            missing(&ours.edges, &theirs.edges),
            missing(&theirs.edges, &ours.edges),
        );
        found.insert(
            "edges",
            format!("reader only {:?}, Mermaid only {:?}", only.0, only.1),
        );
    }
    let rows: Vec<String> = common
        .filter(|id| ours.rows.get(*id) != theirs.rows.get(*id))
        .take(6)
        .map(|id| format!("{id}: {:?} vs {:?}", ours.rows.get(id), theirs.rows.get(id)))
        .collect();
    if !rows.is_empty() {
        found.insert("rows", rows.join("; "));
    }
    if ours.counts != theirs.counts {
        found.insert(
            "counts",
            format!("{:?} vs {:?}", ours.counts, theirs.counts),
        );
    }
    found
}

/// How long `model.mjs` may take over the whole corpus.
const ORACLE_TIMEOUT: Duration = Duration::from_secs(60);

/// Mermaid's model of each path, one row each, from the oracle package.
/// `None`, with a message, when `node` or the package's `node_modules` is
/// missing; with `HEX_T11_ORACLE_REQUIRED=1`, as in CI, that fails instead.
fn oracle_rows(paths: &[PathBuf]) -> Option<Vec<serde_json::Value>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-ui/oracle");
    let required = std::env::var("HEX_T11_ORACLE_REQUIRED").is_ok_and(|value| value == "1");
    let skip = |why: String| {
        assert!(!required, "HEX_T11_ORACLE_REQUIRED=1, but {why}");
        eprintln!("reader_differential skipped: {why}");
        None
    };
    if !dir.join("node_modules/mermaid").is_dir() {
        let dir = dir.display();
        return skip(format!("{dir} has no node_modules: run `npm ci` there"));
    }
    let child = Command::new("node")
        .arg(dir.join("model.mjs"))
        .args(paths)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let child = match child {
        Ok(child) => child,
        Err(e) => return skip(format!("`node` does not start: {e}")),
    };
    // A Mermaid hang would stall the suite: the wait is bounded, and the
    // child killed by its PID when the bound passes. The waiting thread is
    // detached; it ends with the child.
    let pid = child.id().to_string();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(child.wait_with_output()));
    let Ok(waited) = receiver.recv_timeout(ORACLE_TIMEOUT) else {
        let kill = if cfg!(windows) {
            Command::new("taskkill").args(["/F", "/PID", &pid]).status()
        } else {
            Command::new("kill").args(["-9", &pid]).status()
        };
        panic!("model.mjs ran past {ORACLE_TIMEOUT:?}; killed pid {pid}: {kill:?}");
    };
    let output = waited.unwrap_or_else(|e| panic!("model.mjs: {e}"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "model.mjs: {stderr}");
    Some(serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("model.mjs: {e}")))
}

/// The failure of fixture `key`, if any: it differs as `found` says, and
/// `listed` holds the aspects `known-differences.toml` records for it.
fn verdict(key: &str, found: &BTreeMap<&str, String>, listed: Option<&[String]>) -> Option<String> {
    let aspects: Vec<&str> = found.keys().copied().collect();
    match listed {
        Some(listed) if listed == aspects.as_slice() => None,
        Some(listed) => Some(format!("{key}: listed {listed:?}, now {found:?}")),
        None if found.is_empty() => None,
        None => Some(format!("{key}: {found:?}")),
    }
}

/// The known-differences match fails both ways: on a listed difference
/// that is fixed, on one that changed aspect, and on an unlisted one.
#[test]
fn differential_known_differences_fail_when_fixed() {
    let model = |to: &str| Model {
        labels: [("A", vec!["A".to_owned()]), ("B", vec!["B".to_owned()])]
            .into_iter()
            .map(|(id, label)| (id.to_owned(), label))
            .collect(),
        edges: vec![("A".to_owned(), to.to_owned())],
        rows: BTreeMap::new(),
        counts: (2, 1),
    };
    let edges = ["edges".to_owned()];
    let listed = Some(edges.as_slice());
    let differ = differences(&model("B"), &model("A"));
    assert_eq!(differ.keys().copied().collect::<Vec<_>>(), ["edges"]);
    assert_eq!(verdict("f", &differ, listed), None);
    let fixed = differences(&model("B"), &model("B"));
    assert!(fixed.is_empty());
    assert!(verdict("f", &fixed, listed).is_some());
    assert!(verdict("f", &differ, None).is_some());
    assert_eq!(verdict("f", &fixed, None), None);
    let mut relabelled = model("B");
    relabelled
        .labels
        .insert("A".to_owned(), vec!["other".to_owned()]);
    let changed = differences(&relabelled, &model("B"));
    assert!(verdict("f", &changed, listed).is_some());
}

/// The recorded differences: fixture to the aspects it differs in.
fn known_differences() -> BTreeMap<String, Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/t11/reader/known-differences.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
    let table: toml::Table = text.parse().unwrap_or_else(|e| panic!("{e}"));
    let mut known = BTreeMap::new();
    let entries = table.get("difference").and_then(toml::Value::as_array);
    for entry in entries.into_iter().flatten() {
        let field = |key: &str| {
            entry
                .get(key)
                .unwrap_or_else(|| panic!("{entry}: no {key}"))
        };
        let cause = field("cause").as_str().unwrap_or_default();
        let fixture = field("fixture").as_str().unwrap_or_default().to_owned();
        assert!(!cause.trim().is_empty(), "{fixture}: no cause");
        let differs = field("differs").as_array().into_iter().flatten();
        let mut aspects: Vec<String> = differs
            .map(|aspect| aspect.as_str().unwrap_or_default().to_owned())
            .collect();
        assert!(!aspects.is_empty(), "{fixture}: differs in nothing");
        aspects.sort();
        assert!(
            known.insert(fixture.clone(), aspects).is_none(),
            "{fixture}: twice"
        );
    }
    known
}

/// S-3567, C-3588, C-3574 item 1: for every accepted corpus fixture outside
/// `hostile/` and every at-cap fixture, the reader's node ids, labels, edge
/// endpoints, counts and member rows per class and entity equal Mermaid's
/// model. A mismatch fails unless `known-differences.toml` lists the fixture
/// with the aspects it differs in and a cause; a listed fixture that no
/// longer differs that way fails until its entry goes.
#[test]
fn reader_differential() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut keys = Vec::new();
    for dir in [
        "diagrams/docs",
        "diagrams/note",
        "diagrams/repo",
        "t11/at-cap",
    ] {
        let mut names: Vec<String> = std::fs::read_dir(root.join(dir))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| Path::new(name).extension().is_some_and(|ext| ext == "mmd"))
            .collect();
        names.sort();
        keys.extend(names.into_iter().map(|name| format!("{dir}/{name}")));
    }
    assert_eq!(keys.len(), 167 + 5, "the corpus and the at-cap fixtures");
    let paths: Vec<PathBuf> = keys.iter().map(|key| root.join(key)).collect();
    let Some(rows) = oracle_rows(&paths) else {
        return;
    };
    assert_eq!(rows.len(), keys.len());
    let mut known = known_differences();
    let mut failures = Vec::new();
    for (key, row) in keys.iter().zip(&rows) {
        assert_eq!(row["accepted"], true, "{key}: Mermaid refuses it");
        let text = std::fs::read_to_string(root.join(key)).unwrap();
        let found = differences(&reader_model(&read(&text)), &oracle_model(row));
        failures.extend(verdict(key, &found, known.remove(key).as_deref()));
    }
    failures.extend(
        known
            .keys()
            .map(|key| format!("{key}: listed, no such fixture")),
    );
    eprintln!("reader_differential: {} fixtures compared", keys.len());
    assert!(
        failures.is_empty(),
        "{}:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
