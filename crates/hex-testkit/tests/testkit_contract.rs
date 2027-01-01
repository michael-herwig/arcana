//! Contract tests for fixtures, oracles, the comparison and the shape of the
//! scenario catalogue.

use std::collections::HashSet;
use std::path::PathBuf;

use hex_testkit::fixture::{FixtureSpec, RepoKind, Step};
use hex_testkit::scenarios::{self, ProbeDivergence, all};
use hex_testkit::{
    ABSENT, BINARY_INVOCATION, Divergence, Fixture, Implementation, Invocation, Isolation, Mask,
    Mode, Oracle, Outcome, Probe, Program, Scenario, check, compare, compare_probe, read_probe,
};
use serde_json::Value;

fn committed() -> FixtureSpec {
    FixtureSpec {
        kind: RepoKind::Git,
        root_subdir: None,
        steps: vec![
            Step::Commit {
                message: "chore: first".into(),
                files: vec![("a.txt".into(), "one\n".into())],
            },
            Step::Commit {
                message: "chore: second".into(),
                files: vec![("b.txt".into(), "two\n".into())],
            },
        ],
    }
}

fn not_git() -> FixtureSpec {
    FixtureSpec {
        kind: RepoKind::NotGit,
        root_subdir: None,
        steps: Vec::new(),
    }
}

fn invocation(mode: Mode) -> Invocation {
    Invocation::new("status", &["--root", "{root}", "status"], mode)
}

fn scenario(name: &str, spec: FixtureSpec, mode: Mode) -> Scenario {
    Scenario::new(name, spec, vec![invocation(mode)])
}

fn out(code: i32, stdout: &str) -> Outcome {
    Outcome {
        code,
        stdout: stdout.into(),
        stderr: String::new(),
    }
}

// ---- fixtures ----

#[test]
fn c005_the_same_scenario_built_twice_has_the_same_head_sha() {
    let first = Fixture::build(&committed()).expect("build");
    let second = Fixture::build(&committed()).expect("build");
    let sha = first.head_sha().expect("git");
    assert!(sha.is_some());
    assert_eq!(sha, second.head_sha().expect("git"));
}

#[test]
fn c005_identity_and_dates_are_pinned() {
    let fixture = Fixture::build(&committed()).expect("build");
    let log = std::process::Command::new("git")
        .args([
            "log",
            "-1",
            "--format=%an|%ae|%ad|%cn|%ce|%cd",
            // raw, not iso-strict: git 2.56 writes a UTC offset as Z where 2.43 writes +00:00.
            "--date=raw",
        ])
        .current_dir(fixture.root())
        .env_clear()
        .envs(fixture.env())
        .output()
        .expect("git log");
    assert!(log.status.success());
    assert_eq!(
        String::from_utf8_lossy(&log.stdout).trim(),
        "Hex Fixture|fixture@hex.invalid|1767225600 +0000|\
         Hex Fixture|fixture@hex.invalid|1767225600 +0000"
    );
}

#[test]
fn c005_home_and_git_configuration_are_isolated_inside_the_base_directory() {
    let fixture = Fixture::build(&committed()).expect("build");
    let env: std::collections::HashMap<String, String> = fixture.env().into_iter().collect();
    assert!(fixture.home().starts_with(fixture.base()));
    assert!(fixture.root().starts_with(fixture.base()));
    assert_eq!(env.get("HOME").map(String::as_str), fixture.home().to_str());
    assert_eq!(
        env.get("GIT_CONFIG_NOSYSTEM").map(String::as_str),
        Some("1")
    );
    let global = PathBuf::from(
        env.get("GIT_CONFIG_GLOBAL")
            .expect("GIT_CONFIG_GLOBAL is set"),
    );
    assert!(global.starts_with(fixture.home()));
}

#[test]
fn c005_the_base_directory_is_removed_on_drop() {
    let fixture = Fixture::build(&committed()).expect("build");
    let base = fixture.base().to_path_buf();
    assert!(base.is_dir());
    drop(fixture);
    assert!(!base.exists(), "{} survived the drop", base.display());
}

#[test]
fn c005_a_not_git_fixture_has_no_repository() {
    let fixture = Fixture::build(&not_git()).expect("build");
    assert!(!fixture.root().join(".git").exists());
    assert_eq!(
        fixture.head_sha().expect("no repository is not an error"),
        None
    );
}

#[test]
fn c005_a_worktree_step_adds_a_sibling_directory_to_the_base() {
    let mut spec = committed();
    spec.steps.push(Step::Worktree {
        path: "wt".into(),
        branch: Some("feature".into()),
        lock: false,
        prunable: false,
    });
    let fixture = Fixture::build(&spec).expect("build");
    assert!(fixture.base().join("wt").is_dir());
}

#[test]
fn c005_an_uncommitted_write_stays_out_of_the_history() {
    let mut spec = committed();
    spec.steps.push(Step::Write {
        path: "untracked.txt".into(),
        content: "x\n".into(),
    });
    let fixture = Fixture::build(&spec).expect("build");
    assert!(fixture.root().join("untracked.txt").is_file());
    let plain = Fixture::build(&committed()).expect("build");
    assert_eq!(
        fixture.head_sha().expect("git"),
        plain.head_sha().expect("git")
    );
}

// ---- oracles ----

