//! Contract tests of component set II's black-box review: the review
//! directives and evidence model, the staleness of a review record, and the
//! confidence grid. The record-detection and rule-field tests are in
//! `console_t10_grammar.rs`; the page behaviour is a Playwright test
//! (`e2e/review.spec.ts`).

use hex::console::model::Severity;
use hex::console::render::lint;
use serde_json::Value;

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

const REVIEW: &str = ".agents/reviews/review_feat-x-1a2b3c4d.md";

/// A repository with two commits that touch `src/lib.rs`: its base and head.
/// The base holds the test files the evidence names, one note under `.agents/`
/// that names a test no test file does, and no review record.
struct Branch {
    repo: TempRepo,
    base: String,
    head: String,
}

fn repo() -> Branch {
    let repo = TempRepo::new();
    repo.write(
        "crates/hex-gate/tests/origin.rs",
        "fn pair_null_origin_without_navigate_refused() {}\n",
    );
    repo.write("e2e/gate-probe.spec.ts", "// p-g1.json 2-file-page\n");
    repo.write(
        "crates/hex-gate/tests/state.rs",
        "fn state_route_answers_ok() {}\n",
    );
    repo.write(
        ".agents/notes.md",
        "only_named_in_agents_notes is a note, not a test\n",
    );
    repo.write("src/lib.rs", "pub fn one() {}\n");
    let base = repo.commit_all("base");
    repo.write("src/lib.rs", "pub fn two() {}\n");
    let head = repo.commit_all("head");
    Branch { repo, base, head }
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

impl Branch {
    /// The fixture `rel` with its commits (`@BASE@`, `@HEAD@` and the ones
    /// the worked example names) swapped for this repository's.
    fn text(&self, rel: &str) -> String {
        t10_fixture(rel)
            .replace("@BASE@", short(&self.base))
            .replace("0641ad8", short(&self.base))
            .replace("@HEAD@", short(&self.head))
            .replace("981bc91", short(&self.head))
            .replace("549a7c0", short(&self.head))
    }

    /// `hex lint --json` on `rel`: the exit code and the findings as
    /// (rule, line).
    fn lint(&self, rel: &str) -> (Option<i32>, Vec<(String, u64)>) {
        let output = hex_command()
            .arg("--root")
            .arg(self.repo.root())
            .current_dir(self.repo.root())
            .args(["lint", "--json", rel])
            .output()
            .unwrap_or_else(|error| panic!("hex lint: {error}"));
        let doc: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("hex lint --json is not JSON: {error}"));
        let findings = doc
            .pointer("/files/0/findings")
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("no findings array in {doc}"))
            .iter()
            .map(|finding| {
                (
                    finding["rule"].as_str().unwrap_or_default().to_owned(),
                    finding["line"].as_u64().unwrap_or_default(),
                )
            })
            .collect();
        (output.status.code(), findings)
    }

    /// The review page of `rel`, from a console started now.
    fn review_page(&self, rel: &str) -> String {
        let server = Server::start(&self.repo, &[]).unwrap_or_else(|error| panic!("{error}"));
        let cookie = session_cookie(&server);
        let (status, body) = get_html(&server, &cookie, &format!("/r/{rel}/review"));
        assert_eq!(status, 200, "{body}");
        body
    }
}

fn line_of(text: &str, needle: &str) -> u64 {
    let at = text
        .lines()
        .position(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("`{needle}` is not in the record"));
    u64::try_from(at + 1).unwrap_or_default()
}

/// Program names a review must never start: shells, interpreters, build and
/// test runners. Each gets a shim that records itself and fails.
#[cfg(unix)]
const DECOYS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "env",
    "cargo",
    "npm",
    "npx",
    "node",
    "python3",
    "python",
    "task",
    "playwright",
    "make",
    "timeout",
];

/// A directory of recording shims: `git` logs its argv then runs the real
/// one; every decoy logs and exits 127. The log holds one line per start,
/// the program name then each argument, separated by 0x1f.
#[cfg(unix)]
struct Shims {
    dir: tempfile::TempDir,
    log: std::path::PathBuf,
}

