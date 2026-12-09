//! Views against a temporary worktree: the common page, its markup against
//! the gallery, the margin threads and the record topic.

use std::collections::BTreeSet;
use std::fs;
use std::sync::Arc;

use serde_json::json;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use super::record::{add_keys, demote_h1};
use super::shell::prefs_attr;
use super::threads::wrap_run;
use super::topic::RecordTopic;
use super::{Html, page};
use crate::console::hub::SnapshotBody;
use crate::console::inbox::NewItem;
use crate::console::proto::{ServerEvent, Topic};
use crate::console::records::RecordTouched;
use crate::console::routes::Route;
use crate::console::{Config, ConsoleState, paths};

const GENERIC: &str = "docs/generic.md";
const BODY: &str = "# A generic file\n\nThe console reads every record from disk & shows it.\n\n## Second\n\nA closing paragraph.\n\n## Third\n\nMore.\n";

fn worktree() -> (tempfile::TempDir, Arc<ConsoleState>) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    // The record read asks git whether a file is ignored, so the root must be a repository.
    assert_eq!(crate::git::run(dir.path(), &["init", "-q"]).code, 0);
    fs::create_dir_all(dir.path().join("docs")).expect("docs dir");
    fs::write(dir.path().join(GENERIC), BODY).expect("the record");
    let state = ConsoleState::new(Config::new(dir.path(), dir.path().join(".git")));
    (dir, Arc::new(state))
}

fn record(state: &ConsoleState, path: &str) -> String {
    let Html(html) = page(
        Route::Record {
            path: path.to_owned(),
        },
        state,
    )
    .expect("the page");
    html
}

