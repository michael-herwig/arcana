//! Contract tests of the diagram lint rules, from `adr_0035`: the seven
//! `diagram-*` rules under C-3551 as amended, fed by preflight and the
//! reader's `Outline` (C-3589). `hex_record_check` returns the findings of
//! `lint`, so the table test compares the two.
//!
//! Contracts: C-3551 as amended, C-3471.

use std::fmt::Write as _;

use hex::console::model::{Finding, FindingClass, Severity};
use hex::console::render::{
    RenderCtx, check, check_record, lint, lint_record, render_record, run_lint,
};

/// The `diagram-*` findings of `source`, leaving out `diagram-no-alt`, which
/// the tests of the other rules have no caption or takeaway to satisfy.
fn diagram(source: &str) -> Vec<Finding> {
    lint(source)
        .into_iter()
        .filter(|finding| {
            finding
                .rule
                .as_deref()
                .is_some_and(|r| r.starts_with("diagram-") && r != "diagram-no-alt")
        })
        .collect()
}

fn fence(body: &str) -> String {
    format!("```mermaid\n{body}\n```\n")
}

fn of_rule<'a>(findings: &'a [Finding], rule: &str) -> Vec<&'a Finding> {
    findings
        .iter()
        .filter(|finding| finding.rule.as_deref() == Some(rule))
        .collect()
}

fn nodes(count: usize) -> String {
    let mut text = String::from("flowchart TD\n");
    for n in 0..count {
        let _ = writeln!(text, "  N{n}[Node {n}]");
    }
    text
}

/// C-3551: each rule's class and severity, and `hex_record_check` reports
/// what `hex lint` reports.
#[test]
fn lint_rule_class_severity_table() {
    let rows: [(&str, &str, FindingClass, Severity); 7] = [
        (
            "diagram-gate",
            "flowchart TD\n  A --> B\n  click A href \"x\"",
            FindingClass::ForbiddenKey,
            Severity::Error,
        ),
        (
            "diagram-parse",
            "flowchart TD\n  A --> B\n  A !!! B",
            FindingClass::BadType,
            Severity::Warning,
        ),
        (
            "diagram-semantic",
            "flowchart TD",
            FindingClass::BadType,
            Severity::Error,
        ),
        (
            "diagram-size",
            &"flowchart TD\n".repeat(301),
            FindingClass::Misplaced,
            Severity::Error,
        ),
        (
            "diagram-size",
            &nodes(21),
            FindingClass::Misplaced,
            Severity::Warning,
        ),
        (
            "diagram-link",
            "flowchart TD\n  A --> B\n  %% link Z #a",
            FindingClass::BadType,
            Severity::Error,
        ),
        (
            "diagram-unsupported-type",
            "gantt\n  title x",
            FindingClass::BadType,
            Severity::Warning,
        ),
    ];
    for (rule, body, class, severity) in rows {
        let source = fence(body);
        let findings = lint(&source);
        let hit = findings
            .iter()
            .find(|f| f.rule.as_deref() == Some(rule) && f.severity == severity)
            .unwrap_or_else(|| panic!("{rule} {severity:?}: {findings:?}"));
        assert_eq!(hit.class, class, "{rule}");
        assert_eq!(hit.directive, "diagram", "{rule}");
        let tool = check(&source, usize::MAX);
        assert_eq!(tool.findings, findings, "{rule}: hex_record_check differs");
    }
    // `render=false` is source only: no rule of any kind.
    let off = "```mermaid {render=false}\nflowchart TD\n  click A href \"x\"\n```\n";
    assert_eq!(diagram(off), []);
}

