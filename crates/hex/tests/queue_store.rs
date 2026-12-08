//! The decision queue's store, fold and read verbs: how records are published
//! and read back, which state a set of files folds to, and what `queue list`,
//! `show`, `proceed` and `park` do with them. The contract is
//! `.agents/adrs/adr_0032_loop_autonomy.md`, section "Queue record and storage".

use common::loopfix::{GOAL, LoopFix, PLAN, Run, sample_answer, sample_event, sample_question};
use hex::queue::fold::{self, fold};
use hex::queue::ledger;
use hex::queue::store::{self, Stored};
use hex::queue::types::{
    Answer, Class, Credential, Event, EventKind, Folded, MAX_EVENTS, MAX_NON_TERMINAL,
    MAX_OPEN_PER_RAISER, MAX_RECORD_BYTES, Question, State,
};
use hex::rundir::{RunDir, Wrote};
use hex::ulid;
use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

const DAY: i64 = 86_400;
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const OTHER_GOAL: &str = ".agents/goals/other.md";

/// Fixed ids that sort in letter order and share no last six characters,
/// except `ID_A` and `ID_A2`.
const ID_A: &str = "d01ARZ3NDEKTSV4RRFFQ6AAAAAA";
const ID_A2: &str = "d01ARZ3NDEKTSV4RRFFQ7AAAAAA";
const ID_B: &str = "d01ARZ3NDEKTSV4RRFFQ6BBBBBB";
const ID_C: &str = "d01ARZ3NDEKTSV4RRFFQ6CCCCCC";
const ID_D: &str = "d01ARZ3NDEKTSV4RRFFQ6DDDDDD";
const ID_E: &str = "d01ARZ3NDEKTSV4RRFFQ6EEEEEE";
const ID_F: &str = "d01ARZ3NDEKTSV4RRFFQ6FFFFFF";
const ID_G: &str = "d01ARZ3NDEKTSV4RRFFQ6GGGGGG";
const ID_H: &str = "d01ARZ3NDEKTSV4RRFFQ6HHHHHH";

/// A `now` before every sample record's `expires_at`.
const NOW_EARLY: &str = "2026-12-02T00:00:00Z";
/// Eight days after the sample records were created.
const NOW_LATE: &str = "2026-12-09T00:00:00Z";

static NULL: Value = Value::Null;

// --- helpers -----------------------------------------------------------------------

/// A fixture whose goal session carries `queue: 1`.
fn queue_fix() -> LoopFix {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    fix
}

/// RFC 3339 UTC `offset` seconds from the real clock.
fn at(offset: i64) -> String {
    let now = jiff::Timestamp::now().as_second();
    jiff::Timestamp::from_second(now + offset)
        .unwrap_or_else(|error| panic!("the offset stays in range: {error}"))
        .to_string()
}

/// A sample record of `class` created now and due in six days.
fn question(id: &str, class: Class) -> Question {
    let mut record = sample_question(id);
    record.class = class;
    record.created = at(0);
    record.expires_at = at(6 * DAY);
    record
}

fn raised_by(id: &str, class: Class, raiser: &str) -> Question {
    let mut record = question(id, class);
    raiser.clone_into(&mut record.raised_by);
    record
}

fn proceeded(id: &str) -> Event {
    sample_event(
        id,
        EventKind::Proceeded,
        json!({"option": "a", "base_sha": SHA}),
    )
}

fn parked(id: &str) -> Event {
    sample_event(id, EventKind::Parked, json!({"base_sha": SHA}))
}

fn frozen(id: &str) -> Event {
    sample_event(id, EventKind::Frozen, json!({"steps": [], "commits": []}))
}

fn applied(id: &str) -> Event {
    sample_event(id, EventKind::Applied, json!({"outcome": "confirmed"}))
}

fn withdrawn(id: &str) -> Event {
    sample_event(id, EventKind::Withdrawn, json!({}))
}

fn proposal(id: &str) -> Event {
    sample_event(
        id,
        EventKind::Proposal,
        json!({
            "option": "b",
            "note": "looks cheaper",
            "credential": "link",
            "origin": {"surface": "console"},
        }),
    )
}

/// The event files of record `id` in ULID order.
fn events_of(fix: &LoopFix, id: &str) -> Vec<Event> {
    let dir = RunDir::open(&fix.common_dir(), false)
        .unwrap_or_else(|error| panic!("the run directory opens: {error}"));
    let path = ["queue", id, "events"];
    let present = dir
        .exists(&path)
        .unwrap_or_else(|error| panic!("the events directory is readable: {error}"));
    if !present {
        return Vec::new();
    }
    let names = dir
        .list(&path)
        .unwrap_or_else(|error| panic!("the events list: {error}"));
    names
        .iter()
        .map(|name| {
            let bytes = dir
                .read(&path, name, MAX_RECORD_BYTES)
                .unwrap_or_else(|error| panic!("{name} reads: {error}"));
            Event::decode(&bytes).unwrap_or_else(|error| panic!("{name} decodes: {error}"))
        })
        .collect()
}

fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&NULL)
}

fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    field(value, key)
        .as_array()
        .map_or_else(<&[Value]>::default, Vec::as_slice)
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    field(value, key).as_str().unwrap_or("")
}

fn body(run: &Run) -> &Value {
    run.json.as_ref().unwrap_or(&NULL)
}

/// Everything a run printed, for message checks that hold under either flag.
fn said(run: &Run) -> String {
    format!("{}\n{}", run.stdout, run.stderr)
}

/// The ids of `records` in a `queue list --json` answer, in printed order.
fn listed(run: &Run) -> Vec<String> {
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    items(body(run), "records")
        .iter()
        .map(|record| text(record, "id").to_owned())
        .collect()
}

fn list(fix: &LoopFix, args: &[&str]) -> Run {
    let full: Vec<&str> = ["queue", "list"]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    fix.run_json(&full)
}

fn stored(question: Question, answer: Option<Answer>, events: Vec<Event>) -> Stored {
    Stored {
        question,
        answer,
        events,
    }
}

fn folded(stored: &Stored, now: &str) -> Folded {
    fold(stored, now).unwrap_or_else(|error| panic!("the record folds: {error}"))
}

fn publish_ok(fix: &LoopFix, id: &str, file: &str, bytes: &[u8]) -> Wrote {
    store::publish(&fix.common_dir(), id, file, bytes)
        .unwrap_or_else(|error| panic!("{file} of {id} is published: {error}"))
}

fn publish_refused(fix: &LoopFix, id: &str, file: &str, bytes: &[u8]) -> bool {
    store::publish(&fix.common_dir(), id, file, bytes).is_err()
}

fn encoded(record: &Question) -> Vec<u8> {
    record
        .encode()
        .unwrap_or_else(|error| panic!("the sample record is valid: {error}"))
}