fn sha(text: &str) -> String {
    use std::fmt::Write as _;
    Sha256::digest(text.as_bytes())
        .iter()
        .fold(String::new(), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

/// Every opening tag as `(name, sorted attribute names without id, data-block, data-key)`.
fn shapes(html: &str, prefix: &str) -> BTreeSet<(String, Vec<String>)> {
    let mut out = BTreeSet::new();
    for piece in html.split('<').skip(1) {
        let Some((tag, _)) = piece.split_once('>') else {
            continue;
        };
        if !tag.starts_with(prefix) {
            continue;
        }
        let mut words = tag.split_whitespace();
        let name = words.next().unwrap_or_default().to_owned();
        // A word that only closes a quoted value, as in `focus="WP 3"`, is no attribute.
        // `data-prefs` is the shell's own live attribute; the gallery frame has none statically.
        let mut attrs: Vec<String> = words
            .filter(|word| word.contains('=') || !word.ends_with('"'))
            .map(|word| word.split('=').next().unwrap_or_default().to_owned())
            .filter(|attr| {
                !matches!(
                    attr.as_str(),
                    "id" | "data-block" | "data-key" | "data-prefs"
                )
            })
            .collect();
        attrs.sort();
        out.insert((name, attrs));
    }
    out
}

#[test]
fn the_generic_page_has_header_contents_blocks_and_one_live_region() {
    let (_dir, state) = worktree();
    let html = record(&state, GENERIC);
    assert!(html.contains("<hex-record-header"));
    assert!(html.contains("untyped"));
    assert!(html.contains("A generic file"));
    assert!(html.contains("aria-label=\"Contents\""), "{html}");
    assert!(html.contains(&format!("data-rev=\"{}\"", sha(BODY))));
    assert_eq!(
        html.matches("<h1").count(),
        1,
        "the header holds the page's one h1"
    );
    assert_eq!(html.matches("<hex-status").count(), 1);
    assert!(
        html.contains("aria-atomic=\"true\"></hex-status>"),
        "empty region"
    );
    let blocks: Vec<&str> = html
        .split(" data-block=\"")
        .skip(1)
        .map(|s| s.split('"').next().unwrap_or_default())
        .collect();
    assert!(blocks.len() >= 5, "{blocks:?}");
    assert_eq!(
        blocks.iter().collect::<BTreeSet<_>>().len(),
        blocks.len(),
        "unique keys"
    );
    assert!(
        blocks.contains(&"second"),
        "a heading's key is its anchor id"
    );
}

#[test]
fn the_session_page_carries_the_link_credential_marker_and_no_gate() {
    let (_dir, state) = worktree();
    for route in [
        Route::Home,
        Route::Inbox,
        Route::Activity,
        Route::Record {
            path: GENERIC.to_owned(),
        },
    ] {
        let Html(html) = page(route, &state).expect("a page");
        assert!(html.contains("data-hex-credential=\"link\""));
        assert!(!html.contains("data-hex-gate"));
    }
}

#[test]
fn a_page_loads_at_most_eight_files() {
    let (_dir, state) = worktree();
    let html = record(&state, GENERIC);
    let requests = html.matches(" src=\"").count() + html.matches("rel=\"stylesheet\"").count();
    assert!(requests <= 8, "{requests}");
    assert!(html.contains("/assets/"));
}

#[test]
fn the_gallery_carries_the_socket_only_for_ws_one() {
    let (_dir, state) = worktree();
    let socket = |ws| page(Route::Gallery { ws }, &state).expect("the gallery").0;
    assert!(socket(true).contains("data-ws=\"/ws/v1\""));
    assert!(!socket(false).contains("data-ws="));
}

#[test]
fn the_hex_elements_of_a_page_have_the_shapes_of_the_gallery() {
    let (_dir, state) = worktree();
    let gallery = hex_ui::gallery_html(true).expect("the gallery");
    let known = shapes(&gallery, "hex-");
    let mut pages = vec![record(&state, GENERIC)];
    for route in [Route::Home, Route::Inbox, Route::Activity] {
        pages.push(page(route, &state).expect("a page").0);
    }
    for html in &pages {
        let found = shapes(html, "hex-");
        assert!(found.len() >= 2, "the shell and the live region at least");
        for shape in &found {
            assert!(known.contains(shape), "{shape:?} has no gallery fragment");
        }
    }
}

/// The frame's own markup: the same bytes as the gallery frame for what
/// does not depend on the page.
#[test]
fn the_frame_chrome_equals_the_gallery_frame() {
    let (_dir, state) = worktree();
    let html = record(&state, GENERIC);
    let frame = hex_ui::Gallery::get("shell.html").expect("shell.html");
    let frame = String::from_utf8(frame.data.into_owned()).expect("UTF-8");
    let between = |text: &str, from: &str, to: &str| -> String {
        let start = text.find(from).expect(from);
        let tail = text.get(start..).expect(from);
        let end = tail.find(to).expect(to) + to.len();
        tail.get(..end).expect(to).to_owned()
    };
    for (from, to) in [
        ("<dialog id=\"keys\"", "</dialog>"),
        ("<hex-status", "</hex-status>"),
        ("<div class=\"tools\">", "</div>\n</header>"),
        ("<div class=\"toasts\"", "</div>"),
        ("<a class=\"skip\"", "</a>"),
    ] {
        let want = between(&frame, from, to);
        assert!(
            html.contains(&want),
            "the frame differs from the gallery at {from}"
        );
    }
}

/// The text of `html` from the first `from` to the next `to`, both included.
fn between(html: &str, from: &str, to: &str) -> String {
    let tail = html.get(html.find(from).expect(from)..).expect(from);
    tail.get(..tail.find(to).expect(to) + to.len())
        .expect(to)
        .to_owned()
}

fn gallery_comments() -> String {
    let file = hex_ui::Gallery::get("comments.html").expect("comments.html");
    String::from_utf8(file.data.into_owned()).expect("UTF-8")
}

#[test]
fn the_record_page_carries_the_create_composer_of_the_gallery() {
    let (_dir, state) = worktree();
    let html = record(&state, GENERIC);
    let want = between(
        &gallery_comments(),
        "<hex-composer id=\"ex-composer\" data-c-skip>",
        "</hex-composer>",
    )
    .replace("\"ex-composer", "\"composer");
    assert!(html.contains(&want), "the create composer differs: {html}");
    assert_eq!(
        html.matches("<hex-composer id=").count(),
        1,
        "one page-level composer"
    );
}

#[test]
fn the_record_and_threads_pages_carry_the_thread_templates_of_the_gallery() {
    let (_dir, state) = worktree();
    let gallery = gallery_comments();
    let message = between(
        &gallery,
        "<template data-template=\"thread-message\">",
        "</template>",
    );
    let thread = between(
        &gallery,
        "<template data-template=\"thread\">",
        "</template>",
    );
    let threads = page(
        Route::RecordThreads {
            path: GENERIC.to_owned(),
        },
        &state,
    )
    .expect("the threads page")
    .0;
    for html in [record(&state, GENERIC), threads] {
        assert!(
            html.contains(&message),
            "the thread-message template differs"
        );
        assert!(html.contains(&thread), "the thread template differs");
    }
}

fn write_event(
    state: &ConsoleState,
    id: &str,
    thread: &str,
    kind: &str,
    author: &str,
    rev: &str,
    root: bool,
) {
    let anchor = if root {
        json!({
            "rev": rev, "proj_version": 1, "block": "none",
            "quote": {"exact": "every record", "prefix": "", "suffix": ""},
            "pos": {"start": 17, "end": 29}
        })
    } else {
        serde_json::Value::Null
    };
    let event = json!({
        "schema_version": 1, "id": id, "thread": thread, "kind": kind, "record": GENERIC,
        "anchor": anchor, "body": format!("a {kind} by {author}"), "author": author,
        "credential": if author == "agent" { "agent" } else { "link" },
        "worktree": "w", "branch": "main", "created": "2026-12-05T10:00:00Z"
    });
    let dir = paths::comments_dir(&state.config.common_dir, GENERIC);
    fs::create_dir_all(&dir).expect("comments dir");
    fs::write(dir.join(format!("{id}.json")), event.to_string()).expect("event");
}

#[test]
fn a_thread_shows_its_mark_in_the_block_and_its_word_in_the_margin() {
    let (_dir, state) = worktree();
    write_event(
        &state,
        "c01JEB0000000000000000000A",
        "t01JEB0000000000000000000A",
        "comment",
        "human",
        &sha(BODY),
        true,
    );
    let human = record(&state, GENERIC);
    assert!(human.contains("agent reading"), "{human}");
    assert!(human.contains("class=\"anchor\""));
    assert!(human.contains("<sup data-proj=\"skip\" aria-hidden=\"true\">1</sup></a> from disk"));
    assert!(human.contains("data-topic=\"comments\""));
    write_event(
        &state,
        "c01JEB0000000000000000000B",
        "t01JEB0000000000000000000A",
        "reply",
        "agent",
        &sha(BODY),
        false,
    );
    let agent = record(&state, GENERIC);
    assert!(agent.contains("your turn") && agent.contains("data-author=\"agent\""));
    assert!(!agent.contains("draft"));
    let threads = page(
        Route::RecordThreads {
            path: GENERIC.to_owned(),
        },
        &state,
    )
    .expect("threads")
    .0;
    assert!(threads.contains("your turn"));
}

#[test]
fn a_mark_covers_text_across_entities_and_stops_at_a_tag() {
    let open = "<m>";
    let close = "</m>";
    assert_eq!(
        wrap_run("a &amp; b c", 2, 5, open, close).as_deref(),
        Some("a <m>&amp; b</m> c")
    );
    assert_eq!(
        wrap_run("ab<em>cd</em>ef", 1, 5, open, close).as_deref(),
        Some("a<m>b</m><em>cd</em>ef")
    );
    assert_eq!(
        wrap_run("a\u{1F600}bc", 3, 4, open, close).as_deref(),
        Some("a\u{1F600}<m>b</m>c")
    );
    assert_eq!(wrap_run("abc", 5, 6, open, close), None);
}

#[test]
fn controls_get_a_data_key_and_h1_becomes_h2() {
    let html = "<hex-button id=\"x-go\" tone=\"neutral\"><button>Go</button></hex-button><hex-decision ref=\"D-1\">";
    let keyed = add_keys(html, "b-1");
    assert!(keyed.contains("<hex-button data-key=\"x-go\" id=\"x-go\""));
    assert!(keyed.contains("<hex-decision data-key=\"D-1\" ref=\"D-1\">"));
    assert_eq!(demote_h1("<h1 id=\"t\">T</h1>"), "<h2 id=\"t\">T</h2>");
}

#[tokio::test]
async fn a_touch_publishes_only_the_changed_blocks() {
    let (dir, state) = worktree();
    let topic = RecordTopic::new(&state);
    let mut events = state.hub.subscribe(Topic::Record, GENERIC);
    let first = topic.snapshot(GENERIC).expect("snapshot");
    let edited = BODY.replace("closing paragraph", "final paragraph");
    fs::write(dir.path().join(GENERIC), &edited).expect("edit");
    topic.touched(&RecordTouched {
        path: GENERIC.to_owned(),
        rev: sha(&edited),
    });
    let event = events.try_recv().expect("an event");
    let ServerEvent::RecordChanged(changed) = &event.event else {
        panic!("{:?}", event.event);
    };
    assert_eq!(changed.rev, sha(&edited));
    assert_eq!(changed.blocks.len(), 1, "{changed:?}");
    assert!(changed.blocks[0].html.contains("final paragraph"));
    assert!(changed.order.len() > 1 && changed.order.contains(&changed.blocks[0].key));
    assert_ne!(first.rev, Some(changed.rev.clone()));
    fs::remove_file(dir.path().join(GENERIC)).expect("remove");
    topic.touched(&RecordTouched {
        path: GENERIC.to_owned(),
        rev: String::new(),
    });
    let gone = events.try_recv().expect("an event");
    assert!(matches!(gone.event, ServerEvent::RecordRemoved(_)));
}

/// A record outside the homes, as `docs/` holds, is watched once a client has its snapshot.
#[tokio::test]
async fn an_edit_of_an_open_record_outside_the_homes_reaches_its_subscriber() {
    let (dir, state) = worktree();
    fs::create_dir_all(dir.path().join(".git/refs")).expect("the git directory");
    let token = CancellationToken::new();
    let topics = super::register(&state, token.clone());
    let _watch = state.records.watch(token.clone()).expect("the watcher");
    let mut events = state.hub.subscribe(Topic::Record, GENERIC);
    state
        .hub
        .snapshot(Topic::Record, GENERIC, None)
        .expect("snapshot");
    let edited = BODY.replace("closing paragraph", "final paragraph");
    fs::write(dir.path().join(GENERIC), &edited).expect("edit");
    let event = tokio::time::timeout(std::time::Duration::from_millis(500), events.recv())
        .await
        .expect("record.changed within 500 ms")
        .expect("an event");
    let ServerEvent::RecordChanged(changed) = &event.event else {
        panic!("{:?}", event.event);
    };
    assert_eq!(changed.rev, sha(&edited));
    assert_eq!(changed.blocks.len(), 1, "{changed:?}");
    token.cancel();
    topics.await.expect("the topic task ends");
}

#[tokio::test]
async fn the_registered_provider_answers_the_record_snapshot() {
    let (_dir, state) = worktree();
    let handle = super::register(&state, CancellationToken::new());
    let answer = state
        .hub
        .snapshot(Topic::Record, GENERIC, None)
        .expect("snapshot");
    assert_eq!(answer.rev, Some(sha(BODY)));
    assert!(matches!(answer.body, SnapshotBody::Full(_)));
    let same = state
        .hub
        .snapshot(Topic::Record, GENERIC, Some(&sha(BODY)))
        .expect("snapshot");
    assert!(matches!(same.body, SnapshotBody::Unchanged));
    handle.abort();
}

// --- typed views ------------------------------------------------------------------------

const ADR: &str = ".agents/adrs/adr_0099_options.md";
const DISCUSSION: &str = ".agents/discussions/tagged.md";
const GOAL: &str = ".agents/goals/goal.md";
const RESEARCH: &str = ".agents/research/research_expired.md";
const SPEC: &str = ".agents/specs/spec_console.md";

/// A temporary worktree holding the console fixtures `rels`, each at its own path.
fn fixtures(rels: &[&str]) -> (tempfile::TempDir, Arc<ConsoleState>) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    assert_eq!(crate::git::run(dir.path(), &["init", "-q"]).code, 0);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/console");
    for rel in rels {
        let to = dir.path().join(rel);
        fs::create_dir_all(to.parent().expect("a parent")).expect("the record's home");
        fs::copy(root.join(rel), &to).expect("the fixture");
    }
    let state = ConsoleState::new(Config::new(dir.path(), dir.path().join(".git")));
    (dir, Arc::new(state))
}

/// The line of `html` that holds the single-line block `key`.
fn block<'a>(html: &'a str, key: &str) -> &'a str {
    html.lines()
        .find(|line| line.contains(&format!("data-block=\"{key}\"")))
        .unwrap_or_else(|| panic!("no block {key}"))
}

