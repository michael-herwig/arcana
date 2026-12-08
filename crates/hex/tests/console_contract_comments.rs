//! Contract tests of anchors and the comment store (C-3020 to C-3022, C-3034,
//! C-3039, C-3058, S-002). They drive the `anchor` and `comments` seams
//! directly and need no server. Offsets are UTF-16 code units.

#![expect(
    clippy::unwrap_used,
    clippy::string_slice,
    clippy::assert_is_empty,
    reason = "helpers outside #[test] bodies unwrap and slice on known fixtures"
)]

use std::fmt::Write as _;

use hex::console::Config;
use hex::console::anchor::{ProjectedBlock, Projection, project, resolve};
use hex::console::comments::{CommentMeta, Store};
use hex::console::error::ErrorClass;
use hex::console::model::{
    Anchor, AnchorState, Author, CommentCredential, CommentEvent, CommentKind, PROJ_VERSION, Pos,
    Quote, ThreadState,
};
use hex::console::paths;
use hex::console::proto::CommentCreate;
use hex::console::render::{Block, RenderCtx, render_record};
use sha2::{Digest, Sha256};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;
use console_common::TempRepo;

// --- anchor helpers -----------------------------------------------------------------

fn text_block(key: &str, nodes: &[&str]) -> Block {
    Block {
        key: key.to_owned(),
        html: String::new(),
        text_nodes: nodes.iter().map(|node| (*node).to_owned()).collect(),
        source_span: (0, 0),
    }
}

/// The revision the projection helper stamps; `anchor_at` anchors carry another.
const CURRENT_REV: &str = "current-rev";

fn projection(blocks: &[(&str, &str)]) -> Projection {
    Projection {
        rev: CURRENT_REV.to_owned(),
        proj_version: PROJ_VERSION,
        blocks: blocks
            .iter()
            .map(|(key, text)| ProjectedBlock {
                key: (*key).to_owned(),
                text: (*text).to_owned(),
            })
            .collect(),
    }
}

fn units(text: &str) -> u32 {
    u32::try_from(text.encode_utf16().count()).unwrap()
}

/// The UTF-16 span of the `n`th (0-based) occurrence of `needle` in `text`.
fn span(text: &str, needle: &str, n: usize) -> (u32, u32) {
    let (byte, _) = text.match_indices(needle).nth(n).unwrap();
    let start = units(&text[..byte]);
    (start, start + units(needle))
}

fn anchor_at(block: &str, exact: &str, prefix: &str, suffix: &str, pos: (u32, u32)) -> Anchor {
    Anchor {
        rev: "stale-rev".to_owned(),
        proj_version: PROJ_VERSION,
        block: block.to_owned(),
        quote: Quote {
            exact: exact.to_owned(),
            prefix: prefix.to_owned(),
            suffix: suffix.to_owned(),
        },
        pos: Pos {
            start: pos.0,
            end: pos.1,
        },
        part: None,
    }
}

// --- C-3022: projection -------------------------------------------------------------

/// C-3022: a block's projection is its text nodes in document order; the
/// projection keeps the block order and names its rules version.
#[test]
fn c3022_projection_joins_text_nodes_per_block_in_document_order() {
    let blocks = [
        text_block("h-title", &["Title"]),
        text_block("b2", &["Hello ", "wor", "ld"]),
    ];
    let projected = project(&blocks);
    assert_eq!(projected.proj_version, PROJ_VERSION);
    assert_eq!(projected.proj_version, 1);
    let keys: Vec<&str> = projected.blocks.iter().map(|b| b.key.as_str()).collect();
    assert_eq!(keys, ["h-title", "b2"]);
    assert_eq!(projected.blocks[0].text, "Title");
    assert_eq!(projected.blocks[1].text, "Hello world");
}

/// C-3022: no blocks, no projected blocks.
#[test]
fn c3022_projection_of_nothing_is_empty() {
    assert!(project(&[]).blocks.is_empty());
}

// --- C-3022: resolution -------------------------------------------------------------

