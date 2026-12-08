//! Contract tests of the diagram track's server wave, written from `adr_0035`
//! (the amendments of 2026-12-06) before the code exists.
//!
//! Contracts: C-3471 (registry rows), C-3501, C-3502, C-3504, C-3574 (budget
//! half), C-3595, C-011.

use std::fs;
use std::path::{Path, PathBuf};

use hex::console::diagram::{model, types};
use hex::console::render::{RenderCtx, lint, render_record};
use model::{
    Accent, BlockFacts, Edge, Frame, FrameKind, Group, Head, LineStyle, Link, Member, MemberKind,
    Message, Node, NodeKind, Outline, Participant, Preflighted, Refusal, RefusalKind, Unread,
};
use types::{CAPS, DrawBudget, Header, Key, MAX_BLOCKS, TABLE, Unsupported, entry, read_header};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn header(text: &str) -> Header {
    read_header(text).unwrap_or_else(|gone| panic!("{text:?} is unsupported: {gone:?}"))
}

fn gone(text: &str) -> Unsupported {
    match read_header(text) {
        Err(gone) => gone,
        Ok(found) => panic!("{text:?} is supported: {found:?}"),
    }
}

/// C-3502: `TABLE` holds exactly the five release 1 keys, each with the
/// headers the record lists; C-3504: gantt, timeline and native C4 are
/// unsupported with their pointer; C-3574 item 2: one draw budget per key,
/// none `Click` or `Source`.
#[test]
fn table_keys_and_pointers() {
    let keys: Vec<&str> = TABLE.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(keys, ["flowchart", "sequence", "state", "class", "er"]);

    let headers = |key: Key| entry(key).headers.to_vec();
    assert_eq!(headers(Key::Flowchart), ["flowchart", "graph"]);
    assert_eq!(headers(Key::Sequence), ["sequenceDiagram"]);
    assert_eq!(headers(Key::State), ["stateDiagram-v2", "stateDiagram"]);
    assert_eq!(headers(Key::Class), ["classDiagram"]);
    assert_eq!(headers(Key::Er), ["erDiagram"]);

    let budgets: Vec<DrawBudget> = TABLE.iter().map(|row| row.budget).collect();
    assert_eq!(
        budgets,
        [
            DrawBudget::Auto(Some(80)),
            DrawBudget::Auto(None),
            DrawBudget::Auto(Some(40)),
            DrawBudget::Auto(Some(30)),
            DrawBudget::Auto(Some(64)),
        ]
    );
    assert!(
        budgets
            .iter()
            .all(|budget| matches!(budget, DrawBudget::Auto(_))),
        "no family is Click or Source today"
    );

    let table_pointer = "use the plan `dag` directive or a table until release 2";
    let c4_pointer = "use a flowchart with boundary subgraphs until release 2";
    for (source, pointer) in [
        ("gantt\n  title Plan", Some(table_pointer)),
        ("timeline\n  title Log", Some(table_pointer)),
        ("C4Context\n  title Map", Some(c4_pointer)),
        ("C4Container\n  title Map", Some(c4_pointer)),
        ("pie\n  \"a\": 1", None),
        ("plantuml", None),
        ("mindmap", None),
    ] {
        assert_eq!(gone(source).pointer, pointer, "{source}");
    }
}

/// C-3574 item 2: `Auto(None)` has no limit, `Auto(n)` allows weight up to
/// and including `n`, `Click` and `Source` never run automatically.
#[test]
fn draw_budget_within() {
    assert!(DrawBudget::Auto(None).within(u32::MAX));
    assert!(DrawBudget::Auto(Some(80)).within(80));
    assert!(!DrawBudget::Auto(Some(80)).within(81));
    assert!(!DrawBudget::Click.within(0));
    assert!(!DrawBudget::Source.within(0));
}

