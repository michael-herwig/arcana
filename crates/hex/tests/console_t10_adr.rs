//! Contract tests of component set II's one-column ADR page: the decisions
//! overview, the slot table and its lint, the outcome forms and the frozen
//! record shapes, written from `adr_0034` before the code exists. Every test
//! is a stub for the step that builds the behaviour (`#[ignore = "T10P6:
//! stub"]`) and its owner removes the marker with the implementation.
//!
//! Contracts: C-3440, C-3441, C-3443, C-3444. Scenarios: S-3419, S-3444,
//! S-3446, S-3447, and the amendment's Rust tests `decisions_overview_states`,
//! `lint_slots_adr_long`, `lint_slot_short`. S-3420, S-3445, S-3448 and S-3450
//! are Playwright tests (`e2e/adr.spec.ts`).
//!
//! `fixtures/t10/adr/adr_long.md` is `adr_0034` as of commit `b8e6f40`;
//! `fixtures/t10/adr/example-adr.md` is the example ADR page. The frozen
//! shapes of `adr_0025` to `adr_0033` live in `fixtures/adr-shapes/`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::time::{Duration, Instant};

use hex::console::model::Severity;
use hex::console::render::lint;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{
    Server, TempRepo, block_on, crate_dir, hex_command, http_client, t10_fixture,
};

/// The session cookie of a first-hop exchange. The shared helper builds its
/// request outside the runtime, which `reqwest`'s timeout cannot do, so the
/// request is built inside an async block here.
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

const SLOT_RULES: [&str; 6] = [
    "slot-missing",
    "slot-empty",
    "slot-order",
    "slot-long",
    "slot-short",
    "option-effect-missing",
];

/// The repository holding `files` (path, text), committed, and a console on it.
fn console(files: &[(String, String)]) -> (TempRepo, Server, String) {
    let repo = TempRepo::new();
    for (path, text) in files {
        repo.write(path, text);
    }
    repo.commit_all("records");
    let server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    let cookie = session_cookie(&server);
    (repo, server, cookie)
}

fn page(server: &Server, cookie: &str, path: &str) -> String {
    let (status, body) = get_html(server, cookie, &format!("/r/{path}"));
    assert_eq!(status, 200, "GET /r/{path}: {body}");
    body
}

/// The decisions overview: from its heading to the end of the first `details`.
fn overview(page: &str) -> &str {
    let start = page
        .find("Decisions in this record")
        .unwrap_or_else(|| panic!("no decisions overview in {page}"));
    let rest = page.get(start..).unwrap_or_default();
    let end = rest
        .find("</details>")
        .map_or(rest.len(), |at| at + "</details>".len());
    rest.get(..end).unwrap_or_default()
}

/// The opening tag of the `details` that holds `needle`.
fn details_around(page: &str, needle: &str) -> String {
    let at = page
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is not in {page}"));
    let start = page
        .get(..at)
        .and_then(|head| head.rfind("<details"))
        .unwrap_or(0);
    let end = page
        .get(start..)
        .and_then(|tail| tail.find('>'))
        .unwrap_or(0);
    page.get(start..=start + end).unwrap_or_default().to_owned()
}

fn adr_path(name: &str) -> String {
    format!(".agents/adrs/{name}.md")
}

/// Every `id="..."` of `page` appears once (`adr_0030` anchors: one id per page).
fn duplicate_ids(page: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut twice = Vec::new();
    for part in page.split(" id=\"").skip(1) {
        let id = part.split('"').next().unwrap_or_default();
        if !seen.insert(id.to_owned()) {
            twice.push(id.to_owned());
        }
    }
    twice
}