/// S-3553: the semantic cases and every soft limit.
#[test]
fn lint_diagram_semantic_and_soft() {
    let semantic = |body: &str| {
        let findings = diagram(&fence(body));
        of_rule(&findings, "diagram-semantic")
            .into_iter()
            .map(|f| (f.line, f.severity, f.message.clone()))
            .collect::<Vec<_>>()
    };
    let empty = semantic("flowchart TD");
    assert_eq!(empty.len(), 1, "{empty:?}");
    assert!(empty[0].2.contains("empty"), "{empty:?}");
    assert_eq!(empty[0].1, Severity::Error);

    let end = semantic("flowchart TD\n  A --> end");
    assert_eq!(end.len(), 1, "{end:?}");
    assert_eq!(end[0].0, 3);
    assert!(end[0].2.contains("`end`"), "{end:?}");
    assert_eq!(semantic("flowchart TD\n  A --> End").len(), 1);
    assert_eq!(semantic("flowchart TD\n  A[end] --> B").len(), 1);
    // A subgraph closer, a quoted label and an id that holds `end` are fine.
    assert_eq!(
        semantic("flowchart TD\n  subgraph S\n    A --> B\n  end"),
        []
    );
    assert_eq!(
        semantic("flowchart TD\n  A[\"end\"] --> B\n  B --> endpoint"),
        []
    );

    let declared =
        semantic("sequenceDiagram\n  participant A\n  participant B\n  A->>B: hi\n  A->>C: lost");
    assert_eq!(declared.len(), 1, "{declared:?}");
    assert_eq!(declared[0].0, 6);
    assert!(declared[0].2.contains("undeclared"), "{declared:?}");
    // Implicit participants are not declared ones.
    assert_eq!(semantic("sequenceDiagram\n  A->>B: hi\n  B->>C: ok"), []);

    let soft = |body: &str| {
        let findings = diagram(&fence(body));
        of_rule(&findings, "diagram-size")
            .into_iter()
            .map(|f| (f.severity, f.message.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(soft(&nodes(20)), []);
    let over = soft(&nodes(21));
    assert_eq!(over.len(), 1, "{over:?}");
    assert_eq!(over[0].0, Severity::Warning);
    assert!(over[0].1.contains("21 nodes"), "{over:?}");

    let mut edges = String::from("flowchart TD\n");
    for n in 0..31 {
        let _ = writeln!(edges, "  A{} --> B{}", n % 10, n % 7);
    }
    let over = soft(&edges);
    assert_eq!(over.len(), 1, "{over:?}");
    assert!(over[0].1.contains("31 edges"), "{over:?}");
    assert_eq!(soft(&edges.replacen("  A0 --> B3\n", "", 1)), []);

    let sequence = |participants: usize, messages: usize| {
        let mut text = String::from("sequenceDiagram\n");
        for n in 0..participants {
            let _ = writeln!(text, "  participant P{n}");
        }
        for _ in 0..messages {
            text.push_str("  P0->>P1: ping\n");
        }
        text
    };
    assert_eq!(soft(&sequence(6, 15)), []);
    let over = soft(&sequence(7, 2));
    assert!(
        over.len() == 1 && over[0].1.contains("7 participants"),
        "{over:?}"
    );
    let over = soft(&sequence(2, 16));
    assert!(
        over.len() == 1 && over[0].1.contains("16 messages"),
        "{over:?}"
    );
}

/// S-3514: a label line of 41 columns warns, 40 does not; `<br>` splits.
#[test]
fn diagram_label_columns_lint() {
    let warns = |label: &str| {
        let findings = diagram(&fence(&format!("flowchart TD\n  A[\"{label}\"] --> B")));
        of_rule(&findings, "diagram-size")
            .into_iter()
            .map(|f| (f.line, f.severity))
            .collect::<Vec<_>>()
    };
    assert_eq!(warns(&"x".repeat(40)), []);
    assert_eq!(warns(&"x".repeat(41)), [(3, Severity::Warning)]);
    assert_eq!(warns(&"x".repeat(90)), [(3, Severity::Warning)]);
    let broken = format!("{}<br>{}", "x".repeat(40), "y".repeat(40));
    assert_eq!(warns(&broken), []);
    // CJK glyphs take two columns each.
    assert_eq!(warns(&"漢".repeat(20)), []);
    assert_eq!(warns(&"漢".repeat(21)), [(3, Severity::Warning)]);
}

/// S-3502: `fork1` and `join1` are plain ids; the `@{ shape }` form is refused.
#[test]
fn activity_fork_join_and_shape_refusal_lint() {
    let ok = fence("flowchart TD\n  S([Start]) --> fork1\n  fork1 --> A\n  A --> join1");
    assert_eq!(diagram(&ok), []);
    let bad = format!(
        "# T\n\n{}",
        fence("flowchart TD\n  S([Start]) --> fork1\n  F@{ shape: fork }")
    );
    let findings = diagram(&bad);
    let gate = of_rule(&findings, "diagram-gate");
    assert_eq!(gate.len(), 1, "{findings:?}");
    assert_eq!(gate[0].line, 6);
    assert_eq!(gate[0].severity, Severity::Error);
    assert!(gate[0].message.contains("@{"), "{gate:?}");
}

/// S-3503: three unsupported types warn with their pointer; `plantuml` is no diagram.
#[test]
fn unsupported_types_pill_lint() {
    let source = format!(
        "{}\n{}\n{}\n```plantuml\n@startuml\n@enduml\n```\n",
        fence("gantt\n  title x"),
        fence("pie\n  \"a\": 1"),
        fence("C4Container\n  title x"),
    );
    let findings = lint(&source);
    let found = of_rule(&findings, "diagram-unsupported-type");
    assert_eq!(found.len(), 3, "{findings:?}");
    assert!(found.iter().all(|f| f.severity == Severity::Warning));
    assert_eq!(found.iter().map(|f| f.line).collect::<Vec<_>>(), [2, 7, 12]);
    assert!(found[0].message.contains("dag"), "{found:?}");
    assert!(found[2].message.contains("flowchart"), "{found:?}");
    assert!(found[1].message.contains("`pie`"), "{found:?}");
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.rule.as_deref().is_some_and(|r| r.starts_with("diagram-")))
            .count(),
        3
    );
}

/// S-3519: the 33rd diagram of a record earns one `diagram-size` warning.
#[test]
fn diagram_count_cap_lint() {
    let one = fence("flowchart TD\n  A --> B");
    let at_cap = one.repeat(32);
    assert_eq!(diagram(&at_cap), []);
    let source = one.repeat(33);
    let findings = diagram(&source);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].rule.as_deref(), Some("diagram-size"));
    assert_eq!(findings[0].severity, Severity::Warning);
    assert_eq!(findings[0].line, 32 * 4 + 1);
    // A `render=false` fence does not count.
    let off = "```mermaid {render=false}\nflowchart TD\n  A --> B\n```\n";
    assert_eq!(diagram(&format!("{at_cap}{off}")), []);
}