/// C-3502 header reading: the first line that is not blank, a `%%` comment
/// or an `acc` line; a flowchart header takes one of the five directions.
#[test]
fn header_reading() {
    for (text, key, line) in [
        ("flowchart TD\n  A-->B", Key::Flowchart, 1),
        ("graph LR;\n  A-->B", Key::Flowchart, 1),
        ("flowchart\n  A-->B", Key::Flowchart, 1),
        (
            "\n%% a note\n\naccTitle: T\n  flowchart RL\n",
            Key::Flowchart,
            5,
        ),
        ("graph TB", Key::Flowchart, 1),
        ("graph BT", Key::Flowchart, 1),
        ("sequenceDiagram\n  A->>B: hi", Key::Sequence, 1),
        ("stateDiagram-v2\n  [*] --> A", Key::State, 1),
        ("stateDiagram\n  [*] --> A", Key::State, 1),
        ("classDiagram\n  class A", Key::Class, 1),
        ("erDiagram\n  A ||--o{ B : has", Key::Er, 1),
    ] {
        assert_eq!(header(text), Header { key, line }, "{text:?}");
    }

    let bad = gone("flowchart LL\n  A-->B");
    assert_eq!((bad.token.as_str(), bad.line), ("flowchart LL", 1));
    assert_eq!(gone("flowchart TD x").token, "flowchart TD x");
    assert_eq!(
        gone("Flowchart TD").token,
        "Flowchart",
        "headers are case-sensitive"
    );
    assert_eq!(gone("\n\nsankey-beta").line, 3);
    assert_eq!(gone("").token, "");
}

/// C-3514, C-3574: the caps stand, and a record renders at most 32 blocks.
#[test]
fn caps_and_block_limit() {
    assert_eq!(MAX_BLOCKS, 32);
    assert_eq!(CAPS.nodes, 100);
    assert_eq!(CAPS.edges, 200);
    assert_eq!(CAPS.cost, 20_000);
    assert_eq!(CAPS.members, 50);
    assert_eq!(CAPS.messages, 150);
    assert_eq!(CAPS.participants, 20);
    assert_eq!(CAPS.groups, 30);
    assert_eq!(CAPS.group_depth, 3);
    assert_eq!(CAPS.label_bytes, 200);
}

fn node(ordinal: u32, id: &str) -> Node {
    Node {
        ordinal,
        id: id.to_owned(),
        label: vec![id.to_owned(), "second line".to_owned()],
        kind: NodeKind::Decision,
        accent: Accent::Human,
        line: ordinal + 1,
    }
}

fn edge(ordinal: u32, from: &str, to: &str) -> Edge {
    Edge {
        ordinal,
        from: from.to_owned(),
        to: to.to_owned(),
        label: Some("yes".to_owned()),
        style: LineStyle::Dotted,
        tail: Head::None,
        head: Head::Arrow,
        from_count: None,
        to_count: None,
        line: ordinal + 4,
    }
}

fn sample() -> Outline {
    Outline {
        family: Key::Flowchart,
        nodes: vec![node(1, "a"), node(2, "b"), node(3, "c")],
        edges: vec![edge(1, "a", "b"), edge(2, "b", "c")],
        groups: vec![Group {
            ordinal: 1,
            id: "g".to_owned(),
            title: "Group".to_owned(),
            members: vec!["a".to_owned(), "b".to_owned()],
            depth: 1,
            line: 2,
        }],
        participants: vec![Participant {
            ordinal: 1,
            id: "u".to_owned(),
            label: "User".to_owned(),
            actor: true,
            line: 2,
        }],
        messages: vec![Message {
            ordinal: 1,
            from: "u".to_owned(),
            to: "u".to_owned(),
            text: "ping".to_owned(),
            style: LineStyle::Solid,
            head: Head::Cross,
            note: None,
            line: 3,
        }],
        frames: vec![Frame {
            ordinal: 1,
            kind: FrameKind::Alt,
            label: "ok".to_owned(),
            depth: 1,
            first: 1,
            last: 1,
            line: 3,
        }],
        members: vec![Member {
            ordinal: 1,
            owner: "Box".to_owned(),
            kind: MemberKind::Attribute,
            text: "string id".to_owned(),
            keys: vec!["PK".to_owned()],
            line: 5,
        }],
        unread: vec![Unread {
            line: 9,
            text: "weird".to_owned(),
        }],
    }
}

