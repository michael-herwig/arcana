//! The `mermaid` own language (C-3413, C-3542): the tokenizer's classes and
//! the projection. The source view that shows it is not wired into the code
//! block path yet, so the test compiles the tokenizer file itself; it has no
//! dependency beyond `std`.

#[path = "../src/console/render/langs/mermaid.rs"]
mod mermaid;

use mermaid::tokens;

/// The classed tokens of `line`, plain text left out.
fn classed(line: &str) -> Vec<(&'static str, &str)> {
    tokens(line)
        .into_iter()
        .filter(|(class, _)| !class.is_empty())
        .collect()
}

fn of_class<'a>(line: &'a str, class: &str) -> Vec<&'a str> {
    classed(line)
        .into_iter()
        .filter(|(c, _)| *c == class)
        .map(|(_, text)| text)
        .collect()
}

/// C-3542: every listed class gets its `t-` class, and the text of the
/// tokens is the line (C-3414).
#[test]
fn mermaid_tokenizer_classes() {
    // The header keyword and its direction.
    assert_eq!(
        classed("flowchart LR"),
        [("keyword", "flowchart"), ("keyword", "LR")]
    );
    assert_eq!(
        classed("graph TD"),
        [("keyword", "graph"), ("keyword", "TD")]
    );
    assert_eq!(classed("sequenceDiagram"), [("keyword", "sequenceDiagram")]);
    assert_eq!(classed("stateDiagram-v2"), [("keyword", "stateDiagram-v2")]);
    assert_eq!(classed("erDiagram"), [("keyword", "erDiagram")]);
    assert_eq!(
        classed("  direction RL"),
        [("keyword", "direction"), ("keyword", "RL")]
    );
    // A direction word elsewhere is an id.
    assert_eq!(classed("LR"), [("variable", "LR")]);

    // Each listed per-type keyword.
    for word in [
        "subgraph",
        "end",
        "participant",
        "actor",
        "alt",
        "else",
        "opt",
        "loop",
        "par",
        "state",
        "class",
        "note",
        "autonumber",
        "accTitle",
        "accDescr",
    ] {
        assert_eq!(
            classed(&format!("  {word} x")),
            [("keyword", word), ("variable", "x")],
            "{word}"
        );
    }
    assert_eq!(of_class("Note over A,B: hi", "keyword"), ["Note"]);
    assert_eq!(of_class("endpoint --> done", "keyword"), Vec::<&str>::new());

    // Each listed arrow and cardinality marker.
    for arrow in [
        "-->", "---", "-.->", "-.-", "==>", "===", "->>", "-->>", "->", "-x", "--x", "--o", "<-->",
        "<|--", "--|>", "<|..", "..|>", "*--", "..>",
    ] {
        let line = format!("A {arrow} B");
        assert_eq!(of_class(&line, "punct"), [arrow], "{line}");
        assert_eq!(of_class(&line, "variable"), ["A", "B"], "{line}");
    }
    for marker in ["||--o{", "||--||", "}o--||", "|o--o|", "}|..|{", "||..o{"] {
        let line = format!("CUSTOMER {marker} ORDER : places");
        assert_eq!(of_class(&line, "punct"), [marker], "{line}");
        assert_eq!(
            of_class(&line, "variable"),
            ["CUSTOMER", "ORDER"],
            "the text after the colon stays plain: {line}"
        );
    }
}

/// C-3542: labels, comments, the palette classes and ids.
#[test]
fn mermaid_tokenizer_labels_comments_and_ids() {
    // Strings and bracket labels.
    assert_eq!(
        of_class("A[\"Open (the) gate\"] --> B{Signed?}", "string"),
        ["[\"Open (the) gate\"]", "{Signed?}"]
    );
    assert_eq!(
        of_class("A((Start)) --> B([End])", "string"),
        ["((Start))", "([End])"]
    );
    assert_eq!(of_class("A -->|yes| B", "string"), ["|yes|"]);
    assert_eq!(of_class("A -->|yes| B", "punct"), ["-->"]);
    assert_eq!(
        of_class("subgraph s1 [\"Phase one\"]", "string"),
        ["[\"Phase one\"]"]
    );
    assert_eq!(
        of_class("A[never closed --> B", "string"),
        ["[never closed --> B"]
    );

    // Comments.
    assert_eq!(
        classed("A --> B %% the hot path"),
        [
            ("variable", "A"),
            ("punct", "-->"),
            ("variable", "B"),
            ("comment", "%% the hot path")
        ]
    );
    assert_eq!(
        classed("%% only a comment"),
        [("comment", "%% only a comment")]
    );

    // The two classes of the console's palette.
    assert_eq!(
        classed("A:::human --> B:::agent"),
        [
            ("variable", "A"),
            ("type", ":::human"),
            ("punct", "-->"),
            ("variable", "B"),
            ("type", ":::agent")
        ]
    );
    assert_eq!(of_class("A:::other", "type"), Vec::<&str>::new());

    // Ids.
    assert_eq!(
        of_class("node_1 --> node_2", "variable"),
        ["node_1", "node_2"]
    );
    assert_eq!(of_class("n1 --> 2", "variable"), ["n1"]);
}

/// C-3414: the tokens of every line, plain text included, join to the
/// literal byte for byte.
#[test]
fn mermaid_tokenizer_projection_is_the_literal() {
    for line in [
        "",
        "flowchart LR",
        "  A[\"Open\"] -->|yes| B{Signed?}:::human",
        "A -.-> B %% note",
        "CUSTOMER ||--o{ ORDER : places",
        "participant A as Alice",
        "A->>B: hello, world",
        "é — ü --> \u{1F600}",
        "A[unclosed",
        "A --",
        "|",
        ":::",
        ":::hum",
        "%%",
        "stateDiagram-v",
        "a<b>c & \"d\"",
        "x \u{202e} y",
    ] {
        let joined: String = tokens(line).into_iter().map(|(_, text)| text).collect();
        assert_eq!(joined, line, "{line:?}");
        assert!(
            tokens(line).iter().all(|(_, text)| !text.is_empty()),
            "no empty token: {line:?}"
        );
    }
}