/// The cap counts the blocks the renderer counts: a refused block is no count.
#[test]
fn diagram_count_cap_skips_refused_blocks() {
    let one = fence("flowchart TD\n  A --> B");
    let refused = fence("flowchart TD\n  click A x");
    let findings = diagram(&format!("{refused}{}", one.repeat(32)));
    assert!(
        findings
            .iter()
            .all(|f| f.rule.as_deref() != Some("diagram-size")),
        "{findings:?}"
    );
    let findings = diagram(&format!("{refused}{}", one.repeat(33)));
    let size: Vec<_> = findings
        .iter()
        .filter(|f| f.rule.as_deref() == Some("diagram-size"))
        .collect();
    assert_eq!(size.len(), 1, "{findings:?}");
    assert_eq!(size[0].line, 4 + 32 * 4 + 1);
}

/// S-3529: six refused `%% link` lines and two good ones.
#[test]
fn diagram_links_lint() {
    let body = "flowchart TD\n  Q[Release] --> A\n  %% link Q #release-steps\n  \
%% link A ../plans/x.md\n  %% link A javascript:x\n  %% link A //evil\n  \
%% link A ../../../../etc/passwd\n  %% link A %2e%2e/x\n  %% link A #missing\n  \
%% link Z #a";
    let source = format!("## Release steps\n\n{}", fence(body));
    let findings = lint(&source);
    let links = of_rule(&findings, "diagram-link");
    assert_eq!(links.len(), 6, "{findings:?}");
    assert!(links.iter().all(|f| f.severity == Severity::Error));
    // The bodies start on file line 4; the first bad link is the fifth body line.
    assert_eq!(
        links.iter().map(|f| f.line).collect::<Vec<_>>(),
        [8, 9, 10, 11, 12, 13]
    );
}