#[test]
fn an_adr_shows_its_status_options_and_the_chosen_one() {
    let (_dir, state) = fixtures(&[ADR]);
    let html = record(&state, ADR);
    assert!(html.contains("<hex-pill state=\"pending\" data-s=\"pending\">Proposed</hex-pill>"));
    assert!(html.contains("<dt>Deciders</dt><dd>fixture</dd>"), "{html}");
    assert!(html.contains("<dt>Date</dt><dd>2026-12-05</dd>"));
    for id in ["option-1", "option-2", "option-3"] {
        assert!(block(&html, id).contains("data-card=\"option\""), "{id}");
    }
    let chosen = block(&html, "option-2");
    assert!(chosen.contains("data-chosen") && chosen.contains(">chosen</hex-pill>"));
    assert!(!block(&html, "option-1").contains("chosen"));
    assert!(!block(&html, "option-3").contains("chosen"));
    assert!(
        !block(&html, "c-3022").contains("data-card"),
        "only options are cards"
    );
}

#[test]
fn an_adr_links_the_decisions_it_supersedes() {
    let (dir, state) = fixtures(&[]);
    let home = dir.path().join(".agents/adrs");
    fs::create_dir_all(&home).expect("the home");
    fs::write(home.join("adr_0001_old.md"), "# ADR: Old\n").expect("the old ADR");
    let text = "# ADR: New\n\n## Metadata\n\n**Status:** Superseded by something\n**Supersedes:** adr_0001 and\n`adr_0002`, whose file is gone\n**Date:** 2026-12-05\n";
    fs::write(home.join("adr_0003_new.md"), text).expect("the new ADR");
    let html = record(&state, ".agents/adrs/adr_0003_new.md");
    assert!(html.contains("data-s=\"parked\">Superseded</hex-pill>"));
    assert!(html.contains("<a href=\"/r/.agents/adrs/adr_0001_old.md\">"));
    assert!(
        html.contains(", adr_0002</dd>"),
        "an unresolved name stays text: {html}"
    );
}

#[test]
fn a_chosen_option_matches_at_a_word_boundary() {
    use crate::console::render::{chosen_option, names};
    assert!(names("Option 2: Push", "Option 2"));
    assert!(names("Option 2", "Option 2: Push"));
    assert!(!names("Option 1: Poll", "Option 10"));
    assert!(!names("Option 10", "Option 1"));
    let outcome = "## Decision Outcome\n\nChosen option: \u{201c}Option 2\u{201d}, because.\n";
    assert_eq!(chosen_option(outcome).as_deref(), Some("Option 2"));
    assert_eq!(chosen_option("No outcome yet.\n"), None);
}

#[test]
fn a_discussion_shows_a_row_with_status_and_origin_per_item() {
    let (_dir, state) = fixtures(&[DISCUSSION]);
    let html = record(&state, DISCUSSION);
    assert!(html.contains("<hex-pill state=\"active\" data-s=\"active\">active</hex-pill>"));
    assert!(
        html.contains("<dt>Items</dt><dd>2 settled, 3 tentative, 1 open</dd>"),
        "{html}"
    );
    assert_eq!(html.matches("<li id=\"item-").count(), 6);
    assert!(html.contains("data-status=\"settled\" data-origin=\"human\""));
    assert!(html.contains("<hex-pill state=\"info\" data-s=\"info\">recon</hex-pill>"));
    assert!(html.contains("data-s=\"pending\">tentative</hex-pill>"));
    assert!(
        html.contains(
            "<span class=\"sr-only\">[settled \u{b7} human]</span> The console never polls."
        ),
        "the tag text stays where the projection counts it: {html}"
    );
    let untagged = html
        .split("<li id=\"item-")
        .find(|li| li.contains("An untagged bullet"))
        .expect("the row");
    assert!(untagged.contains("data-status=\"tentative\"") && !untagged.contains("data-origin"));
}

#[test]
fn an_item_origin_with_markup_stays_text_in_its_attribute() {
    let (dir, state) = fixtures(&[]);
    let home = dir.path().join(".agents/discussions");
    fs::create_dir_all(&home).expect("the home");
    let text = "# Discussion: Hostile\n\nState: active\n\n## Requirements\n\n\
        - [settled \u{b7} [a](https://h/x/hidden)] t\n\
        - [open \u{b7} x\" onmouseover=\"y] u\n\
        - [open \u{b7} **b] c** v\n";
    fs::write(home.join("hostile.md"), text).expect("the record");
    let html = record(&state, ".agents/discussions/hostile.md");
    for opening in html
        .split("<li id=\"item-")
        .skip(1)
        .filter_map(|piece| piece.split_once('>').map(|(open, _)| open))
    {
        assert!(!opening.contains("hidden"), "{opening}");
        assert!(!opening.contains("onmouseover=\"y"), "{opening}");
        assert!(!opening.contains('<'), "{opening}");
    }
    assert!(html.contains("data-origin=\"a h\""), "{html}");
    assert!(html.contains("data-origin=\"x&quot; onmouseover=&quot;y\""));
}

#[test]
fn a_goal_is_a_progress_list_with_its_source() {
    let (_dir, state) = fixtures(&[GOAL, DISCUSSION]);
    let html = record(&state, GOAL);
    assert!(html.contains("data-s=\"active\">1 of 2 done</hex-pill>"));
    assert!(html.contains("<progress value=\"1\" max=\"2\""));
    assert!(
        html.contains("<li id=\"dod-1\" data-c=\"\" data-s=\"pending\">"),
        "{html}"
    );
    assert!(html.contains("<li id=\"dod-2\" data-c=\"\" data-s=\"done\">"));
    assert!(html.contains(&format!("<dt>Source</dt><dd><a href=\"/r/{DISCUSSION}\">")));
    assert!(html.contains("<dt>Written</dt><dd>2026-12-05</dd>"));
    let (_dir, alone) = fixtures(&[GOAL]);
    let html = record(&alone, GOAL);
    assert!(
        html.contains(&format!("<dt>Source</dt><dd>{DISCUSSION}</dd>")),
        "no link to a missing file"
    );
}

#[test]
fn research_past_its_expiry_shows_the_expired_pill() {
    let (_dir, state) = fixtures(&[RESEARCH]);
    let html = record(&state, RESEARCH);
    assert!(
        html.contains("<hex-pill state=\"parked\" data-s=\"parked\">expired</hex-pill>"),
        "{html}"
    );
    assert!(html.contains("<dt>Expires</dt><dd>2024-07-15</dd>"));
    let fresh = BODY_RESEARCH.replace("2024-07-15", "2999-12-31");
    let (dir, state) = fixtures(&[]);
    fs::create_dir_all(dir.path().join(".agents/research")).expect("the home");
    fs::write(dir.path().join(RESEARCH), fresh).expect("the record");
    let html = record(&state, RESEARCH);
    assert!(html.contains("<dt>Expires</dt><dd>2999-12-31</dd>"));
    assert!(!html.contains(">expired</hex-pill>"));
}

const BODY_RESEARCH: &str = "# Research: Fresh\n\n## Metadata\n\n**Date:** 2024-01-15\n**Expires:** 2024-07-15\n\n## Direct Answer\n\nText.\n";

#[test]
fn an_expiry_is_the_date_before_today() {
    use super::typed::expired;
    let today = "2026-12-05".parse().expect("a date");
    assert!(expired("2026-12-04", today));
    assert!(!expired("2026-12-05", today), "the last day still counts");
    assert!(expired("2024-07-15 (re-run the probe)", today));
    assert!(!expired("never", today) && !expired("", today));
}

#[test]
fn a_spec_shows_each_contract_and_scenario_heading_as_a_card() {
    let (_dir, state) = fixtures(&[SPEC]);
    let html = record(&state, SPEC);
    assert!(block(&html, "c-001").contains("data-card=\"contract\""));
    assert!(block(&html, "s-001").contains("data-card=\"scenario\""));
    assert!(
        html.contains("<dt>Contracts</dt><dd>1</dd>")
            && html.contains("<dt>Scenarios</dt><dd>1</dd>")
    );
}