/// C-3022 stage 1: on the same `rev` the stored position is used, even where
/// stage 2 would pick another hit by prefix and suffix agreement.
#[test]
fn c3022_the_same_rev_uses_the_stored_position() {
    let text = "x beta y beta z";
    let second = span(text, "beta", 1);
    let mut stored = anchor_at("b1", "beta", "x ", " y", second);
    stored.rev = CURRENT_REV.to_owned();
    let found = resolve(&stored, &projection(&[("b1", text)]));
    assert_eq!(found.state, AnchorState::Anchored);
    assert_eq!((found.start, found.end), second);
    stored.rev = "stale-rev".to_owned();
    let moved = resolve(&stored, &projection(&[("b1", text)]));
    assert_eq!((moved.start, moved.end), span(text, "beta", 0));
}

/// C-3022 stage 2: `exact` found where the stored `pos` points keeps that place.
#[test]
fn c3022_exact_text_at_the_stored_place_is_anchored_there() {
    let text = "alpha beta gamma";
    let found = resolve(
        &anchor_at("b1", "beta", "alpha ", " gamma", (6, 10)),
        &projection(&[("b1", text)]),
    );
    assert_eq!(found.state, AnchorState::Anchored);
    assert_eq!(found.block.as_deref(), Some("b1"));
    assert_eq!((found.start, found.end), (6, 10));
}

/// C-3022 stage 2: a unique `exact` in the block is found after the text before it grew.
#[test]
fn c3022_a_unique_exact_in_the_block_follows_the_text_that_moved() {
    let text = "a new intro sentence. alpha beta gamma";
    let found = resolve(
        &anchor_at("b1", "beta", "alpha ", " gamma", (6, 10)),
        &projection(&[("b1", text)]),
    );
    assert_eq!(found.state, AnchorState::Anchored);
    assert_eq!(found.block.as_deref(), Some("b1"));
    assert_eq!((found.start, found.end), span(text, "beta", 0));
}

/// C-3022 stage 2: `exact` gone from its block but unique in the record is
/// anchored in the block that holds it.
#[test]
fn c3022_a_unique_exact_elsewhere_in_the_record_moves_the_anchor_to_that_block() {
    let found = resolve(
        &anchor_at("b1", "needle", "a ", " b", (0, 6)),
        &projection(&[
            ("b1", "nothing left here"),
            ("b2", "now the needle lives here"),
        ]),
    );
    assert_eq!(found.state, AnchorState::Anchored);
    assert_eq!(found.block.as_deref(), Some("b2"));
    assert_eq!(
        (found.start, found.end),
        span("now the needle lives here", "needle", 0)
    );
}

/// C-3022 stage 2: several hits are told apart by prefix and suffix agreement.
#[test]
fn c3022_several_hits_pick_the_best_prefix_and_suffix_agreement() {
    let text = "red apple, green apple, blue apple";
    let found = resolve(
        &anchor_at("b1", "apple", "green ", ", blue", (0, 5)),
        &projection(&[("b1", text)]),
    );
    assert_eq!(found.state, AnchorState::Anchored);
    assert_eq!((found.start, found.end), span(text, "apple", 1));
}

/// C-3022 stage 2: with no context to tell several hits apart, the one nearest `pos` wins.
#[test]
fn c3022_several_equal_hits_pick_the_one_nearest_the_stored_position() {
    let text = "x apple y apple z apple";
    let third = span(text, "apple", 2);
    let found = resolve(
        &anchor_at("b1", "apple", "", "", (third.0 + 1, third.1 + 1)),
        &projection(&[("b1", text)]),
    );
    assert_eq!(found.state, AnchorState::Anchored);
    assert_eq!((found.start, found.end), third);
}