// --- store -------------------------------------------------------------------------

#[test]
fn publish_writes_the_question_where_the_queue_keeps_it() {
    let fix = queue_fix();
    let bytes = encoded(&question(ID_A, Class::TwoWay));
    let wrote = publish_ok(&fix, ID_A, "question.json", &bytes);
    let expected = fix
        .common_dir()
        .join("hex")
        .join("queue")
        .join(ID_A)
        .join("question.json");
    assert_eq!(wrote.path, expected);
    assert_eq!(std::fs::read(&expected).expect("the file reads"), bytes);
}

#[test]
fn publish_puts_an_event_under_the_events_directory() {
    let fix = queue_fix();
    publish_ok(
        &fix,
        ID_A,
        "question.json",
        &encoded(&question(ID_A, Class::TwoWay)),
    );
    let name = format!("{}.json", ulid::next());
    let bytes = proceeded(ID_A).encode().expect("the event is valid");
    let wrote = publish_ok(&fix, ID_A, &format!("events/{name}"), &bytes);
    assert!(wrote.path.ends_with(format!("queue/{ID_A}/events/{name}")));
    assert_eq!(std::fs::read(&wrote.path).expect("the file reads"), bytes);
}

#[test]
fn a_published_file_is_never_overwritten() {
    let fix = queue_fix();
    let first = encoded(&question(ID_A, Class::TwoWay));
    let wrote = publish_ok(&fix, ID_A, "question.json", &first);
    let mut other = question(ID_A, Class::OneWay);
    "a different question".clone_into(&mut other.question);
    assert!(
        publish_refused(&fix, ID_A, "question.json", &encoded(&other)),
        "a second question.json is refused"
    );
    assert_eq!(std::fs::read(&wrote.path).expect("the file reads"), first);
}

#[test]
fn publish_refuses_a_name_that_leaves_the_record_directory() {
    let fix = queue_fix();
    let bytes = encoded(&question(ID_A, Class::TwoWay));
    publish_ok(&fix, ID_A, "question.json", &bytes);
    for file in ["../other.json", "events/../../escape.json", "/abs.json", ""] {
        assert!(publish_refused(&fix, ID_A, file, &bytes), "{file:?}");
    }
    for id in ["../x", "", "dX", "d/x"] {
        assert!(publish_refused(&fix, id, "question.json", &bytes), "{id:?}");
    }
    let queue = fix.common_dir().join("hex").join("queue");
    let mut names: Vec<_> = std::fs::read_dir(&queue)
        .expect("the queue directory reads")
        .map(|entry| entry.expect("an entry reads").file_name())
        .collect();
    names.sort();
    assert_eq!(names, [std::ffi::OsString::from(ID_A)]);
}

#[test]
fn read_all_returns_records_sorted_with_their_answer_and_events_in_order() {
    let fix = queue_fix();
    for id in [ID_C, ID_A, ID_B] {
        fix.write_question(&question(id, Class::TwoWay));
    }
    fix.append_event(&proceeded(ID_A));
    fix.append_event(&proposal(ID_A));
    fix.write_answer(&sample_answer(ID_B, "b"));

    let all = store::read_all(&fix.common_dir()).expect("the queue reads");
    let ids: Vec<&str> = all.iter().map(|s| s.question.id.as_str()).collect();
    assert_eq!(ids, [ID_A, ID_B, ID_C]);
    let by_id = |id: &str| all.iter().find(|s| s.question.id == id).expect("listed");
    assert_eq!(by_id(ID_A).events, [proceeded(ID_A), proposal(ID_A)]);
    assert_eq!(by_id(ID_A).answer, None);
    assert_eq!(by_id(ID_B).answer, Some(sample_answer(ID_B, "b")));
    assert_eq!(by_id(ID_C).events.len(), 0);
    assert_eq!(by_id(ID_C).question, question_as_written(&fix, ID_C));
}

/// The question of `id` as the fixture read it back from its file.
fn question_as_written(fix: &LoopFix, id: &str) -> Question {
    let dir = RunDir::open(&fix.common_dir(), false)
        .unwrap_or_else(|error| panic!("the run directory opens: {error}"));
    let bytes = dir
        .read(&["queue", id], "question.json", MAX_RECORD_BYTES)
        .unwrap_or_else(|error| panic!("the question reads: {error}"));
    Question::decode(&bytes).unwrap_or_else(|error| panic!("the question decodes: {error}"))
}

#[test]
fn the_256th_non_terminal_record_fits_and_the_257th_is_refused() {
    let fix = queue_fix();
    for index in 0..MAX_NON_TERMINAL - 1 {
        let raiser = format!("track:t{index}");
        fix.write_question(&raised_by(&ulid::record_id(), Class::TwoWay, &raiser));
    }
    // A withdrawn record is terminal and takes no slot.
    let gone = ulid::record_id();
    fix.write_question(&raised_by(&gone, Class::TwoWay, "track:gone"));
    fix.append_event(&withdrawn(&gone));

    let last = raised_by(&ulid::record_id(), Class::TwoWay, "track:last");
    publish_ok(&fix, &last.id, "question.json", &encoded(&last));
    let extra = raised_by(&ulid::record_id(), Class::TwoWay, "track:extra");
    assert!(publish_refused(
        &fix,
        &extra.id,
        "question.json",
        &encoded(&extra)
    ));
}

#[test]
fn a_raiser_holds_at_most_32_open_records() {
    let fix = queue_fix();
    for _ in 0..MAX_OPEN_PER_RAISER {
        fix.write_question(&raised_by(&ulid::record_id(), Class::OneWay, "track:busy"));
    }
    let more = raised_by(&ulid::record_id(), Class::OneWay, "track:busy");
    assert!(publish_refused(
        &fix,
        &more.id,
        "question.json",
        &encoded(&more)
    ));
    let other = raised_by(&ulid::record_id(), Class::OneWay, "track:idle");
    publish_ok(&fix, &other.id, "question.json", &encoded(&other));
}

#[cfg(unix)]
mod modes {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn mode(path: &std::path::Path) -> u32 {
        std::fs::metadata(path)
            .unwrap_or_else(|error| panic!("the path exists: {error}"))
            .permissions()
            .mode()
            & 0o777
    }

    #[test]
    fn published_files_are_private_to_the_owner() {
        let fix = queue_fix();
        let wrote = publish_ok(
            &fix,
            ID_A,
            "question.json",
            &encoded(&question(ID_A, Class::TwoWay)),
        );
        assert_eq!(mode(&wrote.path), 0o600);
        let record_dir = wrote.path.parent().expect("the file has a directory");
        assert_eq!(mode(record_dir), 0o700);
    }
}

// --- fold --------------------------------------------------------------------------