/// S-3505: refusals in order, and a finding's `line` is the file line.
#[test]
fn preflight_order_and_refusals_lint() {
    let at_ten = |body: &str| {
        let source = format!("{}{}", "\n".repeat(8), fence(body));
        let findings = diagram(&source);
        let gate: Vec<_> = findings
            .iter()
            .filter(|f| f.rule.as_deref() == Some("diagram-gate"))
            .map(|f| f.line)
            .collect();
        gate
    };
    // The diagram's line 3 is file line 12.
    assert_eq!(at_ten("flowchart TD\n  A --> B\n  click A x"), [12]);
    assert_eq!(at_ten("flowchart TD\n  A --> B\n  CLICK A x"), [12]);
    assert_eq!(at_ten("flowchart TD\n  A --> B\n  A-->B; click A x"), [12]);
    assert_eq!(at_ten("flowchart TD\n  A --> B\n  class A foo"), [12]);
    assert_eq!(at_ten("flowchart TD\n  A --> B\n  %%{init: {}}%%"), [12]);
    assert_eq!(at_ten("flowchart TD\n  A --> B\n  A --> B\u{0}"), [12]);
    assert_eq!(at_ten("---\ntitle: x\n---\nflowchart TD\n  A --> B"), [10]);
    for ok in [
        "flowchart TD\n  A[\"a<br/>b\"] --> B",
        "classDiagram\n  class Foo\n  Foo : +int x",
        "classDiagram\n  class Foo {\n    <<interface>>\n  }",
        "flowchart TD\n  A[\"<img onerror=x>\"] --> B",
    ] {
        assert_eq!(at_ten(ok), Vec::<u32>::new(), "{ok}");
    }
    let crlf = fence("flowchart TD\n  A --> B").replace('\n', "\r\n");
    assert_eq!(diagram(&crlf), []);
}

/// S-3506: one source per cap is a `diagram-size` error; reserved ids are gate refusals.
#[test]
fn caps_and_ir_check_lint() {
    let size_errors = |body: &str| -> Vec<String> {
        let findings = diagram(&fence(body));
        of_rule(&findings, "diagram-size")
            .into_iter()
            .filter(|f| f.severity == Severity::Error)
            .map(|f| f.message.clone())
            .collect()
    };
    let at = |count: usize| {
        let mut text = String::from("flowchart TD\n");
        for n in 0..count {
            let _ = writeln!(text, "  N{n}[x]");
        }
        text
    };
    assert_eq!(size_errors(&at(100)), Vec::<String>::new());
    let over = size_errors(&at(101));
    assert!(over.iter().any(|m| m.contains("100 nodes")), "{over:?}");
    let mut edges = String::from("flowchart TD\n");
    for n in 0..201 {
        let _ = writeln!(edges, "  A --> B{}", n % 40);
    }
    assert!(
        size_errors(&edges).iter().any(|m| m.contains("200 edges")),
        "{:?}",
        size_errors(&edges)
    );
    let mut people = String::from("sequenceDiagram\n");
    for n in 0..21 {
        let _ = writeln!(people, "  participant P{n}");
    }
    assert!(
        size_errors(&people)
            .iter()
            .any(|m| m.contains("20 participants"))
    );
    let mut talk = String::from("sequenceDiagram\n");
    for _ in 0..151 {
        talk.push_str("  A->>B: x\n");
    }
    assert!(
        size_errors(&talk)
            .iter()
            .any(|m| m.contains("150 messages"))
    );
    let label = format!("flowchart TD\n  A[\"{}\"] --> B", "x".repeat(201));
    assert!(size_errors(&label).iter().any(|m| m.contains("200 bytes")));
    let deep = "flowchart TD\n  subgraph a\n  subgraph b\n  subgraph c\n  subgraph d\n  X\n  end\n  end\n  end\n  end";
    assert!(size_errors(deep).iter().any(|m| m.contains("group levels")));
    assert!(
        size_errors(&"flowchart TD\n".repeat(301))
            .iter()
            .any(|m| m.contains("lines"))
    );

    let gate = |body: &str| {
        of_rule(&diagram(&fence(body)), "diagram-gate")
            .into_iter()
            .map(|f| f.line)
            .collect::<Vec<_>>()
    };
    assert_eq!(gate("flowchart TD\n  A --> __x"), [3]);
    assert_eq!(
        gate("flowchart TD\n  A:::human --> B:::agent"),
        Vec::<u32>::new()
    );
    assert_eq!(gate("flowchart TD\n  A:::other --> B"), [3]);
}

