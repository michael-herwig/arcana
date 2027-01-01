//! Contract tests of the queue's read side in component set II: a queued
//! decision renders the options of the version it asked about. Every decision
//! is raised with `hex queue add --source`.
//!
//! Contracts: C-3424, C-3426, C-3490. Scenario: S-3432. S-3431
//! (`queue_source_fields`) is covered by `queue_source.rs`.

use std::fs;
use std::path::Path;

use hex::queue::types::Question;
use serde_json::json;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, block_on, hex_command, http_client, t10_fixture};

/// The session cookie of a first-hop exchange. The shared helper builds its
/// request outside the runtime, which `reqwest`'s timeout cannot do.
fn session_cookie(server: &Server) -> String {
    let link = server.first_hop_url().unwrap_or_else(|e| panic!("{e}"));
    let url = if link.starts_with("http") {
        link
    } else {
        format!("{}{link}", server.base_url())
    };
    let response = block_on(async { http_client().get(url).send().await })
        .unwrap_or_else(|error| panic!("the first-hop exchange: {error}"));
    response
        .headers()
        .get(reqwest::header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|line| line.split(';').next())
        .unwrap_or_else(|| panic!("the first-hop exchange set no cookie"))
        .to_owned()
}

/// `GET target` as the session of `cookie`: the status and the HTML body.
fn get_html(server: &Server, cookie: &str, target: &str) -> (u16, String) {
    let url = format!("{}{target}", server.base_url());
    block_on(async {
        let response = http_client()
            .get(url)
            .header(reqwest::header::COOKIE, cookie)
            .header(reqwest::header::ACCEPT, "text/html")
            .send()
            .await
            .unwrap_or_else(|error| panic!("GET {target}: {error}"));
        let status = response.status().as_u16();
        let body = response
            .text()
            .await
            .unwrap_or_else(|error| panic!("GET {target}: {error}"));
        (status, body)
    })
}

const ADR: &str = ".agents/adrs/adr_9000_pick.md";
const SOURCE: &str = ".agents/adrs/adr_9000_pick.md#x-idle-rung";

/// A decision file for the choice of [`ADR`]: keys a, b, c, the values come
/// from the choice.
fn decision_file() -> serde_json::Value {
    let option = |key: &str, label: &str| json!({"key": key, "label": label, "consequence": format!("{label} wins")});
    json!({
        "raised_by": "meta",
        "question": "Which idle wake rung does the console use?",
        "options": [
            option("a", "Stop hook"),
            option("b", "Wait call"),
            option("c", "Socket"),
        ],
        "recommended": "b",
        "rationale": "The wait call passed its probe.",
        "blocks": {"paths": ["src/view.rs"]},
        "acts": [],
    })
}

/// Raises the decision with `hex queue add --source` and reads its id back.
fn raise(repo: &TempRepo, scratch: &Path) -> String {
    let session = repo.common_dir().join("hex").join("goal-session.json");
    fs::create_dir_all(session.parent().unwrap_or(scratch))
        .unwrap_or_else(|error| panic!("the run dir: {error}"));
    fs::write(
        &session,
        json!({"v": 1, "state": "running", "goal_file": ".agents/goals/g.md"}).to_string(),
    )
    .unwrap_or_else(|error| panic!("the goal session: {error}"));
    let file = scratch.join("q.json");
    fs::write(&file, decision_file().to_string())
        .unwrap_or_else(|error| panic!("the decision file: {error}"));
    let output = hex_command()
        .arg("--root")
        .arg(repo.root())
        .args(["queue", "add", "--json", "--file"])
        .arg(&file)
        .args(["--source", SOURCE])
        .current_dir(repo.root())
        .output()
        .unwrap_or_else(|error| panic!("hex queue add starts: {error}"));
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "queue add: {stdout}");
    let body: serde_json::Value =
        serde_json::from_str(&stdout).unwrap_or_else(|error| panic!("{error}: {stdout}"));
    body.get("id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| panic!("no id in {stdout}"))
        .to_owned()
}