#[test]
fn c006_a_missing_golden_names_the_scenario_and_the_invocation() {
    let dir = tempfile::tempdir().expect("tempdir");
    let fixture = Fixture::build(&not_git()).expect("build");
    let sc = scenario("no-golden", not_git(), Mode::Json);
    let oracle = Oracle::Golden {
        dir: dir.path().to_path_buf(),
    };
    let err = oracle
        .answer(&sc, &sc.invocations[0], &fixture)
        .expect_err("no golden exists");
    assert_eq!(err.to_string(), "no golden for no-golden/status");
    assert_eq!(
        std::fs::read_dir(dir.path()).expect("readable").count(),
        0,
        "a golden oracle never writes"
    );
}

#[test]
fn c006_a_golden_is_read_from_scenario_slash_invocation_dot_json_or_txt() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sc = scenario("with-golden", not_git(), Mode::Json);
    std::fs::create_dir_all(dir.path().join("with-golden")).expect("mkdir");
    std::fs::write(
        dir.path().join("with-golden/status.json"),
        "{\"ok\": true}\n",
    )
    .expect("write");
    let fixture = Fixture::build(&not_git()).expect("build");
    let oracle = Oracle::Golden {
        dir: dir.path().to_path_buf(),
    };
    let answer = oracle
        .answer(&sc, &sc.invocations[0], &fixture)
        .expect("golden read");
    assert_eq!(answer.stdout, "{\"ok\": true}\n");

    let text = scenario("with-golden", not_git(), Mode::Text);
    std::fs::write(dir.path().join("with-golden/status.txt"), "root: x\n").expect("write");
    let answer = oracle
        .answer(&text, &text.invocations[0], &fixture)
        .expect("golden read");
    assert_eq!(answer.stdout, "root: x\n");
}

// ---- comparison ----

#[test]
fn c006_equal_outcomes_compare_equal() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let sc = scenario("equal", not_git(), Mode::Text);
    let a = out(0, "root: x\n");
    assert!(compare(&sc, &sc.invocations[0], &fixture, &a, &a.clone()).is_ok());
}

#[test]
fn c006_the_exit_code_is_compared_first() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let sc = scenario("codes", not_git(), Mode::Json);
    let err = compare(
        &sc,
        &sc.invocations[0],
        &fixture,
        &out(1, "{\"a\":1}"),
        &out(0, "{\"a\":2}"),
    )
    .expect_err("codes differ");
    assert_eq!(err.pointer, "exit code");
    assert_eq!((err.oracle.as_str(), err.binary.as_str()), ("1", "0"));
}

#[test]
fn c006_a_json_mismatch_names_scenario_argv_pointer_and_both_values() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let sc = scenario("pointer", not_git(), Mode::Json);
    let oracle = out(0, "{\"ok\":true,\"a\":{\"b\":[1,2]}}");
    let binary = out(0, "{\"ok\":true,\"a\":{\"b\":[1,3]}}");
    let err = compare(&sc, &sc.invocations[0], &fixture, &oracle, &binary).expect_err("differ");
    assert_eq!(err.scenario, "pointer");
    assert_eq!(err.argv, ["--root", "{root}", "status"]);
    assert_eq!(err.pointer, "/a/b/1");
    assert_eq!((err.oracle.as_str(), err.binary.as_str()), ("2", "3"));
    let message = err.to_string();
    for part in ["pointer", "--root {root} status", "/a/b/1", "2", "3"] {
        assert!(message.contains(part), "`{part}` missing from: {message}");
    }
}

#[test]
fn c006_json_whitespace_is_free_but_key_order_is_not() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let sc = scenario("order", not_git(), Mode::Json);
    let compact = out(0, "{\"a\":1,\"b\":2}");
    let spaced = out(0, "{\n  \"a\": 1,\n  \"b\": 2\n}\n");
    assert!(compare(&sc, &sc.invocations[0], &fixture, &compact, &spaced).is_ok());
    let swapped = out(0, "{\"b\":2,\"a\":1}");
    assert!(compare(&sc, &sc.invocations[0], &fixture, &compact, &swapped).is_err());
}

#[test]
fn c006_text_mode_compares_bytes() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let sc = scenario("bytes", not_git(), Mode::Text);
    let err = compare(
        &sc,
        &sc.invocations[0],
        &fixture,
        &out(0, "a\n"),
        &out(0, "a\r\n"),
    )
    .expect_err("a CR is a difference");
    assert_eq!(err.scenario, "bytes");
}

#[test]
fn c006_the_fixture_base_is_normalised_on_both_sides_and_nothing_else() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let base = fixture.base().display().to_string();
    let sc = scenario("normalise", not_git(), Mode::Text);
    let oracle = out(0, &format!("root: {base}/repo\nhome: {base}/home\n"));
    let binary = out(0, "root: <FIXTURE>/repo\nhome: <FIXTURE>/home\n");
    assert!(compare(&sc, &sc.invocations[0], &fixture, &oracle, &binary).is_ok());

    let other_oracle = out(0, "path: /somewhere/else\n");
    let other_binary = out(0, "path: <FIXTURE>/else\n");
    assert!(
        compare(
            &sc,
            &sc.invocations[0],
            &fixture,
            &other_oracle,
            &other_binary
        )
        .is_err()
    );
}

// ---- the catalogue's shape ----