/// The links spec's ADR (`#option-2` is its authored anchor) and a table-form
/// ADR (whose derived cards are the only `option-<n>` anchors) carry each id once.
#[test]
fn option_anchors_are_unique_on_the_page() {
    let authored = fs::read_to_string(
        crate_dir().join("tests/fixtures/console/.agents/adrs/adr_0099_options.md"),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let path = adr_path("adr_0099_options");
    let (_repo, server, cookie) = console(&[(path.clone(), authored)]);
    let html = page(&server, &cookie, &path);
    assert_eq!(duplicate_ids(&html), Vec::<String>::new(), "{html}");
    assert!(html.contains("id=\"option-2\""), "the anchor stays: {html}");
}

/// S-3444 (C-3443): two open choices, one open marker and nine Sub-choices
/// rows give three open rows, each a link to its target, and a closed
/// `details` "Decided here: 9 (agent defaults: 9)".
#[test]
fn decisions_overview_rows() {
    let path = adr_path("adr_9100_overview_rows");
    let (_repo, server, cookie) = console(&[(path.clone(), t10_fixture("adr/overview-rows.md"))]);
    let html = page(&server, &cookie, &path);
    let overview = overview(&html);

    let folded = overview
        .find("Decided here")
        .unwrap_or_else(|| panic!("no folded part in {overview}"));
    let (open, decided) = overview.split_at(folded);
    assert_eq!(open.matches("scope=\"row\"").count(), 3, "{open}");
    for target in ["#x-rung", "#x-fallback", "#clarify-1"] {
        assert!(
            open.contains(&format!("href=\"{target}\"")),
            "{target}: {open}"
        );
    }
    assert!(
        decided.contains("Decided here: 9 (agent defaults: 9)"),
        "{decided}"
    );
    assert_eq!(decided.matches("scope=\"row\"").count(), 9, "{decided}");
    let tag = details_around(overview, "Decided here");
    assert!(!tag.contains(" open"), "closed while a row is open: {tag}");
}

/// C-3443: with no choice, row 1 takes its state from the first Status word
/// (Proposed needs you; Accepted, Rejected and Superseded are decided, the
/// last two with the word as the answer). With no open row the first table
/// is the line "Nothing waits for you." and the `details` is open. A
/// Sub-choices row is an agent default.
#[test]
fn decisions_overview_states() {
    let statuses = ["Proposed", "Accepted", "Rejected", "Superseded"];
    let files: Vec<(String, String)> = statuses
        .iter()
        .enumerate()
        .map(|(at, status)| {
            (
                adr_path(&format!("adr_91{:02}_{status}", at + 1)),
                t10_fixture("adr/overview-status.md").replace("@STATUS@", status),
            )
        })
        .collect();
    let (_repo, server, cookie) = console(&files);
    let overview_of = |index: usize| -> String {
        let (path, _) = files
            .get(index)
            .unwrap_or_else(|| panic!("no record {index}"));
        overview(&page(&server, &cookie, path)).to_owned()
    };

    let proposed = overview_of(0);
    assert!(proposed.contains("Needs you"), "{proposed}");
    assert!(
        proposed.contains("A record with no choice"),
        "the title is the question: {proposed}"
    );
    assert!(
        proposed.contains("href=\"#decision-outcome\""),
        "{proposed}"
    );
    assert!(proposed.contains("Agent default"), "{proposed}");
    assert!(!proposed.contains("Nothing waits for you."), "{proposed}");

    for (index, word) in [(1, None), (2, Some("Rejected")), (3, Some("Superseded"))] {
        let decided = overview_of(index);
        assert!(decided.contains("Nothing waits for you."), "{decided}");
        assert!(decided.contains("Decided"), "{decided}");
        assert!(decided.contains("Agent default"), "{decided}");
        let tag = details_around(&decided, "Decided here");
        assert!(tag.contains(" open"), "the details is open: {tag}");
        if let Some(word) = word {
            assert!(
                decided.contains(word),
                "the Status word is the answer: {decided}"
            );
        }
    }
}

/// The rule slugs and severities of `source`, restricted to the slot rules.
fn slot_findings(source: &str) -> Vec<(String, Severity)> {
    lint(source)
        .into_iter()
        .filter_map(|finding| Some((finding.rule?, finding.severity)))
        .filter(|(slug, _)| SLOT_RULES.contains(&slug.as_str()))
        .collect()
}

/// The date the embedded ADR template names after `slot-errors-from:`, if it
/// names a date at all; absent, slot findings are warnings (C-3444).
fn slot_errors_from() -> Option<String> {
    let path = crate_dir().join("../../hex/hex-init/assets/templates/adr.md");
    let template =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let line = template
        .lines()
        .find(|line| line.contains("slot-errors-from:"))?;
    let date = line.split_once("slot-errors-from:")?.1.trim();
    let shape = date.len() == 10
        && date.char_indices().all(|(at, c)| {
            if matches!(at, 4 | 7) {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        });
    shape.then(|| date.to_owned())
}

/// S-3446 (C-3444): a Proposed ADR dated on `SLOT_ERRORS_FROM` without
/// Validation is a `slot-missing` error and shows a "Not filled" slot; an
/// Accepted legacy ADR without it is a warning and the ruler shows only a
/// hollow mark. With no date in the template every slot finding is a warning.
#[test]
fn lint_slots_severity() {
    let from = slot_errors_from();
    let proposed_date = from.clone().unwrap_or_else(|| "2026-12-06".to_owned());
    let proposed = t10_fixture("adr/slots.md")
        .replace("@STATUS@", "Proposed")
        .replace("@DATE@", &proposed_date);
    let legacy = t10_fixture("adr/slots.md")
        .replace("@STATUS@", "Accepted")
        .replace("@DATE@", "2026-11-01");

    let severity = if from.is_some() {
        Severity::Error
    } else {
        Severity::Warning
    };
    assert_eq!(
        slot_findings(&proposed),
        [("slot-missing".to_owned(), severity)]
    );
    assert_eq!(
        slot_findings(&legacy),
        [("slot-missing".to_owned(), Severity::Warning)]
    );

    let files = [
        (adr_path("adr_9201_proposed"), proposed),
        (adr_path("adr_9202_legacy"), legacy),
    ];
    let (repo, server, cookie) = console(&files);
    let proposed_page = page(&server, &cookie, &files[0].0);
    let legacy_page = page(&server, &cookie, &files[1].0);

    assert_eq!(
        proposed_page.contains("Not filled"),
        from.is_some(),
        "the placeholder shows at error severity only: {proposed_page}"
    );
    if from.is_some() {
        assert!(
            proposed_page.contains("Ask the agent to fill"),
            "{proposed_page}"
        );
    }
    assert!(!legacy_page.contains("Not filled"), "{legacy_page}");
    assert!(
        legacy_page.contains('○'),
        "the ruler shows the slot as absent: {legacy_page}"
    );

    let exit = |path: &str| {
        hex_command()
            .arg("--root")
            .arg(repo.root())
            .args(["lint", path])
            .output()
            .unwrap_or_else(|error| panic!("hex lint: {error}"))
            .status
            .code()
    };
    assert_eq!(exit(&files[0].0), Some(i32::from(from.is_some())));
    assert_eq!(exit(&files[1].0), Some(0), "a legacy record only warns");
}

/// C-3444: the warnings `adr_long` (this record before the amendments) gets
/// are all warnings, all slot rules, and name the slots it overruns: the
/// Metadata, Context and Industry Context bounds, and Contracts coming before
/// the Non-Functional Requirements.
#[test]
fn lint_slots_adr_long() {
    let findings = slot_findings(&t10_fixture("adr/adr_long.md"));
    assert!(
        findings
            .iter()
            .all(|(_, severity)| *severity == Severity::Warning),
        "a record dated before `SLOT_ERRORS_FROM` only warns: {findings:?}"
    );
    let count = |slug: &str| findings.iter().filter(|(found, _)| found == slug).count();
    assert!(count("slot-long") >= 3, "{findings:?}");
    assert!(count("slot-order") >= 1, "{findings:?}");

    // The reviewed snapshot: the title (124 of 90 characters), Metadata (17
    // lines), Context (37), one three-line driver, Industry Context (33), 28
    // contracts over 12 lines, and Non-Functional Requirements after Contracts.
    let at: Vec<(String, u32)> = lint(&t10_fixture("adr/adr_long.md"))
        .into_iter()
        .filter_map(|finding| Some((finding.rule?, finding.line)))
        .filter(|(slug, _)| SLOT_RULES.contains(&slug.as_str()))
        .collect();
    let long: Vec<u32> = at
        .iter()
        .filter(|(slug, _)| slug == "slot-long")
        .map(|(_, line)| *line)
        .collect();
    assert_eq!(
        long,
        [
            1, 3, 24, 73, 81, 235, 250, 266, 307, 321, 359, 375, 406, 442, 460, 483, 498, 541, 578,
            607, 642, 673, 708, 726, 807, 852, 883, 928, 942, 1037, 1090, 1129, 1166
        ]
    );
    assert_eq!(at.len(), long.len() + 1, "{at:?}");
    assert_eq!(at.last(), Some(&("slot-order".to_owned(), 1239)));
}

/// C-3444: two drivers and five requirement rows are two `slot-short`
/// warnings and no other slot finding.
#[test]
fn lint_slot_short() {
    assert_eq!(
        slot_findings(&t10_fixture("adr/slot-short.md")),
        [
            ("slot-short".to_owned(), Severity::Warning),
            ("slot-short".to_owned(), Severity::Warning)
        ]
    );
}

/// S-3447 (C-3440): `**Chosen Option:** O3`, `**Recommended Option:** A`,
/// `(a)`, "B, D3, W3" and the colon outside the bold each resolve to their
/// option cards (`option-<n>`); a value that names no option stays text with
/// "Not parsed as". The example ADR's `**Recommended Option:**` names the
/// second option of its choice.
#[test]
fn chosen_option_forms() {
    let cases: [(&str, &[&str]); 6] = [
        ("**Chosen Option:** O3", &["#option-4"]),
        ("**Recommended Option:** A", &["#option-1"]),
        ("**Chosen Option:** (a)", &["#option-1"]),
        (
            "**Chosen Option:** B, D3, W3",
            &["#option-2", "#option-3", "#option-5"],
        ),
        ("**Chosen Option**: O3", &["#option-4"]),
        ("**Chosen Option:** Z9", &[]),
    ];
    let mut files: Vec<(String, String)> = cases
        .iter()
        .enumerate()
        .map(|(at, (outcome, _))| {
            (
                adr_path(&format!("adr_93{at:02}_outcome")),
                t10_fixture("adr/outcome-forms.md").replace("@OUTCOME@", outcome),
            )
        })
        .collect();
    files.push((
        adr_path("adr_9399_example"),
        t10_fixture("adr/example-adr.md"),
    ));
    let (_repo, server, cookie) = console(&files);

    for ((path, _), (outcome, links)) in files.iter().zip(cases) {
        let html = page(&server, &cookie, path);
        for link in links {
            assert!(
                html.contains(&format!("href=\"{link}\"")),
                "`{outcome}` has no link to {link}: {html}"
            );
        }
        if links.is_empty() {
            assert!(html.contains("Z9"), "the value stays as text: {html}");
            assert!(html.contains("Not parsed as"), "C-3441's note: {html}");
        }
    }
    let example = page(&server, &cookie, &adr_path("adr_9399_example"));
    assert!(
        example.contains("href=\"#option-2\""),
        "I2 is the second option: {example}"
    );
}

/// S-3419 (C-3440, C-3441): every frozen shape of `adr_0025` to `adr_0033`
/// renders with no "Not parsed as" hint and no `derived-unparsed`; the copy
/// with a garbled Consequences shows the hint and the warning.
#[test]
fn adr_shapes_parse() {
    let dir = crate_dir()
        .join("tests")
        .join("fixtures")
        .join("adr-shapes");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.to_ascii_lowercase().ends_with(".md"))
        .collect();
    names.sort();
    assert!(
        names.iter().any(|name| name.contains("garbled")),
        "{names:?}"
    );
    assert!(
        names.len() >= 10,
        "adr_0025 to adr_0033 and the garbled copy: {names:?}"
    );

    let files: Vec<(String, String)> = names
        .iter()
        .map(|name| {
            let text = fs::read_to_string(dir.join(name))
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            (format!(".agents/adrs/{name}"), text)
        })
        .collect();
    let (_repo, server, cookie) = console(&files);
    for (path, text) in &files {
        let garbled = path.contains("garbled");
        let html = page(&server, &cookie, path);
        let unparsed = lint(text)
            .iter()
            .any(|finding| finding.rule.as_deref() == Some("derived-unparsed"));
        assert_eq!(html.contains("Not parsed as"), garbled, "{path}: {html}");
        assert_eq!(unparsed, garbled, "{path}");
    }
}

/// The text of `html` from the first `from` to the next `</section>`.
fn section<'a>(html: &'a str, from: &str) -> &'a str {
    let start = html
        .find(from)
        .unwrap_or_else(|| panic!("`{from}` is not in {html}"));
    let rest = html.get(start..).unwrap_or_default();
    let end = rest
        .find("</section>")
        .map_or(rest.len(), |at| at + "</section>".len());
    rest.get(..end).unwrap_or_default()
}

