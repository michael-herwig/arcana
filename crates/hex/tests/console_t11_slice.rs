//! The server slice of the diagram work (`adr_0035`): the subset renderer is
//! gone, the DAG keeps its SVG allowlist, and the plan template's wave graph
//! renders as a block with its text alternative.
//!
//! Contracts: C-3525, C-3598, C-3084, C-3554, C-3581, C-009. Scenarios:
//! S-3516 (DAG half), S-3525 (wave graph half), S-3574.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use hex::console::layout;
use hex::console::model::{PlanGraph, PlanNode, WorkState};
use hex::console::render::{RenderCtx, render_record};
use regex::Regex;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Message, WebSocket};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, block_on, http_client, session_cookie};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn node(id: &str, wave: u32, state: WorkState) -> PlanNode {
    PlanNode {
        id: id.to_owned(),
        title: format!("Title of {id}"),
        state,
        wave,
    }
}

/// C-3525, C-3554: the subset renderer is deleted. Its two files are gone and
/// `layout` offers the DAG only.
#[test]
fn subset_renderer_is_deleted() {
    let layout_dir = manifest().join("src/console/layout");
    for gone in ["parse.rs", "drawing.rs"] {
        assert!(
            !layout_dir.join(gone).exists(),
            "{gone} still holds the subset renderer"
        );
    }
    let module = read(&layout_dir.join("mod.rs"));
    for name in ["pub fn diagram", "mod parse", "mod drawing", "EdgeKind"] {
        assert!(!module.contains(name), "layout/mod.rs still has `{name}`");
    }
    assert!(module.contains("pub fn dag"), "the DAG stays");
}