fn is_slug(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[test]
fn c004_scenario_and_invocation_names_are_unique_slugs() {
    let scenarios = all();
    assert_ne!(scenarios.len(), 0);
    let mut seen = HashSet::new();
    for sc in &scenarios {
        assert!(
            is_slug(&sc.name),
            "scenario name `{}` is not [a-z0-9-]+",
            sc.name
        );
        assert!(
            seen.insert(sc.name.clone()),
            "duplicate scenario `{}`",
            sc.name
        );
        let mut names = HashSet::new();
        for inv in &sc.invocations {
            assert!(
                is_slug(&inv.name),
                "{}: invocation `{}` is not [a-z0-9-]+",
                sc.name,
                inv.name
            );
            assert!(
                names.insert(inv.name.clone()),
                "{}: duplicate invocation",
                sc.name
            );
        }
    }
}

#[test]
fn c004_every_scenario_is_checked_in_json_and_in_text_mode() {
    for sc in all() {
        for mode in [Mode::Json, Mode::Text] {
            assert!(
                sc.invocations.iter().any(|i| i.mode == mode),
                "{} has no {mode:?} invocation",
                sc.name
            );
        }
    }
}

#[test]
fn c007_every_catalogue_shape_holds_for_the_status_and_the_family_catalogues_together() {
    let every = scenarios::every();
    assert!(every.len() >= all().len());
    let mut seen = HashSet::new();
    // `finalize git` takes the rest of argv verbatim, so its JSON calls carry
    // `--json` in argv and run in text mode; the runner's appended flag would be swallowed.
    let in_mode = |i: &Invocation, mode: Mode| {
        i.mode == mode || (mode == Mode::Json && i.argv.iter().any(|a| a == "--json"))
    };
    let compared = |name: &str, mode: Mode| {
        every.iter().any(|sc| {
            sc.name == name
                && sc
                    .invocations
                    .iter()
                    .any(|i| i.setup.is_none() && in_mode(i, mode))
        })
    };
    for sc in &every {
        assert!(is_slug(&sc.name), "`{}` is not a slug", sc.name);
        assert!(seen.insert(sc.name.clone()), "duplicate `{}`", sc.name);
        // A writing call runs once per fixture, so its two modes may live in
        // a `<stem>-json` and `<stem>-text` scenario pair instead of one scenario.
        let stem = sc
            .name
            .strip_suffix("-json")
            .or_else(|| sc.name.strip_suffix("-text"));
        for mode in [Mode::Json, Mode::Text] {
            let paired = stem.is_some_and(|s| {
                compared(&format!("{s}-json"), mode) || compared(&format!("{s}-text"), mode)
            });
            assert!(
                compared(&sc.name, mode) || paired,
                "{} has no compared {mode:?} invocation",
                sc.name
            );
        }
    }
}

#[test]
fn c007_every_declared_divergence_is_one_line_citing_adr_0029() {
    for sc in scenarios::every() {
        for inv in &sc.invocations {
            if let Some(divergence) = &inv.divergence {
                assert!(
                    divergence.reason_is_valid(),
                    "{}/{}: `{}`",
                    sc.name,
                    inv.name,
                    divergence.reason()
                );
            }
        }
    }
    assert!(Divergence::exit(2, "", "adr_0029 C-2906: a bad root exits 2").reason_is_valid());
    assert!(!Divergence::exit(2, "", "no record cited").reason_is_valid());
    assert!(!Divergence::exit(2, "", "adr_0029 first\nsecond line").reason_is_valid());
    assert!(!Divergence::pointer("/a", Value::Null, "").reason_is_valid());
}

#[test]
fn c007_the_status_scenario_for_a_bad_root_declares_exit_2_with_empty_stdout() {
    let sc = all()
        .into_iter()
        .find(|s| s.name == "repo-dangling-root")
        .expect("the bad --root scenario exists");
    assert_ne!(sc.invocations.len(), 0);
    for inv in &sc.invocations {
        match &inv.divergence {
            Some(Divergence::Exit { code, stdout, .. }) => {
                assert_eq!((*code, stdout.as_str()), (2, ""), "{}", inv.name);
            }
            other => panic!(
                "{}: expected the exit-2 divergence, got {other:?}",
                inv.name
            ),
        }
    }
}

#[test]
fn c007_calls_builds_a_json_and_a_text_invocation_per_run_in_order() {
    let sc = scenarios::verbs::calls(
        "demo",
        not_git(),
        &[
            ("lint", &["--root", "{root}", "kb", "lint"]),
            ("index", &["--root", "{root}", "kb", "index"]),
        ],
    );
    let seen: Vec<_> = sc
        .invocations
        .iter()
        .map(|i| (i.name.as_str(), i.mode))
        .collect();
    assert_eq!(
        seen,
        [
            ("lint-json", Mode::Json),
            ("lint-text", Mode::Text),
            ("index-json", Mode::Json),
            ("index-text", Mode::Text),
        ]
    );
    assert_eq!(sc.invocations[2].argv, ["--root", "{root}", "kb", "index"]);
    assert_eq!(sc.isolation, Isolation::Shared);
    assert!(sc.probes.is_empty() && sc.masks.is_empty() && !sc.timestamps);
}

#[test]
fn c007_builders_set_the_scenario_and_invocation_extensions() {
    let sc = Scenario::new(
        "ext",
        not_git(),
        vec![
            Invocation::new("a", &["x"], Mode::Text)
                .in_dir("sub")
                .with_stdin("in")
                .with_env("K", "V")
                .with_program(Program::Guard)
                .as_setup(Implementation::Python)
                .diverging(Divergence::exit(2, "", "adr_0029 C-2906")),
        ],
    )
    .per_side()
    .with_probes(vec![Probe::file("f", "a.txt")])
    .with_masks(vec![Mask::Pointer("/x".into())])
    .with_timestamps();
    let inv = &sc.invocations[0];
    assert_eq!(inv.cwd.as_deref(), Some("sub"));
    assert_eq!(inv.stdin.as_deref(), Some("in"));
    assert_eq!(inv.env, [("K".to_owned(), "V".to_owned())]);
    assert_eq!(inv.program, Program::Guard);
    assert_eq!(inv.setup, Some(Implementation::Python));
    assert!(inv.divergence.is_some());
    assert_eq!(sc.isolation, Isolation::PerSide);
    assert_eq!(sc.probes.len(), 1);
    assert_eq!(sc.masks.len(), 1);
    assert!(sc.timestamps);
}

// ---- probes ----

#[test]
fn c007_probes_read_files_json_refs_log_directories_and_absence() {
    let fixture = Fixture::build(&committed()).expect("build");
    let read = |probe| read_probe(&fixture, &probe).expect("read");
    assert_eq!(read(Probe::file("f", "a.txt")), "one\n");
    assert_eq!(read(Probe::file("f", "missing.txt")), ABSENT);
    assert_eq!(read(Probe::dir("d", "nope")), ABSENT);
    let refs = read(Probe::refs("r"));
    assert!(refs.contains("refs/heads/"), "refs: {refs}");
    let log = read(Probe::log("l"));
    let subjects: Vec<&str> = log
        .lines()
        .map(|l| l.split_once(' ').expect("sha subject").1)
        .collect();
    assert_eq!(subjects, ["chore: second", "chore: first"]);
    let listing = read(Probe::dir("d", "."));
    for entry in ["a.txt", "b.txt", ".git/"] {
        assert!(listing.lines().any(|l| l == entry), "{entry} in {listing}");
    }
    let mut sorted: Vec<&str> = listing.lines().collect();
    sorted.sort_unstable();
    assert_eq!(sorted, listing.lines().collect::<Vec<_>>());
    std::fs::write(fixture.root().join("v.json"), "{\"b\":1,\"a\":2}").expect("write");
    assert_eq!(read(Probe::json("j", "v.json")), "{\"b\":1,\"a\":2}");
}

#[test]
fn c007_a_probe_mismatch_names_the_probe_and_a_json_probe_keeps_key_order() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let sc = Scenario::new("probe", not_git(), Vec::new());
    let text = Probe::file("notes", "n.txt");
    let err = compare_probe(&sc, &text, &fixture, &fixture, "a\n", "b\n").expect_err("differ");
    assert_eq!(err.argv, ["probe", "notes"]);
    assert_eq!(err.scenario, "probe");
    assert!(compare_probe(&sc, &text, &fixture, &fixture, "a\n", "a\n").is_ok());

    let json = Probe::json("state", "s.json");
    assert!(
        compare_probe(
            &sc,
            &json,
            &fixture,
            &fixture,
            "{\"a\":1,\"b\":2}",
            "{ \"a\": 1,\n \"b\": 2 }"
        )
        .is_ok()
    );
    assert!(
        compare_probe(
            &sc,
            &json,
            &fixture,
            &fixture,
            "{\"a\":1,\"b\":2}",
            "{\"b\":2,\"a\":1}"
        )
        .is_err()
    );
}