/// The distinct `**C-<n>` contract ids a fixture opens.
fn contract_ids(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("**C-"))
        .map(|rest| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .filter(|digits| !digits.is_empty())
        .collect()
}

/// A small ADR with `contracts` contracts in two groups and 2 scenarios.
fn small_adr(contracts: usize) -> String {
    let mut text = String::from(
        "# ADR: Small\n\n## Metadata\n\n**Status:** Accepted\n**Date:** 2026-12-06\n\n\
         ## Contracts\n\n",
    );
    for number in 0..contracts {
        let group = if number % 2 == 0 { "Alpha" } else { "Beta" };
        if number < 2 {
            let _ = write!(text, "### {group}\n\n");
        }
        let _ = write!(
            text,
            "**C-{} Part {number}.** Says something.\n\n",
            9000 + number
        );
    }
    text.push_str(
        "## Scenarios\n\n| ID | Given | When | Then | Covers | Test |\n|---|---|---|---|---|---|\n\
         | S-9001 | a | b | c | C-9000 | `t_one` |\n| S-9002 | a | b | c | C-9001 | none |\n",
    );
    text
}

/// C-3446: the ADR page is one column with no rails. It has the header
/// strip with a Contents button, no contents list, and ends with the
/// comment margin, the composer and the templates a record page ends with.
#[test]
fn adr_page_one_column() {
    let path = adr_path("adr_9102_example");
    let (_repo, server, cookie) = console(&[(path.clone(), t10_fixture("adr/example-adr.md"))]);
    let html = page(&server, &cookie, &path);
    assert!(!html.contains("aria-label=\"Contents\""), "{html}");
    assert!(html.contains("data-act=\"contents.open\""), "{html}");
    let at = |needle: &str| {
        html.find(needle)
            .unwrap_or_else(|| panic!("`{needle}` is not in {html}"))
    };
    assert!(at("class=\"strip\"") > at("<hex-record-header"), "{html}");
    assert!(at("class=\"strip\"") < at("</article>"), "{html}");
    assert!(at("</article>") < at("id=\"margin\""), "{html}");
    assert!(
        at("id=\"margin\"") < at("<hex-composer id=\"composer\""),
        "{html}"
    );
    assert!(
        at("<hex-composer id=\"composer\"") < at("data-template=\"thread-message\""),
        "{html}"
    );
}