#[test]
fn typed_pages_use_only_the_shapes_of_the_gallery() {
    let known = shapes(&hex_ui::gallery_html(true).expect("the gallery"), "hex-");
    let (_dir, state) = fixtures(&[ADR, DISCUSSION, GOAL, RESEARCH, SPEC]);
    for path in [ADR, DISCUSSION, GOAL, RESEARCH, SPEC] {
        for shape in &shapes(&record(&state, path), "hex-") {
            assert!(
                known.contains(shape),
                "{path}: {shape:?} has no gallery fragment"
            );
        }
    }
}

#[test]
fn the_record_topic_carries_the_typed_blocks() {
    let (_dir, state) = fixtures(&[ADR]);
    let snapshot = RecordTopic::new(&state).snapshot(ADR).expect("snapshot");
    let text = snapshot.state.to_string();
    assert!(
        text.contains("data-chosen") && text.contains("data-card"),
        "{text}"
    );
}

// --- plan views -------------------------------------------------------------------------

const PLAN: &str = ".agents/plans/plan_pipelines.md";
const LEGACY: &str = ".agents/plans/plan_legacy_wp.md";
const NO_TABLES: &str = ".agents/plans/plan_no_tables.md";
const LARGEST: &str = ".agents/plans/plan_largest_real.md";

fn route(state: &ConsoleState, route: Route) -> Result<String, crate::console::error::Error> {
    page(route, state).map(|html| html.0)
}

fn dag_route(state: &ConsoleState, path: &str) -> Result<String, crate::console::error::Error> {
    route(
        state,
        Route::RecordDag {
            path: path.to_owned(),
        },
    )
}

fn step_route(
    state: &ConsoleState,
    path: &str,
    step: &str,
) -> Result<String, crate::console::error::Error> {
    route(
        state,
        Route::RecordStep {
            path: path.to_owned(),
            step: step.to_owned(),
        },
    )
}

fn has_id(html: &str, id: &str) -> bool {
    html.contains(&format!(" id=\"{id}\""))
}

/// Marks step `P1.2` as held by agent `a1`, which has run an `Edit` that is still going.
fn hold_step(state: &ConsoleState) {
    use crate::console::model::{ActiveAgent, ActiveAgents, HookEvent, HookInput};
    let mut agents = ActiveAgents::default();
    agents.by_step.insert(
        "P1.2".to_owned(),
        ActiveAgent {
            agent_id: "a1".to_owned(),
            agent_type: "builder".to_owned(),
            tool_name: Some("Edit".to_owned()),
        },
    );
    state.records.set_active_agents(agents);
    let mut call = HookInput::new(HookEvent::PreToolUse, "s1");
    call.tool_name = "Agent".to_owned();
    call.tool_use_id = "call1".to_owned();
    call.subagent_type = "builder".to_owned();
    call.prompt = "Do it.\nHex-Step: P1.2\n".to_owned();
    let _ = state.activity.ingest(call);
    let mut edit = HookInput::new(HookEvent::PreToolUse, "s1");
    edit.tool_name = "Edit".to_owned();
    edit.tool_use_id = "t1".to_owned();
    edit.agent_id = "a1".to_owned();
    edit.agent_type = "builder".to_owned();
    edit.path = "src/render/header.rs".to_owned();
    let _ = state.activity.ingest(edit);
}

/// The element of `html` that holds `needle`, from its opening tag to the next `</{name}>`.
fn element<'a>(html: &'a str, needle: &str, name: &str) -> &'a str {
    let at = html
        .find(needle)
        .unwrap_or_else(|| panic!("no {needle} in {html}"));
    let tail = html.get(at..).unwrap_or_default();
    let end = tail.find(&format!("</{name}>")).unwrap_or(tail.len());
    tail.get(..end).unwrap_or_default()
}

#[test]
fn a_plan_shows_its_header_with_state_tier_updated_and_next() {
    let (_dir, state) = fixtures(&[PLAN]);
    let html = record(&state, PLAN);
    assert!(
        html.contains("data-s=\"active\">executing</hex-pill>"),
        "{html}"
    );
    for fact in [
        "<dt>Tier</dt><dd>high</dd>",
        "<dt>Updated</dt><dd>2026-12-05</dd>",
        "<dt>Next</dt><dd><code>/hex-execute .agents/plans/plan_pipelines.md</code></dd>",
        "<dt>Contracts</dt><dd>2</dd>",
    ] {
        assert!(html.contains(fact), "{fact}");
    }
    let branch = "# Plan: X\n\n## Status\n\n- State: planned\n- Feature-branch: hex/x <!-- c -->\n";
    assert_eq!(
        super::plan::feature_branch(branch).as_deref(),
        Some("hex/x")
    );
}

#[test]
fn a_plan_has_its_graph_before_the_table_with_a_node_per_pipeline() {
    let (_dir, state) = fixtures(&[PLAN]);
    let html = record(&state, PLAN);
    let graph = html.find("<hex-dag").expect("the graph");
    let table = html.find("<table").expect("the table");
    let heading = html.find("id=\"parallelization\"").expect("the heading");
    assert!(
        heading < graph && graph < table,
        "the graph sits under its heading"
    );
    let dag = element(&html, "<hex-dag", "hex-dag");
    for (id, col) in [("P1", 0), ("P2", 0), ("P3", 1)] {
        assert!(
            dag.contains(&format!(
                "<a href=\"#pipe-{}\" data-id=\"{id}\" data-col=\"{col}\"",
                id.to_lowercase()
            )),
            "{id}: {dag}"
        );
    }
    assert!(dag.contains("<path data-from=\"P1\" data-to=\"P3\""));
    assert!(dag.contains("data-critical"), "the critical path is marked");
    assert!(dag.contains(">critical path</span>"));
    assert!(html.contains("data-topic=\"plan\"") && html.contains("data-block=\"plan-dag\""));
    assert!(
        !element(&html, "data-block=\"plan-dag\"", "hex-dag").is_empty(),
        "the graph is a block of the record"
    );
}

#[test]
fn the_pipeline_table_has_a_live_status_per_row() {
    let (_dir, state) = fixtures(&[PLAN]);
    let html = record(&state, PLAN);
    assert!(html.contains("<th scope=\"col\" data-proj=\"skip\">Live</th></tr></thead>"));
    for id in ["P1", "P2", "P3"] {
        let row = element(
            &html,
            &format!("<tr id=\"pipe-{}\"", id.to_lowercase()),
            "tr",
        );
        assert!(row.contains(&format!("data-step=\"{id}\"")), "{row}");
        assert!(
            row.contains("<td data-proj=\"skip\"><hex-pill state="),
            "{row}"
        );
    }
    let p2 = element(&html, "<tr id=\"pipe-p2\"", "tr");
    assert!(
        p2.contains("state=\"done\"") || p2.contains("state=\"pending\""),
        "{p2}"
    );
}

#[test]
fn steps_show_their_state_covers_links_and_pills() {
    let (_dir, state) = fixtures(&[PLAN]);
    let html = record(&state, PLAN);
    let done = element(&html, "<li id=\"step-p2-1\"", "li");
    assert!(
        done.contains("data-s=\"done\""),
        "a ticked box is done: {done}"
    );
    assert!(done.contains("checked"));
    assert!(done.contains("data-step=\"P2.1\""), "{done}");
    let open = element(&html, "<li id=\"step-p1-2\"", "li");
    assert!(
        open.contains("<li id=\"step-p1-2\" data-c=\"\" data-s=\""),
        "{open}"
    );
    assert!(
        html.contains(">Covers: <a href=\"#c-001\">C-001</a>, <a href=\"#s-001\">S-001</a></li>"),
        "{html}"
    );
    assert!(
        html.contains(">Covers: <a href=\"#c-002\">C-002</a></li>"),
        "each contract with a card is a link"
    );
}

#[test]
fn contracts_and_scenarios_are_cards_and_the_marker_is_a_callout() {
    let (_dir, state) = fixtures(&[PLAN]);
    let html = record(&state, PLAN);
    assert!(block(&html, "c-001").contains("data-card=\"contract\""));
    assert!(block(&html, "s-001").contains("data-card=\"scenario\""));
    let marker = html
        .lines()
        .find(|line| line.contains("which port does the console bind"))
        .expect("the marker");
    assert!(
        marker.starts_with("<hex-callout kind=\"important\" data-block=\"b-")
            && marker.ends_with("</hex-callout>"),
        "{marker}"
    );
    assert_eq!(marker.matches("data-block=").count(), 1);
}