/// The raised `question.json`, read through the queue's public types.
fn stored(repo: &TempRepo, id: &str) -> Question {
    let bytes = fs::read(
        repo.common_dir()
            .join("hex")
            .join("queue")
            .join(id)
            .join("question.json"),
    )
    .unwrap_or_else(|error| panic!("question.json: {error}"));
    Question::decode(&bytes).unwrap_or_else(|error| panic!("question.json is valid: {error}"))
}

fn decision_page(id: &str) -> String {
    format!("# Ask\n\n```hex-decision {{ref={id}}}\n```\n")
}

/// A repository with two sourced decisions and a page for each: `changed`
/// was raised on the committed asked version and the record changed after;
/// `uncommitted` was raised while the record had uncommitted edits.
/// Returns the repository and both ids.
fn raised() -> (TempRepo, String, String) {
    let repo = TempRepo::new();
    let scratch = tempfile::tempdir().unwrap_or_else(|error| panic!("scratch: {error}"));
    repo.write(ADR, &t10_fixture("queue/asked.md"));
    repo.commit_all("asked");
    let changed = raise(&repo, scratch.path());
    repo.write(ADR, &t10_fixture("queue/changed.md"));
    let uncommitted = raise(&repo, scratch.path());
    repo.write("docs/ask-changed.md", &decision_page(&changed));
    repo.write("docs/ask-uncommitted.md", &decision_page(&uncommitted));
    repo.commit_all("changed after the raise");
    (repo, changed, uncommitted)
}

/// C-3490: `queue add --source` stores the option values of the choice and
/// pins the commit asked about, or null while the record has edits; the render
/// reads exactly these fields.
#[test]
fn queue_source_fields_are_stored_for_the_render() {
    let (repo, changed, uncommitted) = raised();
    let head = stored(&repo, &changed);
    assert_eq!(head.source.as_deref(), Some(SOURCE));
    let rev = head.source_rev.as_deref().unwrap_or_default();
    assert_eq!(rev.len(), 40, "the asked commit: {rev:?}");
    let values: Vec<_> = head.options.iter().map(|o| o.value.as_deref()).collect();
    assert_eq!(values, [Some("i1"), Some("i2"), Some("i3")]);
    let loose = stored(&repo, &uncommitted);
    assert_eq!(loose.source.as_deref(), Some(SOURCE));
    assert_eq!(loose.source_rev, None, "uncommitted");
}

/// S-3432 (C-3490, C-3426): a queue item whose source record changed after the
/// raise renders the asked version's option cards, read-only in tabs mode,
/// with "Record changed since this was asked" and "Show current version";
/// `question.json` holds no preview. An item with no `source_rev` renders the
/// current version and says "Asked about an uncommitted version".
#[test]
fn queue_source_render() {
    let (repo, changed, _) = raised();

    let server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    let cookie = session_cookie(&server);
    let page = |path: &str| {
        let (status, body) = get_html(&server, &cookie, &format!("/r/{path}"));
        assert_eq!(status, 200, "{body}");
        body
    };

    let asked = page("docs/ask-changed.md");
    for label in ["Stop hook asked", "Wait call asked", "Socket asked"] {
        assert!(
            asked.contains(label),
            "the asked version shows `{label}`: {asked}"
        );
    }
    assert!(!asked.contains("rewritten"), "{asked}");
    assert!(
        asked.contains("Record changed since this was asked"),
        "{asked}"
    );
    assert!(asked.contains("Show current version"), "{asked}");
    assert!(asked.contains("role=\"tablist\""), "tabs mode: {asked}");

    let stored = fs::read_to_string(
        repo.common_dir()
            .join("hex")
            .join("queue")
            .join(&changed)
            .join("question.json"),
    )
    .unwrap_or_else(|error| panic!("question.json: {error}"));
    assert!(
        !stored.contains("asked_preview_marker"),
        "previews are never copied into the queue: {stored}"
    );

    let current = page("docs/ask-uncommitted.md");
    assert!(
        current.contains("Asked about an uncommitted version"),
        "{current}"
    );
    assert!(
        current.contains("rewritten"),
        "the current version renders: {current}"
    );
}
