//! Unit tests of the derived-part parsers and their HTML.

use std::path::Path;

use super::html::{Placed, tab_stop, tag_source};
use super::*;

const OUTCOME_FORMS: &str = include_str!("../../../../tests/fixtures/t10/adr/outcome-forms.md");

fn forms(outcome: &str) -> Derived {
    parse(&OUTCOME_FORMS.replace("@OUTCOME@", outcome))
}

fn none(_: &str) -> Vec<(String, String)> {
    Vec::new()
}

fn html_of(derived: &Derived) -> String {
    let (placed, _) = render(derived, &none, 0, &[]);
    placed.iter().map(|p| p.html.as_str()).collect()
}

#[test]
fn the_option_table_numbers_its_rows() {
    let derived = forms("**Chosen Option:** O3");
    let options = derived.options.unwrap_or_else(|| panic!("no options"));
    assert_eq!(options.form, Form::Table);
    let keys: Vec<&str> = options.items.iter().map(|o| o.key.as_str()).collect();
    assert_eq!(keys, ["A", "B", "D3", "O3", "W3"]);
    assert_eq!(options.items.last().map(|o| o.position), Some(5));
    assert_eq!(
        options.items.first().map(|o| o.summary.as_str()),
        Some("The first way")
    );
}

#[test]
fn option_headings_and_a_choice_are_options_too() {
    let headings = "# T\n\n## Considered Options\n\n### Option 1: Push\n\nPush it.\n\n### Option 2: Pull\n\nPull it.\n\n## Decision Outcome\n\n**Chosen Option:** Option 2\n";
    let derived = parse(headings);
    let options = derived.options.unwrap_or_else(|| panic!("no options"));
    assert_eq!(options.form, Form::Headings);
    assert_eq!(options.items.len(), 2);
    assert_eq!(
        derived.outcome.map(|o| o.picked),
        Some(vec![2]),
        "Option 2 is the second card"
    );

    let choice = "# T\n\n## Considered Options\n\n::::choice[Which?]{#which}\n:::option[I1 First]{value=i1}\nOne.\n:::\n\n:::option[I2 Second]{value=i2}\nTwo.\n:::\n::::\n\n## Decision Outcome\n\n**Recommended Option:** I2 Second\n";
    let derived = parse(choice);
    let options = derived.options.unwrap_or_else(|| panic!("no options"));
    assert_eq!(options.form, Form::Choice);
    assert_eq!(options.choice_id.as_deref(), Some("which"));
    assert_eq!(
        options.items.get(1).map(|o| o.summary.as_str()),
        Some("Two.")
    );
    let outcome = derived.outcome.unwrap_or_else(|| panic!("no outcome"));
    assert_eq!((outcome.picked, outcome.word), (vec![2], "Recommended"));
}

#[test]
fn each_outcome_form_picks_its_options() {
    let cases: [(&str, &[usize]); 5] = [
        ("**Chosen Option:** O3", &[4]),
        ("**Recommended Option:** A", &[1]),
        ("**Chosen Option:** (a)", &[1]),
        ("**Chosen Option:** B, D3, W3", &[2, 3, 5]),
        ("**Chosen Option**: O3", &[4]),
    ];
    for (outcome, picked) in cases {
        let derived = forms(outcome);
        assert_eq!(derived.unparsed, [], "{outcome}");
        let found = derived.outcome.unwrap_or_else(|| panic!("{outcome}"));
        assert_eq!(found.picked, picked, "{outcome}");
        assert!(found.rationale.starts_with("The rationale"), "{outcome}");
    }
}

#[test]
fn an_outcome_that_names_no_option_is_unparsed() {
    let derived = forms("**Chosen Option:** Z9");
    let outcome = derived.outcome.unwrap_or_else(|| panic!("no outcome"));
    assert_eq!(outcome.picked, Vec::<usize>::new());
    assert_eq!(outcome.unresolved, ["Z9"]);
    let unparsed: Vec<&str> = derived.unparsed.iter().map(|u| u.part).collect();
    assert_eq!(unparsed, ["outcome"]);
    assert!(html_of(&forms("**Chosen Option:** Z9")).contains("Not parsed as outcome"));
}