#[test]
fn c007_a_probe_is_normalised_like_an_answer() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let base = fixture.base().display().to_string();
    let sc = Scenario::new("probe-norm", not_git(), Vec::new());
    let probe = Probe::file("f", "f.txt");
    assert!(
        compare_probe(
            &sc,
            &probe,
            &fixture,
            &fixture,
            &format!("path {base}/x\n"),
            "path <FIXTURE>/x\n"
        )
        .is_ok()
    );
}

fn diverging_probe(reason: &str, pointer: &str) -> Scenario {
    Scenario::new("probe-div", not_git(), Vec::new())
        .with_probes(vec![Probe::json("session", "s.json")])
        .with_probe_divergences(vec![ProbeDivergence::new("session", pointer, reason)])
}

#[test]
fn c007_a_probe_divergence_hides_only_the_declared_pointer() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let json = Probe::json("session", "s.json");
    let sc = diverging_probe("adr_0032 C-3246: queue shape", "/queue");
    let run = |o: &str, b: &str| compare_probe(&sc, &json, &fixture, &fixture, o, b);
    assert!(run(r#"{"id":1,"queue":[1]}"#, r#"{"id":1,"queue":{"n":1}}"#).is_ok());
    assert!(
        run(r#"{"id":1,"queue":[1]}"#, r#"{"id":1}"#).is_ok(),
        "present on one side only"
    );
    let other = run(r#"{"id":1,"queue":[1]}"#, r#"{"id":2,"queue":[2]}"#).expect_err("id differs");
    assert_eq!(other.pointer, "/id");
}

#[test]
fn c007_a_stale_probe_divergence_is_an_error_not_a_pass() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let json = Probe::json("session", "s.json");
    let sc = diverging_probe("adr_0032 C-3246: queue shape", "/queue");
    let absent = compare_probe(&sc, &json, &fixture, &fixture, r#"{"id":1}"#, r#"{"id":1}"#)
        .expect_err("pointer on neither side");
    assert_eq!(absent.pointer, "probe divergence pointer");
    let not_json = compare_probe(&sc, &json, &fixture, &fixture, "x", "x").expect_err("not JSON");
    assert_eq!(not_json.pointer, "probe divergence pointer");
}

#[test]
fn c007_a_probe_divergence_needs_a_reason_and_a_json_probe() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let json = Probe::json("session", "s.json");
    let doc = r#"{"queue":1}"#;
    for reason in ["", "  ", "a\nb"] {
        let sc = diverging_probe(reason, "/queue");
        let err = compare_probe(&sc, &json, &fixture, &fixture, doc, doc).expect_err(reason);
        assert_eq!(err.pointer, "probe divergence reason", "{reason:?}");
    }
    let sc = diverging_probe("adr_0032 C-3246: queue shape", "/queue");
    let file = Probe::file("session", "s.txt");
    let err = compare_probe(&sc, &file, &fixture, &fixture, doc, doc).expect_err("file probe");
    assert_eq!(err.pointer, "probe divergence pointer");
}

#[test]
fn c007_a_probe_divergence_naming_no_probe_fails_the_check_before_building() {
    let sc = Scenario::new("probe-none", not_git(), Vec::new())
        .with_probe_divergences(vec![ProbeDivergence::new("ghost", "/a", "adr_0032 C-3246")]);
    let oracle = Oracle::Golden {
        dir: PathBuf::from("/nonexistent-goldens"),
    };
    let err = check(&sc, std::path::Path::new("/nonexistent-binary"), &oracle).expect_err("stale");
    assert!(err.to_string().contains("probe ghost"), "{err}");
}

// ---- normalisation ----

/// Unwraps a setup step; a failure aborts the test with `what`.
fn must<T, E: std::fmt::Debug>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error:?}"))
}

fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .ancestors()
        .nth(2)
        .unwrap_or_else(|| panic!("the repository root"))
        .to_path_buf()
}

fn first(sc: &Scenario) -> &Invocation {
    sc.invocations
        .first()
        .unwrap_or_else(|| panic!("a scenario with one invocation"))
}

fn text_compare(
    sc: &Scenario,
    oracle: &str,
    binary: &str,
) -> Result<(), Box<hex_testkit::Mismatch>> {
    let fixture = must(Fixture::build(&not_git()), "build");
    compare(sc, first(sc), &fixture, &out(0, oracle), &out(0, binary))
}

fn text_scenario(configure: impl FnOnce(Scenario) -> Scenario) -> Scenario {
    configure(scenario("norm", not_git(), Mode::Text))
}

#[test]
fn c007_the_oracle_self_invocation_in_every_form_equals_the_binary_one() {
    let repo = repo_root().display().to_string();
    let script = format!("{repo}/hex/hex-core/scripts/hex.py");
    let sc = text_scenario(|sc| sc);
    let oracle = format!(
        "1 python3 {script} plan lint\n2 {script} x\n3 python3 hex.py y\n4 `hex.py z` w\n5 hex.py\n"
    );
    let binary = format!(
        "1 {BINARY_INVOCATION} plan lint\n2 {BINARY_INVOCATION} x\n3 {BINARY_INVOCATION} y\n4 `{BINARY_INVOCATION} z` w\n5 {BINARY_INVOCATION}\n"
    );
    text_compare(&sc, &oracle, &binary).expect("both print <HEX>");
    let compiled = binary.replace(
        BINARY_INVOCATION,
        "ocx package exec ocx.sh/arcana/hex:9.9.9 -- hex",
    );
    text_compare(&sc, &oracle, &compiled)
        .expect("the compiled prefix is <HEX> whatever the version");
}

#[test]
fn c007_a_hex_py_token_inside_a_word_is_not_a_self_invocation() {
    let sc = text_scenario(|sc| sc);
    assert!(text_compare(&sc, "gethex.py\n", &format!("get{BINARY_INVOCATION}\n")).is_err());
}

#[test]
fn c007_the_oracle_skill_root_is_removed_and_the_binary_side_keeps_what_it_prints() {
    let repo = repo_root().display().to_string();
    let sc = text_scenario(|sc| sc);
    let path = "hex-core/references/workers/builder.md";
    text_compare(
        &sc,
        &format!("see {repo}/hex/{path}\n"),
        &format!("see {path}\n"),
    )
    .expect("the skill-relative path equals the oracle's absolute one");
    assert!(
        text_compare(
            &sc,
            &format!("see {path}\n"),
            &format!("see {repo}/hex/{path}\n")
        )
        .is_err(),
        "a binary printing an absolute path is a difference"
    );
}

#[test]
fn c007_timestamps_are_replaced_only_when_the_scenario_opts_in() {
    let plain = text_scenario(|sc| sc);
    let opted = text_scenario(Scenario::with_timestamps);
    let (a, b) = ("at 2026-12-05T10:11:12Z\n", "at 2026-12-05T10:11:13Z\n");
    assert!(text_compare(&plain, a, b).is_err());
    text_compare(&opted, a, b).expect("<TS> on both sides");
    assert!(text_compare(&opted, a, "at 2026-12-05 10:11:13\n").is_err());
}

#[test]
fn c007_masks_replace_regex_matches_in_text_and_pointer_values_in_json() {
    let regex = text_scenario(|sc| sc.with_masks(vec![Mask::Regex(r"\d+ cores".into())]));
    text_compare(&regex, "has 4 cores\n", "has 16 cores\n").expect("masked");
    assert!(text_compare(&regex, "has 4 cpus\n", "has 16 cpus\n").is_err());

    let json = scenario("mask-json", not_git(), Mode::Json)
        .with_masks(vec![Mask::Pointer("/inputs/cores".into())]);
    let fixture = Fixture::build(&not_git()).expect("build");
    let inv = &json.invocations[0];
    let oracle = out(0, "{\"ok\":true,\"inputs\":{\"cores\":4,\"kind\":\"x\"}}");
    let binary = out(0, "{\"ok\":true,\"inputs\":{\"cores\":16,\"kind\":\"x\"}}");
    compare(&json, inv, &fixture, &oracle, &binary).expect("masked on both sides");
    let other = out(0, "{\"ok\":true,\"inputs\":{\"cores\":16,\"kind\":\"y\"}}");
    let err = compare(&json, inv, &fixture, &oracle, &other).expect_err("unmasked part differs");
    assert_eq!(err.pointer, "/inputs/kind");
}