/// S-3568: a statement the reader does not know is a `diagram-parse` warning on its file line.
#[test]
fn reader_unread_lines_lint() {
    let source = format!(
        "# T\n\n{}",
        fence("flowchart TD\n  A --> B\n  A !!! B\n  C --> D")
    );
    let findings = diagram(&source);
    let parse = of_rule(&findings, "diagram-parse");
    assert_eq!(parse.len(), 1, "{findings:?}");
    assert_eq!(parse[0].line, 6);
    assert_eq!(parse[0].severity, Severity::Warning);
    assert_eq!(parse[0].class, FindingClass::BadType);
    assert!(parse[0].message.contains("A !!! B"), "{parse:?}");
    assert_eq!(diagram(&fence("flowchart TD\n  A --> B\n  C --> D")), []);
}

/// A `diagram` container takes the same rules as a fence.
#[test]
fn container_form_lints_like_a_fence() {
    let source = ":::diagram{#d caption=\"c\"}\nflowchart TD\n  A --> B\n  click A x\n:::\n";
    let findings = diagram(source);
    let gate = of_rule(&findings, "diagram-gate");
    assert_eq!(gate.len(), 1, "{findings:?}");
    assert_eq!(gate[0].line, 4);
}

/// S-3540: a rendered fence needs a caption source and a takeaway source;
/// `render=false` is exempt.
#[test]
fn lint_diagram_no_alt() {
    let body = "flowchart TD\n  A --> B";
    let no_alt = |source: &str| of_rule(&lint(source), "diagram-no-alt").len();
    let no_caption = format!("```mermaid {{desc=\"d\"}}\n{body}\n```\n");
    let no_takeaway = format!("```mermaid {{title=\"t\"}}\n{body}\n```\n");
    let off = "```mermaid {render=false}\nflowchart TD\n  A --> B\n  click A x\n```\n";
    let both = format!("```mermaid {{title=\"t\" desc=\"d\"}}\n{body}\n```\n");
    assert_eq!(no_alt(&no_caption), 1);
    assert_eq!(no_alt(&no_takeaway), 1);
    assert_eq!(no_alt(off), 0);
    assert_eq!(no_alt(&both), 0);
    // Two blocks, two findings, each on its opener line.
    let two = format!("{no_caption}\n{no_takeaway}");
    let findings = lint(&two);
    let hits = of_rule(&findings, "diagram-no-alt");
    assert_eq!(hits.iter().map(|f| f.line).collect::<Vec<_>>(), [1, 6]);
    assert_eq!(hits[0].class, FindingClass::MissingAttribute);
    assert_eq!(hits[0].severity, Severity::Error);
    assert_eq!(hits[0].directive, "diagram");
    assert!(hits[0].message.contains("caption"), "{hits:?}");
    assert!(hits[1].message.contains("takeaway"), "{hits:?}");
    // accTitle and accDescr are sources; a blank attribute is not one.
    let acc = fence("flowchart TD\n  accTitle: T\n  accDescr: D\n  A --> B");
    assert_eq!(no_alt(&acc), 0);
    let blank = format!("```mermaid {{title=\" \" desc=\"d\"}}\n{body}\n```\n");
    assert_eq!(no_alt(&blank), 1);
    // The container form (C-3550): `caption`, and the takeaway from `accDescr`;
    // a container has no `desc` attribute.
    let container = ":::diagram{#d caption=\"c\"}\nflowchart TD\n  accDescr: d\n  A --> B\n:::\n";
    assert_eq!(no_alt(container), 0);
    let container_desc = ":::diagram{#d caption=\"c\" desc=\"d\"}\nflowchart TD\n  A --> B\n:::\n";
    assert_eq!(no_alt(container_desc), 1);
    let bare = ":::diagram{#d}\nflowchart TD\n  A --> B\n:::\n";
    assert_eq!(no_alt(bare), 1);
    // A block that does not draw is not asked for an alternative.
    assert_eq!(no_alt(&fence("gantt\n  title x")), 0);
    assert_eq!(no_alt(&fence("flowchart TD\n  A --> B\n  click A x")), 0);
}