/// C-3022 stage 3: a Bitap match with similarity of at least 0.8 is `fuzzy`.
#[test]
fn c3022_a_slightly_edited_span_is_found_fuzzy() {
    let text = "Intro: the quick brown fax jumps over";
    let found = resolve(
        &anchor_at(
            "b1",
            "the quick brown fox jumps",
            "Intro: ",
            " over",
            (7, 32),
        ),
        &projection(&[("b1", text)]),
    );
    assert_eq!(found.state, AnchorState::Fuzzy);
    assert_eq!(found.block.as_deref(), Some("b1"));
    assert!(found.start.abs_diff(7) <= 2, "start {}", found.start);
    assert!(found.end.abs_diff(32) <= 2, "end {}", found.end);
}

/// C-3022 stage 4: a span below the similarity threshold is `orphaned`, kept
/// under its stored block.
#[test]
fn c3022_a_rewritten_span_is_orphaned_under_its_stored_block() {
    let found = resolve(
        &anchor_at(
            "b1",
            "the quick brown fox jumps",
            "Intro: ",
            " over",
            (7, 32),
        ),
        &projection(&[("b1", "Intro: a slow green dog over"), ("b2", "unrelated")]),
    );
    assert_eq!(found.state, AnchorState::Orphaned);
    assert_eq!(found.block.as_deref(), Some("b1"));
}

/// C-3022: offsets count UTF-16 code units, so an astral character before the
/// span counts twice.
#[test]
fn c3022_offsets_are_utf16_code_units_after_an_astral_character() {
    let text = "a\u{1F600}b target c";
    let found = resolve(
        &anchor_at("b1", "target", "b ", " c", (0, 6)),
        &projection(&[("b1", text)]),
    );
    assert_eq!(found.state, AnchorState::Anchored);
    assert_eq!((found.start, found.end), (5, 11));
}

/// C-3022: an astral `exact` spans two code units per character.
#[test]
fn c3022_an_astral_exact_spans_two_code_units_per_character() {
    let text = "x \u{1F600}\u{1F600} y";
    let found = resolve(
        &anchor_at("b1", "\u{1F600}\u{1F600}", "x ", " y", (0, 0)),
        &projection(&[("b1", text)]),
    );
    assert_eq!(found.state, AnchorState::Anchored);
    assert_eq!((found.start, found.end), (2, 6));
}

/// C-3022: the projection built from rendered text nodes and the resolution
/// agree on UTF-16 offsets across node boundaries.
#[test]
fn c3022_project_then_resolve_counts_utf16_across_text_nodes() {
    let projected = project(&[text_block("b1", &["a\u{1F600}", "b target c"])]);
    let found = resolve(&anchor_at("b1", "target", "b ", " c", (1, 7)), &projected);
    assert_eq!(found.state, AnchorState::Anchored);
    assert_eq!((found.start, found.end), (5, 11));
}

// --- comment store helpers ----------------------------------------------------------

const RECORD: &str = "docs/note.md";
const SOURCE: &str = "# Notes\n\nThe quick brown fox jumps over the lazy dog.\n";