// ---- divergences and invariants ----

#[test]
fn c007_a_pointer_divergence_replaces_the_oracles_value_before_comparing() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let reason = "adr_0029 C-2904: the allow rule names the compiled invocation";
    let inv = invocation(Mode::Json).diverging(Divergence::pointer(
        "/rule",
        Value::String("new".into()),
        reason,
    ));
    let sc = Scenario::new("pointer-divergence", not_git(), vec![inv.clone()]);
    let oracle = out(0, "{\"ok\":true,\"rule\":\"old\"}");
    compare(
        &sc,
        &inv,
        &fixture,
        &oracle,
        &out(0, "{\"ok\":true,\"rule\":\"new\"}"),
    )
    .expect("the binary's declared value matches");
    let err = compare(
        &sc,
        &inv,
        &fixture,
        &oracle,
        &out(0, "{\"ok\":true,\"rule\":\"old\"}"),
    )
    .expect_err("the undeclared old value is a difference");
    assert_eq!(err.pointer, "/rule");
}

#[test]
fn c007_an_exit_divergence_replaces_the_oracles_exit_code_and_stdout() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let inv = invocation(Mode::Json).diverging(Divergence::exit(
        2,
        "",
        "adr_0029 C-2906: a bad --root exits 2",
    ));
    let sc = Scenario::new("exit-divergence", not_git(), vec![inv.clone()]);
    compare(&sc, &inv, &fixture, &out(1, ""), &out(2, "")).expect("exit 2 as declared");
    assert!(compare(&sc, &inv, &fixture, &out(1, ""), &out(1, "")).is_err());
}

#[test]
fn c007_a_divergence_without_an_adr_0029_reason_fails_the_comparison() {
    let fixture = Fixture::build(&not_git()).expect("build");
    let inv = invocation(Mode::Json).diverging(Divergence::exit(2, "", "because"));
    let sc = Scenario::new("bad-reason", not_git(), vec![inv.clone()]);
    assert!(compare(&sc, &inv, &fixture, &out(1, ""), &out(2, "")).is_err());
}

#[test]
fn c007_exit_one_with_empty_stdout_fails_for_every_program_but_guard() {
    let fixture = Fixture::build(&not_git()).expect("build");
    for program in [Program::Spine, Program::Retro] {
        let inv = invocation(Mode::Text).with_program(program);
        let sc = Scenario::new("empty-exit-1", not_git(), vec![inv.clone()]);
        let err = compare(&sc, &inv, &fixture, &out(1, ""), &out(1, ""))
            .expect_err("C-2908: exit 1 never prints nothing");
        assert_eq!(err.pointer, "stdout");
    }
    let guard = invocation(Mode::Text).with_program(Program::Guard);
    let sc = Scenario::new("empty-exit-1-guard", not_git(), vec![guard.clone()]);
    compare(&sc, &guard, &fixture, &out(1, ""), &out(1, "")).expect("guard may print nothing");
}

// ---- stubs on the fixture's PATH ----

#[test]
fn c007_a_stub_step_writes_an_executable_first_on_the_fixture_path() {
    let mut spec = not_git();
    spec.steps.push(Step::Stub {
        name: "gh".into(),
        script: "#!/bin/sh\necho stub\n".into(),
    });
    let fixture = Fixture::build(&spec).expect("build");
    let stub = fixture.bin().join("gh");
    assert!(stub.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&stub).expect("stat").permissions().mode();
        assert_ne!(mode & 0o111, 0, "the stub is executable");
    }
    let path = fixture
        .env()
        .into_iter()
        .find(|(k, _)| k == "PATH")
        .expect("PATH")
        .1;
    let first = std::env::split_paths(&path).next().expect("a first entry");
    assert_eq!(first, fixture.bin());
}

#[test]
fn c007_a_stub_name_with_a_path_separator_is_refused() {
    let mut spec = not_git();
    spec.steps.push(Step::Stub {
        name: "../gh".into(),
        script: "#!/bin/sh\n".into(),
    });
    assert!(Fixture::build(&spec).is_err());
}

// ---- the shared fixture builders ----

#[test]
fn c007_the_common_builders_yield_plans_worktrees_remotes_stubs_and_goals() {
    use scenarios::verbs::common::{
        Answer, PipelineRow, forge_stub, goal_text, origin, pipeline_worktrees, plan_text,
    };
    let plan = plan_text(
        "executing",
        &[
            PipelineRow::new("P1", "a.rs"),
            PipelineRow::new("P2", "b.rs").after(2, "P1"),
        ],
        &[],
    );
    assert!(plan.contains("- State: executing"));
    assert!(plan.contains("## Status"));
    assert!(plan.contains("| P2 |"));
    assert_eq!(pipeline_worktrees("plan_x", &["P1", "P2"], "").len(), 2);
    assert!(matches!(origin(&["main"]), Step::Origin { .. }));
    let Step::Stub { name, script } = forge_stub("gh", &[Answer::gh_auth("octo")]) else {
        panic!("forge_stub is a Stub step");
    };
    assert_eq!(name, "gh");
    assert!(script.starts_with("#!"), "a script with its own shebang");
    assert!(script.contains("octo"));
    let goal = goal_text("plan.md", &[(true, "done"), (false, "open")]);
    assert!(goal.contains("## Definition of done"));
    assert!(goal.contains("- [x] done") && goal.contains("- [ ] open"));
}

// ---- running both sides: isolation, setup, stdin, env, program, golden ----

#[cfg(unix)]
mod sides {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use hex_testkit::CheckError;

    use super::*;