/// C-3588: the `Outline` is plain data that survives a JSON round trip, refuses
/// a field it does not know, and comes out in source order.
#[test]
fn outline_shapes() {
    let outline = sample();
    let json = serde_json::to_value(&outline).expect("serialises");
    let back: Outline = serde_json::from_value(json.clone()).expect("reads back");
    assert_eq!(back, outline);

    // Unknown fields are refused at the top and in a nested element.
    let mut top = json.clone();
    top["extra"] = true.into();
    assert!(serde_json::from_value::<Outline>(top).is_err());
    let mut nested = json.clone();
    nested["nodes"][0]["extra"] = true.into();
    assert!(serde_json::from_value::<Outline>(nested).is_err());

    // Output is sorted by ordinal whatever order the reader pushed in.
    let mut shuffled = sample();
    shuffled.nodes.reverse();
    shuffled.edges.reverse();
    let sorted = shuffled.sorted();
    assert_eq!(sorted, outline);
    let ordinals: Vec<u32> = sorted.nodes.iter().map(|n| n.ordinal).collect();
    assert_eq!(ordinals, [1, 2, 3]);

    // The other contract types round trip the same way.
    let preflighted = Preflighted {
        text: "flowchart TD\n\n  A-->B".to_owned(),
        title: Some("Path".to_owned()),
        descr: Some("The path.".to_owned()),
        caption: Some("Caption".to_owned()),
        takeaway: Some("Takeaway".to_owned()),
        links: vec![Link {
            node: "A".to_owned(),
            target: "#top".to_owned(),
            line: 3,
        }],
        line_map: vec![5, 6, 7],
    };
    let value = serde_json::to_value(&preflighted).expect("serialises");
    let read: Preflighted = serde_json::from_value(value).expect("reads back");
    assert_eq!(read, preflighted);

    let refusal = Refusal {
        kind: RefusalKind::Gate,
        line: Some(7),
        what: "`click`".to_owned(),
    };
    let value = serde_json::to_value(&refusal).expect("serialises");
    assert_eq!(
        serde_json::from_value::<Refusal>(value).expect("reads back"),
        refusal
    );
}

/// C-3588's count rule and C-3574 item 1's weight: a sequence diagram counts
/// participants as nodes and messages as edges, each unread statement counts
/// as one node and one edge, and weight is nodes + edges + member rows.
#[test]
fn block_facts_count_and_weigh() {
    let facts = BlockFacts::of(&sample());
    // Flowchart: 3 nodes and 2 edges, plus one unread statement.
    assert_eq!((facts.nodes, facts.edges, facts.rows), (4, 3, 1));
    assert_eq!(facts.cost, 12);
    assert_eq!(facts.weight, 8);

    let mut sequence = sample();
    sequence.family = Key::Sequence;
    sequence.unread.clear();
    let facts = BlockFacts::of(&sequence);
    assert_eq!((facts.nodes, facts.edges), (1, 1));

    let at_cap = Outline {
        family: Key::Sequence,
        participants: (1..=20)
            .map(|n| Participant {
                ordinal: n,
                id: format!("p{n}"),
                label: format!("P{n}"),
                actor: false,
                line: n,
            })
            .collect(),
        messages: (1..=150)
            .map(|n| Message {
                ordinal: n,
                from: "p1".to_owned(),
                to: "p2".to_owned(),
                text: "m".to_owned(),
                style: LineStyle::Solid,
                head: Head::Arrow,
                note: None,
                line: n,
            })
            .collect(),
        ..Outline::default()
    };
    let facts = BlockFacts::of(&at_cap);
    assert_eq!(
        facts.weight, 170,
        "the record's weight of a sequence diagram at its caps"
    );
    assert!(entry(Key::Sequence).budget.within(facts.weight));
}