struct Fixture {
    repo: TempRepo,
    store: Store,
    rev: String,
    block: String,
    exact: String,
    prefix: String,
    suffix: String,
    start: u32,
    end: u32,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for byte in Sha256::digest(bytes) {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

fn fixture() -> Fixture {
    let repo = TempRepo::new();
    repo.write(RECORD, SOURCE);
    let rendered = render_record(SOURCE, &RenderCtx::new(RECORD));
    let projected = project(&rendered.blocks);
    let held = projected
        .blocks
        .iter()
        .find(|block| block.text.contains("quick brown fox"))
        .unwrap_or_else(|| panic!("a block holds the sentence: {:?}", projected.blocks));
    let (start, end) = span(&held.text, "quick brown fox", 0);
    let config = Config::new(repo.root(), repo.common_dir());
    Fixture {
        store: Store::new(&config),
        rev: sha256_hex(SOURCE.as_bytes()),
        block: held.key.clone(),
        exact: "quick brown fox".to_owned(),
        prefix: "The ".to_owned(),
        suffix: " jumps over the lazy dog.".to_owned(),
        start,
        end,
        repo,
    }
}

fn action_id(n: u64) -> String {
    format!("c{n:026}")
}

fn meta(n: u64) -> CommentMeta {
    CommentMeta {
        action_id: action_id(n),
        author: Author::Human,
        credential: CommentCredential::Link,
        branch: "main".to_owned(),
    }
}

fn request(fx: &Fixture) -> CommentCreate {
    CommentCreate {
        path: RECORD.to_owned(),
        rev: fx.rev.clone(),
        proj_version: PROJ_VERSION,
        block: fx.block.clone(),
        exact: fx.exact.clone(),
        prefix: fx.prefix.clone(),
        suffix: fx.suffix.clone(),
        start: fx.start,
        end: fx.end,
        body: "Why a fox?".to_owned(),
        part: None,
        view: None,
        seen: None,
        to: None,
    }
}

fn event_files(repo: &TempRepo, record: &str) -> Vec<std::path::PathBuf> {
    let dir = paths::comments_dir(&repo.common_dir(), record);
    let mut files: Vec<_> = std::fs::read_dir(dir).map_or_else(
        |_| Vec::new(),
        |entries| entries.flatten().map(|entry| entry.path()).collect(),
    );
    files.sort();
    files
}

fn seed_event(repo: &TempRepo, record: &str, id: &str, thread: &str, kind: CommentKind) {
    let anchor = (kind == CommentKind::Comment).then(|| anchor_at("b1", "x", "", "", (0, 1)));
    let event = CommentEvent {
        schema_version: 1,
        id: id.to_owned(),
        thread: thread.to_owned(),
        kind,
        record: record.to_owned(),
        anchor,
        body: "seed".to_owned(),
        author: Author::Human,
        credential: CommentCredential::Link,
        worktree: repo.root().display().to_string(),
        branch: "main".to_owned(),
        created: "2026-12-05T10:00:00Z".to_owned(),
        to: None,
    };
    let path = paths::comment_file(&repo.common_dir(), record, id).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_vec(&event).unwrap()).unwrap();
}

// --- C-3020, C-3021: event files ----------------------------------------------------

/// C-3021: a root comment is an event named by its action id, with the thread
/// `t` plus the ULID of the root event and the anchor of the selection.
#[test]
fn c3021_a_root_comment_is_an_event_with_thread_and_anchor() {
    let fx = fixture();
    let event = fx.store.create(&meta(1), &request(&fx)).unwrap();
    assert_eq!(event.schema_version, 1);
    assert_eq!(event.id, action_id(1));
    assert_eq!(event.thread, format!("t{}", &event.id[1..]));
    assert_eq!(event.kind, CommentKind::Comment);
    assert_eq!(event.record, RECORD);
    assert_eq!(event.body, "Why a fox?");
    assert_eq!(event.author, Author::Human);
    assert_eq!(event.credential, CommentCredential::Link);
    assert_eq!(event.branch, "main");
    let anchor = event.anchor.as_ref().unwrap();
    assert_eq!(anchor.rev, fx.rev);
    assert_eq!(anchor.proj_version, 1);
    assert_eq!(anchor.block, fx.block);
    assert_eq!(anchor.quote.exact, "quick brown fox");
    assert_eq!(anchor.quote.prefix, "The ");
    assert_eq!((anchor.pos.start, anchor.pos.end), (fx.start, fx.end));
}

/// C-3020: the event is one file under `comments/<key>/<action id>.json`
/// that holds the event.
#[test]
fn c3020_the_event_is_stored_under_the_hashed_record_key() {
    let fx = fixture();
    let event = fx.store.create(&meta(1), &request(&fx)).unwrap();
    let path = paths::comment_file(&fx.repo.common_dir(), RECORD, &event.id).unwrap();
    assert!(path.is_file(), "{} is missing", path.display());
    let stored: CommentEvent = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(stored, event);
}

/// C-3020: run files are 0600.
#[cfg(unix)]
#[test]
fn c3020_the_event_file_is_mode_0600() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture();
    let event = fx.store.create(&meta(1), &request(&fx)).unwrap();
    let path = paths::comment_file(&fx.repo.common_dir(), RECORD, &event.id).unwrap();
    let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

/// C-3034: creating the event file exclusively dedupes its action: a repeated
/// action id leaves one file and one event.
#[test]
fn c3034_a_repeated_action_id_writes_no_second_event() {
    let fx = fixture();
    let _first = fx.store.create(&meta(1), &request(&fx)).unwrap();
    let _repeat = fx.store.create(&meta(1), &request(&fx));
    assert_eq!(event_files(&fx.repo, RECORD).len(), 1);
    let threads = fx.store.threads(RECORD).unwrap();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].events.len(), 1);
}