#[test]
fn trailing_prose_after_the_keys_does_not_unparse_the_outcome() {
    let derived = forms("**Chosen Option:** O3, with the sub-choices above.");
    assert_eq!(derived.unparsed, []);
    assert_eq!(derived.outcome.map(|o| o.picked), Some(vec![4]));
}

#[test]
fn no_options_means_no_hint() {
    let derived = parse("# T\n\n## Decision Outcome\n\n**Chosen Option:** the single path\n");
    assert_eq!(derived.unparsed, []);
    let outcome = derived.outcome.unwrap_or_else(|| panic!("no outcome"));
    assert_eq!(outcome.value, "the single path");
}

#[test]
fn the_outcome_card_links_each_option_and_a_choice_card_carries_the_anchor() {
    let table = html_of(&forms("**Chosen Option:** B, W3"));
    for link in ["href=\"#option-2\"", "href=\"#option-5\""] {
        assert!(table.contains(link), "{link}: {table}");
    }
    assert!(table.contains("id=\"option-2\""), "the cards: {table}");
    assert!(
        !table.contains("Awaiting you"),
        "no choice, no keys: {table}"
    );

    let choice = "# T\n\n## Considered Options\n\n::::choice[Which?]{#which}\n:::option[I1 First]{value=i1}\nOne.\n:::\n\n:::option[I2 Second]{value=i2}\nTwo.\n:::\n::::\n\n## Decision Outcome\n\n**Recommended Option:** I2 Second\n";
    let html = html_of(&parse(choice));
    assert!(html.contains("href=\"#option-2\""), "{html}");
    assert!(html.contains("id=\"option-2\""), "{html}");
    assert!(html.contains("href=\"#x-which\""), "{html}");
    assert!(html.contains("Awaiting you"), "{html}");
}

#[test]
fn the_ledger_reads_the_madr_aliases() {
    let source = "# T\n\n## Consequences\n\n**Good.**\n\n- Fast.\n- Cheap,\n  and small.\n\n**Bad.**\n\n- Slow `x`.\n\n**Risks:** one thing; another.\n\n**Confirmation:** a test.\n\n**Reversibility.** One rule.\n\n**What changes for users:**\n- Nothing.\n";
    let derived = parse(source);
    let ledger = derived.ledger.unwrap_or_else(|| panic!("no ledger"));
    assert_eq!(ledger.gains, ["Fast.", "Cheap, and small."]);
    assert_eq!(ledger.costs, ["Slow `x`."]);
    assert_eq!(ledger.risks, ["one thing; another."]);
    assert_eq!(ledger.confirmation.as_deref(), Some("a test."));
    assert_eq!(ledger.reversibility.as_deref(), Some("One rule."));
    assert_eq!(derived.unparsed, []);
}

#[test]
fn a_consequences_section_without_group_labels_is_left_alone_and_empty_labels_are_unparsed() {
    let plain = parse("# T\n\n## Consequences\n\n- One.\n- Two.\n");
    assert_eq!((plain.ledger, plain.unparsed), (None, Vec::new()));

    let garbled = parse(
        "# T\n\n### Consequences\n\n**Positive:**\n**Negative:**\n**Risks:**\n\n## Validation\n",
    );
    assert_eq!(garbled.ledger, None);
    let parts: Vec<&str> = garbled.unparsed.iter().map(|u| u.part).collect();
    assert_eq!(parts, ["ledger"]);
}