/// The line map turns a diagram line into the record's file line.
#[test]
fn preflighted_line_map() {
    let preflighted = Preflighted {
        text: "a\nb\nc".to_owned(),
        line_map: vec![10, 11, 12],
        ..Preflighted::default()
    };
    assert_eq!(preflighted.file_line(1), Some(10));
    assert_eq!(preflighted.file_line(3), Some(12));
    assert_eq!(preflighted.file_line(0), None);
    assert_eq!(preflighted.file_line(4), None);
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = fs::read_dir(dir) else {
        panic!("{} is not readable", dir.display());
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// C-3595: until a Rust engine passes the exit gate no engine dependency
/// enters `crates/hex/Cargo.toml`, and nothing under `console::diagram`
/// lays a diagram out (the reader and the text alternative read, never draw).
#[test]
fn no_engine_dependency() {
    let manifest = fs::read_to_string(root().join("Cargo.toml")).expect("reads the manifest");
    for engine in ["mermaid-rs-renderer", "merman"] {
        assert!(
            !manifest.contains(engine),
            "crates/hex/Cargo.toml names {engine}"
        );
    }

    let mut files = Vec::new();
    rust_files(&root().join("src/console/diagram"), &mut files);
    assert!(
        files.len() >= 2,
        "the diagram module holds its files: {files:?}"
    );
    for file in files {
        let text = fs::read_to_string(&file).expect("reads a diagram file");
        for call in [
            "console::layout",
            "super::layout",
            "layout::",
            "mermaid_rs_renderer",
            "merman",
        ] {
            assert!(
                !text.contains(call),
                "{} calls a layout: `{call}`",
                file.display()
            );
        }
    }
}

fn repo_root() -> PathBuf {
    root().parent().and_then(Path::parent).map_or_else(
        || panic!("{} has no workspace root", root().display()),
        Path::to_path_buf,
    )
}

fn source_of(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn html_of(source: &str) -> (String, bool) {
    let rendered = render_record(source, &RenderCtx::new("docs/a.md"));
    let html = rendered
        .blocks
        .iter()
        .map(|block| block.html.as_str())
        .collect::<String>();
    (html, rendered.has_diagram)
}

/// C-3501: a `mermaid` fence and a `diagram` container both go to
/// `render_block`, and any other language stays a code block. A drawn block
/// sets `has_diagram`; other languages do not.
#[test]
fn fence_and_container_route_to_render_block() {
    for walker in ["src/console/render/code.rs", "src/console/render/walk.rs"] {
        let text = source_of(walker);
        assert!(
            text.contains("render_block("),
            "{walker} never calls render_block"
        );
        assert!(
            !text.contains("layout::"),
            "{walker} still draws the subset itself"
        );
    }
    assert!(source_of("src/console/diagram/block.rs").contains("preflight::preflight_at("));

    let (fence, has_diagram) = html_of("```mermaid\ngraph TD\n  A[One] --> B[Two]\n```\n");
    assert!(fence.contains("<hex-diagram"), "{fence}");
    assert!(has_diagram, "a drawn block loads the diagram assets");

    let container = ":::diagram{#flow caption=\"Flow\"}\nflowchart TD\n  A[One] --> B[Two]\n:::\n";
    let (container, has_diagram) = html_of(container);
    assert!(container.contains("<hex-diagram"), "{container}");
    assert!(has_diagram);

    let (other, has_diagram) = html_of("```plantuml\nAlice -> Bob\n```\n");
    assert!(!other.contains("<hex-diagram"), "{other}");
    assert!(other.contains("class=\"code\""), "a code block: {other}");
    assert!(!has_diagram);
}

/// C-3471, C-3551 as amended: `rules/diagram.rs` registers the seven rows,
/// each with the class and severity of the record's table (`diagram-parse` a
/// warning, `diagram-size` an error or a warning by the finding), and the
/// registry lists them. The registry is crate-private, so the test reads its
/// source.
#[test]
fn seven_rule_rows() {
    let rows =
        regex::Regex::new(r#"Rule::new\(\s*"(diagram-[a-z-]+)",\s*(\w+),\s*Level::(\w+)\s*\)"#)
            .unwrap_or_else(|error| panic!("{error}"));
    let source = source_of("src/console/render/rules/diagram.rs");
    let found: Vec<(&str, &str, &str)> = rows
        .captures_iter(&source)
        .filter_map(|caps| {
            Some((
                caps.get(1)?.as_str(),
                caps.get(2)?.as_str(),
                caps.get(3)?.as_str(),
            ))
        })
        .collect();
    assert_eq!(
        found,
        [
            ("diagram-gate", "ForbiddenKey", "Error"),
            ("diagram-parse", "BadType", "Warning"),
            ("diagram-semantic", "BadType", "Error"),
            ("diagram-no-alt", "MissingAttribute", "Error"),
            ("diagram-size", "Misplaced", "PerFinding"),
            ("diagram-link", "BadType", "Error"),
            ("diagram-unsupported-type", "BadType", "Warning"),
        ]
    );
    assert!(
        !source.contains("diagram-render"),
        "`diagram-render` left the table"
    );

    let registry = source_of("src/console/render/rules/mod.rs");
    let table = registry
        .split_once("const RULES")
        .and_then(|(_, rest)| rest.split_once("];"))
        .map_or_else(
            || panic!("rules/mod.rs has no RULES table"),
            |(table, _)| table,
        );
    assert_eq!(
        table.matches("diagram::").count(),
        7,
        "RULES lists the seven rows"
    );
}

/// C-011: a wall-clock bound in a `console_t11_*` binary is named `timing_*`
/// and runs alone, so both `console-timing` override blocks carry its filter;
/// the group stays one thread wide and no retry is added.
#[test]
fn timing_filter_present() {
    let text = fs::read_to_string(repo_root().join(".config/nextest.toml"))
        .unwrap_or_else(|error| panic!("nextest.toml: {error}"));
    let config: toml::Table = text
        .parse()
        .unwrap_or_else(|error| panic!("nextest.toml does not parse: {error}"));
    let overrides = config
        .get("profile")
        .and_then(|profile| profile.get("default"))
        .and_then(|default| default.get("overrides"))
        .and_then(toml::Value::as_array)
        .unwrap_or_else(|| panic!("no [[profile.default.overrides]]"));
    assert_eq!(overrides.len(), 2, "the two console-timing blocks");
    for block in overrides {
        let filter = block
            .get("filter")
            .and_then(toml::Value::as_str)
            .unwrap_or_default();
        assert!(
            filter.contains("binary(/^console_t11_/) and test(/^timing_/)"),
            "a block lacks the filter: {filter}"
        );
    }
    assert!(!text.contains("retries"), "a timing bound never retries");
    let group = config
        .get("test-groups")
        .and_then(|groups| groups.get("console-timing"))
        .and_then(|group| group.get("max-threads"))
        .and_then(toml::Value::as_integer);
    assert_eq!(group, Some(1));
}

fn lint_rules(source: &str) -> Vec<String> {
    lint(source)
        .into_iter()
        .filter_map(|finding| finding.rule)
        .collect()
}

/// S-3539 (C-3406 as amended, C-3550): a `mermaid` fence takes `render`
/// (bool) and `desc` (string); a bad bool is `fence-attr-value`, any other
/// attribute is `fence-attr-unknown`.
#[test]
fn mermaid_fence_attrs() {
    let fence = |attrs: &str| {
        format!(
            "```mermaid {{{attrs}}}\nflowchart TD\n  accTitle: T\n  accDescr: D\n  A --> B\n```\n"
        )
    };
    assert_eq!(lint_rules(&fence("render=false")), Vec::<String>::new());
    assert_eq!(lint_rules(&fence("render=maybe")), ["fence-attr-value"]);
    assert_eq!(
        lint_rules(&fence("desc=\"One sentence.\"")),
        Vec::<String>::new()
    );
    assert_eq!(lint_rules(&fence("size=3")), ["fence-attr-unknown"]);
    let desc = |chars: usize| fence(&format!("desc=\"{}\"", "é".repeat(chars)));
    assert_eq!(lint_rules(&desc(200)), Vec::<String>::new());
    assert_eq!(lint_rules(&desc(201)), ["fence-attr-value"]);
}