/// S-3516 (DAG half), C-3598, C-3084: the DAG's SVG writes only the elements
/// and attributes of C-3598's lists, `data-*` values are numbers or ids, and
/// none of the refused names appears.
#[test]
fn dag_svg_allowlist() {
    let graph = PlanGraph {
        nodes: vec![
            node("P1", 1, WorkState::Done),
            node("P2", 1, WorkState::Active),
            node("P3", 2, WorkState::Pending),
        ],
        edges: vec![
            ["P1".to_owned(), "P3".to_owned()],
            ["P2".to_owned(), "P3".to_owned()],
        ],
        critical_path: vec!["P1".to_owned(), "P3".to_owned()],
    };
    let svg = layout::dag(&graph)
        .svg
        .unwrap_or_else(|| panic!("a 3 node DAG has an svg"));
    let elements: BTreeSet<&str> = [
        "svg", "g", "rect", "circle", "ellipse", "line", "polyline", "polygon", "path",
    ]
    .into();
    let attributes: BTreeSet<&str> = [
        "viewBox",
        "preserveAspectRatio",
        "x",
        "y",
        "width",
        "height",
        "rx",
        "ry",
        "cx",
        "cy",
        "r",
        "x1",
        "y1",
        "x2",
        "y2",
        "points",
        "d",
        "fill",
        "class",
        "role",
        "aria-labelledby",
        "aria-describedby",
        "aria-hidden",
        "focusable",
    ]
    .into();
    let tag = Regex::new(r"<([A-Za-z][A-Za-z0-9]*)([^>]*)>").unwrap_or_else(|e| panic!("{e}"));
    let attr =
        Regex::new(r#"([A-Za-z][A-Za-z0-9-]*)(?:="([^"]*)")?"#).unwrap_or_else(|e| panic!("{e}"));
    let mut seen = 0;
    for found in tag.captures_iter(&svg) {
        seen += 1;
        let name = &found[1];
        assert!(elements.contains(name), "element {name} in {svg}");
        for pair in attr.captures_iter(found[2].trim_end_matches('/')) {
            let key = &pair[1];
            let value = pair.get(2).map_or("", |m| m.as_str());
            assert!(
                key.starts_with("data-") || attributes.contains(key),
                "attribute {key} in {svg}"
            );
            match key {
                "fill" | "preserveAspectRatio" => assert_eq!(value, "none", "{svg}"),
                "data-from" | "data-to" => {
                    assert!(["P1", "P2", "P3"].contains(&value), "{key}={value}");
                }
                _ => {}
            }
        }
    }
    assert!(seen >= 3, "an svg and two edges: {svg}");
    for refused in [
        "<text",
        "<marker",
        "<defs",
        "<use",
        "foreignObject",
        "<script",
        "<style",
        "style=",
        "href",
        "onclick",
        "onload",
    ] {
        assert!(!svg.contains(refused), "{refused} in {svg}");
    }
}

/// S-3525 (wave graph half), C-3525: the plan template's wave graph renders
/// as a `hex-diagram` block with its text alternative, and the server HTML
/// holds no `svg`, `iframe` or `img`.
#[test]
fn plan_template_wave_graph_renders() {
    let template = read(&manifest().join("../../hex/hex-init/assets/templates/plan.md"));
    let rendered = render_record(&template, &RenderCtx::new("docs/plan.md"));
    let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
    assert!(
        rendered.has_diagram,
        "the wave graph loads the diagram assets"
    );
    assert!(html.contains("<hex-diagram"), "{html}");
    assert!(
        html.contains("<summary>Diagram as text</summary>"),
        "no text alternative in the wave graph block"
    );
    assert!(
        !html.contains("hex-error"),
        "the wave graph is refused: {html}"
    );
    for refused in ["<svg", "<iframe", "<img"] {
        assert!(!html.contains(refused), "{refused} in the server HTML");
    }
    let text = html
        .split_once("<details class=\"dg-text\">")
        .unwrap_or_else(|| panic!("no text details in {html}"))
        .1;
    for group in ["<li>Wave 1", "<li>Wave 2"] {
        assert!(
            text.contains(group),
            "{group} missing from the text part: {text}"
        );
    }
    for (n, id) in [(1, "P1"), (2, "P2"), (3, "P3")] {
        let row = format!(" data-n=\"{n}\" data-c=\"n-{id}\">Step {n}: {id} ");
        assert!(
            text.contains(&row),
            "row {id} missing from the text part: {text}"
        );
    }
}

/// The release 1 types, one fixture each (S-001): the flowchart with both accents and a
/// dotted line, the activity with fork and join, the C4 style with a boundary subgraph,
/// then sequence, state, class and ER.
///
/// The third field is the node rows its "Diagram as text" lists: the states of a state
/// diagram leave out the start and end marks, a group is a heading, not a row.
const RELEASE_1: [(&str, &str, usize); 7] = [
    ("flowchart", "note/flowchart-01.mmd", 3),
    ("activity", "note/flowchart-02.mmd", 8),
    ("c4", "note/flowchart-03.mmd", 4),
    ("sequence", "note/sequence-01.mmd", 2),
    ("state", "note/state-01.mmd", 4),
    ("class", "note/class-01.mmd", 3),
    ("er", "note/er-01.mmd", 3),
];

fn diagram_source(file: &str) -> String {
    read(&manifest().join("tests/fixtures/diagrams").join(file))
}

/// A record holding one captioned, described fence of each release 1 type.
fn release_1_record() -> String {
    let mut text = String::from("# Release 1\n\n");
    for (kind, file, _) in RELEASE_1 {
        write!(
            text,
            "```mermaid {{#d-{kind} title=\"Caption of {kind}\" desc=\"Takeaway of {kind}.\"}}\n{}```\n\n",
            diagram_source(file)
        )
        .unwrap_or_else(|e| panic!("{e}"));
    }
    text
}

/// The records of the fixture trees that hold a diagram fence or container.
fn diagram_records() -> Vec<(String, String)> {
    let tests = manifest().join("tests/fixtures");
    let mut found = vec![("release 1 fixtures".to_owned(), release_1_record())];
    let opens = Regex::new(r"(?m)^\s*(```mermaid|:::diagram)").unwrap_or_else(|e| panic!("{e}"));
    let mut stack = vec![tests];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .flatten()
        {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "md") {
                let text = fs::read_to_string(&path).unwrap_or_default();
                if opens.is_match(&text) {
                    found.push((path.display().to_string(), text));
                }
            }
        }
    }
    found
}

/// Every `.mmd` fixture under `tests/fixtures/diagrams`, with its source.
fn mmd_fixtures() -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut stack = vec![manifest().join("tests/fixtures/diagrams")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .flatten()
        {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "mmd") {
                found.push((path.display().to_string(), read(&path)));
            }
        }
    }
    found
}