#[test]
fn every_state_row_matches_its_files_and_the_first_row_wins() {
    let two = |events: Vec<Event>| stored(question(ID_A, Class::TwoWay), None, events);
    let one = |events: Vec<Event>| stored(question(ID_A, Class::OneWay), None, events);
    let answered = |class, events: Vec<Event>| {
        stored(
            question(ID_A, class),
            Some(sample_answer(ID_A, "b")),
            events,
        )
    };
    let rows = [
        ("one_way without events", one(vec![]), State::Parked),
        (
            "two_way proceeded",
            two(vec![proceeded(ID_A)]),
            State::Assumed,
        ),
        (
            "two_way proceeded then parked",
            two(vec![proceeded(ID_A), parked(ID_A)]),
            State::Parked,
        ),
        (
            "two_way parked then proceeded",
            two(vec![parked(ID_A), proceeded(ID_A)]),
            State::Assumed,
        ),
        (
            "one_way proceeded: the class row comes first",
            one(vec![proceeded(ID_A)]),
            State::Parked,
        ),
        (
            "two_way answered",
            answered(Class::TwoWay, vec![proceeded(ID_A)]),
            State::Answered,
        ),
        (
            "one_way answered by typed words",
            answered(Class::OneWay, vec![]),
            State::Answered,
        ),
        (
            "frozen beats answered",
            answered(Class::TwoWay, vec![proceeded(ID_A), frozen(ID_A)]),
            State::Frozen,
        ),
        (
            "applied beats frozen",
            answered(
                Class::TwoWay,
                vec![proceeded(ID_A), frozen(ID_A), applied(ID_A)],
            ),
            State::Applied,
        ),
        (
            "withdrawn beats applied",
            answered(
                Class::TwoWay,
                vec![proceeded(ID_A), applied(ID_A), withdrawn(ID_A)],
            ),
            State::Withdrawn,
        ),
        (
            "withdrawn one_way",
            one(vec![withdrawn(ID_A)]),
            State::Withdrawn,
        ),
        (
            "a proposal changes nothing",
            two(vec![proceeded(ID_A), proposal(ID_A)]),
            State::Assumed,
        ),
    ];
    for (name, record, want) in rows {
        assert_eq!(folded(&record, NOW_EARLY).state, want, "{name}");
    }
}

#[test]
fn a_one_way_answer_without_typed_words_is_ignored_with_a_note() {
    let mut paired = sample_answer(ID_A, "b");
    paired.credential = Credential::Paired;
    let mut unquoted = sample_answer(ID_A, "b");
    unquoted.quote = None;
    for (name, answer) in [("paired", paired), ("typed without a quote", unquoted)] {
        let record = stored(question(ID_A, Class::OneWay), Some(answer), vec![]);
        let view = folded(&record, NOW_EARLY);
        assert_eq!(view.state, State::Parked, "{name}");
        assert_eq!(view.answer, None, "{name}");
        assert!(
            view.notes
                .iter()
                .any(|note| note.contains("rejected_answer")),
            "{name}: {:?}",
            view.notes
        );
    }
}

#[test]
fn a_hand_written_one_way_answer_without_a_witness_is_ignored_with_a_note() {
    let mut unwitnessed = sample_answer(ID_A, "b");
    unwitnessed.witnessed = None;
    let mut refuted = sample_answer(ID_A, "b");
    refuted.witnessed = Some(false);
    for (name, answer) in [("none", unwitnessed), ("false", refuted)] {
        let record = stored(question(ID_A, Class::OneWay), Some(answer), vec![]);
        let view = folded(&record, NOW_EARLY);
        assert_eq!(view.state, State::Parked, "witnessed {name}");
        assert_eq!(view.answer, None, "witnessed {name}");
        assert!(
            view.notes.iter().any(|note| note.contains("not_witnessed")),
            "witnessed {name}: {:?}",
            view.notes
        );
    }
    let mut witnessed = sample_answer(ID_A, "b");
    witnessed.witnessed = Some(true);
    let record = stored(question(ID_A, Class::OneWay), Some(witnessed), vec![]);
    assert_eq!(folded(&record, NOW_EARLY).state, State::Answered);
}

fn reclassified(id: &str, to: &str) -> Event {
    sample_event(id, EventKind::Reclassified, json!({"to": to}))
}

#[test]
fn a_reclassified_event_raises_a_two_way_record_and_never_lowers_a_one_way_one() {
    let raised = stored(
        question(ID_A, Class::TwoWay),
        None,
        vec![proceeded(ID_A), reclassified(ID_A, "one_way")],
    );
    let view = folded(&raised, NOW_EARLY);
    assert_eq!(view.question.class, Class::OneWay);
    assert_eq!(view.state, State::Parked, "a one_way record parks");

    let lowered = stored(
        question(ID_A, Class::OneWay),
        None,
        vec![reclassified(ID_A, "two_way")],
    );
    let view = folded(&lowered, NOW_EARLY);
    assert_eq!(view.question.class, Class::OneWay);
    assert_eq!(view.state, State::Parked);
}

#[test]
fn supersede_cycles_and_self_supersede_fold_without_looping() {
    let with = |id: &str, old: &str, step: &str| {
        let mut record = question(id, Class::TwoWay);
        record.supersedes = Some(old.to_owned());
        record.blocks.steps = vec![step.to_owned()];
        stored(record, None, vec![proceeded(id)])
    };
    let views = fold::fold_all(
        &[with(ID_A, ID_B, "p/a"), with(ID_B, ID_A, "p/b")],
        NOW_EARLY,
    )
    .expect("the cycle folds");
    for view in &views {
        assert_eq!(view.state, State::Superseded, "{}", view.question.id);
        let mut steps = view.question.blocks.steps.clone();
        steps.sort();
        assert_eq!(steps, ["p/a", "p/b"], "each side inherits the other once");
    }

    let own = fold::fold_all(&[with(ID_C, ID_C, "p/c")], NOW_EARLY).expect("the loop folds");
    assert_eq!(
        own[0].state,
        State::Assumed,
        "a record never replaces itself"
    );
    assert_eq!(own[0].question.blocks.steps, ["p/c"]);
}

#[test]
fn a_paired_answer_counts_on_a_two_way_record() {
    let mut paired = sample_answer(ID_A, "b");
    paired.credential = Credential::Paired;
    paired.quote = None;
    let record = stored(
        question(ID_A, Class::TwoWay),
        Some(paired.clone()),
        vec![proceeded(ID_A)],
    );
    let view = folded(&record, NOW_EARLY);
    assert_eq!(view.state, State::Answered);
    assert_eq!(view.answer, Some(paired));
    assert_eq!(view.notes.len(), 0);
}