#[test]
fn contracts_and_scenarios_become_cards() {
    let source = "# T\n\n## Contracts\n\n### 1. Group\n\n**C-3001 Grammar.** First line\nsecond line.\n\n**C-3002 Manifest:** text.\n\n- **C-3003** listed\n\n**C-3004 broken\n\n## Scenarios\n\n| ID | Given | When | Then | Contracts | Test |\n|---|---|---|---|---|---|\n| S-1 | g | w | t | C-3001, C-3002 | `a_test` |\n| X-1 | no | no | no | none | none |\n";
    let derived = parse(source);
    let ids: Vec<(&str, &str)> = derived
        .contracts
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();
    assert_eq!(
        ids,
        [
            ("C-3001", "Grammar"),
            ("C-3002", "Manifest"),
            ("C-3003", "")
        ]
    );
    assert_eq!(
        derived.contracts.first().map(|c| c.group.as_str()),
        Some("1. Group")
    );
    let parts: Vec<&str> = derived.unparsed.iter().map(|u| u.part).collect();
    assert_eq!(parts, ["contract"]);
    assert_eq!(derived.scenarios.len(), 1);
    let scenario = derived.scenarios.first().unwrap_or_else(|| panic!("none"));
    assert_eq!(scenario.contracts, ["C-3001", "C-3002"]);
    assert_eq!(scenario.test, "a_test");
}

#[test]
fn contract_cards_show_coverage_amendments_and_the_scenario_test() {
    let source = "# T\n\n## Contracts\n\n**C-1 One.** a\n\n**C-2 Two.** b\n\n## Scenarios\n\n| ID | Given | When | Then | Contracts | Test |\n|---|---|---|---|---|---|\n| S-1 | g | w | t | C-1 | `a_test` |\n\n## Amendment 2026-12-05: more\n\nChanges C-2.\n";
    let derived = parse(source);
    let covered = |id: &str| -> Vec<(String, String)> {
        if id == "C-1" {
            vec![("T10P6".to_owned(), "pending".to_owned())]
        } else {
            Vec::new()
        }
    };
    let (placed, parts) = render(&derived, &covered, 0, &[]);
    let html: String = placed.iter().map(|p| p.html.as_str()).collect();
    assert!(html.contains("id=\"c-1\""), "{html}");
    assert!(html.contains("Covered by: T10P6 (pending)"), "{html}");
    assert!(html.contains("test <code>a_test</code>"), "{html}");
    assert!(html.contains("Uncovered"), "{html}");
    assert!(html.contains("Amended 2026-12-05"), "{html}");
    assert!(html.contains("id=\"s-1\""), "{html}");
    assert!(html.contains("not run"), "{html}");
    let keys: Vec<&str> = parts.iter().map(|p| p.key.as_str()).collect();
    for key in ["c-1", "c-2", "s-1", "amendment-2026-12-05"] {
        assert!(keys.contains(&key), "{key}: {keys:?}");
    }
}

#[test]
fn the_timeline_runs_newest_first_and_reads_tables_and_bullets() {
    let table = "# T\n\n## Amendment 2026-12-05: late\n\nOver C-9.\n\n## Changelog\n\n| Date | Author | Change |\n|---|---|---|\n| 2026-11-01 | a | Created |\n| 2026-12-05 | b | Amendment: late |\n";
    let derived = parse(table);
    let dates: Vec<(&str, bool)> = derived
        .timeline
        .iter()
        .map(|r| (r.date.as_str(), r.amendment))
        .collect();
    assert_eq!(
        dates,
        [
            ("2026-12-05", true),
            ("2026-12-05", false),
            ("2026-11-01", false)
        ]
    );
    assert_eq!(
        derived.timeline.first().map(|r| r.ids.clone()),
        Some(vec!["C-9".to_owned()])
    );
    assert_eq!(derived.header.amended.as_deref(), Some("2026-12-05"));

    let bullets = parse(
        "# T\n\n## Changelog\n\n- 2026-11-27: created.\n- 2026-11-28: shipped,\n  in two lines.\n",
    );
    assert_eq!(bullets.timeline.len(), 2);
    assert_eq!(bullets.unparsed, []);

    let bad = parse("# T\n\n## Changelog\n\nSome prose, no rows.\n");
    let parts: Vec<&str> = bad.unparsed.iter().map(|u| u.part).collect();
    assert_eq!(parts, ["timeline"]);
}