/// A relative `%% link` resolves against the record's own directory when the
/// renderer knows the record's path.
#[test]
fn link_target_resolves_against_record_path() {
    let link =
        |target: &str| format!("```mermaid\nflowchart TD\n  A --> B\n  %% link A {target}\n```\n");
    let links = |source: &str, record: &str| {
        let rendered = render_record(source, &RenderCtx::new(record));
        of_rule(&rendered.findings, "diagram-link").len()
    };
    // Three levels deep, `../../../x.md` stays inside the worktree.
    assert_eq!(links(&link("../../../x.md"), "docs/a/b/r.md"), 0);
    // At the root, `../x.md` leaves it.
    assert_eq!(links(&link("../x.md"), "r.md"), 1);
}

/// C-3551: a diagram finding shows as a pill, never as `hex-error`; the
/// container form still lints `diagram-no-alt`.
#[test]
fn diagram_finding_never_replaces_the_element() {
    let source = ":::diagram{caption=\"x\"}\nflowchart TD\n  A --> B\n:::\n";
    let rendered = render_record(source, &RenderCtx::new(".agents/plans/r.md"));
    let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
    assert!(html.contains("<hex-diagram"), "{html}");
    assert!(!html.contains("hex-error"), "{html}");
    assert_eq!(of_rule(&lint(source), "diagram-no-alt").len(), 1);
}

/// Lint, `hex_record_check` and the render judge a relative `%% link` by the
/// same record path.
#[test]
fn lint_and_render_agree_on_a_link_by_record_path() {
    let source = fence("flowchart TD\n  A --> B\n  %% link A ../../../x.md");
    let record = "docs/a/b/c/r.md";
    let links = |findings: &[Finding]| of_rule(findings, "diagram-link").len();
    let rendered = render_record(&source, &RenderCtx::new(record));
    assert_eq!(links(&rendered.findings), 0);
    assert_eq!(links(&lint_record(&source, Some(record))), 0);
    assert_eq!(links(&check_record(&source, 100, Some(record)).findings), 0);
    // No path: the default `.agents/plans/` directory is two levels deep.
    assert_eq!(links(&lint(&source)), 1);
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join(record);
    std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
    std::fs::write(&file, &source).expect("write");
    let out = run_lint(dir.path(), &[std::path::PathBuf::from(record)], true);
    assert!(!out.stdout.contains("diagram-link"), "{}", out.stdout);
}

/// A record given as `./docs/a/b.md` or with `..` is judged at its real depth.
#[test]
fn lint_normalises_the_record_path() {
    let source = fence("flowchart TD\n  A --> B\n  %% link A ../../../x.md");
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("docs/a/b.md");
    std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
    std::fs::write(&file, &source).expect("write");
    std::fs::create_dir_all(dir.path().join("docs/x")).expect("mkdir");
    let links = |record: &str| {
        let out = run_lint(dir.path(), &[std::path::PathBuf::from(record)], true);
        out.stdout.matches("diagram-link").count()
    };
    let plain = links("docs/a/b.md");
    assert_eq!(plain, 1, "two levels deep: ../../../ leaves the root");
    assert_eq!(links("./docs/a/b.md"), plain);
    assert_eq!(links("docs/x/../a/b.md"), plain);
    assert_eq!(links(&file.display().to_string()), plain);
}