#[cfg(unix)]
impl Shims {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("a temp dir: {error}"));
        let log = dir.path().join("starts.log");
        let real_git = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|entry| entry.join("git"))
            .find(|candidate| candidate.is_file())
            .unwrap_or_else(|| panic!("git is on PATH"));
        let record = |name: &str| {
            format!(
                "printf '%s' '{name}' >> '{log}'\nfor a in \"$@\"; do printf '\\037%s' \"$a\" >> '{log}'; done\nprintf '\\n' >> '{log}'\n",
                log = log.display()
            )
        };
        let mut shims = vec![(
            "git",
            format!(
                "#!/bin/sh\n{}exec '{}' \"$@\"\n",
                record("git"),
                real_git.display()
            ),
        )];
        for name in DECOYS {
            shims.push((name, format!("#!/bin/sh\n{}exit 127\n", record(name))));
        }
        for (name, body) in shims {
            let path = dir.path().join(name);
            std::fs::write(&path, body).unwrap_or_else(|error| panic!("{name}: {error}"));
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .unwrap_or_else(|error| panic!("{name}: {error}"));
        }
        Self { dir, log }
    }

    /// The shim directory ahead of the inherited `PATH`.
    fn path(&self) -> std::ffi::OsString {
        let inherited = std::env::var_os("PATH").unwrap_or_default();
        std::env::join_paths(
            std::iter::once(self.dir.path().to_owned()).chain(std::env::split_paths(&inherited)),
        )
        .unwrap_or_else(|error| panic!("PATH joins: {error}"))
    }

    /// Every start so far: (program, arguments).
    fn starts(&self) -> Vec<(String, Vec<String>)> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(|line| {
                let mut parts = line.split('\x1f').map(str::to_owned);
                (parts.next().unwrap_or_default(), parts.collect())
            })
            .collect()
    }
}

/// True when `argv` is one of the git calls of the review code: a revision
/// only after `--end-of-options`, a search term only after `-e`, paths only
/// after `--`.
#[cfg(unix)]
fn fixed_git_argv(argv: &[String]) -> bool {
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    // The runner puts `-C <root>` before the verb.
    let words = match words.as_slice() {
        ["-C", _, rest @ ..] => rest,
        all => all,
    };
    match words {
        ["rev-parse", "--verify", "--quiet", "--end-of-options", spec] => {
            spec.ends_with("^{commit}")
        }
        [
            "diff",
            "--numstat" | "--name-only",
            "-z",
            "--end-of-options",
            range,
            "--",
        ] => range.contains(".."),
        ["merge-base", "--is-ancestor", "--end-of-options", _, _]
        | ["grep", "-F", "-q", "-e", _, _, "--", ..] => true,
        _ => false,
    }
}