#[test]
fn overdue_is_a_flag_that_leaves_the_state_alone() {
    // sample records were created on 2026-12-01 and expire on 2026-12-08.
    let mut parked_record = sample_question(ID_A);
    parked_record.class = Class::OneWay;
    let record = stored(parked_record.clone(), None, vec![]);
    let early = folded(&record, NOW_EARLY);
    assert_eq!((early.state, early.overdue), (State::Parked, false));
    let late = folded(&record, NOW_LATE);
    assert_eq!((late.state, late.overdue), (State::Parked, true));

    let answered = stored(
        sample_question(ID_B),
        Some(sample_answer(ID_B, "a")),
        vec![proceeded(ID_B)],
    );
    let late = folded(&answered, NOW_LATE);
    assert_eq!((late.state, late.overdue), (State::Answered, true));

    for event in [withdrawn(ID_A), applied(ID_A)] {
        let ended = stored(parked_record.clone(), None, vec![event]);
        let late = folded(&ended, NOW_LATE);
        assert!(late.state.is_terminal());
        assert!(!late.overdue, "a terminal record is never overdue");
    }
}

#[test]
fn the_folded_view_carries_the_answer_the_proposals_and_every_event_in_order() {
    let events = vec![proceeded(ID_A), proposal(ID_A), frozen(ID_A)];
    let record = stored(
        question(ID_A, Class::TwoWay),
        Some(sample_answer(ID_A, "b")),
        events.clone(),
    );
    let view = folded(&record, NOW_EARLY);
    assert_eq!(view.question, record.question);
    assert_eq!(view.answer, record.answer);
    assert_eq!(view.events, events);
    assert_eq!(view.proposals, [proposal(ID_A)]);
    assert_eq!(view.ledger.len(), 0);
}

#[test]
fn the_folded_view_serialises_as_the_decision_object() {
    let mut record = question(ID_A, Class::TwoWay);
    record.source = Some("docs/choices.md#x-layout".to_owned());
    record.source_rev = Some("a".repeat(40));
    if let Some(option) = record.options.first_mut() {
        option.value = Some("left".to_owned());
    }
    let view = folded(&stored(record, None, vec![proceeded(ID_A)]), NOW_EARLY);
    let object = serde_json::to_value(&view).expect("the view serialises");
    assert_eq!(field(&object, "schema_version"), 1);
    assert_eq!(field(&object, "id"), ID_A);
    assert_eq!(field(&object, "state"), "assumed");
    assert_eq!(field(&object, "overdue"), false);
    assert_eq!(field(&object, "source"), "docs/choices.md#x-layout");
    assert_eq!(field(&object, "source_rev"), &Value::from("a".repeat(40)));
    let first = items(&object, "options").first().expect("an option");
    assert_eq!(field(first, "value"), "left");
    assert_eq!(items(&object, "events").len(), 1);
    assert_eq!(items(&object, "proposals").len(), 0);
    assert_eq!(items(&object, "ledger").len(), 0);
    for absent in ["answer", "notes"] {
        assert!(object.get(absent).is_none(), "{absent} is left out");
    }

    let plain = folded(
        &stored(question(ID_B, Class::OneWay), None, vec![]),
        NOW_EARLY,
    );
    let object = serde_json::to_value(&plain).expect("the view serialises");
    for absent in ["source", "source_rev", "answer", "notes"] {
        assert!(object.get(absent).is_none(), "{absent} is left out");
    }
    let first = items(&object, "options").first().expect("an option");
    assert!(first.get("value").is_none());
}

#[test]
fn folding_256_records_is_timed_and_each_lands_in_its_state() {
    let records: Vec<Stored> = (0..MAX_NON_TERMINAL)
        .map(|index| {
            let id = ulid::record_id();
            let events = vec![proceeded(&id), proposal(&id)];
            let answer = (index % 4 == 0).then(|| sample_answer(&id, "b"));
            stored(question(&id, Class::TwoWay), answer, events)
        })
        .collect();
    let start = std::time::Instant::now();
    let views = fold::fold_all(&records, NOW_EARLY).expect("the records fold");
    let elapsed = start.elapsed();
    println!("fold of {} records took {elapsed:?}", records.len());
    assert_eq!(views.len(), MAX_NON_TERMINAL);
    for (index, view) in views.iter().enumerate() {
        let want = if index % 4 == 0 {
            State::Answered
        } else {
            State::Assumed
        };
        assert_eq!(view.state, want, "record {index}");
    }
}

// --- list --------------------------------------------------------------------------

/// Eight records in every state the queue lists: A and H parked, B and G
/// assumed, C answered, D frozen, E withdrawn, F superseded by G. H belongs
/// to another goal.
fn mixed() -> LoopFix {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::OneWay));

    fix.write_question(&raised_by(ID_B, Class::TwoWay, "track:t1"));
    fix.append_event(&proceeded(ID_B));

    fix.write_question(&question(ID_C, Class::TwoWay));
    fix.append_event(&proceeded(ID_C));
    fix.write_answer(&sample_answer(ID_C, "b"));

    fix.write_question(&question(ID_D, Class::TwoWay));
    fix.append_event(&frozen(ID_D));

    fix.write_question(&question(ID_E, Class::TwoWay));
    fix.append_event(&withdrawn(ID_E));

    fix.write_question(&question(ID_F, Class::TwoWay));
    fix.append_event(&proceeded(ID_F));
    let mut successor = question(ID_G, Class::TwoWay);
    successor.supersedes = Some(ID_F.to_owned());
    fix.write_question(&successor);
    fix.append_event(&proceeded(ID_G));

    let mut elsewhere = question(ID_H, Class::OneWay);
    OTHER_GOAL.clone_into(&mut elsewhere.goal);
    fix.write_question(&elsewhere);
    fix
}

#[test]
fn list_prints_every_record_with_its_folded_state() {
    let fix = mixed();
    let run = list(&fix, &[]);
    assert_eq!(
        listed(&run),
        [ID_A, ID_B, ID_C, ID_D, ID_E, ID_F, ID_G, ID_H]
    );
    assert_eq!(field(body(&run), "ok"), true);
    assert_eq!(field(body(&run), "command"), "queue list");
    let states: Vec<&str> = items(body(&run), "records")
        .iter()
        .map(|record| text(record, "state"))
        .collect();
    assert_eq!(
        states,
        [
            "parked",
            "assumed",
            "answered",
            "frozen",
            "withdrawn",
            "superseded",
            "assumed",
            "parked",
        ]
    );
    let counts = field(body(&run), "counts");
    for (state, want) in [
        ("parked", 2),
        ("assumed", 2),
        ("answered", 1),
        ("frozen", 1),
        ("withdrawn", 1),
        ("superseded", 1),
    ] {
        assert_eq!(field(counts, state), want, "{state}");
    }
}