/// C-3445: a long record gets the contract index, closed groups with an
/// "Open all groups" button, and the scenario rows past 12 inside one
/// "Show all <n> scenarios" `details`.
#[test]
fn long_record_folds() {
    let path = adr_path("adr_9103_long");
    let source = t10_fixture("adr/adr_long.md");
    let unique = contract_ids(&source).len();
    assert!(unique > 12, "the fixture is a long record");
    let (_repo, server, cookie) = console(&[(path.clone(), source)]);
    let html = page(&server, &cookie, &path);

    let index = section(&html, "aria-label=\"Contract index\"");
    assert!(
        index.contains("tabindex=\"0\""),
        "a focusable scroll region: {index}"
    );
    assert_eq!(index.matches("scope=\"row\"").count(), unique, "{index}");
    assert!(index.contains("Uncovered"), "{index}");

    assert_eq!(html.matches("Open all groups").count(), 1, "{html}");
    let cards = section(&html, "data-block=\"derived-contracts\"");
    let mut folded = 0;
    for part in cards.split("<details class=\"group\"").skip(1) {
        let head = part.split_once('>').map_or("", |(tag, _)| tag);
        assert!(!head.contains("open"), "closed by default: {head}");
        let count: usize = part
            .split_once(" contract")
            .and_then(|(before, _)| before.rsplit('(').next())
            .and_then(|digits| digits.parse().ok())
            .unwrap_or_else(|| panic!("no count in {part}"));
        folded += count;
    }
    assert_eq!(folded, unique, "every card sits in a group: {cards}");

    let scenarios = section(&html, "data-block=\"derived-scenarios\"");
    let total = scenarios.matches("class=\"scenario-row\"").count();
    let label = format!("Show all {total} scenarios");
    let (shown, rest) = scenarios
        .split_once(&label)
        .unwrap_or_else(|| panic!("no `{label}` in {scenarios}"));
    assert!(total > 12, "{scenarios}");
    assert_eq!(
        shown.matches("class=\"scenario-row\"").count(),
        12,
        "{shown}"
    );
    assert_eq!(
        rest.matches("class=\"scenario-row\"").count(),
        total - 12,
        "{rest}"
    );
    let tag = details_around(scenarios, &label);
    assert!(!tag.contains(" open"), "{tag}");
}