#[test]
fn a_legacy_plan_gets_rows_a_graph_and_its_own_status_words() {
    let (_dir, state) = fixtures(&[LEGACY]);
    let html = record(&state, LEGACY);
    for id in ["pipe-wp-1", "pipe-wp-6", "pipe-wp-3"] {
        assert!(has_id(&html, id), "{id}");
    }
    for node in ["WP 1", "WP 6", "WP 3"] {
        assert!(html.contains(&format!("data-id=\"{node}\"")), "{node}");
    }
    assert!(html.contains("data-step=\"WP 3\""));
    assert!(html.contains("<a href=\"#c-701\">C-701</a>") || html.contains("C-701"));
    let (dir, state) = fixtures(&[]);
    fs::create_dir_all(dir.path().join(".agents/plans")).expect("the home");
    let text = "# Plan: Unknown status\n\n## Status\n\n- State: planned\n\n---\n\n## Implementation Steps\n\n| WP | Depends on | Wave | Status |\n|---|---|---|---|\n| WP1 | \u{2014} | 1 | in limbo |\n";
    fs::write(dir.path().join(".agents/plans/plan_x.md"), text).expect("the plan");
    let html = record(&state, ".agents/plans/plan_x.md");
    assert!(
        html.contains(
            "<hex-pill state=\"info\" data-s=\"info\" data-step=\"WP 1\">info</hex-pill>"
        ),
        "{html}"
    );
}

#[test]
fn a_plan_without_either_table_says_so_and_has_no_graph() {
    let (_dir, state) = fixtures(&[NO_TABLES]);
    let html = record(&state, NO_TABLES);
    assert!(
        html.contains("data-s=\"info\">no pipeline table</hex-pill>"),
        "{html}"
    );
    assert!(!html.contains("<hex-dag") && !html.contains("id=\"pipe-"));
    assert!(
        dag_route(&state, NO_TABLES).is_err(),
        "no graph page either"
    );
}

#[test]
fn the_graph_page_is_deterministic_and_reads_as_text() {
    let (_dir, state) = fixtures(&[PLAN]);
    let one = dag_route(&state, PLAN).expect("the graph page");
    assert_eq!(
        one,
        dag_route(&state, PLAN).expect("again"),
        "same input, same bytes"
    );
    assert!(one.contains("<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 "));
    assert!(
        one.contains("<li>P3 Covers C-002 (views), blocked, critical path</li>"),
        "{one}"
    );
    assert!(one.contains("<li>P1 to P3</li>") && one.contains("<li>P2 to P3</li>"));
    assert!(one.contains("<h1>Graph of Plan: Console fixture with pipelines</h1>"));
    let (_dir, state) = worktree();
    let error = dag_route(&state, GENERIC).expect_err("a generic record has no graph");
    assert_eq!(error.class, crate::console::error::ErrorClass::NotFound);
}

#[test]
fn a_step_page_shows_the_card_its_covers_and_its_files() {
    let (_dir, state) = fixtures(&[PLAN]);
    let html = step_route(&state, PLAN, "P1.2").expect("the step page");
    assert!(
        html.contains("<h4><span class=\"id\">P1.2</span> Render the header.</h4>"),
        "{html}"
    );
    assert!(html.contains("<hex-step id=\"step-card\" ref=\"P1.2\" data-s=\""));
    assert!(html.contains(&format!(
        "<a href=\"/r/{PLAN}#c-001\">C-001</a>, <a href=\"/r/{PLAN}#s-001\">S-001</a>"
    )));
    assert!(html.contains("<code>src/render/header.rs</code>"));
    assert!(html.contains("No tool events yet."));
    assert!(
        step_route(&state, PLAN, "p1.2").is_ok(),
        "an id matches in any case"
    );
    let error = step_route(&state, PLAN, "P9.9").expect_err("an unknown step");
    assert_eq!(error.class, crate::console::error::ErrorClass::NotFound);
}

#[test]
fn an_agent_on_a_step_shows_on_the_node_the_row_the_step_and_its_page() {
    let (_dir, state) = fixtures(&[PLAN]);
    hold_step(&state);
    let html = record(&state, PLAN);
    let step = element(&html, "<li id=\"step-p1-2\"", "li");
    assert!(step.contains("data-s=\"active\""), "{step}");
    assert!(
        step.contains("<span class=\"agent\">a1 \u{b7} src/render/header.rs</span>"),
        "the badge names the agent and its tool: {step}"
    );
    let node = element(&html, "<a href=\"#pipe-p1\"", "a");
    assert!(
        node.contains("data-s=\"active\"") && node.contains("a1 \u{b7} src/render/header.rs"),
        "{node}"
    );
    let row = element(&html, "<tr id=\"pipe-p1\"", "tr");
    assert!(
        row.contains("data-s=\"active\"") && row.contains("a1"),
        "{row}"
    );
    let page = step_route(&state, PLAN, "P1.2").expect("the step page");
    assert!(page.contains("<div data-row=\"tool\"><dt>Tool</dt><dd data-field=\"tool\">src/render/header.rs</dd></div>"), "{page}");
    assert!(
        page.contains("<li>Edit src/render/header.rs, running</li>"),
        "{page}"
    );
}

#[test]
fn a_finished_tool_leaves_the_step_with_no_tool_line() {
    use crate::console::model::{HookEvent, HookInput};
    let (_dir, state) = fixtures(&[PLAN]);
    hold_step(&state);
    let mut done = HookInput::new(HookEvent::PostToolUse, "s1");
    done.tool_name = "Edit".to_owned();
    done.tool_use_id = "t1".to_owned();
    done.agent_id = "a1".to_owned();
    done.agent_type = "builder".to_owned();
    let _ = state.activity.ingest(done);
    let page = step_route(&state, PLAN, "P1.2").expect("the step page");
    assert!(page.contains("<div data-row=\"tool\" hidden>"), "{page}");
    assert!(
        page.contains("<li>Edit src/render/header.rs, running</li>")
            && page.contains(", finished</li>")
    );
}

#[test]
fn plan_pages_use_only_the_shapes_of_the_gallery() {
    let known = shapes(&hex_ui::gallery_html(true).expect("the gallery"), "hex-");
    let (_dir, state) = fixtures(&[PLAN, LEGACY]);
    hold_step(&state);
    let mut pages = vec![record(&state, PLAN), record(&state, LEGACY)];
    pages.push(dag_route(&state, PLAN).expect("graph"));
    pages.push(step_route(&state, PLAN, "P1.2").expect("step"));
    for html in &pages {
        for shape in &shapes(html, "hex-") {
            // The renderer writes a plan's mermaid block without a caption attribute.
            let renderers = shape.0 == "hex-diagram";
            assert!(
                renderers || known.contains(shape),
                "{shape:?} has no gallery fragment"
            );
        }
    }
}

#[test]
fn the_plan_view_adds_little_to_the_largest_plan() {
    let (_dir, state) = fixtures(&[LARGEST]);
    let html = record(&state, LARGEST);
    let model = state.records.view_model(LARGEST).expect("the plan");
    let plain: usize = crate::console::render::render_record(
        &model.source,
        &crate::console::render::RenderCtx::new(LARGEST),
    )
    .blocks
    .iter()
    .map(|block| block.html.len())
    .sum();
    let added = html.len().saturating_sub(plain);
    assert!(
        html.contains("<hex-dag"),
        "the size fixture is a legacy plan with a graph"
    );
    assert!(
        added <= 48 * 1024,
        "the plan view and the page frame add {added} bytes over {plain}"
    );
}

/// The p95 of a render is only asserted against the record's 50 ms in an
/// optimised build; an unoptimised build, run beside other tests, gets 2 s.
#[test]
fn the_largest_plan_renders_within_the_budget() {
    let (_dir, state) = fixtures(&[LARGEST]);
    let _ = record(&state, LARGEST);
    let mut times: Vec<std::time::Duration> = (0..20)
        .map(|_| {
            let start = std::time::Instant::now();
            let html = record(&state, LARGEST);
            let took = start.elapsed();
            assert_ne!(html, "");
            took
        })
        .collect();
    times.sort();
    let p95 = times[18];
    let limit = if cfg!(debug_assertions) { 2_000 } else { 50 };
    assert!(
        p95 <= std::time::Duration::from_millis(limit),
        "p95 {p95:?}"
    );
}