#[test]
fn the_header_strip_reads_metadata() {
    let source = "# T\n\n## Metadata\n\n**Status:** Proposed until the owner rules\n**Date:** 2026-12-06\n**Related:** [0030](adr_0030.md)\n**Supersedes:** adr_0001\n**Superseded By:** adr_0099\n\nOne-way door: two-way, the key.\n\n## Context\n";
    let header = parse(source).header;
    assert_eq!(header.status, "Proposed");
    assert_eq!(header.note, "until the owner rules");
    assert!(header.provisional);
    assert_eq!(header.door.as_deref(), Some("two-way"));
    assert_eq!(header.superseded_by.as_deref(), Some("adr_0099"));
    let labels: Vec<&str> = header.relations.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels, ["Related", "Supersedes"]);

    let html = header::strip_html(&header, 2, 3);
    for needle in [
        "Needs you: 2",
        "href=\"#decisions\"",
        "Contents",
        "Provisional",
        "Two-way door",
        "Comments \u{b7} 3 open",
        "Superseded by",
        "Status note",
    ] {
        assert!(html.contains(needle), "{needle}: {html}");
    }
    assert!(!header::strip_html(&header, 0, 0).contains("Needs you"));
}

/// The Superseded banner keeps the words of the value and links only its `adr_` tokens.
#[test]
fn the_superseded_banner_links_tokens_inside_its_words() {
    let source = "# T\n\n## Metadata\n\n**Status:** Superseded\n**Superseded By:** partially adr_0002, then adr_0003 and adr_0002\n\n## Context\n";
    let mut header = parse(source).header;
    header.successor_links = vec!["<a>two</a>".to_owned(), "<a>three</a>".to_owned()];
    let html = header::strip_html(&header, 0, 0);
    assert!(
        html.contains("Superseded by partially <a>two</a>, then <a>three</a> and <a>two</a>"),
        "{html}"
    );
}

/// A Related entry written as Markdown links shows the link text, never the raw source.
#[test]
fn a_related_chip_shows_link_text_not_markdown() {
    let source = "# T\n\n## Metadata\n\n**Status:** Accepted\n**Related:** [0030](adr_0030_hex_console.md) (amended, C-3055) \u{b7} [`notes.md`](../design/notes.md) \u{b7} `plain`\n\n## Context\n";
    let html = header::strip_html(&parse(source).header, 0, 0);
    let chip = html
        .split("<span class=\"chip\">Related: ")
        .nth(1)
        .and_then(|rest| rest.split("</span>").next())
        .unwrap_or_default();
    assert!(chip.contains("0030"), "{chip}");
    assert!(chip.contains("(amended, C-3055)"), "{chip}");
    assert!(chip.contains("<code>notes.md</code>"), "{chip}");
    assert!(chip.contains("<code>plain</code>"), "{chip}");
    for raw in ["[", "](", "`", "adr_0030_hex_console.md"] {
        assert!(!chip.contains(raw), "{raw:?} in {chip}");
    }
}

fn shapes() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/adr-shapes");
    let mut files: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let text = std::fs::read_to_string(entry.path()).ok()?;
            Some((name, text))
        })
        .collect();
    files.sort();
    files
}

#[test]
fn every_frozen_shape_parses_and_the_garbled_copy_does_not() {
    let files = shapes();
    assert!(
        files.len() >= 10,
        "{:?}",
        files.iter().map(|f| &f.0).collect::<Vec<_>>()
    );
    for (name, text) in &files {
        let unparsed = parse(text).unparsed;
        if name.contains("garbled") {
            assert_eq!(
                unparsed.iter().map(|u| u.part).collect::<Vec<_>>(),
                ["ledger"],
                "{name}"
            );
        } else {
            assert_eq!(unparsed, [], "{name}");
        }
    }
}

const OVERVIEW_ROWS: &str = include_str!("../../../../tests/fixtures/t10/adr/overview-rows.md");
const OVERVIEW_STATUS: &str = include_str!("../../../../tests/fixtures/t10/adr/overview-status.md");

fn overview_html(derived: &Derived, threads: usize) -> String {
    let (placed, _) = render(derived, &none, threads, &[]);
    placed
        .iter()
        .find(|p| p.key == "derived-overview")
        .map_or_else(|| panic!("no overview in {placed:?}"), |p| p.html.clone())
}