/// C-3445: with 12 contracts or fewer every group stays open (no `details`,
/// no "Open all groups") and 12 scenario rows or fewer have no fold; the
/// contract index is there at any size.
#[test]
fn short_record_stays_open() {
    let path = adr_path("adr_9104_small");
    let (_repo, server, cookie) = console(&[(path.clone(), small_adr(12))]);
    let html = page(&server, &cookie, &path);
    assert!(html.contains("aria-label=\"Contract index\""), "{html}");
    assert!(!html.contains("Open all groups"), "{html}");
    assert!(!html.contains("<details class=\"group\""), "{html}");
    assert!(!html.contains("Show all"), "{html}");
    assert_eq!(
        html.matches("class=\"contract-card\"").count(),
        12,
        "{html}"
    );
}

/// C-3446: contract cards render in plans as well.
#[test]
fn plan_renders_contract_cards() {
    let path = ".agents/plans/plan_9105_small.md".to_owned();
    let source = small_adr(3).replacen("# ADR: Small", "# Plan: Small", 1);
    let (_repo, server, cookie) = console(&[(path.clone(), source)]);
    let html = page(&server, &cookie, &path);
    assert_eq!(html.matches("class=\"contract-card\"").count(), 3, "{html}");
}

/// C-3442: each marker is a small `hex-choice` with the control `clarify-<n>`
/// (Accept the recommendation, Other with a textarea), in place of its
/// paragraph; two open markers add "Accept all 2 recommendations" to the
/// overview footer, one marker adds none.
#[test]
fn clarify_markers_are_choices() {
    let path = adr_path("adr_9106_clarify");
    let single = adr_path("adr_9107_clarify_single");
    let (_repo, server, cookie) = console(&[
        (path.clone(), t10_fixture("adr/clarify-markers.md")),
        (single.clone(), t10_fixture("adr/overview-rows.md")),
    ]);
    let html = page(&server, &cookie, &path);
    for (n, question, accept) in [
        (
            1,
            "does the console show the rung as none or hide the wake row?",
            "Accept recommendation: show none",
        ),
        (
            2,
            "which timeout does the wait call use?",
            "Accept recommendation: 9 seconds",
        ),
    ] {
        let at = html
            .find(&format!("<hex-choice id=\"clarify-{n}\""))
            .unwrap_or_else(|| panic!("no hex-choice clarify-{n} in {html}"));
        let end = html
            .get(at..)
            .and_then(|t| t.find("</hex-choice>"))
            .unwrap_or(0);
        let choice = html.get(at..at + end).unwrap_or_default();
        assert!(choice.contains(question), "{choice}");
        assert!(choice.contains(accept), "{choice}");
        assert!(choice.contains("value=\"accept\""), "{choice}");
        assert!(choice.contains("value=\"other\""), "{choice}");
        assert!(choice.contains("<textarea"), "{choice}");
        assert!(
            choice.contains(" data-c=\"\""),
            "an id carries the target: {choice}"
        );
        assert!(
            choice.contains("tabindex=\"-1\""),
            "the jump target: {choice}"
        );
        assert!(choice.contains("type=\"submit\""), "{choice}");
    }
    assert!(
        html.contains("the owner sees why nothing wakes."),
        "the reason is the panel text: {html}"
    );
    assert!(
        !html.contains(">[NEEDS CLARIFICATION"),
        "the marker paragraph is replaced: {html}"
    );
    assert!(
        html.contains("The paragraph between the markers stays text."),
        "{html}"
    );
    let footer = overview(&html);
    assert!(
        footer.contains("data-act=\"clarify.accept-all\""),
        "{footer}"
    );
    assert!(footer.contains("Accept all 2 recommendations"), "{footer}");

    let one = page(&server, &cookie, &single);
    assert!(one.contains("<hex-choice id=\"clarify-1\""), "{one}");
    assert!(!one.contains("clarify.accept-all"), "{one}");
}