    /// A fake binary running a shell body, and a golden directory for the oracle,
    /// so the kit's plumbing is observable without the real binary.
    struct Kit {
        _dir: tempfile::TempDir,
        oracle: Oracle,
        goldens: PathBuf,
        binary: PathBuf,
    }

    impl Kit {
        /// `body` runs with `$who` set to `hex`, `retro` or `guard`.
        fn new(body: &str) -> Self {
            let dir = must(tempfile::tempdir(), "tempdir");
            let binary = dir.path().join("hex-bin");
            must(
                std::fs::write(
                    &binary,
                    format!(
                        "#!/bin/sh\ncase \"$1\" in retro|guard) who=$1; shift;; *) who=hex;; esac\n{body}\n"
                    ),
                ),
                "write",
            );
            must(
                std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)),
                "chmod",
            );
            let goldens = dir.path().join("goldens");
            Self {
                oracle: Oracle::Golden {
                    dir: goldens.clone(),
                },
                goldens,
                _dir: dir,
                binary,
            }
        }

        /// Records `text` at `rel` below the golden directory.
        fn golden(&self, rel: &str, text: &str) {
            let path = self.goldens.join(rel);
            must(
                std::fs::create_dir_all(path.parent().unwrap_or(&self.goldens)),
                "mkdir",
            );
            must(std::fs::write(path, text), "write");
        }

        fn run(&self, inv: &Invocation, fixture: &Fixture) -> Outcome {
            must(
                hex_testkit::run_binary(&self.binary, inv, fixture),
                "binary runs",
            )
        }
    }

    const REPORT: &str = "printf 'who=%s\\n' \"$who\"\nfor a in \"$@\"; do printf 'arg=%s\\n' \"$a\"; done\nprintf 'cwd=%s\\n' \"$(basename \"$(pwd)\")\"\nprintf 'env=%s\\n' \"${HEX_KIT_VAR-unset}\"\nprintf 'invocation=%s\\n' \"${HEX_INVOCATION-unset}\"\nprintf 'stdin=%s\\n' \"$(cat)\"";

    fn lines(outcome: &Outcome) -> Vec<String> {
        outcome.stdout.lines().map(str::to_owned).collect()
    }

    #[test]
    fn c007_stdin_env_cwd_and_program_reach_the_binary() {
        let kit = Kit::new(REPORT);
        let mut spec = not_git();
        spec.steps.push(Step::Write {
            path: "sub/keep".into(),
            content: "x".into(),
        });
        let fixture = Fixture::build(&spec).expect("build");
        let inv = Invocation::new("run", &["--root", "{root}", "go"], Mode::Text)
            .in_dir("sub")
            .with_stdin("hello")
            .with_env("HEX_KIT_VAR", "set");
        let seen = lines(&kit.run(&inv, &fixture));
        assert!(seen.contains(&"who=hex".to_owned()), "{seen:?}");
        assert!(seen.contains(&format!("arg={}", fixture.root().display())));
        assert!(seen.contains(&"cwd=sub".to_owned()));
        assert!(seen.contains(&"env=set".to_owned()));
        assert!(seen.contains(&"stdin=hello".to_owned()));
        assert!(
            seen.contains(&format!("invocation={BINARY_INVOCATION}")),
            "the binary runs with HEX_INVOCATION set"
        );
    }

    #[test]
    fn c007_json_mode_appends_json_for_the_spine_only_and_no_stdin_reads_empty() {
        let kit = Kit::new(REPORT);
        let fixture = Fixture::build(&not_git()).expect("build");
        let spine = Invocation::new("s", &["x"], Mode::Json);
        assert!(lines(&kit.run(&spine, &fixture)).contains(&"arg=--json".to_owned()));
        assert!(lines(&kit.run(&spine, &fixture)).contains(&"stdin=".to_owned()));
        let retro = Invocation::new("r", &["x"], Mode::Json).with_program(Program::Retro);
        assert!(!lines(&kit.run(&retro, &fixture)).contains(&"arg=--json".to_owned()));
    }

    #[test]
    fn c007_program_picks_the_binary_subcommand() {
        let kit = Kit::new(REPORT);
        let fixture = Fixture::build(&not_git()).expect("build");
        for (program, who) in [(Program::Retro, "retro"), (Program::Guard, "guard")] {
            let inv = Invocation::new("p", &["x"], Mode::Text).with_program(program);
            assert!(lines(&kit.run(&inv, &fixture)).contains(&format!("who={who}")));
        }
    }

    #[test]
    fn c007_a_stub_is_found_on_the_path_of_the_binary() {
        let kit = Kit::new("gh");
        let mut spec = not_git();
        spec.steps.push(Step::Stub {
            name: "gh".into(),
            script: "#!/bin/sh\necho stubbed-gh\n".into(),
        });
        let fixture = Fixture::build(&spec).expect("build");
        let inv = Invocation::new("s", &[], Mode::Text);
        assert_eq!(kit.run(&inv, &fixture).stdout, "stubbed-gh\n");
    }

    /// `write` stores a seed file; any other verb prints a counter that grows with each call.
    const WRITER: &str = "case \"$1\" in write) printf seeded > seed.txt; exit 0;; esac\nprintf x >> counter.txt\ncat counter.txt\nprintf '\\n'";

    fn counter_scenario() -> Scenario {
        Scenario::new(
            "counter",
            not_git(),
            vec![
                Invocation::new("first", &["count"], Mode::Text),
                Invocation::new("second", &["count"], Mode::Text),
            ],
        )
        .per_side()
    }

    #[test]
    fn c007_per_side_isolation_gives_the_binary_its_own_fixture_and_runs_in_order() {
        let kit = Kit::new(WRITER);
        kit.golden("counter/first.txt", "x\n");
        kit.golden("counter/second.txt", "xx\n");
        check(&counter_scenario(), &kit.binary, &kit.oracle).expect("the binary counts 1 then 2");
    }

    #[test]
    fn c007_a_snapshot_setup_is_applied_and_is_not_compared() {
        let kit = Kit::new(&format!(
            "{WRITER}\ncase \"$1\" in read) cat seed.txt;; esac"
        ));
        kit.golden("python-setup/setup/seed/.deleted", "");
        kit.golden("python-setup/setup/seed/repo/seed.txt", "seeded");
        kit.golden("python-setup/read.txt", "x\nseeded");
        let sc = Scenario::new(
            "python-setup",
            not_git(),
            vec![
                Invocation::new("seed", &["write"], Mode::Text).as_setup(Implementation::Python),
                Invocation::new("read", &["read"], Mode::Text),
            ],
        )
        .per_side();
        check(&sc, &kit.binary, &kit.oracle).expect("the binary fixture holds the seed");
    }

    #[test]
    fn c007_a_binary_setup_seeds_the_binary_fixture() {
        let kit = Kit::new(&format!(
            "{WRITER}\ncase \"$1\" in read) cat seed.txt;; esac"
        ));
        kit.golden("binary-setup/read.txt", "x\nseeded");
        let sc = Scenario::new(
            "binary-setup",
            not_git(),
            vec![
                Invocation::new("seed", &["write"], Mode::Text).as_setup(Implementation::Binary),
                Invocation::new("read", &["read"], Mode::Text),
            ],
        )
        .per_side();
        check(&sc, &kit.binary, &kit.oracle).expect("the binary fixture holds the seed");
    }

    #[test]
    fn c007_probes_run_after_the_last_invocation_on_the_binarys_fixture() {
        let kit = Kit::new(WRITER);
        kit.golden("counter/first.txt", "x\n");
        kit.golden("counter/second.txt", "xx\n");
        kit.golden("counter/counter.txt", "xx");
        kit.golden("counter/root.txt", "counter.txt");
        let sc = counter_scenario().with_probes(vec![
            Probe::file("counter", "counter.txt"),
            Probe::dir("root", "."),
        ]);
        check(&sc, &kit.binary, &kit.oracle).expect("the fixture ends with the recorded files");
    }

    #[test]
    fn c007_a_probe_difference_fails_the_check_naming_the_probe() {
        // The binary prints the recorded answer but leaves a different file behind.
        let kit = Kit::new("printf binary > side.txt\necho done");
        kit.golden("probe-diff/side.txt", "done\n");
        kit.golden("probe-diff/side-probe.txt", "oracle");
        let sc = Scenario::new(
            "probe-diff",
            not_git(),
            vec![Invocation::new("side", &["side"], Mode::Text)],
        )
        .per_side()
        .with_probes(vec![Probe::file("side-probe", "side.txt")]);
        match check(&sc, &kit.binary, &kit.oracle) {
            Err(CheckError::Mismatch(m)) => assert_eq!(m.argv, ["probe", "side-probe"]),
            other => panic!("expected a probe mismatch, got {other:?}"),
        }
    }

    #[test]
    fn c007_a_golden_oracle_reads_probes_from_scenario_slash_probe_dot_txt() {
        let kit = Kit::new(WRITER);
        let dir = tempfile::tempdir().expect("tempdir");
        let sc = Scenario::new(
            "golden-probe",
            not_git(),
            vec![Invocation::new("seed", &["write"], Mode::Text).as_setup(Implementation::Binary)],
        )
        .per_side()
        .with_probes(vec![Probe::file("seed", "seed.txt")]);
        let golden = Oracle::Golden {
            dir: dir.path().to_path_buf(),
        };
        let missing = check(&sc, &kit.binary, &golden).expect_err("no probe golden");
        assert!(
            missing
                .to_string()
                .contains("no golden for golden-probe/seed"),
            "{missing}"
        );
        write_golden_probe(dir.path(), "golden-probe", "seed", "seeded");
        check(&sc, &kit.binary, &golden).expect("the recorded probe matches");
        write_golden_probe(dir.path(), "golden-probe", "seed", "other");
        assert!(check(&sc, &kit.binary, &golden).is_err());
    }

    fn write_golden_probe(dir: &Path, scenario: &str, probe: &str, text: &str) {
        must(std::fs::create_dir_all(dir.join(scenario)), "mkdir");
        must(
            std::fs::write(dir.join(scenario).join(format!("{probe}.txt")), text),
            "write",
        );
    }
}

/// A golden or setup snapshot holds the exact bytes the oracle answered; under
/// the repository's `text=auto eol=lf` a commit rewrites CRLF to LF, so a fresh
/// checkout compares different bytes than the blessing tree did.
#[test]
fn goldens_are_committed_byte_exact() {
    let Oracle::Golden { dir: golden } = Oracle::from_vars(Some("golden"), None, &repo_root());
    for rel in [
        "any-scenario/any-invocation.txt",
        "any-scenario/setup/seed/repo/f",
    ] {
        let out = std::process::Command::new("git")
            .args(["check-attr", "text", "--"])
            .arg(golden.join(rel))
            .current_dir(&golden)
            .output()
            .expect("git check-attr");
        let attrs = String::from_utf8_lossy(&out.stdout);
        assert!(
            attrs.contains("text: unset"),
            "{rel} is normalised by git, so a golden with CRLF changes at commit: {attrs}"
        );
    }
}