/// A malformed attribute string keeps the fence's language, so the rules run.
#[test]
fn malformed_fence_attrs_keep_the_language() {
    let source = "```mermaid {title=\"x\nflowchart TD\n  A --> B\n  click A x\n```\n";
    let findings = lint(source);
    assert_eq!(of_rule(&findings, "diagram-gate").len(), 1, "{findings:?}");
}

/// A fence `desc` of more than 200 characters is a `fence-attr-value`; 200 is not.
#[test]
fn long_fence_desc_is_fence_attr_value() {
    let source = |len: usize| {
        format!(
            "```mermaid {{desc=\"{}\"}}\nflowchart TD\n  A --> B\n```\n",
            "d".repeat(len)
        )
    };
    let findings = lint(&source(201));
    assert_eq!(
        of_rule(&findings, "fence-attr-value").len(),
        1,
        "{findings:?}"
    );
    let findings = lint(&source(200));
    assert!(
        of_rule(&findings, "fence-attr-value").is_empty(),
        "{findings:?}"
    );
}

/// An undeclared participant is judged against every declaration of the source.
#[test]
fn participant_declarations_count_wherever_they_stand() {
    let semantic = |body: &str| {
        let findings = diagram(&fence(body));
        of_rule(&findings, "diagram-semantic")
            .into_iter()
            .map(|f| f.message.clone())
            .collect::<Vec<_>>()
    };
    let head = "sequenceDiagram\n";
    assert_eq!(
        semantic(&format!(
            "{head}  participant A\n  create participant B\n  A->>B: hi"
        )),
        Vec::<String>::new()
    );
    assert_eq!(
        semantic(&format!(
            "{head}  participant A; participant B\n  A->>B: hi"
        )),
        Vec::<String>::new()
    );
    assert_eq!(
        semantic(&format!(
            "{head}  participant A\n  A->>B: hi\n  participant B as Bob"
        )),
        Vec::<String>::new()
    );
    let bad = semantic(&format!(
        "{head}  participant A\n  participant B\n  A->>C: hi"
    ));
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].contains("`C`"), "{bad:?}");
    // One message to and from the same undeclared id is one finding.
    let own = semantic(&format!("{head}  participant B\n  A->>A: hi"));
    assert_eq!(own.len(), 1, "{own:?}");
}

/// `end` inside a comment or a quoted label is not the closer.
#[test]
fn end_in_comment_or_quotes_is_not_semantic() {
    let semantic = |body: &str| of_rule(&diagram(&fence(body)), "diagram-semantic").len();
    assert_eq!(
        semantic("flowchart TD\n  %% A --> end\n  A[\"go (end)\"] --> B"),
        0
    );
    assert_eq!(semantic("flowchart TD\n  A --> end"), 1);
    assert_eq!(semantic("flowchart TD\n  A --> B\n  C[end]"), 1);
}

/// Refusal and unread-line messages: no invented location, no soft warning
/// next to a size refusal, one `diagram-parse` per line.
#[test]
fn refusal_messages_and_dedupe() {
    let mut text = String::from("flowchart TD\n");
    for n in 0..101 {
        let _ = writeln!(text, "  N{n}[x]");
    }
    let findings = diagram(&fence(&text));
    let sizes = of_rule(&findings, "diagram-size");
    assert_eq!(sizes.len(), 1, "{sizes:?}");
    assert!(!sizes[0].message.contains("line"), "{}", sizes[0].message);
    assert!(
        sizes[0].message.contains("100 nodes"),
        "{}",
        sizes[0].message
    );
    let parse = diagram(&fence("flowchart TD\n  A --> B\n  A !!! B; C !!! D"));
    assert_eq!(of_rule(&parse, "diagram-parse").len(), 1, "{parse:?}");
}