// --- C-3034: conflict ---------------------------------------------------------------

/// C-3034: a `rev` that is not the record's current revision is a `conflict`
/// and writes nothing.
#[test]
fn c3034_a_stale_rev_is_a_conflict() {
    let fx = fixture();
    let mut stale = request(&fx);
    stale.rev = sha256_hex(b"an older version of the record");
    let error = fx.store.create(&meta(1), &stale).unwrap_err();
    assert_eq!(error.class, ErrorClass::Conflict);
    assert!(event_files(&fx.repo, RECORD).is_empty());
}

/// C-3034: another `proj_version` than the server's is a `conflict`.
#[test]
fn c3034_another_proj_version_is_a_conflict() {
    let fx = fixture();
    let mut other = request(&fx);
    other.proj_version = PROJ_VERSION + 1;
    let error = fx.store.create(&meta(1), &other).unwrap_err();
    assert_eq!(error.class, ErrorClass::Conflict);
    assert!(event_files(&fx.repo, RECORD).is_empty());
}

/// C-3034: when `exact` is not the text at `start..end` of the recomputed
/// projection, the create is a `conflict`.
#[test]
fn c3034_a_selection_that_disagrees_with_the_projection_is_a_conflict() {
    let fx = fixture();
    let mut shifted = request(&fx);
    shifted.start += 4;
    shifted.end += 4;
    let error = fx.store.create(&meta(1), &shifted).unwrap_err();
    assert_eq!(error.class, ErrorClass::Conflict);
    assert!(event_files(&fx.repo, RECORD).is_empty());
}

// --- C-3021, C-3039: body limit -----------------------------------------------------

/// C-3021: a body of 4,000 characters is accepted, counted in characters and
/// not bytes.
#[test]
fn c3021_a_body_of_4000_characters_is_accepted() {
    let fx = fixture();
    let mut long = request(&fx);
    long.body = "\u{e9}".repeat(4_000);
    let event = fx.store.create(&meta(1), &long).unwrap();
    assert_eq!(event.body.chars().count(), 4_000);
}

/// C-3021: a body of 4,001 characters is `invalid_input`.
#[test]
fn c3021_a_body_of_4001_characters_is_invalid_input() {
    let fx = fixture();
    let mut long = request(&fx);
    long.body = "x".repeat(4_001);
    let error = fx.store.create(&meta(1), &long).unwrap_err();
    assert_eq!(error.class, ErrorClass::InvalidInput);
    assert!(event_files(&fx.repo, RECORD).is_empty());
}

// --- replies, states, threads -------------------------------------------------------

/// C-3021: a reply is an event of the same thread without an anchor.
#[test]
fn c3021_a_reply_joins_the_thread_without_an_anchor() {
    let fx = fixture();
    let root = fx.store.create(&meta(1), &request(&fx)).unwrap();
    let reply = fx
        .store
        .reply(
            &CommentMeta {
                author: Author::Agent,
                credential: CommentCredential::Agent,
                ..meta(2)
            },
            &hex::console::proto::CommentReply {
                thread: root.thread.clone(),
                body: "Because it is quick.".to_owned(),
                to: None,
            },
        )
        .unwrap();
    assert_eq!(reply.kind, CommentKind::Reply);
    assert_eq!(reply.thread, root.thread);
    assert_eq!(reply.record, RECORD);
    assert!(reply.anchor.is_none());
    assert_eq!(reply.author, Author::Agent);
    assert_eq!(reply.credential, CommentCredential::Agent);
}