/// One page build parses a record's derived parts once, not once per consumer.
#[test]
fn a_record_page_parses_its_derived_parts_once() {
    let (_dir, state) = fixtures(&[LARGEST]);
    let before = crate::console::render::parse_runs();
    let _ = record(&state, LARGEST);
    assert_eq!(crate::console::render::parse_runs() - before, 1);
}

#[test]
fn step_lines_read_in_both_plan_forms() {
    use super::plan::{deps, step_title};
    assert_eq!(
        step_title("- [ ] **Step P1.2:** Render it.", "p1.2").as_deref(),
        Some("Render it.")
    );
    assert_eq!(
        step_title("  * [x] **Step P1.2:** Done", "P1.2").as_deref(),
        Some("Done")
    );
    assert_eq!(step_title("- [ ] **Step P1.20:** Other", "P1.2"), None);
    assert_eq!(
        step_title("**1.1 (WP 2):** write the skill", "1.1").as_deref(),
        Some("write the skill")
    );
    assert_eq!(step_title("- [x] **1.1 (WP 2):** x", "1.10"), None);
    assert_eq!(step_title("plain text", "1.1"), None);
    assert_eq!(deps("P1, `P2` (review), \u{2014}, -"), ["P1", "P2"]);
}

fn new_item(id: &str, kind: crate::console::model::InboxKind, body: &str) -> NewItem {
    NewItem {
        id: id.to_owned(),
        kind,
        record: "docs/generic.md".to_owned(),
        anchor_id: Some("second".to_owned()),
        thread: None,
        control: None,
        values: None,
        decision: None,
        class: None,
        proposal: None,
        body: body.to_owned(),
        credential: crate::console::model::Credential::Link,
    }
}

fn inbox_page(state: &ConsoleState, route: Route) -> String {
    page(route, state).expect("the inbox page").0
}

#[test]
fn the_frame_embeds_the_preferences_as_escaped_json() {
    use crate::console::model::{ConsolePrefs, Theme};
    let prefs = ConsolePrefs {
        theme: Theme::Dark,
        shortcuts: false,
        ..ConsolePrefs::default()
    };
    let attr = prefs_attr(prefs).expect("serialised");
    assert!(
        attr.contains("&quot;theme&quot;:&quot;dark&quot;"),
        "{attr}"
    );
    assert!(attr.contains("&quot;shortcuts&quot;:false"), "{attr}");
    let (_dir, state) = worktree();
    assert!(
        inbox_page(&state, Route::Home).contains("<hex-shell data-ws=\"/ws/v1\" data-prefs=\"{")
    );
}

#[test]
fn the_home_page_lists_the_records_of_the_worktree_and_the_session() {
    let (dir, state) = worktree();
    let none = inbox_page(&state, Route::Home);
    assert!(
        none.contains("No plans, decisions or research files"),
        "{none}"
    );
    assert!(none.contains("No agent session has reported"), "{none}");
    assert!(none.contains("<table class=\"kv\">"), "{none}");
    assert!(
        none.contains("<span data-session-pill><hex-pill state=\"info\""),
        "{none}"
    );
    assert!(
        none.contains("<hex-time data-last-heard datetime=\"\">Not yet</hex-time>"),
        "{none}"
    );
    let plans = dir.path().join(".agents/plans");
    fs::create_dir_all(&plans).expect("plans dir");
    fs::write(plans.join("plan one.md"), "# One\n").expect("a plan");
    fs::write(plans.join("notes.txt"), "x").expect("not a record");
    let html = inbox_page(&state, Route::Home);
    assert!(html.contains("<table class=\"ro-table\">"), "{html}");
    assert!(
        html.contains("data-type=\"plan\" data-title=\"plan one\""),
        "{html}"
    );
    assert!(
        html.contains("href=\"/r/.agents/plans/plan%20one.md\">plan one</a>"),
        "{html}"
    );
    assert!(html.contains("<hex-time datetime=\"20"), "{html}");
    assert!(html.contains("data-ro-limit=\"8\""), "{html}");
    assert!(
        html.contains("<a href=\"/records\">All 1 records</a>"),
        "{html}"
    );
    assert!(!html.contains("notes.txt"));
    assert_eq!(html.matches("<h1").count(), 1);
}

#[test]
fn the_home_page_names_the_active_and_the_waiting_records() {
    let (dir, state) = worktree();
    let none = inbox_page(&state, Route::Home);
    assert!(
        none.contains("<h2 id=\"home-active\">Active</h2>"),
        "{none}"
    );
    assert!(none.contains("Waiting for your decision"), "{none}");
    assert!(
        none.contains("<p data-ov-empty>Nothing is active."),
        "{none}"
    );
    assert!(
        none.contains("<p data-ov-empty>Nothing waits for you."),
        "{none}"
    );
    let plans = dir.path().join(".agents/plans");
    fs::create_dir_all(&plans).expect("plans dir");
    fs::write(
        plans.join("p.md"),
        "# Plan: P\n\n## Status\n\n- State:   executing\n\nA [NEEDS CLARIFICATION: x] here.\n",
    )
    .expect("a plan");
    let html = inbox_page(&state, Route::Home);
    let (_, rest) = html
        .split_once("data-ov=\"active\"")
        .expect("the active list");
    let (active, waiting) = rest
        .split_once("data-ov=\"waiting\"")
        .expect("the waiting list");
    assert!(
        active.contains("<li data-path=\".agents/plans/p.md\">"),
        "{html}"
    );
    assert!(waiting.contains("1 to clarify"), "{html}");
    assert!(html.contains("data-waiting-badge"), "{html}");
    assert!(html.contains("data-records-seed=\""), "{html}");
    assert!(html.contains("<div class=\"ribbon\" data-ribbon"), "{html}");
    assert!(
        html.contains("<span data-topic=\"records\" hidden></span>"),
        "{html}"
    );
}

#[test]
fn the_records_page_is_one_table_with_a_chip_per_type_and_a_preselected_one() {
    let (dir, state) = worktree();
    let dir_a = dir.path().join(".agents/discussions");
    fs::create_dir_all(&dir_a).expect("dir");
    fs::write(dir_a.join("d.md"), "# D\n\nState: active\n").expect("a discussion");
    let html = inbox_page(
        &state,
        Route::Records {
            query: "type=discussion".to_owned(),
        },
    );
    for kind in [
        "discussion",
        "adr",
        "plan",
        "spec",
        "research",
        "goal",
        "review",
    ] {
        assert!(
            html.contains(&format!("data-type=\"{kind}\" data-act=\"ro.type\"")),
            "{kind}: {html}"
        );
    }
    assert!(
        html.contains("data-type=\"discussion\" data-act=\"ro.type\" aria-pressed=\"true\""),
        "{html}"
    );
    assert!(
        html.contains("data-type=\"plan\" data-act=\"ro.type\" aria-pressed=\"false\""),
        "{html}"
    );
    assert!(
        html.contains("data-nav=\"records\" aria-current=\"page\""),
        "{html}"
    );
    let grouped = inbox_page(
        &state,
        Route::Records {
            query: "status=open".to_owned(),
        },
    );
    assert!(grouped.contains("All records in one table"), "{grouped}");
}