/// The `hex-diagram` elements of `html`, tags included.
fn diagram_blocks(html: &str) -> Vec<&str> {
    html.split("<hex-diagram")
        .skip(1)
        .map(|rest| {
            rest.split_once("</hex-diagram>")
                .map_or(rest, |(body, _)| body)
        })
        .collect()
}

fn assert_no_picture(html: &str, what: &str) {
    for refused in ["<svg", "<iframe", "<img", "<canvas", "<object", "<embed"] {
        assert!(
            !html.contains(refused),
            "{refused} in the server HTML of {what}"
        );
    }
}

type Ws = WebSocket<std::net::TcpStream>;

fn ws_connect(server: &Server, cookie: &str) -> Ws {
    let port = server.port();
    let stream =
        std::net::TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|error| panic!("{error}"));
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(30)))
        .unwrap_or_else(|error| panic!("{error}"));
    let mut request = format!("ws://127.0.0.1:{port}/ws/v1")
        .into_client_request()
        .unwrap_or_else(|error| panic!("{error}"));
    for (name, value) in [
        ("Cookie", cookie.to_owned()),
        ("Origin", format!("http://127.0.0.1:{port}")),
        ("Sec-WebSocket-Protocol", "hex.console.v1".to_owned()),
    ] {
        request.headers_mut().insert(
            name,
            value.parse().unwrap_or_else(|error| panic!("{error}")),
        );
    }
    let (socket, _) = tokio_tungstenite::tungstenite::client(request, stream)
        .unwrap_or_else(|error| panic!("the upgrade is accepted: {error}"));
    socket
}

fn ws_recv(ws: &mut Ws) -> Value {
    loop {
        match ws
            .read()
            .unwrap_or_else(|error| panic!("no frame in time: {error}"))
        {
            Message::Text(text) => {
                return serde_json::from_str(text.as_str())
                    .unwrap_or_else(|error| panic!("{error}: {text}"));
            }
            Message::Close(frame) => panic!("the socket closed: {frame:?}"),
            _ => {}
        }
    }
}

fn ws_until(ws: &mut Ws, ty: &str) -> Value {
    loop {
        let frame = ws_recv(ws);
        if frame.get("type").and_then(Value::as_str) == Some(ty) {
            return frame;
        }
    }
}

/// S-3574, C-3581: every diagram fixture record, as the renderer writes it, as the
/// record page carries it and as a `record.changed` morph carries an edited block,
/// holds no diagram `svg` and no `iframe`. The DAG's `svg` lives in the plan views, not
/// in a `hex-diagram`.
#[test]
fn record_html_has_no_diagram_svg() {
    let records = diagram_records();
    assert!(!records.is_empty(), "the release 1 record is always there");
    for (name, text) in &records {
        let rendered = render_record(text, &RenderCtx::new("docs/a.md"));
        let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
        assert!(
            html.contains("<hex-diagram"),
            "{name} holds a diagram: {html}"
        );
        assert_no_picture(&html, name);
    }

    // Every `.mmd` fixture (note, docs, repo, hostile), as a mermaid fence.
    let fixtures = mmd_fixtures();
    assert!(
        fixtures.len() > 100,
        "the .mmd fixtures shrank: {}",
        fixtures.len()
    );
    for (name, source) in &fixtures {
        let fenced = format!("```mermaid\n{source}\n```\n");
        let rendered = render_record(&fenced, &RenderCtx::new("docs/a.md"));
        let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
        assert_no_picture(&html, name);
    }

    let repo = TempRepo::new();
    repo.write("docs/r1.md", &release_1_record());
    repo.commit_all("a record");
    let server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    let cookie = session_cookie(&server);
    let url = format!("{}/r/docs/r1.md", server.base_url());
    let page = block_on(async {
        let response = http_client()
            .get(url)
            .header(reqwest::header::COOKIE, &cookie)
            .header(reqwest::header::ACCEPT, "text/html")
            .send()
            .await
            .unwrap_or_else(|e| panic!("GET: {e}"));
        assert_eq!(response.status().as_u16(), 200);
        response.text().await.unwrap_or_else(|e| panic!("{e}"))
    });
    let blocks = diagram_blocks(&page);
    assert_eq!(blocks.len(), RELEASE_1.len(), "{page}");
    for block in blocks {
        assert_no_picture(block, "a diagram block of the page");
    }
    assert!(!page.contains("<iframe"), "an iframe in the record page");

    let mut ws = ws_connect(&server, &cookie);
    let welcome = ws_recv(&mut ws);
    assert_eq!(welcome["type"], "welcome");
    ws.send(Message::text(
        json!({
            "schema_version": 1,
            "id": "01JEB000000000000000000001",
            "type": "hello",
            "data": {
                "subscriptions": [{"topic": "record", "key": "docs/r1.md"}],
                "pending_actions": []
            }
        })
        .to_string(),
    ))
    .unwrap_or_else(|error| panic!("{error}"));
    ws_until(&mut ws, "snapshot");
    let edited = release_1_record().replace("Decision card", "Decision card, edited");
    assert_ne!(edited, release_1_record());
    fs::write(repo.root().join("docs/r1.md"), &edited).unwrap_or_else(|error| panic!("{error}"));
    let event = ws_until(&mut ws, "record.changed");
    let changed = event["data"]["blocks"]
        .as_array()
        .unwrap_or_else(|| panic!("{event}"));
    let morph: String = changed
        .iter()
        .filter_map(|block| block["html"].as_str())
        .collect();
    assert!(
        morph.contains("<hex-diagram") && morph.contains("Decision card, edited"),
        "the morph carries the edited diagram block: {event}"
    );
    assert_no_picture(&morph, "the record.changed morph");
}