#[test]
fn a_listed_record_carries_class_overdue_raiser_and_a_short_question() {
    let fix = queue_fix();
    let mut long = raised_by(ID_B, Class::TwoWay, "track:t1");
    long.question = "why ".repeat(100);
    fix.write_question(&long);
    fix.append_event(&proceeded(ID_B));
    let run = list(&fix, &[]);
    let record = items(body(&run), "records").first().expect("one record");
    assert_eq!(text(record, "id"), ID_B);
    assert_eq!(text(record, "class"), "two_way");
    assert_eq!(text(record, "raised_by"), "track:t1");
    assert_eq!(field(record, "overdue"), false);
    let question = text(record, "question");
    assert!(question.starts_with("why"));
    assert!(question.chars().count() <= 120, "{question:?}");
}

#[test]
fn list_filters_by_state_by_due_and_by_goal() {
    let fix = mixed();
    let ids = |args: &[&str]| listed(&list(&fix, args));
    assert_eq!(ids(&["--state", "parked"]), [ID_A, ID_H]);
    assert_eq!(ids(&["--state", "assumed"]), [ID_B, ID_G]);
    assert_eq!(ids(&["--state", "superseded"]), [ID_F]);
    assert_eq!(ids(&["--due"]), [ID_C, ID_D]);
    assert_eq!(ids(&["--goal", OTHER_GOAL]), [ID_H]);
    assert_eq!(
        ids(&["--goal", GOAL]),
        [ID_A, ID_B, ID_C, ID_D, ID_E, ID_F, ID_G]
    );
    assert_eq!(ids(&["--state", "parked", "--goal", GOAL]), [ID_A]);
    assert_eq!(ids(&["--due", "--goal", OTHER_GOAL]), Vec::<String>::new());
}

#[test]
fn list_due_marks_a_frozen_record_as_a_reversal_in_progress() {
    let fix = mixed();
    let run = fix.run(&["queue", "list", "--due"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    let line_of = |id: &str| {
        run.stdout
            .lines()
            .find(|line| line.starts_with(id))
            .unwrap_or_else(|| panic!("{id} is listed: {}", run.stdout))
    };
    assert!(
        line_of(ID_D).contains("(reversal in progress)"),
        "{}",
        run.stdout
    );
    assert!(!line_of(ID_C).contains("reversal"), "{}", run.stdout);
    let json = list(&fix, &["--due"]);
    let frozen = items(body(&json), "records")
        .iter()
        .find(|row| text(row, "id") == ID_D)
        .expect("the frozen record is listed");
    assert_eq!(
        text(frozen, "state"),
        "frozen",
        "the JSON state is unchanged"
    );
}

#[test]
fn an_unanswered_record_eight_days_old_is_overdue_and_still_parked() {
    let fix = queue_fix();
    let mut old = question(ID_A, Class::OneWay);
    old.created = at(-8 * DAY);
    old.expires_at = at(-DAY);
    fix.write_question(&old);
    fix.write_question(&question(ID_B, Class::OneWay));

    let run = list(&fix, &[]);
    let rows = items(body(&run), "records");
    let overdue: Vec<(&str, &str, bool)> = rows
        .iter()
        .map(|row| {
            (
                text(row, "id"),
                text(row, "state"),
                field(row, "overdue").as_bool().unwrap_or(false),
            )
        })
        .collect();
    assert_eq!(overdue, [(ID_A, "parked", true), (ID_B, "parked", false)]);
    let shown = fix.run_json(&["queue", "show", ID_A]);
    assert_eq!(field(field(body(&shown), "record"), "overdue"), true);
}

#[test]
fn list_in_text_mode_names_each_record_and_its_state() {
    let fix = mixed();
    let run = fix.run(&["queue", "list", "--state", "frozen"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert!(run.stdout.contains(ID_D), "{}", run.stdout);
    assert!(run.stdout.contains("frozen"), "{}", run.stdout);
    assert!(!run.stdout.contains(ID_A), "{}", run.stdout);
}

#[test]
fn a_loop_session_without_a_queue_directory_refuses_to_list_or_show() {
    let fix = queue_fix();
    for argv in [vec!["queue", "list"], vec!["queue", "show", ID_A]] {
        let run = fix.run_json(&argv);
        assert_eq!(run.code, Some(1), "{argv:?}: {}", said(&run));
        assert_ne!(run.stdout, "", "{argv:?} never exits 1 with empty stdout");
        assert_eq!(field(body(&run), "ok"), false, "{argv:?}");
        assert!(said(&run).contains("queue"), "{argv:?}: {}", said(&run));
    }
}

#[test]
fn a_session_without_a_queue_flag_and_no_queue_directory_lists_nothing() {
    let fix = LoopFix::new();
    fix.session(&[]);
    let run = list(&fix, &[]);
    assert_eq!(listed(&run), Vec::<String>::new());
    assert_eq!(field(body(&run), "ok"), true);
    let shown = fix.run_json(&["queue", "show", ID_A]);
    assert_eq!(shown.code, Some(1), "{}", said(&shown));
    assert!(
        said(&shown).contains("no decision matches"),
        "{}",
        said(&shown)
    );
}

// --- supersede ---------------------------------------------------------------------

#[test]
fn a_superseded_record_is_terminal_even_when_it_was_withdrawn_first() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::TwoWay));
    fix.append_event(&withdrawn(ID_A));
    let mut successor = question(ID_B, Class::TwoWay);
    successor.supersedes = Some(ID_A.to_owned());
    fix.write_question(&successor);
    fix.append_event(&proceeded(ID_B));

    let shown = fix.run_json(&["queue", "show", ID_A]);
    assert_eq!(text(field(body(&shown), "record"), "state"), "superseded");
    let shown = fix.run_json(&["queue", "show", ID_B]);
    assert_eq!(text(field(body(&shown), "record"), "state"), "assumed");
}

#[test]
fn a_superseding_record_inherits_what_the_old_one_blocked() {
    let fix = queue_fix();
    let mut old = question(ID_A, Class::TwoWay);
    old.blocks.steps = vec!["p/s1".to_owned()];
    old.blocks.paths = vec!["src/**".to_owned()];
    fix.write_question(&old);
    fix.append_event(&proceeded(ID_A));

    let mut bare = question(ID_B, Class::TwoWay);
    bare.supersedes = Some(ID_A.to_owned());
    fix.write_question(&bare);
    fix.append_event(&proceeded(ID_B));

    let mut adds = question(ID_C, Class::TwoWay);
    adds.supersedes = Some(ID_A.to_owned());
    adds.blocks.steps = vec!["p/s2".to_owned(), "p/s1".to_owned()];
    fix.write_question(&adds);
    fix.append_event(&proceeded(ID_C));

    let blocks = |id: &str| {
        let shown = fix.run_json(&["queue", "show", id]);
        let record = field(body(&shown), "record");
        let strings = |key: &str| -> Vec<String> {
            items(field(record, "blocks"), key)
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        };
        (strings("steps"), strings("paths"))
    };
    assert_eq!(
        blocks(ID_B),
        (vec!["p/s1".to_owned()], vec!["src/**".to_owned()])
    );
    let (steps, paths) = blocks(ID_C);
    let mut steps_sorted = steps.clone();
    steps_sorted.sort();
    assert_eq!(steps_sorted, ["p/s1", "p/s2"], "the union, each step once");
    assert_eq!(paths, ["src/**"]);
}

// --- show --------------------------------------------------------------------------

#[test]
fn show_prints_the_folded_view_with_answer_proposals_events_and_ledger() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::TwoWay));
    fix.append_event(&proceeded(ID_A));
    fix.append_event(&proposal(ID_A));
    fix.write_answer(&sample_answer(ID_A, "b"));

    let run = fix.run_json(&["queue", "show", ID_A]);
    assert_eq!(run.code, Some(0), "{}", said(&run));
    assert_eq!(field(body(&run), "ok"), true);
    assert_eq!(field(body(&run), "command"), "queue show");
    let record = field(body(&run), "record");
    assert_eq!(field(record, "schema_version"), 1);
    assert_eq!(text(record, "id"), ID_A);
    assert_eq!(text(record, "state"), "answered");
    assert_eq!(field(record, "overdue"), false);
    assert_eq!(text(record, "class"), "two_way");
    assert_eq!(text(record, "question"), "Which way?");
    assert_eq!(text(field(record, "answer"), "option"), "b");
    let kinds: Vec<&str> = items(record, "events")
        .iter()
        .map(|event| text(event, "kind"))
        .collect();
    assert_eq!(kinds, ["proceeded", "proposal"]);
    let proposals = items(record, "proposals");
    assert_eq!(proposals.len(), 1);
    assert_eq!(text(proposals.first().unwrap_or(&NULL), "kind"), "proposal");
    assert!(
        field(record, "ledger")
            .as_array()
            .is_some_and(Vec::is_empty)
    );
}