#[test]
fn the_inbox_sorts_items_into_tabs_and_marks_the_chosen_one() {
    use crate::console::model::InboxKind;
    let (_dir, state) = worktree();
    let empty = inbox_page(&state, Route::Inbox);
    assert!(
        empty.contains("<p data-empty>Nothing needs you."),
        "{empty}"
    );
    assert!(
        empty.contains("<p data-empty>Nothing is answered yet."),
        "{empty}"
    );
    let mut decision = new_item("act-1", InboxKind::DecisionAnswer, "merge <now>");
    decision.decision = Some("D-041".to_owned());
    decision.proposal = Some(true);
    state.inbox.create(decision).expect("a decision answer");
    state
        .inbox
        .create(new_item("act-2", InboxKind::Comment, "a note"))
        .expect("a comment");
    let html = inbox_page(&state, Route::Inbox);
    assert!(
        html.contains("Open <span class=\"badge\">2</span>"),
        "{html}"
    );
    assert!(
        html.contains("<p data-empty hidden>Nothing needs you")
            && html.contains("<p data-empty>Nothing is answered yet"),
        "{html}"
    );
    assert!(
        html.contains("<hex-decision id=\"inbox-decision-act-1\" ref=\"D-041\" data-s=\"open\">")
    );
    assert!(html.contains("Answer: merge &lt;now&gt;"), "{html}");
    assert!(html.contains("unattested proposal"));
    assert!(html.contains("data-act=\"inbox.withdraw\" data-key=\"act-2\""));
    // The row is a card: tag, state and time on top, the path and the excerpt below, the item's signature for the unread check.
    assert!(
        html.contains("<span class=\"tag\" data-field=\"kind\">comment</span>"),
        "{html}"
    );
    assert!(
        html.contains("<hex-time class=\"irow-time\" data-field=\"created\" datetime=\""),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"irow-ex\" data-field=\"excerpt\">merge &lt;now&gt;</span>")
            || html.contains("<span class=\"irow-ex\" data-field=\"excerpt\">a note</span>"),
        "{html}"
    );
    assert!(html.contains("data-sig=\"pending/\""), "{html}");
    // Every page's inbox link carries the unread seed and an empty badge.
    assert!(html.contains("data-unread-seed=\"[["), "{html}");
    assert!(
        html.contains("data-unread-badge aria-hidden=\"true\" hidden"),
        "{html}"
    );
    assert!(
        html.contains(
            "href=\"#inbox-detail-act-1\" data-act=\"inbox.select\" aria-current=\"true\""
        ),
        "the first row is current by default"
    );
    let second = inbox_page(
        &state,
        Route::InboxItem {
            id: "act-2".to_owned(),
        },
    );
    assert!(
        second.contains(
            "href=\"#inbox-detail-act-2\" data-act=\"inbox.select\" aria-current=\"true\""
        )
    );
    assert!(
        !second.contains("href=\"#inbox-detail-act-1\" data-act=\"inbox.select\" aria-current")
    );
}

#[test]
fn a_withdrawn_item_has_a_page_but_no_row_and_an_unknown_one_is_not_found() {
    use crate::console::error::ErrorClass;
    use crate::console::model::InboxKind;
    let (_dir, state) = worktree();
    state
        .inbox
        .create(new_item("act-9", InboxKind::Press, ""))
        .expect("a press");
    state.inbox.withdraw("act-9", "act-w").expect("withdrawn");
    let html = inbox_page(
        &state,
        Route::InboxItem {
            id: "act-9".to_owned(),
        },
    );
    assert!(html.contains("Item act-9 was withdrawn."), "{html}");
    assert!(!html.contains("inbox-row-act-9"));
    let missing = page(
        Route::InboxItem {
            id: "nope".to_owned(),
        },
        &state,
    )
    .expect_err("unknown");
    assert_eq!(missing.class, ErrorClass::NotFound);
}

#[test]
fn the_home_page_lists_recent_calls_as_rows_with_record_links() {
    use crate::console::model::{HookEvent, HookInput};
    let (dir, state) = worktree();
    assert!(inbox_page(&state, Route::Home).contains("No tool calls yet."));
    let plans = dir.path().join(".agents/plans");
    fs::create_dir_all(&plans).expect("plans dir");
    fs::write(plans.join("p.md"), "# P\n").expect("a plan");
    for (id, path) in [("t1", "src/<x>.rs"), ("t2", ".agents/plans/p.md")] {
        let mut call = HookInput::new(HookEvent::PreToolUse, "s1");
        call.tool_name = "Edit".to_owned();
        call.tool_use_id = id.to_owned();
        call.path = path.to_owned();
        let _ = state.activity.ingest(call);
    }
    let html = inbox_page(&state, Route::Home);
    assert!(
        html.contains("<table class=\"act-table\" data-agents>"),
        "{html}"
    );
    assert!(html.contains("src/&lt;x&gt;.rs</code>"), "{html}");
    assert!(
        html.contains("<a href=\"/r/.agents/plans/p.md\"><code class=\"act-path\""),
        "{html}"
    );
    assert!(
        html.find("p.md</code>") < html.find("&lt;x&gt;"),
        "newest first"
    );
}

#[test]
fn the_activity_page_shows_an_empty_note_then_agents_and_tool_calls() {
    use crate::console::model::{HookEvent, HookInput};
    let (_dir, state) = worktree();
    let empty = inbox_page(&state, Route::Activity);
    assert!(empty.contains("No tool calls yet."), "{empty}");
    let mut call = HookInput::new(HookEvent::PreToolUse, "s1");
    call.tool_name = "Edit".to_owned();
    call.tool_use_id = "t1".to_owned();
    call.agent_id = "a1".to_owned();
    call.path = "src/<x>.rs".to_owned();
    let _ = state.activity.ingest(call);
    let html = inbox_page(&state, Route::Activity);
    assert!(
        html.contains("<hex-activity data-s=\"active\" data-agent=\"a1\">"),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"act-tool\" data-tool=\"write\">Edit</span>"),
        "{html}"
    );
    assert!(
        html.contains("<li data-agent-card=\"a1\"><details open>"),
        "{html}"
    );
    assert!(!html.contains("<x>"), "the summary is escaped");
    let mut done = HookInput::new(HookEvent::PostToolUse, "s1");
    done.tool_name = "Edit".to_owned();
    done.tool_use_id = "t1".to_owned();
    done.agent_id = "a1".to_owned();
    let _ = state.activity.ingest(done);
    let html = inbox_page(&state, Route::Activity);
    assert_eq!(
        html.matches("data-call=\"t1\"").count(),
        1,
        "one entry per call: {html}"
    );
    assert!(
        html.contains("<hex-activity data-s=\"idle\" data-agent=\"a1\">"),
        "{html}"
    );
    let home = inbox_page(&state, Route::Home);
    assert!(home.contains("<td class=\"act-agent\">a1</td>"), "{home}");
    assert!(
        home.contains("<td class=\"act-dur\" data-field=\"dur\">"),
        "{home}"
    );
}

#[test]
fn needs_you_counts_open_decisions_in_the_header_and_the_status_bar() {
    use crate::console::model::InboxKind;
    let (_dir, state) = worktree();
    let decision = |id: &str| {
        let mut item = new_item(id, InboxKind::DecisionAnswer, "merge");
        item.decision = Some(format!("D-{id}"));
        item
    };
    state.inbox.create(decision("act-1")).expect("open");
    state.inbox.create(decision("act-2")).expect("answered");
    state.inbox.create(decision("act-3")).expect("withdrawn");
    state
        .inbox
        .create(new_item("act-4", InboxKind::Comment, "a note"))
        .expect("a comment");
    state
        .inbox
        .ack(&["act-2".to_owned()])
        .expect("acknowledged");
    state.inbox.withdraw("act-3", "act-w").expect("withdrawn");
    let html = record(&state, GENERIC);
    assert!(
        html.contains(
            "data-readout=\"needs-you\"><a class=\"chip chip-ask\" href=\"/inbox\">1 needs you</a>"
        ),
        "{html}"
    );
    assert!(html.contains("data-needs>1 needs you</a>"), "{html}");
}

#[test]
fn every_page_subscribes_to_the_inbox_topic_once() {
    let (_dir, state) = worktree();
    for route in [Route::Home, Route::Inbox, Route::Activity] {
        let html = inbox_page(&state, route);
        assert_eq!(html.matches("data-topic=\"inbox\"").count(), 1, "{html}");
        assert_eq!(html.matches("data-topic=\"session\"").count(), 1, "{html}");
    }
    assert_eq!(
        record(&state, GENERIC)
            .matches("data-topic=\"inbox\"")
            .count(),
        1
    );
    assert!(
        inbox_page(&state, Route::Activity)
            .contains("<span data-topic=\"activity\" hidden></span>")
    );
}