/// There is no `hex review check`
/// verb to run an example or a `cmd`.
#[test]
fn review_check_verb_is_absent() {
    let fixture = repo();
    let output = hex_command()
        .arg("--root")
        .arg(fixture.repo.root())
        .current_dir(fixture.repo.root())
        .args(["review", "check"])
        .output()
        .unwrap_or_else(|error| panic!("hex review check: {error}"));
    assert_ne!(output.status.code(), Some(0), "the verb must not exist");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("check"),
        "an unknown subcommand is named: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// `hex lint` of a review record starts no
/// process but `git`, and each git start has a fixed argv, never a shell. The
/// `cmd` and `test` values of the record are data.
#[cfg(unix)]
#[test]
fn lint_starts_only_fixed_git() {
    let fixture = repo();
    fixture
        .repo
        .write(REVIEW, &fixture.text("review/test-name.md"));
    fixture.repo.commit_all("review record");
    let shims = Shims::new();
    let output = hex_command()
        .env("PATH", shims.path())
        .arg("--root")
        .arg(fixture.repo.root())
        .current_dir(fixture.repo.root())
        .args(["lint", "--json", REVIEW])
        .output()
        .unwrap_or_else(|error| panic!("hex lint: {error}"));
    assert!(
        serde_json::from_slice::<Value>(&output.stdout).is_ok(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (program, argv) in shims.starts() {
        assert_eq!(program, "git", "only git may start, got {program} {argv:?}");
        assert!(fixed_git_argv(&argv), "git argv is not fixed: {argv:?}");
    }
}

/// A `planned` pass, a `ran` result of unknown, an
/// executed example with no `at` and a record with no `not-verified` block are
/// two `evidence-result`, `example-executed-fields` and `not-verified-count`;
/// the check fails.
#[test]
fn lint_review_rules() {
    let fixture = repo();
    fixture
        .repo
        .write(REVIEW, &fixture.text("review/lint-rules.md"));
    let (code, findings) = fixture.lint(REVIEW);
    let mut slugs: Vec<String> = findings.into_iter().map(|(slug, _)| slug).collect();
    slugs.sort();
    assert_eq!(
        slugs,
        [
            "evidence-result",
            "evidence-result",
            "example-executed-fields",
            "not-verified-count"
        ]
    );
    assert_eq!(code, Some(1));

    let in_process: Vec<Severity> = lint(&t10_fixture("review/lint-rules.md"))
        .into_iter()
        .map(|finding| finding.severity)
        .collect();
    assert!(in_process.contains(&Severity::Error), "{in_process:?}");
}

/// The worked example lints with no
/// finding; its view has one breaking card, a probe cell that reads "pass,
/// author's claim, run at <commit>", a black-box cell that reads "planned,
/// not run", and the pill "1 not verified" though `nv-1` has no `covers`.
#[test]
fn worked_example_review() {
    let fixture = repo();
    fixture
        .repo
        .write(REVIEW, &fixture.text("review/worked-example.md"));
    fixture.repo.commit_all("review record");

    assert_eq!(fixture.lint(REVIEW), (Some(0), vec![]));

    let html = fixture.review_page(REVIEW);
    assert!(html.contains("1 not verified"), "{html}");
    assert!(html.contains("breaking"), "{html}");
    let at = short(&fixture.head);
    assert!(
        html.contains(&format!("pass, author&#39;s claim, run at {at}")),
        "{html}"
    );
    assert!(html.contains("planned, not run"), "{html}");
}

/// A `cited` test whose name occurs only in `.agents/**` and
/// the record, and one given as a `Test:` body line that no file names, are
/// `test-not-found`; a test a test file names is not. No command runs.
#[test]
fn lint_test_name_check() {
    let fixture = repo();
    let text = fixture.text("review/test-name.md");
    fixture.repo.write(REVIEW, &text);
    fixture.repo.commit_all("review record");

    let (_, findings) = fixture.lint(REVIEW);
    assert_eq!(
        findings,
        [
            ("test-not-found".to_owned(), line_of(&text, "#ev-note")),
            ("test-not-found".to_owned(), line_of(&text, "#ev-body")),
        ]
    );
}

/// The firing fixture of `test-not-found`, which needs the
/// repository, and a declared `blackbox` glob that selects the files searched.
#[test]
fn lint_test_not_found_fixture_and_declared_globs() {
    let fixture = repo();
    fixture
        .repo
        .write(REVIEW, &fixture.text("common/rules/test-not-found.md"));
    fixture.repo.commit_all("review record");
    let (code, findings) = fixture.lint(REVIEW);
    let slugs: Vec<&str> = findings.iter().map(|(slug, _)| slug.as_str()).collect();
    assert_eq!(slugs, ["test-not-found"]);
    assert_eq!(code, Some(1));

    // A name that only a file outside the declared globs holds is not found.
    let text = fixture
        .text("common/rules/test-not-found.md")
        .replace("name_no_file_has", "state_route_answers_ok");
    fixture.repo.write(REVIEW, &text);
    assert_eq!(fixture.lint(REVIEW), (Some(0), vec![]));
    fixture.repo.write(
        ".agents/surfaces.toml",
        "schema_version = 1\n[[surface]]\nname = \"cli\"\nkind = \"cli\"\nblackbox = [\"e2e/**\"]\n",
    );
    let (_, findings) = fixture.lint(REVIEW);
    let slugs: Vec<&str> = findings.iter().map(|(slug, _)| slug.as_str()).collect();
    assert_eq!(
        slugs,
        ["test-not-found"],
        "the glob excludes crates/**/tests"
    );
}

/// With a `surfaces.toml` an undeclared `surface` is a warning; with
/// none it is free text.
#[test]
fn lint_surface_unknown() {
    let fixture = repo();
    fixture
        .repo
        .write(REVIEW, &fixture.text("common/rules/surface-unknown.md"));
    assert_eq!(fixture.lint(REVIEW), (Some(0), vec![]));
    fixture.repo.write(
        ".agents/surfaces.toml",
        "schema_version = 1\n[[surface]]\nname = \"cli\"\nkind = \"cli\"\nrun_allow = [\"cargo test\"]\n",
    );
    let (code, findings) = fixture.lint(REVIEW);
    let slugs: Vec<&str> = findings.iter().map(|(slug, _)| slug.as_str()).collect();
    assert_eq!(slugs, ["surface-unknown"]);
    assert_eq!(code, Some(0), "a warning never fails the check");
    fixture.repo.write(
        ".agents/surfaces.toml",
        "schema_version = 9\n[[surface]]\nname = \"cli\"\nkind = \"cli\"\n",
    );
    assert_eq!(
        fixture.lint(REVIEW),
        (Some(0), vec![]),
        "a refused file declares nothing"
    );
}

/// A `test` value of `--output=/tmp/x; rm -rf .` is
/// `test-value` and nothing else, so no name search ran with it.
#[test]
fn lint_hostile_test_value() {
    let fixture = repo();
    fixture
        .repo
        .write(REVIEW, &fixture.text("review/hostile-test.md"));
    fixture.repo.commit_all("review record");
    let (_, findings) = fixture.lint(REVIEW);
    let slugs: Vec<&str> = findings.iter().map(|(slug, _)| slug.as_str()).collect();
    assert_eq!(slugs, ["test-value"]);
    assert!(
        fixture.repo.root().join("src/lib.rs").exists(),
        "the value was never run"
    );
}

/// A review record at Head H is not `stale` after one commit
/// that touches only the record, and is `stale` after one that touches `src/`.
#[test]
fn review_staleness() {
    let fixture = repo();
    fixture.repo.write(REVIEW, &fixture.text("review/stale.md"));
    fixture.repo.commit_all("review record");
    assert_eq!(
        fixture.review_page(REVIEW).matches("stale").count(),
        0,
        "a commit of the record alone never stales it"
    );

    fixture.repo.write("src/lib.rs", "pub fn three() {}\n");
    fixture.repo.commit_all("source changes");
    assert!(
        fixture.review_page(REVIEW).contains("stale"),
        "a commit that touches src/ stales the record"
    );
}

/// A `ran` pass at an ancestor of Head with `src/` changed
/// since reads "run at an older commit" and does not qualify, so its change is
/// listed under Not verified; for a change with a `ci` fail and a `ci` pass at
/// Head the grid cell shows the fail.
#[test]
fn confidence_precedence() {
    let fixture = repo();
    let text = fixture
        .text("review/precedence.md")
        .replace("@OLD@", short(&fixture.base));
    fixture.repo.write(REVIEW, &text);
    fixture.repo.commit_all("review record");

    let html = fixture.review_page(REVIEW);
    let grid_at = html
        .find("Confidence")
        .unwrap_or_else(|| panic!("no confidence grid in {html}"));
    let not_verified_at = html
        .find("Not verified")
        .unwrap_or_else(|| panic!("no Not verified section in {html}"));
    let grid = html
        .get(grid_at..)
        .and_then(|tail| tail.get(..tail.find("Not verified").unwrap_or(tail.len())))
        .unwrap_or_default();
    assert!(grid.contains("run at an older commit"), "{grid}");
    assert!(grid.contains("fail"), "a fail dominates the cell: {grid}");
    let listed = html.get(not_verified_at..).unwrap_or_default();
    assert!(
        listed.contains("Old route"),
        "an older pass never qualifies: {listed}"
    );
}

/// The review view starts no process but `git`, and every
/// git start of the view has a fixed argv; the baseline is the plain record
/// view of the same file, whose own git calls are not the review's.
#[cfg(unix)]
#[test]
fn review_view_starts_only_fixed_git() {
    let fixture = repo();
    fixture
        .repo
        .write(REVIEW, &fixture.text("review/worked-example.md"));
    fixture.repo.commit_all("review record");
    let shims = Shims::new();
    let server = Server::start_with_env(&fixture.repo, &[], &[("PATH", shims.path().as_os_str())])
        .unwrap_or_else(|error| panic!("{error}"));
    let cookie = session_cookie(&server);
    let (status, _) = get_html(&server, &cookie, &format!("/r/{REVIEW}"));
    assert_eq!(status, 200);
    let baseline = shims.starts();
    let (status, body) = get_html(&server, &cookie, &format!("/r/{REVIEW}/review"));
    assert_eq!(status, 200, "{body}");
    let fresh: Vec<_> = shims.starts().into_iter().skip(baseline.len()).collect();
    assert!(
        fresh.iter().any(|(_, argv)| fixed_git_argv(argv)),
        "the review view asks git: {fresh:?}"
    );
    for (program, argv) in &fresh {
        assert_eq!(program, "git", "only git may start, got {program} {argv:?}");
        assert!(
            fixed_git_argv(argv) || baseline.iter().any(|(_, known)| known == argv),
            "git argv is not fixed: {argv:?}"
        );
    }
}

/// A review record over `base..head` naming one interface change on the `cli`
/// surface.
fn reading_record(base: &str, head: &str) -> String {
    format!(
        "# Review: reading order\n\n## Black-box review\n\n- Base: `{}`\n- Head: `{}`\n\n\
         One flag is added.\n\n::::interface-change[Run]{{#ic-run surface=cli kind=added}}\n\
         A flag.\n::::\n",
        short(base),
        short(head)
    )
}

const SURFACES: &str = "schema_version = 1\n\
    [[surface]]\nname = \"cli\"\nkind = \"cli\"\npaths = [\"src/cli.rs\"]\n\
    [[surface]]\nname = \"wire\"\nkind = \"wire\"\npaths = [\"src/wire.rs\"]\n";

/// The text of `html` from the element `id` to the next `</section>`, or to
/// the end of the header strip for `review-header`.
fn section<'a>(html: &'a str, id: &str) -> &'a str {
    let at = html
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("no section {id} in {html}"));
    let tail = html.get(at..).unwrap_or_default();
    let end = if id == "review-header" {
        "</hex-record-header>"
    } else {
        "</section>"
    };
    tail.get(..tail.find(end).unwrap_or(tail.len()))
        .unwrap_or_default()
}