/// C-3442: a marker written as a list item is a marker too (the decision
/// records write their open questions that way): it gets its control and the
/// overview row's `#clarify-<n>` link lands on it, while the other items of
/// the list stay.
#[test]
fn clarify_list_markers_are_choices() {
    let path = adr_path("adr_9108_clarify_list");
    let (_repo, server, cookie) = console(&[(path.clone(), t10_fixture("adr/clarify-list.md"))]);
    let html = page(&server, &cookie, &path);
    for n in [1, 2] {
        assert!(
            html.contains(&format!("<hex-choice id=\"clarify-{n}\"")),
            "no hex-choice clarify-{n} in {html}"
        );
    }
    assert!(html.contains("Accept recommendation: show none"), "{html}");
    assert!(html.contains("Accept recommendation: 9 seconds"), "{html}");
    assert!(
        !html.contains("[NEEDS CLARIFICATION"),
        "the marker text is replaced: {html}"
    );
    assert!(html.contains("A plain item stays a plain item."), "{html}");
    assert!(
        overview(&html).contains("Accept all 2 recommendations"),
        "{html}"
    );
}

/// The p95 of 20 renders of the page at `path`, after one warm-up.
fn page_p95_ms(server: &Server, cookie: &str, path: &str) -> f64 {
    page(server, cookie, path);
    let mut samples: Vec<Duration> = (0..20)
        .map(|_| {
            let started = Instant::now();
            page(server, cookie, path);
            started.elapsed()
        })
        .collect();
    samples.sort();
    samples
        .get((samples.len() * 95).div_ceil(100).max(1) - 1)
        .copied()
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0
}