#[test]
fn show_fills_the_ledger_with_the_commits_resting_on_the_record() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::TwoWay));
    let base = fix.git(&["rev-parse", "HEAD"]);
    fix.append_event(&sample_event(
        ID_A,
        EventKind::Proceeded,
        json!({"option": "a", "base_sha": base}),
    ));
    fix.git(&["checkout", "-q", "-b", "hex/x", "main"]);
    std::fs::write(fix.root().join("work.txt"), "work\n").expect("the file is written");
    fix.git(&["add", "-A"]);
    fix.git(&[
        "commit",
        "-q",
        "-m",
        "work",
        "--trailer",
        &format!("Hex-Assumes: {ID_A}"),
    ]);
    let sha = fix.git(&["rev-parse", "HEAD"]);
    fix.git(&["checkout", "-q", "main"]);

    let run = fix.run_json(&["queue", "show", ID_A]);
    assert_eq!(run.code, Some(0), "{}", said(&run));
    let rows = items(field(body(&run), "record"), "ledger");
    assert_eq!(rows.len(), 1, "{}", run.stdout);
    let row = rows.first().unwrap_or(&NULL);
    assert_eq!(text(row, "sha"), sha);
    assert_eq!(text(row, "via"), "trailer");
    assert_eq!(text(row, "branch"), "hex/x");
    let text_run = fix.run(&["queue", "show", ID_A]);
    assert!(text_run.stdout.contains("ledger: 1"), "{}", text_run.stdout);
}

#[test]
fn a_rename_out_of_a_blocked_path_still_rests_on_the_record() {
    let fix = queue_fix();
    std::fs::create_dir_all(fix.root().join("old")).expect("the directory is made");
    std::fs::write(fix.root().join("old/a.txt"), "one\ntwo\nthree\nfour\n")
        .expect("the file is written");
    fix.git(&["add", "-A"]);
    fix.git(&["commit", "-q", "-m", "add old"]);
    let mut record = question(ID_A, Class::TwoWay);
    record.blocks.paths = vec!["old/**".to_owned()];
    fix.write_question(&record);
    let base = fix.git(&["rev-parse", "HEAD"]);
    fix.append_event(&sample_event(
        ID_A,
        EventKind::Proceeded,
        json!({"option": "a", "base_sha": base}),
    ));
    fix.git(&["checkout", "-q", "-b", "hex/x", "main"]);
    std::fs::create_dir_all(fix.root().join("new")).expect("the directory is made");
    fix.git(&["mv", "old/a.txt", "new/a.txt"]);
    fix.git(&["commit", "-q", "-m", "move"]);
    let sha = fix.git(&["rev-parse", "HEAD"]);
    fix.git(&["checkout", "-q", "main"]);

    let run = fix.run_json(&["queue", "show", ID_A]);
    let rows = items(field(body(&run), "record"), "ledger");
    assert_eq!(rows.len(), 1, "{}", run.stdout);
    assert_eq!(text(rows.first().unwrap_or(&NULL), "sha"), sha);
    assert_eq!(text(rows.first().unwrap_or(&NULL), "via"), "path");
}

#[test]
fn show_passes_source_source_rev_and_option_values_through() {
    let fix = queue_fix();
    let mut record = question(ID_A, Class::TwoWay);
    record.source = Some("docs/choices.md#x-layout".to_owned());
    record.source_rev = Some("b".repeat(40));
    for (option, value) in record.options.iter_mut().zip(["left", "right"]) {
        option.value = Some(value.to_owned());
    }
    fix.write_question(&record);
    fix.append_event(&proceeded(ID_A));

    let run = fix.run_json(&["queue", "show", ID_A]);
    let shown = field(body(&run), "record");
    assert_eq!(text(shown, "source"), "docs/choices.md#x-layout");
    assert_eq!(text(shown, "source_rev"), "b".repeat(40));
    let values: Vec<&str> = items(shown, "options")
        .iter()
        .map(|option| text(option, "value"))
        .collect();
    assert_eq!(values, ["left", "right"]);
}

#[test]
fn show_leaves_out_what_the_record_never_had() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::OneWay));
    let run = fix.run_json(&["queue", "show", ID_A]);
    let shown = field(body(&run), "record");
    for absent in ["source", "source_rev", "answer", "notes"] {
        assert!(shown.get(absent).is_none(), "{absent} is left out");
    }
    for option in items(shown, "options") {
        assert!(option.get("value").is_none());
    }
    assert_eq!(text(shown, "state"), "parked");
}

