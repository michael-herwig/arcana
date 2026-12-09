//! Contract tests of component set II's relations and records overview: the
//! relations view over a pipeline, the review-state strip of a plan and the
//! related-record entries. The overview's browser behaviour is a Playwright
//! test (`e2e/records.spec.ts`).

use hex::console::model::Severity;
use hex::console::render::lint;
use sha2::{Digest, Sha256};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, block_on, http_client, t10_dir, t10_fixture};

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

/// Position of `needle` in `haystack`, failing the test with the page when absent.
fn at(haystack: &str, needle: &str) -> usize {
    haystack
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is not in the page: {haystack}"))
}

/// `relations of=pipe-q5 view=trace` walks pipeline,
/// plan, contracts, ADRs, discussion and goal in that order; research reads
/// "no link recorded"; the ADR named only by the plan's file name is
/// labelled "inferred" and the ADR the plan names is not.
#[test]
fn relations_trace_fixture() {
    let repo = TempRepo::new();
    repo.copy_tree(&t10_dir().join("records").join("probes-plan"));
    repo.commit_all("probes plan");
    let server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    let cookie = session_cookie(&server);
    let (status, page) = get_html(&server, &cookie, "/r/docs/trace.md");
    assert_eq!(status, 200, "{page}");

    let hops = [
        "Pipeline",
        "Plan",
        "Contracts",
        "ADRs",
        "Discussion",
        "Goal",
    ];
    let mut from = 0;
    for hop in hops {
        let found = page
            .get(from..)
            .and_then(|rest| rest.find(hop))
            .unwrap_or_else(|| panic!("hop `{hop}` is missing or out of order in {page}"));
        from += found + hop.len();
    }
    assert!(
        page.contains("no link recorded"),
        "research has no link: {page}"
    );

    let inferred = at(&page, "inferred");
    let runner = at(&page, "<code>adr_0102");
    let contracts = at(&page, "<code>adr_0101");
    assert!(
        runner.abs_diff(inferred) < contracts.abs_diff(inferred),
        "`inferred` labels the file-name edge to adr_0102, not adr_0101"
    );
}

fn branch_review_path(branch: &str) -> String {
    let slug = branch.replace('/', "-");
    let digest = Sha256::digest(branch.as_bytes());
    let first = digest
        .first_chunk::<4>()
        .copied()
        .map_or(0, u32::from_be_bytes);
    let h8 = format!("{first:08x}");
    format!(".agents/reviews/review_{slug}-{h8}.md")
}

fn review_state_plan(title: &str) -> String {
    format!(
        "# Plan: {title}\n\n## Status\n\n- State:   review\n- Tier:    high\n\
         - Tier-grammar: 5\n- Updated: 2026-12-06\n- Next:    /hex-review\n\n---\n\n\
         ## Overview\n\n**Status:** In Review\n**Date:** 2026-12-06\n"
    )
}

/// A plan at State review whose branch has no review record
/// shows "no review record"; the plan whose branch has one does not.
#[test]
fn records_no_review_chip() {
    let repo = TempRepo::new();
    repo.write(
        ".agents/plans/plan_without_review.md",
        &review_state_plan("without review"),
    );
    repo.write(
        ".agents/plans/plan_with_review.md",
        &review_state_plan("with review"),
    );
    repo.write(
        &branch_review_path("hex/plan-with-review"),
        &t10_fixture("common/review-ok.md"),
    );
    repo.commit_all("plans at review");
    let server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    let cookie = session_cookie(&server);
    let (status, page) = get_html(&server, &cookie, "/records?status=open");
    assert_eq!(status, 200, "{page}");

    let row = |anchor: &str| -> String {
        let start = at(&page, anchor);
        let body = page.get(start + anchor.len()..).unwrap_or_default();
        let end = body.find("rec-plan-").unwrap_or(body.len());
        body.get(..end).unwrap_or_default().to_owned()
    };
    let without = row("rec-plan-plan-without-review");
    let with = row("rec-plan-plan-with-review");
    assert!(without.contains("no review record"), "{without}");
    assert!(!with.contains("no review record"), "{with}");
}

/// A `**Related…:**` entry that names a record without a Markdown
/// link is `relation-link`, a warning; a linked entry is not. A research
/// note dated 2026-12-05 or later with no `**Feeds:**` line is
/// `research-feeds`, a warning; an older note and a note with a line are not.
#[test]
fn lint_relation_hygiene() {
    let rules = |name: &str| -> Vec<(String, Severity, u32)> {
        lint(&t10_fixture(&format!("records/{name}")))
            .into_iter()
            .filter_map(|f| Some((f.rule?, f.severity, f.line)))
            .collect()
    };
    let bare = rules("../common/rules/relation-link.md");
    assert_eq!(bare.len(), 1, "only the bare entry warns: {bare:?}");
    assert_eq!(
        bare.first()
            .map(|(rule, severity, _)| (rule.as_str(), *severity)),
        Some(("relation-link", Severity::Warning))
    );
    let missing = rules("../common/rules/research-feeds.md");
    assert_eq!(
        missing
            .first()
            .map(|(rule, severity, _)| (rule.as_str(), *severity)),
        Some(("research-feeds", Severity::Warning)),
        "{missing:?}"
    );
    assert_eq!(rules("research-feeds-old.md"), []);
    assert_eq!(rules("research-feeds-ok.md"), []);
}