fn report_page(name: &str, fixture: &str) {
    let path = adr_path(&format!("adr_9106_{name}"));
    let (_repo, server, cookie) = console(&[(path.clone(), t10_fixture(fixture))]);
    let p95 = page_p95_ms(&server, &cookie, &path);
    let verdict = if p95 <= 50.0 { "within" } else { "OVER" };
    println!(
        "REPORT {name} {fixture}: p95 {p95:.1} ms (a request, not the render alone), target 50 ms, {verdict}"
    );
}

/// C-3493: the one-column example ADR page renders within 50 ms at p95
/// over 20 requests. Run by the console CI timing job in the release profile.
#[test]
#[ignore = "report only: release profile, run by the console CI timing job"]
fn render_example_adr() {
    report_page("render_example_adr", "adr/example-adr.md");
}

/// C-3493: the same for `adr_long`.
#[test]
#[ignore = "report only: release profile, run by the console CI timing job"]
fn render_adr_long() {
    report_page("render_adr_long", "adr/adr_long.md");
}

/// C-3440: the Superseded banner links the successor when its file is beside
/// the record, and names a successor that has no file as plain text.
#[test]
fn superseded_banner_links_its_successor() {
    let adr = |status: &str, by: &str| {
        format!(
            "# ADR: Old\n\n## Metadata\n\n**Status:** {status}\n**Date:** 2026-12-05\n\
             **Superseded By:** {by}\n\n## Context\n\nText.\n"
        )
    };
    let (old, new) = (adr_path("adr_9201_old"), adr_path("adr_9202_new"));
    let (gone, kept) = (adr_path("adr_9203_gone"), adr_path("adr_9204_missing"));
    let (_repo, server, cookie) = console(&[
        (old.clone(), adr("Superseded", "adr_9202")),
        (new.clone(), "# ADR: New\n".to_owned()),
        (kept.clone(), adr("Superseded", "adr_9299")),
        (gone.clone(), adr("Accepted", "N/A")),
    ]);
    let banner = |path: &str| {
        let html = page(&server, &cookie, path);
        let at = html.find("class=\"banner\"");
        at.and_then(|at| html.get(at..))
            .and_then(|tail| tail.split("</p>").next())
            .map(str::to_owned)
    };
    let linked = banner(&old).unwrap_or_else(|| panic!("no banner"));
    assert!(
        linked.contains(&format!("<a href=\"/r/{new}\">")),
        "the successor is a link: {linked}"
    );
    let plain = banner(&kept).unwrap_or_else(|| panic!("no banner"));
    assert!(
        plain.contains("adr_9299") && !plain.contains("<a "),
        "a successor with no file stays text: {plain}"
    );
    assert_eq!(banner(&gone), None, "N/A names no successor");
}