/// Sections 5 and 6 of a review record with a declaration: the changed
/// files with their line counts, ordered by surface kind (wire before cli, a
/// file with no surface last); the files inside a declared surface that no
/// block names are Unaccounted.
#[test]
fn review_reading_order_and_unaccounted() {
    let fixture = repo();
    fixture.repo.write("src/cli.rs", "a\nb\nc\n");
    fixture.repo.write("src/wire.rs", "w\n");
    let head = fixture.repo.commit_all("surfaces change");
    fixture.repo.write(".agents/surfaces.toml", SURFACES);
    fixture
        .repo
        .write(REVIEW, &reading_record(&fixture.base, &head));
    fixture.repo.commit_all("review record");

    let html = fixture.review_page(REVIEW);
    let order = section(&html, "rv-files");
    let at = |needle: &str| {
        order
            .find(needle)
            .unwrap_or_else(|| panic!("`{needle}` is not in {order}"))
    };
    assert!(
        at("<code>src/wire.rs</code> +1 -0") < at("<code>src/cli.rs</code> +3 -0"),
        "wire reads before cli: {order}"
    );
    assert!(
        at("<code>src/cli.rs</code>") < at("<code>src/lib.rs</code> +1 -1"),
        "a file with no surface reads last: {order}"
    );
    assert!(!order.contains("No surface declaration"), "{order}");
    let loose = section(&html, "rv-unaccounted");
    assert!(loose.contains("<code>src/wire.rs</code>"), "{loose}");
    assert!(
        !loose.contains("src/cli.rs"),
        "a block names the cli surface: {loose}"
    );
}