#[test]
fn show_in_text_mode_prints_computed_fields_before_labelled_agent_text() {
    let fix = queue_fix();
    let mut record = question(ID_A, Class::OneWay);
    record.question = "Pick \u{1b}[31mone\u{1b}[0m side".to_owned();
    fix.write_question(&record);

    let run = fix.run(&["queue", "show", ID_A]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert!(
        !run.stdout.contains('\u{1b}'),
        "control characters are stripped"
    );
    let class = run.stdout.find("one_way").expect("the class is printed");
    let prose = run.stdout.find("Pick").expect("the question is printed");
    assert!(class < prose, "computed fields come first:\n{}", run.stdout);
    assert!(run.stdout.contains("agent-written"), "{}", run.stdout);
}

#[test]
fn an_id_is_accepted_whole_or_as_its_unique_last_six_characters() {
    let fix = queue_fix();
    fix.write_question(&question(ID_B, Class::OneWay));
    fix.write_question(&question(ID_C, Class::OneWay));
    for given in [ID_B, "BBBBBB"] {
        let run = fix.run_json(&["queue", "show", given]);
        assert_eq!(run.code, Some(0), "{given}: {}", said(&run));
        assert_eq!(text(field(body(&run), "record"), "id"), ID_B, "{given}");
    }
}

#[test]
fn an_unknown_or_ambiguous_id_exits_one_and_says_so() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::OneWay));
    fix.write_question(&question(ID_A2, Class::OneWay));
    for given in ["d01ARZ3NDEKTSV4RRFFQ6ZZZZZZ", "AAAAAA"] {
        for verb in ["show", "proceed", "park"] {
            let run = fix.run(&["queue", verb, given]);
            assert_eq!(run.code, Some(1), "{verb} {given}: {}", said(&run));
            assert!(
                said(&run).contains("Error:"),
                "{verb} {given}: {}",
                said(&run)
            );
        }
    }
    assert_eq!(events_of(&fix, ID_A).len(), 0);
}

// --- proceed and park --------------------------------------------------------------

#[test]
fn proceed_writes_one_event_on_the_recommended_option_and_a_replay_writes_none() {
    let fix = queue_fix();
    let mut record = question(ID_A, Class::TwoWay);
    "b".clone_into(&mut record.recommended);
    fix.write_question(&record);

    let run = fix.run_json(&["queue", "proceed", "AAAAAA"]);
    assert_eq!(run.code, Some(0), "{}", said(&run));
    assert_eq!(field(body(&run), "command"), "queue proceed");
    assert_eq!(text(body(&run), "id"), ID_A);
    assert_eq!(text(body(&run), "state"), "assumed");
    assert_eq!(field(body(&run), "noop"), false);
    let events = events_of(&fix, ID_A);
    assert_eq!(events.len(), 1);
    let event = events.first().expect("one event");
    assert_eq!(event.kind, EventKind::Proceeded);
    assert_eq!(text(&event.data, "option"), "b");
    assert_eq!(text(&event.data, "base_sha").len(), 40);

    let again = fix.run_json(&["queue", "proceed", ID_A]);
    assert_eq!(again.code, Some(0), "{}", said(&again));
    assert_eq!(field(body(&again), "noop"), true);
    assert_eq!(text(body(&again), "state"), "assumed");
    assert_eq!(events_of(&fix, ID_A).len(), 1);
}

#[test]
fn park_and_proceed_move_a_two_way_record_back_and_forth() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::TwoWay));
    fix.append_event(&proceeded(ID_A));

    let step = |verb: &str| {
        let run = fix.run_json(&["queue", verb, ID_A]);
        assert_eq!(run.code, Some(0), "{verb}: {}", said(&run));
        (
            text(body(&run), "state").to_owned(),
            field(body(&run), "noop").as_bool().unwrap_or(false),
            events_of(&fix, ID_A).len(),
        )
    };
    assert_eq!(step("park"), ("parked".to_owned(), false, 2));
    assert_eq!(step("park"), ("parked".to_owned(), true, 2));
    assert_eq!(step("proceed"), ("assumed".to_owned(), false, 3));
    assert_eq!(step("proceed"), ("assumed".to_owned(), true, 3));
    let kinds: Vec<EventKind> = events_of(&fix, ID_A).iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [
            EventKind::Proceeded,
            EventKind::Parked,
            EventKind::Proceeded
        ]
    );
}

#[test]
fn park_on_a_record_the_class_already_parks_is_a_noop() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::OneWay));
    let run = fix.run_json(&["queue", "park", ID_A]);
    assert_eq!(run.code, Some(0), "{}", said(&run));
    assert_eq!(field(body(&run), "noop"), true);
    assert_eq!(text(body(&run), "state"), "parked");
    assert_eq!(events_of(&fix, ID_A).len(), 0);
}

#[test]
fn proceed_on_a_one_way_record_is_refused_and_writes_nothing() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::OneWay));
    let run = fix.run_json(&["queue", "proceed", ID_A]);
    assert_eq!(run.code, Some(1), "{}", said(&run));
    assert_eq!(field(body(&run), "ok"), false);
    assert!(said(&run).contains("one_way"), "{}", said(&run));
    assert_eq!(events_of(&fix, ID_A).len(), 0);
}

#[test]
fn a_terminal_record_refuses_both_verbs_and_names_its_state() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::TwoWay));
    fix.append_event(&withdrawn(ID_A));
    fix.write_question(&question(ID_B, Class::TwoWay));
    fix.append_event(&proceeded(ID_B));
    fix.append_event(&applied(ID_B));
    fix.write_question(&question(ID_C, Class::TwoWay));
    let mut successor = question(ID_D, Class::TwoWay);
    successor.supersedes = Some(ID_C.to_owned());
    fix.write_question(&successor);

    for (id, state) in [(ID_A, "withdrawn"), (ID_B, "applied"), (ID_C, "superseded")] {
        let before = events_of(&fix, id).len();
        for verb in ["proceed", "park"] {
            let run = fix.run_json(&["queue", verb, id]);
            assert_eq!(run.code, Some(1), "{verb} {state}: {}", said(&run));
            assert_eq!(field(body(&run), "ok"), false, "{verb} {state}");
            assert!(said(&run).contains(state), "{verb} {state}: {}", said(&run));
        }
        assert_eq!(events_of(&fix, id).len(), before, "{state} stays untouched");
    }
}

#[test]
fn a_record_holds_at_most_256_events() {
    let fix = queue_fix();
    fix.write_question(&question(ID_A, Class::TwoWay));
    for index in 0..MAX_EVENTS {
        // The last of the 256 is a `proceeded`, so `park` has a move left to make.
        fix.append_event(&if index % 2 == 0 {
            parked(ID_A)
        } else {
            proceeded(ID_A)
        });
    }
    assert_eq!(events_of(&fix, ID_A).len(), MAX_EVENTS);

    let run = fix.run_json(&["queue", "park", ID_A]);
    assert_eq!(run.code, Some(1), "{}", said(&run));
    assert_eq!(field(body(&run), "ok"), false);
    assert!(said(&run).contains("256"), "{}", said(&run));
    assert_eq!(events_of(&fix, ID_A).len(), MAX_EVENTS);

    let replay = fix.run_json(&["queue", "proceed", ID_A]);
    assert_eq!(replay.code, Some(0), "a held transition needs no event");
    assert_eq!(field(body(&replay), "noop"), true);
}