/// C-3021: a reply to an unknown thread is `not_found`.
#[test]
fn c3021_a_reply_to_an_unknown_thread_is_not_found() {
    let fx = fixture();
    let error = fx
        .store
        .reply(
            &meta(2),
            &hex::console::proto::CommentReply {
                thread: "t00000000000000000000000000".to_owned(),
                body: "hello".to_owned(),
                to: None,
            },
        )
        .unwrap_err();
    assert_eq!(error.class, ErrorClass::NotFound);
}

/// C-3034: a repeated reply action id adds no second event.
#[test]
fn c3034_a_repeated_reply_action_id_adds_no_second_event() {
    let fx = fixture();
    let root = fx.store.create(&meta(1), &request(&fx)).unwrap();
    let reply = hex::console::proto::CommentReply {
        thread: root.thread,
        body: "once".to_owned(),
        to: None,
    };
    let _first = fx.store.reply(&meta(2), &reply).unwrap();
    let _repeat = fx.store.reply(&meta(2), &reply);
    assert_eq!(event_files(&fx.repo, RECORD).len(), 2);
}

/// C-3021: resolve and reopen are events; the thread is their fold in id order.
#[test]
fn c3021_resolve_and_reopen_fold_into_the_thread_state() {
    let fx = fixture();
    let root = fx.store.create(&meta(1), &request(&fx)).unwrap();
    let resolved = fx
        .store
        .set_state(&meta(2), &root.thread, ThreadState::Resolved)
        .unwrap();
    assert_eq!(resolved.kind, CommentKind::Resolve);
    assert_eq!(
        fx.store.thread(&root.thread).unwrap().state,
        ThreadState::Resolved
    );
    let reopened = fx
        .store
        .set_state(&meta(3), &root.thread, ThreadState::Open)
        .unwrap();
    assert_eq!(reopened.kind, CommentKind::Reopen);
    let thread = fx.store.thread(&root.thread).unwrap();
    assert_eq!(thread.state, ThreadState::Open);
    let kinds: Vec<CommentKind> = thread.events.iter().map(|event| event.kind).collect();
    assert_eq!(
        kinds,
        [
            CommentKind::Comment,
            CommentKind::Resolve,
            CommentKind::Reopen
        ]
    );
}

/// C-3021: a state change on an unknown thread is `not_found`.
#[test]
fn c3021_a_state_change_on_an_unknown_thread_is_not_found() {
    let fx = fixture();
    let error = fx
        .store
        .set_state(
            &meta(1),
            "t00000000000000000000000000",
            ThreadState::Resolved,
        )
        .unwrap_err();
    assert_eq!(error.class, ErrorClass::NotFound);
}

/// C-3021: `thread` of an unknown id is `not_found`.
#[test]
fn c3021_an_unknown_thread_id_is_not_found() {
    let fx = fixture();
    let error = fx.store.thread("t00000000000000000000000000").unwrap_err();
    assert_eq!(error.class, ErrorClass::NotFound);
}

/// C-3021: the threads of a record hold their events in id order, and a
/// record without comments has none.
#[test]
fn c3021_threads_list_events_in_id_order() {
    let fx = fixture();
    assert!(fx.store.threads(RECORD).unwrap().is_empty());
    let first = fx.store.create(&meta(1), &request(&fx)).unwrap();
    let second = fx.store.create(&meta(3), &request(&fx)).unwrap();
    let _reply = fx
        .store
        .reply(
            &meta(4),
            &hex::console::proto::CommentReply {
                thread: first.thread.clone(),
                body: "reply".to_owned(),
                to: None,
            },
        )
        .unwrap();
    let threads = fx.store.threads(RECORD).unwrap();
    assert_eq!(threads.len(), 2);
    let by_id = |id: &str| threads.iter().find(|thread| thread.id == id).unwrap();
    let ids: Vec<&str> = by_id(&first.thread)
        .events
        .iter()
        .map(|event| event.id.as_str())
        .collect();
    assert_eq!(ids, [action_id(1), action_id(4)]);
    assert_eq!(by_id(&second.thread).events.len(), 1);
    assert_eq!(by_id(&second.thread).state, ThreadState::Open);
}