/// An ADR whose `## Considered Options` holds a choice `pick` of `count`
/// options with no authored ids, then `tail`.
fn many_options(count: usize, tail: &str) -> String {
    let mut text = String::from(
        "# ADR: Many\n\n## Metadata\n\n**Status:** Proposed\n**Date:** 2026-12-05\n\n\
         ## Considered Options\n\n::::choice{#pick label=\"Pick one\"}\n",
    );
    text.extend(
        (1..=count)
            .map(|n| format!(":::option{{value=o{n} label=\"Opt {n}\"}}\nSum {n}.\n:::\n\n")),
    );
    text.push_str("::::\n\n");
    text.push_str(tail);
    text
}

/// A matrix naming `pick` whose columns are the option values of `many_options(count, _)`.
fn matrix_of(count: usize) -> String {
    let values: Vec<String> = (1..=count).map(|n| format!("o{n}")).collect();
    let scores = vec!["3"; count];
    format!(
        ":::matrix{{#mx for=pick}}\n\n| Criterion | Weight | {} |\n|---|---|{}\n| Cost | 1.0 | {} |\n\n:::\n",
        values.join(" | "),
        "---|".repeat(count),
        scores.join(" | ")
    )
}

/// The opening tag of the `hex-choice` `pick` on `page`.
fn pick_tag(page: &str) -> String {
    let at = page
        .find("<hex-choice")
        .unwrap_or_else(|| panic!("no hex-choice in {page}"));
    let tail = page.get(at..).unwrap_or_default();
    tail.get(..=tail.find('>').unwrap_or(0))
        .unwrap_or_default()
        .to_owned()
}

/// C-3427, C-3420: a choice of 6 to 9 options hands Compare the id of the
/// matrix that names it (`for=<choice id>`); with no such matrix, or with 5
/// options or fewer, there is no such handover and Compare links the list.
#[test]
fn compare_links_the_matrix_that_names_the_choice() {
    let with = adr_path("adr_9210_matrix");
    let without = adr_path("adr_9211_no_matrix");
    let small = adr_path("adr_9212_small");
    let (_repo, server, cookie) = console(&[
        (with.clone(), many_options(7, &matrix_of(7))),
        (without.clone(), many_options(7, "")),
        (small.clone(), many_options(4, &matrix_of(4))),
    ]);
    let html = page(&server, &cookie, &with);
    let tag = pick_tag(&html);
    assert!(tag.contains(" data-matrix=\"x-mx\""), "{tag}");
    assert!(
        html.contains("<hex-matrix") && html.contains(" id=\"x-mx\""),
        "{html}"
    );
    let tag = pick_tag(&page(&server, &cookie, &without));
    assert!(!tag.contains("data-matrix"), "{tag}");
    let tag = pick_tag(&page(&server, &cookie, &small));
    assert!(!tag.contains("data-matrix"), "{tag}");
}

/// C-3420 (the record's current text): without an authored id, the options of
/// the first choice under an ADR's `## Considered Options` carry the anchors
/// `option-<n>`; a later choice keeps `x-<choice id>-<n>`-style anchors.
#[test]
fn first_choice_under_considered_options_anchors_option_n() {
    let path = adr_path("adr_9213_anchors");
    let later = "## Other\n\n::::choice{#later label=\"Later\"}\n\
        :::option{value=l1 label=\"L1\"}\nSum.\n:::\n\n:::option{value=l2 label=\"L2\"}\nSum.\n:::\n::::\n";
    let (_repo, server, cookie) = console(&[(path.clone(), many_options(3, later))]);
    let html = page(&server, &cookie, &path);
    for n in 1..=3 {
        assert!(
            html.contains(&format!("<hex-option value=\"o{n}\" id=\"option-{n}\"")),
            "option {n}: {html}"
        );
    }
    assert!(
        !html.contains("<hex-option value=\"l1\" id=\"option-"),
        "a choice outside Considered Options: {html}"
    );
    assert_eq!(duplicate_ids(&html), Vec::<String>::new(), "{html}");
}