/// The block's HTML without the two parts that script shows or reads: the toolbar and
/// the stage's source `pre`, both `hidden`.
fn without_script_parts(block: &str) -> String {
    let mut out = block.to_owned();
    for (open, close) in [
        ("<div class=\"tools\"", "</div>"),
        ("<pre class=\"src\"", "</pre>"),
    ] {
        let (head, rest) = out
            .split_once(open)
            .unwrap_or_else(|| panic!("no {open} in {out}"));
        let (attrs, _) = rest
            .split_once('>')
            .unwrap_or_else(|| panic!("{open} never closes in {out}"));
        assert!(attrs.contains(" hidden"), "{open}{attrs}> lost `hidden`");
        let (_, tail) = rest
            .split_once(close)
            .unwrap_or_else(|| panic!("no {close} after {open}"));
        out = format!("{head}{tail}");
    }
    out
}

/// C-3581, C-009: each release 1 fixture's server HTML holds the caption, the takeaway,
/// the legend where due, both `details` and one row per node, and nothing that shows
/// them depends on script: no `hidden`, `template`, `noscript` or `script` outside the
/// toolbar and the source `pre` that script reads.
#[test]
fn server_slice_reads_without_script() {
    let legend_due = ["flowchart", "c4"];
    for (kind, file, rows) in RELEASE_1 {
        let source = diagram_source(file);
        let fenced = format!(
            "```mermaid {{#d-{kind} title=\"Caption of {kind}\" desc=\"Takeaway of {kind}.\"}}\n{source}```\n"
        );
        let rendered = render_record(&fenced, &RenderCtx::new("docs/a.md"));
        let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
        let blocks = diagram_blocks(&html);
        assert_eq!(blocks.len(), 1, "{kind}: {html}");
        let block = without_script_parts(blocks[0]);
        assert!(
            block.contains(&format!(">Caption of {kind}</figcaption>")),
            "{kind}: {block}"
        );
        assert!(
            block.contains(&format!(">Takeaway of {kind}.</p>")),
            "{kind}: {block}"
        );
        assert_eq!(
            block.contains("<ul class=\"legend\" data-proj=\"skip\">"),
            legend_due.contains(&kind),
            "{kind}: legend only where due: {block}"
        );
        for summary in [
            "<summary data-proj=\"skip\">Diagram source</summary>",
            "<summary>Diagram as text</summary>",
        ] {
            assert!(block.contains(summary), "{kind}: {summary} in {block}");
        }
        assert_eq!(block.matches("<details").count(), 2, "{kind}: {block}");
        let text = block
            .split_once("<details class=\"dg-text\">")
            .unwrap_or_else(|| panic!("{kind}: no text details in {block}"))
            .1;
        assert_eq!(text.matches(" data-n=\"").count(), rows, "{kind}: {text}");
        for needs_script in [
            "hidden",
            "<template",
            "<noscript",
            "<script",
            "display:none",
        ] {
            assert!(
                !block.contains(needs_script),
                "{kind}: {needs_script} in {block}"
            );
        }
    }
}