#[test]
fn inbox_rows_and_their_template_fill_the_item_fields_and_no_title() {
    use crate::console::model::InboxKind;
    let (_dir, state) = worktree();
    let mut decision = new_item("act-1", InboxKind::DecisionAnswer, "merge");
    decision.decision = Some("D-041".to_owned());
    state.inbox.create(decision).expect("a decision answer");
    let html = inbox_page(&state, Route::Inbox);
    let row = element(&html, "<li id=\"inbox-row-act-1\"", "li");
    // T11R14.2 (C-002 on T10's test): every page also carries `template#hex-diagram-css` in the head.
    let template = element(&html, "<template id=\"inbox-row-template\"", "template");
    for part in [row, template] {
        for field in ["kind", "record", "anchor_id", "state", "created"] {
            assert!(
                part.contains(&format!("data-field=\"{field}\"")),
                "{field}: {part}"
            );
        }
        assert!(!part.contains("data-field=\"title\""), "{part}");
    }
    assert!(row.contains("data-field=\"decision\">D-041<"), "{row}");
    assert!(!row.contains("data-field=\"control\""), "{row}");
}

#[test]
fn a_pipeline_row_has_a_palette_id_and_a_label() {
    let (_dir, state) = fixtures(&[PLAN]);
    let html = record(&state, PLAN);
    let row = element(&html, "<tr id=\"pipe-p1\"", "tr");
    assert!(
        row.contains("<th") && row.contains("P1"),
        "the id cell: {row}"
    );
    assert!(
        row.contains("render"),
        "the first data cell is the label: {row}"
    );
}

/// Writes a root comment on `part`, a whole-element anchor stored as the server writes it.
fn write_part_comment(state: &ConsoleState, id: &str, rev: &str, key: &str, label: &str) {
    let event = json!({
        "schema_version": 1, "id": format!("c{id}"), "thread": format!("t{id}"),
        "kind": "comment", "record": GENERIC,
        "anchor": {
            "rev": rev, "proj_version": 1, "block": "none",
            "quote": {"exact": label, "prefix": "", "suffix": ""},
            "pos": {"start": 0, "end": 0},
            "part": {
                "key": key, "kind": "section", "label": label, "fp": "00000000",
                "lines": null, "trail": [{"key": "record-top", "kind": "record", "label": "Record"}],
                "whole": true
            }
        },
        "body": "about the element", "author": "human", "credential": "link",
        "worktree": "w", "branch": "main", "created": "2026-12-05T10:00:00Z"
    });
    let dir = paths::comments_dir(&state.config.common_dir, GENERIC);
    fs::create_dir_all(&dir).expect("comments dir");
    fs::write(dir.join(format!("c{id}.json")), event.to_string()).expect("event");
}

#[test]
fn the_composer_names_its_target_fields_and_receivers() {
    let (_dir, state) = worktree();
    let html = record(&state, GENERIC);
    for want in [
        "aria-label=\"Target\"",
        "for=\"composer-lines\"",
        "for=\"composer-to\">Send to</label>",
        "<summary>What the agent gets</summary>",
        "role=\"region\" aria-label=\"Comment\"",
        "<div class=\"tools\">\n<button type=\"button\" class=\"btn btn-g\" data-act=\"comment.mode\" aria-pressed=\"false\" aria-keyshortcuts=\"c\">Comment</button>",
        "data-act=\"comment.open\" hidden>Comment on selected text</button>",
        "id=\"cm-pos\" role=\"status\"",
        "<option value=\"none\" selected>Note on the record (no agent)</option>",
        "<p data-field=\"hint\">Select text and press c to comment on it. With nothing selected, c turns on comment mode: arrow keys move, Enter comments, Escape leaves.</p>",
    ] {
        assert!(html.contains(want), "{want} is missing: {html}");
    }
    assert!(
        !html.contains("<!--hex-composer-->"),
        "the marker is replaced"
    );
}

#[test]
fn records_review_and_inbox_pages_carry_one_composer_and_home_none() {
    let (_dir, state) = fixtures(&[PLAN]);
    let routes = [
        Route::Records {
            query: String::new(),
        },
        Route::RecordReview {
            path: PLAN.to_owned(),
        },
        Route::Inbox,
    ];
    for route in routes {
        let html = page(route.clone(), &state).expect("a page").0;
        assert_eq!(
            html.matches("<hex-composer id=\"composer\"").count(),
            1,
            "{route:?}: {html}"
        );
    }
    let home = page(Route::Home, &state).expect("home").0;
    assert!(!home.contains("<hex-composer id=\"composer\""));
}

#[test]
fn the_record_top_is_a_target_and_the_panel_has_three_groups() {
    let (_dir, state) = worktree();
    let html = record(&state, GENERIC);
    assert!(
        html.contains("<h1 id=\"record-top\" data-c=\"\">A generic file"),
        "{html}"
    );
    let panel = element(&html, "<section id=\"comments\"", "section");
    for want in [
        "<h3 id=\"comments-open-h\">Open (0)</h3>",
        "<aside id=\"margin\"",
        "<h3 id=\"comments-orphans-h\">Unanchored (0)</h3>",
        "<div id=\"comments-orphans\" role=\"group\" aria-labelledby=\"comments-orphans-h\">",
        "<details id=\"comments-resolved\">",
        "<summary>Resolved (0)</summary>",
    ] {
        assert!(panel.contains(want), "{want} is missing: {panel}");
    }
    assert!(panel.contains("data-c-skip"), "the panel is chrome");
}

#[test]
fn inbox_items_of_one_thread_share_a_pane_with_the_thread_and_a_context_link() {
    use crate::console::model::InboxKind;
    let (_dir, state) = worktree();
    write_part_comment(
        &state,
        "01JEB0000000000000000000E2",
        &sha(BODY),
        "second",
        "Section Second",
    );
    for id in ["act-1", "act-2"] {
        let mut item = new_item(id, InboxKind::Comment, "about the element");
        item.thread = Some("t01JEB0000000000000000000E2".to_owned());
        state.inbox.create(item).expect("a comment item");
    }
    let html = inbox_page(&state, Route::Inbox);
    assert_eq!(
        html.matches("data-detail=\"t01JEB0000000000000000000E2\"")
            .count(),
        1,
        "{html}"
    );
    assert_eq!(
        html.matches("data-pane=\"t01JEB0000000000000000000E2\"")
            .count(),
        2,
        "{html}"
    );
    for want in [
        "<hex-thread id=\"thread-t01JEB0000000000000000000E2\"",
        "<hex-composer data-thread=\"t01JEB0000000000000000000E2\"",
        "data-field=\"context\" href=\"/r/docs/generic.md#",
        "data-template=\"thread-message\"",
        "data-topic=\"comments\" data-key=\"docs/generic.md\"",
    ] {
        assert!(html.contains(want), "{want} is missing: {html}");
    }
}

#[test]
fn an_open_element_comment_shows_a_named_mark_after_its_heading() {
    let (_dir, state) = worktree();
    write_part_comment(
        &state,
        "01JEB0000000000000000000E1",
        &sha(BODY),
        "second",
        "Section Second",
    );
    let html = record(&state, GENERIC);
    let mark = "<a class=\"cm\" href=\"#thread-t01JEB0000000000000000000E1\" data-cm=\"second\" data-proj=\"skip\" aria-label=\"1 open comments on ";
    assert!(html.contains(mark), "{html}");
    let at = html.find(mark).expect("the mark");
    let heading = html
        .find("<h2 data-block=\"second\" id=\"second\"")
        .unwrap_or_else(|| panic!("no heading in {html}"));
    let close = html
        .get(heading..)
        .and_then(|rest| rest.find("</h2>"))
        .expect("closed")
        + heading;
    assert!(
        at > close,
        "a mark follows its heading, it is no child of it"
    );
    assert!(html.contains("<h3 id=\"comments-open-h\">Open (1)</h3>"));
}

#[test]
fn an_orphaned_element_comment_is_unanchored_and_marks_the_record_top() {
    let (_dir, state) = worktree();
    write_part_comment(
        &state,
        "01JEB0000000000000000000E2",
        "stale-rev",
        "gone-key",
        "Section Gone",
    );
    let html = record(&state, GENERIC);
    assert!(
        html.contains("<h3 id=\"comments-orphans-h\">Unanchored (1)</h3>"),
        "{html}"
    );
    assert!(html.contains("<h3 id=\"comments-open-h\">Open (0)</h3>"));
    let top = element(&html, "<h1 id=\"record-top\"", "h1");
    assert!(
        top.contains("class=\"cm cm-orphan\""),
        "the record top carries it: {top}"
    );
    assert!(top.contains("unanchored \u{b7} was: "), "{top}");
    assert!(
        html.contains("<p class=\"was\" data-for=\"t01JEB0000000000000000000E2\""),
        "{html}"
    );
}