/// With no declaration the reading order says so, keeps the
/// changed-file order, offers the contract-file hint, and adds no section 6.
#[test]
fn review_reading_order_without_a_declaration() {
    let fixture = repo();
    fixture.repo.write("api/openapi.yaml", "openapi: 3\n");
    let head = fixture.repo.commit_all("a contract file changes");
    fixture
        .repo
        .write(REVIEW, &reading_record(&fixture.base, &head));
    fixture.repo.commit_all("review record");

    let html = fixture.review_page(REVIEW);
    let order = section(&html, "rv-files");
    assert!(order.contains("No surface declaration"), "{order}");
    assert!(
        order.contains("Files that look like interface contracts changed"),
        "{order}"
    );
    assert!(
        order.contains("<code>api/openapi.yaml</code> +1 -0"),
        "{order}"
    );
    assert!(!html.contains("rv-unaccounted"), "{html}");
}

/// A `surfaces.toml` the console refuses (here a newer
/// `schema_version`) shows its notice in the header and declares nothing.
#[test]
fn review_shows_the_refused_surfaces_notice() {
    let fixture = repo();
    fixture.repo.write(
        ".agents/surfaces.toml",
        "schema_version = 9\n[[surface]]\nname = \"cli\"\nkind = \"cli\"\n",
    );
    fixture
        .repo
        .write(REVIEW, &reading_record(&fixture.base, &fixture.head));
    fixture.repo.commit_all("review record");
    let html = fixture.review_page(REVIEW);
    let header = section(&html, "review-header");
    assert!(
        header.contains("surfaces.toml has a newer schema_version than this console reads."),
        "{header}"
    );
    assert!(html.contains("No surface declaration"), "{html}");

    let clean = repo();
    clean
        .repo
        .write(REVIEW, &reading_record(&clean.base, &clean.head));
    clean.repo.commit_all("review record");
    assert!(
        !clean.review_page(REVIEW).contains("surfaces.toml"),
        "no file, no notice"
    );
}

/// A plan target shows its State beside its
/// kind, sections 0 to 4, and neither section 5 nor section 6, with or
/// without a declaration.
#[test]
fn plan_review_shows_state_and_no_file_sections() {
    let fixture = repo();
    let plan = ".agents/plans/plan_probes.md";
    fixture.repo.write(
        plan,
        "# Plan: probes\n\n## Status\n\n- State:   executing\n- Tier:    high\n\n---\n\n\
         ## Interface changes\n\nOne flag is added.\n\n\
         ::::interface-change[Run]{#ic-run surface=cli kind=added}\nA flag.\n::::\n",
    );
    fixture.repo.write(".agents/surfaces.toml", SURFACES);
    fixture.repo.commit_all("plan");
    let html = fixture.review_page(plan);
    let header = section(&html, "review-header");
    assert!(header.contains("State: executing"), "{header}");
    assert!(header.contains(">plan<"), "{header}");
    for id in ["rv-changes", "rv-grid", "rv-unverified"] {
        assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
    }
    for gone in ["rv-files", "rv-unaccounted", "Reading order"] {
        assert!(!html.contains(gone), "a plan has no `{gone}`: {html}");
    }
}