// --- C-3039: limits -----------------------------------------------------------------

/// C-3039: the 501st thread of a record is `rate_limited` with a retry hint.
#[test]
fn c3039_a_record_holds_at_most_500_threads() {
    let fx = fixture();
    for n in 1..=500 {
        seed_event(
            &fx.repo,
            RECORD,
            &action_id(n),
            &format!("t{n:026}"),
            CommentKind::Comment,
        );
    }
    let error = fx.store.create(&meta(900), &request(&fx)).unwrap_err();
    assert_eq!(error.class, ErrorClass::RateLimited);
    assert!(error.retry_after_seconds.is_some());
    assert_eq!(event_files(&fx.repo, RECORD).len(), 500);
}

/// C-3039: a clone holds at most 20,000 events; a reply over it is `rate_limited`.
#[test]
fn c3039_a_clone_holds_at_most_20000_events() {
    let fx = fixture();
    let root = fx.store.create(&meta(1), &request(&fx)).unwrap();
    seed_event(
        &fx.repo,
        "other.md",
        &action_id(100),
        "t100",
        CommentKind::Comment,
    );
    for n in 101..=19_998 {
        seed_event(
            &fx.repo,
            "other.md",
            &action_id(n),
            "t100",
            CommentKind::Reply,
        );
    }
    let reply = hex::console::proto::CommentReply {
        thread: root.thread.clone(),
        body: "one more".to_owned(),
        to: None,
    };
    // The fixture's root plus 19,899 seeded events is 19,900; 100 more make 20,000.
    for n in 0..100 {
        seed_event(
            &fx.repo,
            "other.md",
            &action_id(30_000 + n),
            "t100",
            CommentKind::Reply,
        );
    }
    let error = fx.store.reply(&meta(40_000), &reply).unwrap_err();
    assert_eq!(error.class, ErrorClass::RateLimited);
    assert!(error.retry_after_seconds.is_some());
}

// --- C-3058: retention --------------------------------------------------------------

fn days_from_now(days: i64) -> jiff::Timestamp {
    jiff::Timestamp::from_second(jiff::Timestamp::now().as_second() + days * 86_400).unwrap()
}

/// C-3058: the sweep deletes a thread resolved over 90 days ago with all its
/// events, and keeps open threads and younger resolved ones.
#[test]
fn c3058_threads_resolved_over_90_days_ago_are_deleted_with_their_events() {
    let fx = fixture();
    let old = fx.store.create(&meta(1), &request(&fx)).unwrap();
    fx.store
        .set_state(&meta(2), &old.thread, ThreadState::Resolved)
        .unwrap();
    let open = fx.store.create(&meta(3), &request(&fx)).unwrap();
    assert_eq!(fx.store.sweep(days_from_now(89)).unwrap(), 0);
    assert_eq!(event_files(&fx.repo, RECORD).len(), 3);
    assert_eq!(fx.store.sweep(days_from_now(91)).unwrap(), 1);
    assert_eq!(event_files(&fx.repo, RECORD).len(), 1);
    let threads = fx.store.threads(RECORD).unwrap();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, open.thread);
}

/// C-3039: the comments topic's snapshot is the record's threads, revised by
/// the newest event id.
#[test]
fn c3039_the_comments_snapshot_holds_the_threads_and_the_newest_event_id() {
    let fx = fixture();
    let root = fx.store.create(&meta(1), &request(&fx)).unwrap();
    let state = fx.store.snapshot(RECORD).unwrap();
    assert_eq!(state.rev.as_deref(), Some(root.id.as_str()));
    assert_eq!(state.state["threads"][0]["id"], root.thread.as_str());
}