#[test]
fn the_six_row_sources_come_in_order() {
    let derived = parse(OVERVIEW_ROWS);
    let rows = &derived.overview.rows;
    let targets: Vec<&str> = rows
        .iter()
        .map(|r| r.target.as_deref().unwrap_or_default())
        .collect();
    assert_eq!(&targets[..3], ["x-rung", "x-fallback", "clarify-1"]);
    assert_eq!(rows.len(), 12);
    assert!(rows[..3].iter().all(|r| r.state.is_open()));
    assert_eq!(rows[3].target.as_deref(), Some("sub-highlighter"));
    assert_eq!(rows[3].answer, "syntect");
    assert_eq!(rows[0].answer, "rec. Wait call");
    assert_eq!(rows[2].answer, "rec. show none");
    assert!(!derived.overview.titled);
    assert_eq!(derived.overview.markers, 1);
    let ids: Vec<(&str, usize, &str)> = derived
        .overview
        .ids
        .iter()
        .map(|s| (s.tag, s.nth, s.id.as_str()))
        .collect();
    assert_eq!(ids.first(), Some(&("tr", 0, "sub-highlighter")));
    assert_eq!(ids.len(), 9);
}

#[test]
fn the_status_word_maps_row_one_without_a_choice() {
    let state_of = |status: &str| {
        let derived = parse(&OVERVIEW_STATUS.replace("@STATUS@", status));
        let row = derived.overview.rows[0].clone();
        assert!(derived.overview.titled);
        assert_eq!(row.question, "A record with no choice");
        assert_eq!(row.target.as_deref(), Some("decision-outcome"));
        (row.state.words().1, row.answer)
    };
    assert_eq!(state_of("Proposed").0, "Needs you");
    assert_eq!(state_of("Accepted").0, "Decided");
    assert_eq!(state_of("Rejected"), ("Decided", "Rejected".to_owned()));
    assert_eq!(state_of("Superseded"), ("Decided", "Superseded".to_owned()));
}

#[test]
fn an_answered_choice_is_decided_and_the_owner_list_gets_ids() {
    let source = "# ADR: T\n\n## Considered Options\n\n::::choice[Which?]{#which}\n:::option[A first]{value=a}\nOne.\n:::\n\n:::option[B second]{value=b}\nTwo.\n:::\n::::\n\n## Decision Outcome\n\n**Chosen Option:** B\n\n### Decisions for the owner\n\n- Name: kept as is\n- Scope\n";
    let rows = parse(source).overview.rows;
    assert_eq!(rows[0].state.words().1, "Answered");
    assert_eq!(rows[0].answer, "B second");
    assert_eq!(rows[1].question, "Name");
    assert_eq!(rows[1].answer, "kept as is");
    assert_eq!(rows[1].target.as_deref(), Some("owner-1"));
    assert_eq!(rows[2].answer, "see text");
}

#[test]
fn the_overview_folds_decided_rows_while_one_is_open() {
    let html = overview_html(&parse(OVERVIEW_ROWS), 2);
    let (open, decided) = html
        .split_once("Decided here")
        .unwrap_or_else(|| panic!("{html}"));
    assert_eq!(open.matches("scope=\"row\"").count(), 3, "{open}");
    assert_eq!(decided.matches("scope=\"row\"").count(), 9, "{decided}");
    assert!(decided.contains(": 9 (agent defaults: 9)"), "{decided}");
    assert!(
        open.contains("<details>"),
        "closed while a row is open: {open}"
    );
    assert!(html.contains("href=\"#x-rung\""), "{html}");
    assert!(html.contains("data-c-for=\"x-rung\""), "{html}");
    assert!(html.contains("href=\"#comments\">2 open threads"), "{html}");
    assert!(!html.contains("Accept all"), "one marker: {html}");
    assert!(html.contains("Decisions in this record"), "{html}");
}

#[test]
fn a_record_with_nothing_open_says_so_and_opens_the_details() {
    let html = overview_html(&parse(&OVERVIEW_STATUS.replace("@STATUS@", "Accepted")), 0);
    assert!(html.contains("Nothing waits for you."), "{html}");
    assert!(html.contains("<details open>"), "{html}");
    assert!(!html.contains("Questions that wait"), "{html}");
}