// --- hold sets ---------------------------------------------------------------------

#[test]
fn a_plan_that_exists_but_does_not_parse_refuses_the_hold_set_and_a_missing_one_holds_itself() {
    let fix = queue_fix();
    let mut held = question(ID_A, Class::OneWay);
    held.blocks.steps = vec!["nope/X1".to_owned()];
    fix.write_question(&held);
    let steps = ledger::withheld(fix.root()).expect("a missing plan holds its own step");
    assert_eq!(steps.steps.len(), 1);
    assert_eq!(steps.steps[0].step, "nope/X1");

    let mut held = question(ID_B, Class::OneWay);
    held.blocks.steps = vec!["p/P2.1".to_owned()];
    fix.write_question(&held);
    std::fs::write(fix.root().join(PLAN), "# no table\n").expect("the plan is broken");
    let error = ledger::withheld(fix.root()).expect_err("a broken plan is refused");
    assert!(error.to_string().contains("p.md"), "{error}");
}

#[test]
fn an_applied_record_whose_plan_no_longer_parses_covers_only_its_own_step() {
    let fix = queue_fix();
    let mut record = question(ID_A, Class::TwoWay);
    record.blocks.steps = vec!["p/P2.1".to_owned()];
    fix.write_question(&record);
    fix.append_event(&proceeded(ID_A));
    fix.append_event(&applied(ID_A));
    std::fs::write(fix.root().join(PLAN), "# no table\n").expect("the plan is broken");

    let root = fix.root();
    let common = fix.common_dir();
    let own = ledger::trailers_for(root, &common, "p/P2.1").expect("a broken plan is no hold");
    assert_eq!(own, [format!("Hex-Decided: {ID_A}")]);
    let other = ledger::trailers_for(root, &common, "p/P4.1").expect("a broken plan is no hold");
    assert!(other.is_empty(), "{other:?}");
}

#[test]
fn a_stem_named_record_keeps_its_trailer_when_its_plan_no_longer_parses() {
    let fix = queue_fix();
    let stem = ".agents/plans/plan_t1.md";
    std::fs::rename(fix.root().join(PLAN), fix.root().join(stem)).expect("the plan is renamed");
    let mut record = question(ID_A, Class::TwoWay);
    record.blocks.steps = vec!["plan_t1/P2.1".to_owned()];
    fix.write_question(&record);
    fix.append_event(&proceeded(ID_A));
    fix.append_event(&applied(ID_A));
    std::fs::write(fix.root().join(stem), "# no table\n").expect("the plan is broken");

    let own = ledger::trailers_for(fix.root(), &fix.common_dir(), "plan-t1/P2.1")
        .expect("a broken plan is no hold");
    assert_eq!(own, [format!("Hex-Decided: {ID_A}")]);
}

// --- hostile files -----------------------------------------------------------------

#[cfg(unix)]
mod hostile {
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;

    use super::*;

    /// A queue with a sound record A and a record B the test then tampers with.
    fn pair() -> LoopFix {
        let fix = queue_fix();
        fix.write_question(&question(ID_A, Class::OneWay));
        fix.write_question(&question(ID_B, Class::OneWay));
        fix
    }

    fn question_file(fix: &LoopFix, id: &str) -> PathBuf {
        fix.common_dir()
            .join("hex")
            .join("queue")
            .join(id)
            .join("question.json")
    }

    /// B is left out of the list with a note naming it, A is still listed,
    /// and `show` refuses B.
    fn assert_b_skipped(fix: &LoopFix, why: &str) {
        let run = list(fix, &[]);
        assert_eq!(listed(&run), [ID_A], "{why}: {}", said(&run));
        assert!(said(&run).contains(ID_B), "{why}: a note names the record");
        let shown = fix.run_json(&["queue", "show", ID_B]);
        assert_eq!(shown.code, Some(1), "{why}: {}", said(&shown));
    }

    #[test]
    fn a_symlinked_question_is_skipped_with_a_note() {
        let fix = pair();
        let path = question_file(&fix, ID_B);
        std::fs::remove_file(&path).expect("the question is removed");
        symlink(fix.root().join(GOAL), &path).expect("the link is made");
        assert_b_skipped(&fix, "symlink");
    }

    #[test]
    fn a_hard_linked_question_is_skipped_with_a_note() {
        let fix = pair();
        std::fs::hard_link(question_file(&fix, ID_B), fix.root().join("alias.json"))
            .expect("the second link is made");
        assert_b_skipped(&fix, "hard link");
    }

    #[test]
    fn a_question_with_a_foreign_mode_is_skipped_with_a_note() {
        let fix = pair();
        std::fs::set_permissions(
            question_file(&fix, ID_B),
            std::fs::Permissions::from_mode(0o644),
        )
        .expect("the mode changes");
        assert_b_skipped(&fix, "mode 0644");
    }

    /// The readers behind `hex next` and `worktree commit` refuse while a
    /// record is left out, naming it, because they cannot see what it holds.
    #[test]
    fn the_hold_set_readers_refuse_while_a_record_is_skipped() {
        let fix = queue_fix();
        let mut held = question(ID_B, Class::OneWay);
        held.blocks.steps = vec!["p/P2.1".to_owned()];
        fix.write_question(&held);
        let sound = ledger::withheld(fix.root()).expect("a sound queue reads");
        assert!(
            sound.steps.iter().any(|held| held.step == "p/P2.1"),
            "the parked record holds its step: {:?}",
            sound.steps
        );

        std::fs::set_permissions(
            question_file(&fix, ID_B),
            std::fs::Permissions::from_mode(0o644),
        )
        .expect("the mode changes");
        let error = ledger::withheld(fix.root()).expect_err("a skipped record is refused");
        assert!(error.to_string().contains(ID_B), "{error}");
        let error = ledger::trailers_for(fix.root(), &fix.common_dir(), "p/P2.1")
            .expect_err("a skipped record is refused");
        assert!(error.to_string().contains(ID_B), "{error}");
    }

    #[test]
    fn an_event_dated_in_the_future_skips_its_record_with_a_note() {
        let fix = pair();
        let bytes = parked(ID_B).encode().expect("the event is valid");
        RunDir::open(&fix.common_dir(), true)
            .expect("the run directory opens")
            .publish(
                &["queue", ID_B, "events"],
                "7ZZZZZZZZZ0000000000000000.json",
                &bytes,
            )
            .expect("the event is published");
        assert_b_skipped(&fix, "future ULID");
    }
}