#[test]
fn two_open_markers_offer_accept_all() {
    let source = "# ADR: T\n\n## Open questions\n\n[NEEDS CLARIFICATION: one?] Recommended: yes \u{2014} why\n\n[NEEDS CLARIFICATION: two?] Recommended: no\n";
    let html = overview_html(&parse(source), 0);
    assert!(html.contains("Accept all 2 recommendations"), "{html}");
}

fn ruler_of(error: bool) -> Derived {
    use super::ruler::Entry;
    use crate::console::render::rules::slots::State;
    let entry = |slug, name: &str, state, anchor: Option<&str>, before: Option<&str>| Entry {
        slug,
        name: name.to_owned(),
        state,
        anchor: anchor.map(str::to_owned),
        before: before.map(str::to_owned),
        instruction: "Say what a good answer must do.",
    };
    Derived {
        ruler: Some(Ruler {
            error,
            entries: vec![
                entry("context", "Context", State::Filled, Some("context"), None),
                entry(
                    "validation",
                    "Validation",
                    State::Missing,
                    None,
                    Some("open-questions"),
                ),
            ],
            extras: vec![(
                "Technical Details".to_owned(),
                "technical-details".to_owned(),
            )],
        }),
        ..Derived::default()
    }
}

fn block(derived: &Derived, key: &str) -> Option<Placed> {
    render(derived, &none, 0, &[])
        .0
        .into_iter()
        .find(|p| p.key == key)
}

#[test]
fn the_ruler_marks_filled_missing_and_extra_slots() {
    let warning = block(&ruler_of(false), "derived-slots").unwrap_or_else(|| panic!("no ruler"));
    for needle in [
        "aria-label=\"Slots\"",
        "href=\"#context\"",
        "\u{2713}",
        "\u{25cb}",
        "not in this record",
        "extra",
    ] {
        assert!(warning.html.contains(needle), "{needle}: {}", warning.html);
    }
    assert!(!warning.html.contains("Not filled"), "{}", warning.html);
    assert!(block(&ruler_of(false), "derived-slot-validation").is_none());

    let error = block(&ruler_of(true), "derived-slots").unwrap_or_else(|| panic!("no ruler"));
    assert!(
        error.html.contains("href=\"#slot-validation\""),
        "{}",
        error.html
    );
    assert!(error.html.contains("not filled"), "{}", error.html);
}

#[test]
fn an_error_record_gets_a_placeholder_before_the_next_slot() {
    let placeholder = block(&ruler_of(true), "derived-slot-validation")
        .unwrap_or_else(|| panic!("no placeholder"));
    assert_eq!(placeholder.after, "open-questions");
    assert!(placeholder.before);
    for needle in [
        "id=\"slot-validation\"",
        "Not filled",
        "Say what a good answer must do.",
        "Ask the agent to fill",
        "data-kind=\"slot\"",
    ] {
        assert!(
            placeholder.html.contains(needle),
            "{needle}: {}",
            placeholder.html
        );
    }
}

#[test]
fn source_ids_go_on_the_nth_row_or_item() {
    let table = "<table><thead><tr><th>A</th></tr></thead><tbody><tr data-c=\"tr1\"><td>x</td></tr><tr><td>y</td></tr></tbody></table>";
    let tagged = tag_source(table, "tr", 1, "sub-y").unwrap_or_else(|| panic!("no row"));
    assert!(
        tagged.contains("<tr id=\"sub-y\" tabindex=\"-1\"><td>y"),
        "{tagged}"
    );
    assert!(tag_source(table, "tr", 2, "sub-z").is_none());
    let list = "<ul><li data-c=\"a\">one</li><li>two</li></ul>";
    assert_eq!(
        tag_source(list, "li", 0, "owner-1").as_deref(),
        Some("<ul><li id=\"owner-1\" tabindex=\"-1\" data-c=\"a\">one</li><li>two</li></ul>")
    );
    let heading = "<h2 id=\"decision-outcome\">Decision Outcome</h2>";
    assert_eq!(
        tab_stop(heading, "decision-outcome").as_deref(),
        Some("<h2 id=\"decision-outcome\" tabindex=\"-1\">Decision Outcome</h2>")
    );
}
