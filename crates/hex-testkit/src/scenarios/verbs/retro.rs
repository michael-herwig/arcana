//! The `retro` scenario catalogue: `where`, `read`, `capture`, `mine`, `fold`,
//! `import` and `route`, run as `retro.py <verb>` and `hex retro <verb>`.
//!
//! `retro` prints one JSON document and nothing else, so a call is compared
//! once as parsed JSON and once as stdout bytes. Verbs that write run one
//! fixture per side, as a `<stem>-json` and `<stem>-text` scenario pair when a
//! second call would be refused, and probe the inbox, the ledger and the rows.
//!
//! Entry file names carry a timestamp and eight random hex digits (`capture`)
//! or a digest of the transcript path (`mine`); those scenarios mask the name.
//! `import` and the seeded entries have deterministic names and stay literal.
//!
//! `mine` finds transcripts in a directory named after the absolute fixture
//! path and keyed by it inside every record, so the fixture carries a `git`
//! stub: on its first `rev-parse --show-toplevel` it copies the `tsrc`
//! template into `cfg/projects/<mangled path>` with `@ROOT@` replaced.
//!
//! The two-way scenarios (C-2922) seed state through one implementation and
//! compare the other reading it: an entry `capture` or `import` wrote is read
//! by `read` and `fold`, and a ledger row `fold` wrote is folded again.
//!
//! Python quirk the binary must match: `import` accepts `"v": true` and
//! `"v": 1.0` because it compares `doc.get("v") == 1`, while `fold` and
//! `route` demand an `int`.

use serde_json::{Value, json};

use crate::fixture::{FixtureSpec, Step};
use crate::scenarios::{
    Implementation, Invocation, MEMORY, Mask, Mode, Probe, Program, Scenario, commit, git, memory,
    plain, symlink, write,
};

const J: Mode = Mode::Json;
const T: Mode = Mode::Text;

const INBOX: &str = ".agents/retro/inbox";
const LEDGER: &str = ".agents/retro/ledger";

/// Valid seeded entries, one per day; the stamp and the day of `ts` agree.
const E1: &str = "20260101T000000Z-000000a1.json";
const E2: &str = "20260102T000000Z-000000a2.json";
const E3: &str = "20260103T000000Z-000000a3.json";
const E4: &str = "20260104T000000Z-000000a4.json";
const E5: &str = "20260105T000000Z-000000a5.json";
const E6: &str = "20260106T000000Z-000000a6.json";

/// Names `import` gives the keys `k1`, `k2` and `k3` (`sha256(key)[:8]`).
const IMP1: &str = "20260101T000000Z-6ab9f1eb.json";
const IMP2: &str = "20260102T030405Z-015f7e6b.json";
const IMP3: &str = "20260103T000000Z-2f5052c9.json";

// --- builders ------------------------------------------------------------------------

fn suffix(mode: Mode) -> &'static str {
    if mode == Mode::Json { "json" } else { "text" }
}

/// One `retro` call named `<slug>-json` or `<slug>-text`; `args` start with the verb.
fn call(slug: &str, mode: Mode, args: &[&str]) -> Invocation {
    Invocation::new(&format!("{slug}-{}", suffix(mode)), args, mode).with_program(Program::Retro)
}

fn both(slug: &str, args: &[&str]) -> Vec<Invocation> {
    vec![call(slug, J, args), call(slug, T, args)]
}

/// An uncompared call run through `by` on both fixtures.
fn setup(slug: &str, args: &[&str], by: Implementation) -> Invocation {
    Invocation::new(slug, args, J)
        .with_program(Program::Retro)
        .as_setup(by)
}

fn probes() -> Vec<Probe> {
    vec![
        Probe::file("gitignore", &format!("{INBOX}/.gitignore")),
        Probe::dir("inbox", INBOX),
        Probe::dir("consumed", &format!("{INBOX}/consumed")),
        Probe::dir("rejected", &format!("{INBOX}/rejected")),
        Probe::dir("ledger", LEDGER),
    ]
}

/// A scenario that only reads: one shared fixture.
fn reading(name: &str, spec: FixtureSpec, invocations: Vec<Invocation>) -> Scenario {
    Scenario::new(name, spec, invocations)
}

/// A scenario that writes: one fixture per side and the inbox and ledger probed.
fn writing(name: &str, spec: FixtureSpec, invocations: Vec<Invocation>) -> Scenario {
    reading(name, spec, invocations)
        .per_side()
        .with_probes(probes())
}

/// A writing scenario in its JSON and its text form, for a call a second run would refuse.
fn pair(stem: &str, spec: &FixtureSpec, build: impl Fn(Mode) -> Vec<Invocation>) -> Vec<Scenario> {
    [J, T]
        .into_iter()
        .map(|mode| {
            let name = format!("{stem}-{}", suffix(mode));
            writing(&name, spec.clone(), build(mode))
        })
        .collect()
}

fn tune(list: Vec<Scenario>, f: impl Fn(Scenario) -> Scenario) -> Vec<Scenario> {
    list.into_iter().map(f).collect()
}

fn with_rows(mut sc: Scenario, rows: &[&str]) -> Scenario {
    sc.probes.extend(
        rows.iter()
            .map(|id| Probe::file(&format!("row-{id}"), &format!("{LEDGER}/{id}.json"))),
    );
    sc
}

/// `capture` names: `<stamp of now>-<8 random hex>.json`.
fn name_mask() -> Mask {
    Mask::Regex(r"\d{8}T\d{6}Z-[0-9a-f]{8}\.json".to_owned())
}

/// `mine` names: the stamp is the transcript's, the digest hashes the fixture path.
fn digest_mask() -> Mask {
    Mask::Regex(r"-[0-9a-f]{8}\.json".to_owned())
}

/// Dates computed from today (`due`, `expires` defaults).
fn date_mask() -> Mask {
    Mask::Regex(r"\d{4}-\d{2}-\d{2}".to_owned())
}

fn repo(extra: Vec<Step>) -> FixtureSpec {
    let mut steps = vec![commit(&[("README.md", "retro fixture\n")])];
    steps.extend(extra);
    git(steps)
}

fn merged(mut base: Value, over: &Value) -> Value {
    if let (Some(slot), Some(extra)) = (base.as_object_mut(), over.as_object()) {
        for (k, v) in extra {
            slot.insert(k.clone(), v.clone());
        }
    }
    base
}

fn without(mut value: Value, keys: &[&str]) -> Value {
    if let Some(map) = value.as_object_mut() {
        for key in keys {
            map.remove(*key);
        }
    }
    value
}

/// A valid self entry; `over` replaces fields.
fn entry(over: &Value) -> Value {
    merged(
        json!({
            "v": 1, "ts": "2026-01-01T00:00:00Z", "kind": "pitfall", "scope": "harness",
            "artifact": "hex-plan", "what": "what happened", "tell": "the observable tell"
        }),
        over,
    )
}

/// A valid entry whose `ts` is day `n` of January 2026.
fn day(n: u32, over: &Value) -> Value {
    entry(&merged(
        json!({"ts": format!("2026-01-{n:02}T00:00:00Z")}),
        over,
    ))
}

/// A valid v1 ledger row; `over` replaces fields.
fn row(id: &str, over: &Value) -> Value {
    merged(
        json!({
            "v": 1, "id": id, "title": "A row", "scope": "harness", "artifact": "hex-plan",
            "kind": "pitfall", "severity": null, "status": "open", "entries": [],
            "occurrences": 0, "folds": 0, "first_seen": null, "last_seen": null,
            "folded_at": null, "cost_min": 0, "versions": [], "fixed": null,
            "owner": "alice", "due": "2099-01-01", "expires": "2099-06-01"
        }),
        over,
    )
}

fn put(name: &str, value: &Value) -> Step {
    put_text(name, &value.to_string())
}

fn put_text(name: &str, text: &str) -> Step {
    write(&format!("{INBOX}/{name}"), text)
}

fn seed_row(id: &str, over: &Value) -> Step {
    write(&format!("{LEDGER}/{id}.json"), &row(id, over).to_string())
}

fn consumed(name: &str, value: &Value) -> Step {
    write(&format!("{INBOX}/consumed/{name}"), &value.to_string())
}

fn decisions(value: &Value) -> Step {
    write("decisions.json", &value.to_string())
}

fn fixed_at(at: &str, stale: &[&str]) -> Value {
    json!({"at": at, "by": "someone", "stale_versions": stale})
}

// --- where -----------------------------------------------------------------------------

const UNSAFE_HOMES: &[(&str, &str)] = &[
    ("absolute", "/abs/retro/"),
    ("parent", "../up/"),
    ("embedded-parent", "a/../b/"),
    ("claude", "docs/.claude/rules/"),
    ("claude-case", ".Claude/rules/"),
    ("git", ".git/retro/"),
    ("github", "x/.github/y/"),
    ("tilde", "~/retro/"),
    ("backslash", "\\\\share/retro/"),
    ("idea", ".idea/x/"),
];

fn in_worktree(invocations: Vec<Invocation>) -> Vec<Invocation> {
    invocations
        .into_iter()
        .map(|inv| inv.in_dir("../wt"))
        .collect()
}

fn worktree_step() -> Step {
    Step::Worktree {
        path: "wt".to_owned(),
        branch: Some("feat".to_owned()),
        lock: false,
        prunable: false,
    }
}

fn retro_home(home: &str) -> Step {
    write(MEMORY, &memory(&format!("- Retro: `{home}`"), ""))
}

fn where_homes() -> Vec<Scenario> {
    let subdir = repo(vec![
        write(
            "pkg/.agents/memory/hex.md",
            &memory("- Retro: `pkg-retro/`", ""),
        ),
        write("pkg/deep/keep.txt", "x\n"),
    ]);
    let mut subdir_runs = Vec::new();
    for mode in [J, T] {
        subdir_runs.push(call("deep", mode, &["where"]).in_dir("pkg/deep"));
        subdir_runs.push(call("top", mode, &["where"]));
    }
    vec![
        writing("retro-where", repo(vec![]), both("where", &["where"])),
        writing(
            "retro-where-custom-home",
            repo(vec![retro_home("docs/retro/")]),
            both("where", &["where"]),
        )
        .with_probes(vec![
            Probe::dir("inbox", "docs/retro/inbox"),
            Probe::file("gitignore", "docs/retro/inbox/.gitignore"),
        ]),
        writing("retro-where-home-from-a-subdirectory", subdir, subdir_runs).with_probes(vec![
            Probe::dir("inbox", INBOX),
            Probe::dir("pkg-inbox", "pkg-retro/inbox"),
        ]),
        writing(
            "retro-where-from-a-worktree",
            repo(vec![worktree_step()]),
            in_worktree(both("where", &["where"])),
        ),
    ]
}

fn where_refusals() -> Vec<Scenario> {
    let mut steps = Vec::new();
    let mut runs = Vec::new();
    for (slug, home) in UNSAFE_HOMES {
        steps.push(write(
            &format!("{slug}/.agents/memory/hex.md"),
            &format!("- Retro: `{home}`\n"),
        ));
        for inv in both(&format!("home-{slug}"), &["where"]) {
            runs.push(inv.in_dir(slug));
        }
    }
    for inv in both("read-absolute", &["read"]) {
        runs.push(inv.in_dir("absolute"));
    }
    for inv in both("capture-absolute", &CAPTURE) {
        runs.push(inv.in_dir("absolute"));
    }
    let linked =
        |name: &str, steps: Vec<Step>| reading(name, repo(steps), both("where", &["where"]));
    vec![
        reading("retro-where-unsafe-homes", repo(steps), runs),
        linked(
            "retro-where-symlinked-home",
            vec![
                write(".agents/keep.txt", "x\n"),
                symlink(".agents/retro", "elsewhere"),
            ],
        ),
        linked(
            "retro-where-symlinked-consumed",
            vec![
                put_text("other/keep", "x\n"),
                symlink(&format!("{INBOX}/consumed"), "other"),
            ],
        ),
        linked(
            "retro-where-symlinked-ledger",
            vec![
                write(".agents/retro/keep.txt", "x\n"),
                symlink(LEDGER, "elsewhere"),
            ],
        ),
        writing(
            "retro-where-tracked-inbox",
            repo(vec![commit(&[(&format!("{INBOX}/.gitignore"), "x\n")])]),
            both("where", &["where"]),
        ),
    ]
}

fn not_a_git_tree() -> Scenario {
    let spec = plain(vec![
        write("decisions.json", "{\"v\": 1}"),
        write(
            "proposals.json",
            &json!({"v": 1, "mode": "loop", "sources": ["hex"], "proposals": []}).to_string(),
        ),
    ]);
    let runs: Vec<(&str, Vec<&str>)> = vec![
        ("where", vec!["where"]),
        ("read", vec!["read"]),
        ("capture", CAPTURE.to_vec()),
        ("mine", vec!["mine"]),
        ("fold", vec!["fold", "decisions.json"]),
        ("import", vec!["import", "decisions.json"]),
        ("route", vec!["route", "proposals.json"]),
    ];
    let invocations = runs
        .iter()
        .flat_map(|(slug, args)| both(slug, args))
        .collect();
    reading("retro-not-a-git-tree", spec, invocations)
}

// --- read ------------------------------------------------------------------------------

const TRACKED: &str = "20260101T000100Z-000000fd.json";
const LINK: &str = "20260101T000101Z-000000fe.json";

fn valid_entries() -> Vec<Step> {
    let nested = json!({"extra": {"a": [1, 2.5, null, true, "x"], "b": {}}});
    vec![
        put(E1, &day(1, &json!({}))),
        put(
            E2,
            &day(
                2,
                &json!({
                    "kind": "slow", "severity": "high", "cost_min": 3.5, "role": "builder",
                    "proposed_change": "Cut it.", "evidence": "log 1", "version": "1.2.3"
                }),
            ),
        ),
        put(
            E3,
            &merged(
                day(
                    3,
                    &json!({
                        "kind": "inconvenient", "scope": "unknown", "source": "trajectory",
                        "cost_min": 0, "ts": "2026-01-03T00:00:00.500Z"
                    }),
                ),
                &nested,
            ),
        ),
        put(
            E4,
            &day(
                4,
                &json!({
                    "scope": "project", "artifact": "project", "source": "seed",
                    "ts": "2026-01-04T00:00:00+00:00", "cost_min": 12.25
                }),
            ),
        ),
        put(
            E5,
            &day(
                5,
                &json!({
                    "kind": "defect", "severity": "medium", "artifact": "hex-plan.v2_x",
                    "what": "caf\u{e9} \u{2713} \u{1f600}", "tell": "line one\nline two"
                }),
            ),
        ),
        put_text("notes.txt", "not an entry\n"),
        put_text(".hidden.json", "{}"),
        put_text("dir.json/keep", "x\n"),
        put(&format!("consumed/{E6}"), &day(6, &json!({}))),
    ]
}

fn bad_entries() -> Vec<(&'static str, String)> {
    let nested = (0..40).fold(json!([]), |inner, _| json!([inner]));
    let on = |over: Value| entry(&over).to_string();
    vec![
        ("bad-json", "{not json".to_owned()),
        ("not-object", "[]".to_owned()),
        ("nested", on(json!({"x": nested}))),
        (
            "over-16-kib",
            format!("{{\"pad\": \"{}\"}}", "x".repeat(17_000)),
        ),
        ("no-v", without(entry(&json!({})), &["v"]).to_string()),
        ("v2", on(json!({"v": 2}))),
        ("v-string", on(json!({"v": "1"}))),
        ("v-true", on(json!({"v": true}))),
        ("v-float", on(json!({"v": 1.0}))),
        ("kind", on(json!({"kind": "bogus"}))),
        ("source", on(json!({"source": "model"}))),
        ("scope", on(json!({"scope": "other"}))),
        ("scope-unknown-self", on(json!({"scope": "unknown"}))),
        ("artifact-upper", on(json!({"artifact": "Hex"}))),
        ("artifact-empty", on(json!({"artifact": ""}))),
        ("artifact-long", on(json!({"artifact": "a".repeat(65)}))),
        ("severity", on(json!({"severity": "urgent"}))),
        ("cost-negative", on(json!({"cost_min": -1}))),
        ("cost-string", on(json!({"cost_min": "5"}))),
        ("what-blank", on(json!({"what": "   "}))),
        ("what-long", on(json!({"what": "x".repeat(2001)}))),
        (
            "tell-missing",
            without(entry(&json!({})), &["tell"]).to_string(),
        ),
        ("proposed-int", on(json!({"proposed_change": 5}))),
        ("role-int", on(json!({"role": 1}))),
        ("ts-date", on(json!({"ts": "2026-01-01"}))),
        ("ts-offset", on(json!({"ts": "2026-01-01T00:00:00+02:00"}))),
        ("ts-naive", on(json!({"ts": "2026-01-01T00:00:00"}))),
        ("ts-int", on(json!({"ts": 5}))),
    ]
}

fn skipped_entries() -> Vec<Step> {
    let mut steps = vec![put(E1, &day(1, &json!({})))];
    for (n, (_, text)) in (1u32..).zip(bad_entries()) {
        steps.push(put_text(
            &format!("202601{n:02}T000200Z-{n:08x}.json"),
            &text,
        ));
    }
    steps.push(commit(&[(
        &format!("{INBOX}/{TRACKED}"),
        &entry(&json!({})).to_string(),
    )]));
    steps.push(symlink(&format!("{INBOX}/{LINK}"), E1));
    steps
}

fn read_scenarios() -> Vec<Scenario> {
    let read = || both("read", &["read"]);
    vec![
        reading("retro-read-empty", repo(vec![]), read()),
        reading("retro-read-valid", repo(valid_entries()), read()),
        reading("retro-read-skipped", repo(skipped_entries()), read()),
        reading(
            "retro-read-in-a-custom-home",
            repo(vec![
                retro_home("docs/retro/"),
                write(
                    "docs/retro/inbox/20260101T000000Z-000000a1.json",
                    &day(1, &json!({})).to_string(),
                ),
                put(E2, &day(2, &json!({}))),
            ]),
            read(),
        ),
        reading("retro-read-not-a-git-tree", plain(vec![]), read()),
    ]
}

// --- capture ---------------------------------------------------------------------------

const CAPTURE: [&str; 11] = [
    "capture",
    "--kind",
    "pitfall",
    "--scope",
    "harness",
    "--artifact",
    "hex-plan",
    "--what",
    "a tool call failed",
    "--tell",
    "exit 1 with no output",
];

/// `capture`, then `read` to show what was written; names and stamps masked.
fn captured(stem: &str, spec: &FixtureSpec, args: &[&str]) -> Vec<Scenario> {
    tune(
        pair(stem, spec, |mode| {
            vec![call("capture", mode, args), call("read", J, &["read"])]
        }),
        |sc| sc.with_masks(vec![name_mask()]).with_timestamps(),
    )
}

fn capture_scenarios() -> Vec<Scenario> {
    let wide = "caf\u{e9} \u{2713} \u{1f600} na\u{ef}ve";
    let long = "a".repeat(2000);
    let options = [
        "capture",
        "--kind=defect",
        "--scope",
        "project",
        "--art",
        "project",
        "--what",
        "w",
        "--tell",
        "t",
        "--sev",
        "medium",
        "--proposed",
        "Do x",
        "--ev",
        "see log",
    ];
    let unicode = [
        "capture",
        "--kind",
        "slow",
        "--scope",
        "harness",
        "--artifact",
        "hex-plan",
        "--what",
        wide,
        "--tell",
        "line one\nline two",
    ];
    let limits = [
        "capture",
        "--kind",
        "slow",
        "--scope",
        "harness",
        "--artifact",
        "hex-plan.v2_x",
        "--what",
        long.as_str(),
        "--tell",
        long.as_str(),
        "--proposed-change",
        long.as_str(),
        "--evidence",
        long.as_str(),
    ];
    let beside = repo(vec![
        put(E1, &day(1, &json!({}))),
        put(E2, &day(2, &json!({"severity": "high"}))),
        put_text("20260103T000000Z-000000a3.json", "{not json"),
    ]);
    let mut out = Vec::new();
    out.extend(captured("retro-capture", &repo(vec![]), &CAPTURE));
    out.extend(captured("retro-capture-options", &repo(vec![]), &options));
    out.extend(captured("retro-capture-unicode", &repo(vec![]), &unicode));
    out.extend(captured("retro-capture-limits", &repo(vec![]), &limits));
    out.extend(captured("retro-capture-beside-entries", &beside, &CAPTURE));
    out.extend(tune(
        captured(
            "retro-capture-in-a-custom-home",
            &repo(vec![retro_home("docs/retro/")]),
            &CAPTURE,
        ),
        |mut sc| {
            sc.probes
                .push(Probe::dir("custom-inbox", "docs/retro/inbox"));
            sc
        },
    ));
    out.extend(tune(
        pair(
            "retro-capture-from-a-worktree",
            &repo(vec![worktree_step()]),
            |mode| in_worktree(vec![call("capture", mode, &CAPTURE)]),
        ),
        |sc| sc.with_masks(vec![name_mask()]).with_timestamps(),
    ));
    out
}

fn cap<'a>(artifact: &'a str, what: &'a str, tell: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "capture",
        "--kind",
        "slow",
        "--scope",
        "harness",
        "--artifact",
        artifact,
        "--what",
        what,
        "--tell",
        tell,
    ];
    args.extend_from_slice(extra);
    args
}

fn capture_refusals() -> Scenario {
    let long = "x".repeat(2001);
    let wide = "\u{e9}".repeat(2000);
    let artifact_long = "a".repeat(65);
    let cases: Vec<(&str, Vec<&str>)> = vec![
        ("artifact-upper", cap("Hex", "w", "t", &[])),
        ("artifact-empty", cap("", "w", "t", &[])),
        ("artifact-long", cap(&artifact_long, "w", "t", &[])),
        ("artifact-dash", cap("-x", "w", "t", &[])),
        ("artifact-space", cap("a b", "w", "t", &[])),
        ("what-empty", cap("a", "", "t", &[])),
        ("what-blank", cap("a", "   ", "t", &[])),
        ("what-long", cap("a", &long, "t", &[])),
        ("tell-empty", cap("a", "w", "", &[])),
        ("tell-long", cap("a", "w", &long, &[])),
        (
            "proposed-long",
            cap("a", "w", "t", &["--proposed-change", &long]),
        ),
        ("evidence-long", cap("a", "w", "t", &["--evidence", &long])),
        ("over-16-kib", cap("a", &wide, &wide, &[])),
        (
            "missing-what",
            vec![
                "capture",
                "--kind",
                "slow",
                "--scope",
                "harness",
                "--artifact",
                "a",
                "--tell",
                "t",
            ],
        ),
        ("missing-all", vec!["capture"]),
        (
            "bad-kind",
            vec![
                "capture",
                "--kind",
                "bogus",
                "--scope",
                "harness",
                "--artifact",
                "a",
                "--what",
                "w",
                "--tell",
                "t",
            ],
        ),
        (
            "bad-scope",
            vec![
                "capture",
                "--kind",
                "slow",
                "--scope",
                "unknown",
                "--artifact",
                "a",
                "--what",
                "w",
                "--tell",
                "t",
            ],
        ),
        (
            "bad-severity",
            cap("a", "w", "t", &["--severity", "urgent"]),
        ),
        ("value-missing", vec!["capture", "--what"]),
        ("unknown-option", cap("a", "w", "t", &["--bogus", "x"])),
        ("positional", cap("a", "w", "t", &["extra"])),
        ("ambiguous-prefix", cap("a", "w", "t", &["--s", "x"])),
    ];
    let invocations = cases
        .iter()
        .flat_map(|(slug, args)| both(slug, args))
        .collect();
    reading("retro-capture-refusals", repo(vec![]), invocations)
}

// --- mine ------------------------------------------------------------------------------

const GIT_STUB: &str = r#"#!/bin/sh
bin=$(dirname "$0")
PATH=${PATH#"$bin":}
if [ "$1" = rev-parse ] && [ "$2" = --show-toplevel ]; then
  top=$(git rev-parse --show-toplevel) || exit 1
  name=$(printf %s "$top" | sed 's/[^A-Za-z0-9]/-/g')
  dest="$top/cfg/projects/$name"
  if [ -d "$top/tsrc" ] && [ ! -d "$dest" ]; then
    mkdir -p "$dest" && cp -R "$top/tsrc/." "$dest/"
    for f in $(find "$dest" -name '*.jsonl'); do
      sed "s|@ROOT@|$top|g" "$f" > "$f.tmp" && mv "$f.tmp" "$f"
    done
  fi
fi
exec git "$@"
"#;

const LOCK: &str = "[[skill]]\nname = \"hex-plan\"\npinned = \"pin1\"\n";

fn record(kind: &str, ts: &str, block: &Value) -> String {
    json!({
        "type": kind, "timestamp": ts, "cwd": "@ROOT@", "version": "2.1.0",
        "message": {"content": [block]}
    })
    .to_string()
}

fn used(ts: &str, id: &str, name: &str, input: &Value) -> String {
    record(
        "assistant",
        ts,
        &json!({"type": "tool_use", "id": id, "name": name, "input": input}),
    )
}

fn done(ts: &str, id: &str, error: bool) -> String {
    let block = json!({"type": "tool_result", "tool_use_id": id, "content": "x"});
    let block = if error {
        merged(block, &json!({"is_error": true}))
    } else {
        block
    };
    record("user", ts, &block)
}

fn bash(command: &str) -> Value {
    json!({"command": command})
}

fn lines(records: &[String]) -> String {
    records.join("\n") + "\n"
}

/// Seven crossed deltas in the main session and its sub-agent: six slow, one pitfall.
fn main_session() -> String {
    lines(&[
        used(
            "2026-01-01T10:00:00Z",
            "u1",
            "Bash",
            &bash("cd src && cargo build --release"),
        ),
        done("2026-01-01T10:12:00Z", "u1", false),
        used("2026-01-01T10:13:00Z", "u2", "Bash", &bash("cargo test")),
        done("2026-01-01T10:13:05Z", "u2", true),
        used("2026-01-01T10:13:10Z", "u3", "Bash", &bash("cargo test")),
        done("2026-01-01T10:13:15Z", "u3", true),
        used(
            "2026-01-01T10:14:00Z",
            "u4",
            "Skill",
            &json!({"skill": "hex-plan"}),
        ),
        used("2026-01-01T10:15:00Z", "u5", "Bash", &bash("make slow")),
        done("2026-01-01T10:30:00Z", "u5", false),
        used(
            "2026-01-01T10:31:00Z",
            "u6",
            "Bash",
            &bash("FOO=bar timeout 30 python3.11 -m pytest"),
        ),
        done("2026-01-01T10:42:00Z", "u6", false),
        used(
            "2026-01-01T10:43:00Z",
            "u7",
            "Read",
            &json!({"file_path": "x"}),
        ),
        done("2026-01-01T11:03:00Z", "u7", false),
        used(
            "2026-01-01T11:04:00Z",
            "u8",
            "Bash",
            &bash("PW= hunter2 psql"),
        ),
        done("2026-01-01T11:14:30Z", "u8", false),
        json!({"type": "summary", "summary": "s"}).to_string(),
    ])
}

fn sub_agent() -> String {
    lines(&[
        used(
            "2026-01-01T10:20:00Z",
            "a1",
            "Bash",
            &bash("cargo clippy --all"),
        ),
        done("2026-01-01T10:35:00Z", "a1", false),
    ])
}

/// A file with unrecognised records: bad JSON, an unknown block type and a record with no time.
fn odd_session() -> String {
    let odd = record(
        "assistant",
        "2026-01-01T11:00:00Z",
        &json!({"type": "mystery"}),
    )
    .replace("2.1.0", "2.0.9");
    format!("not json\n{odd}\n{{\"type\":\"user\"}}\n")
}

fn text_only_session() -> String {
    lines(&[
        record(
            "assistant",
            "2026-01-01T09:00:00Z",
            &json!({"type": "text", "text": "hi"}),
        ),
        record(
            "user",
            "2026-01-01T09:01:00Z",
            &json!({"type": "text", "text": "ok"}),
        ),
    ])
}

fn mine_repo(templates: &[(&str, String)]) -> FixtureSpec {
    let mut steps = vec![commit(&[
        ("README.md", "retro fixture\n"),
        ("grimoire.lock", LOCK),
    ])];
    steps.extend(
        templates
            .iter()
            .map(|(path, text)| write(&format!("tsrc/{path}"), text)),
    );
    steps.push(Step::Stub {
        name: "git".to_owned(),
        script: GIT_STUB.to_owned(),
    });
    git(steps)
}

fn mined_repo() -> FixtureSpec {
    mine_repo(&[
        ("s1.jsonl", main_session()),
        ("s2.jsonl", odd_session()),
        ("s1/subagents/agent-a.jsonl", sub_agent()),
    ])
}

fn mine_call(slug: &str, mode: Mode, args: &[&str]) -> Invocation {
    let mut full = vec!["mine"];
    full.extend_from_slice(args);
    call(slug, mode, &full).with_env("CLAUDE_CONFIG_DIR", "cfg")
}

fn mine_scenarios() -> Vec<Scenario> {
    let masked = |sc: Scenario| sc.with_masks(vec![digest_mask()]);
    let mut out = tune(
        pair("retro-mine", &mined_repo(), |mode| {
            vec![
                mine_call("mine", mode, &[]),
                mine_call("again", mode, &[]),
                call("read", J, &["read"]),
            ]
        }),
        masked,
    );
    out.extend(tune(
        pair("retro-mine-transcripts-option", &mined_repo(), |mode| {
            vec![
                call("mine", mode, &["mine", "--trans", "{root}/cfg/projects"]),
                call("read", J, &["read"]),
            ]
        }),
        masked,
    ));
    out.extend(pair(
        "retro-mine-no-tool-pairs",
        &mine_repo(&[("s.jsonl", text_only_session())]),
        |mode| vec![mine_call("mine", mode, &[]), mine_call("again", mode, &[])],
    ));
    out.push(mine_nothing());
    out
}

fn mine_nothing() -> Scenario {
    let spec = repo(vec![write(
        "../home/.claude/projects/elsewhere/x.jsonl",
        "{}\n",
    )]);
    let mut runs = Vec::new();
    for mode in [J, T] {
        runs.push(call("default-dir", mode, &["mine"]));
        runs.push(mine_call("config-dir", mode, &[]));
        runs.push(call(
            "missing",
            mode,
            &["mine", "--transcripts", "{root}/missing"],
        ));
        runs.push(call(
            "a-file",
            mode,
            &["mine", "--transcripts", "{root}/README.md"],
        ));
    }
    reading("retro-mine-nothing-to-mine", spec, runs)
}

// --- fold ------------------------------------------------------------------------------

fn create_item(id: &str, over: &Value) -> Value {
    merged(
        json!({
            "id": id, "title": "Slow build", "scope": "harness", "artifact": "hex-plan",
            "kind": "slow", "owner": "alice", "due": "2099-01-01", "expires": "2099-06-01"
        }),
        over,
    )
}

fn fold_case(
    stem: &str,
    seed: Vec<Step>,
    dec: &Value,
    args: &[&str],
    rows: &[&str],
) -> Vec<Scenario> {
    let mut steps = seed;
    steps.push(decisions(dec));
    let mut full = vec!["fold", "decisions.json"];
    full.extend_from_slice(args);
    tune(
        pair(stem, &repo(steps), |mode| vec![call("fold", mode, &full)]),
        |sc| with_rows(sc.with_timestamps(), rows),
    )
}

fn dated(list: Vec<Scenario>) -> Vec<Scenario> {
    tune(list, |sc| sc.with_masks(vec![date_mask()]))
}

fn fold_create() -> Vec<Scenario> {
    let one = json!({"v": 1, "create": [create_item("slow-build", &json!({}))]});
    let defaults = json!({"v": 1, "create": [without(create_item("slow-build", &json!({})), &["due", "expires"])]});
    let many = json!({"v": 1, "create": [
        create_item("beta-row", &json!({"title": "Gr\u{f6}\u{df}e \u{2713} \u{1f600}", "scope": "unknown"})),
        create_item("alpha-row", &json!({"due": "2099-03-01", "expires": "2099-03-01"})),
    ]});
    let mut out = fold_case("retro-fold-create", vec![], &one, &[], &["slow-build"]);
    out.extend(dated(fold_case(
        "retro-fold-create-default-dates",
        vec![],
        &defaults,
        &[],
        &["slow-build"],
    )));
    out.extend(fold_case(
        "retro-fold-create-several",
        vec![],
        &many,
        &[],
        &["alpha-row", "beta-row"],
    ));
    out
}

fn fold_assign() -> Vec<Scenario> {
    let lock = write("grimoire.lock", LOCK);
    let seed = vec![
        put(E1, &day(1, &json!({"version": "1.0", "severity": "low"}))),
        put(E2, &day(2, &json!({"severity": "high"}))),
        put(E3, &day(3, &json!({}))),
        lock,
    ];
    let dec = json!({"v": 1,
        "create": [create_item("slow-build", &json!({}))],
        "assign": [{"file": E1, "id": "slow-build"}, {"file": E2, "id": "slow-build"}]});
    let trajectory =
        json!({"scope": "unknown", "source": "trajectory", "version": "1.0.0", "kind": "slow"});
    let cost_seed = vec![
        put(
            E1,
            &day(1, &merged(trajectory.clone(), &json!({"cost_min": 5}))),
        ),
        put(E2, &day(2, &merged(trajectory, &json!({"cost_min": 7.5})))),
        put(
            E3,
            &day(
                3,
                &json!({"kind": "slow", "source": "trajectory", "cost_min": 30}),
            ),
        ),
        put_text(
            ".mine-state.json",
            &json!({"files": {}, "written": [E1, E2]}).to_string(),
        ),
    ];
    let cost = json!({"v": 1,
        "create": [create_item("slow-build", &json!({}))],
        "assign": [{"file": E1, "id": "slow-build"}, {"file": E2, "id": "slow-build"}, {"file": E3, "id": "slow-build"}]});
    let mut out = fold_case("retro-fold-assign", seed, &dec, &[], &["slow-build"]);
    out.extend(fold_case(
        "retro-fold-trusted-cost",
        cost_seed,
        &cost,
        &[],
        &["slow-build"],
    ));
    out.extend(fold_case(
        "retro-fold-wall-minutes-make-a-row-big",
        vec![seed_row("costly", &json!({"cost_min": 12}))],
        &json!({"v": 1, "set": [{"id": "costly", "owner": "zed"}]}),
        &["--wall-min", "100"],
        &["costly"],
    ));
    for (slug, wall) in [("negative", "-5"), ("fraction", "12.5")] {
        out.extend(fold_case(
            &format!("retro-fold-wall-minutes-{slug}"),
            vec![seed_row("costly", &json!({"cost_min": 12}))],
            &json!({"v": 1, "set": [{"id": "costly", "owner": "zed"}]}),
            &["--wall-min", wall],
            &["costly"],
        ));
    }
    out
}

fn fold_status() -> Vec<Scenario> {
    let seed = vec![
        seed_row("fix-me", &json!({"versions": ["1.0", "unknown"]})),
        seed_row("ship-me", &json!({"versions": ["1.0"]})),
        seed_row("defer-me", &json!({})),
        seed_row("reopen-me", &json!({"status": "deferred"})),
        seed_row(
            "lapsed",
            &json!({"status": "expired", "expired_at": "2026-01-01T00:00:00Z"}),
        ),
        seed_row(
            "fixed-up",
            &json!({"status": "fixed", "fixed": fixed_at("2026-01-01T00:00:00Z", &[])}),
        ),
    ];
    let dec = json!({"v": 1, "status": [
        {"id": "fix-me", "to": "fixed", "by": "abc123"},
        {"id": "ship-me", "to": "fixed", "by": "def", "shipped": true},
        {"id": "defer-me", "to": "deferred", "declined": true},
        {"id": "reopen-me", "to": "open"},
        {"id": "lapsed", "to": "open"},
        {"id": "fixed-up", "to": "deferred"}]});
    let rows = [
        "fix-me",
        "ship-me",
        "defer-me",
        "reopen-me",
        "lapsed",
        "fixed-up",
    ];
    let reopen = vec![
        seed_row(
            "old-fix",
            &json!({"status": "fixed", "fixed": fixed_at("2025-12-01T00:00:00Z", &[])}),
        ),
        seed_row(
            "stale-fix",
            &json!({"status": "fixed", "fixed": fixed_at("2025-12-01T00:00:00Z", &["1.0"])}),
        ),
        put(E1, &day(1, &json!({"version": "2.0"}))),
        put(E2, &day(2, &json!({"version": "1.0"}))),
    ];
    let reopening =
        json!({"v": 1, "assign": [{"file": E1, "id": "old-fix"}, {"file": E2, "id": "stale-fix"}]});
    let declined = vec![
        seed_row(
            "decl-a",
            &json!({"status": "deferred", "declined_at": "2026-01-02T00:00:00Z"}),
        ),
        seed_row(
            "decl-b",
            &json!({"status": "deferred", "declined_at": "2026-01-02T00:00:00Z"}),
        ),
        put(E1, &day(1, &json!({}))),
        put(E3, &day(3, &json!({}))),
    ];
    let later =
        json!({"v": 1, "assign": [{"file": E3, "id": "decl-a"}, {"file": E1, "id": "decl-b"}]});
    let mut out = fold_case("retro-fold-status", seed, &dec, &[], &rows);
    out.extend(fold_case(
        "retro-fold-reopens-a-fixed-row",
        reopen,
        &reopening,
        &[],
        &["old-fix", "stale-fix"],
    ));
    out.extend(fold_case(
        "retro-fold-later-entry-lifts-a-decline",
        declined,
        &later,
        &[],
        &["decl-a", "decl-b"],
    ));
    out
}

fn fold_listing() -> Vec<Scenario> {
    let old = json!({"due": "2019-01-01", "expires": "2020-01-01"});
    let seed = vec![
        seed_row(
            "big-one",
            &json!({"occurrences": 3, "folds": 2, "entries": ["x1.json", "x2.json", "x3.json"]}),
        ),
        seed_row("late-one", &json!({"due": "2020-01-01"})),
        seed_row("old-one", &old),
        seed_row(
            "deferred-old",
            &merged(old.clone(), &json!({"status": "deferred"})),
        ),
        seed_row(
            "done-one",
            &merged(
                old,
                &json!({"status": "fixed", "fixed": fixed_at("2026-01-01T00:00:00Z", &[])}),
            ),
        ),
        seed_row("quiet-one", &json!({})),
        seed_row("reopen-one", &json!({"status": "reopened"})),
        seed_row(
            "declined-big",
            &json!({"status": "deferred", "occurrences": 3, "folds": 2, "declined_at": "2026-01-01T00:00:00Z"}),
        ),
        seed_row(
            "already-expired",
            &json!({"status": "expired", "expired_at": "2026-01-01T00:00:00Z", "expires": "2020-01-01"}),
        ),
        write(
            &format!("{LEDGER}/legacy-row.json"),
            &without(
                row("legacy-row", &json!({"occurrences": 3, "folds": 2})),
                &["owner", "due", "expires"],
            )
            .to_string(),
        ),
    ];
    let rows = [
        "old-one",
        "deferred-old",
        "done-one",
        "already-expired",
        "legacy-row",
    ];
    let restart = vec![
        seed_row(
            "old-one",
            &json!({"status": "expired", "expired_at": "2026-01-01T00:00:00Z", "due": "2019-01-01", "expires": "2020-01-01"}),
        ),
        put(E1, &day(1, &json!({}))),
    ];
    let restarting = json!({"v": 1, "assign": [{"file": E1, "id": "old-one"}]});
    let mut out = fold_case(
        "retro-fold-lists-rows-that-need-attention",
        seed,
        &json!({"v": 1}),
        &[],
        &rows,
    );
    out.extend(dated(fold_case(
        "retro-fold-new-evidence-restarts-an-expired-row",
        restart,
        &restarting,
        &[],
        &["old-one"],
    )));
    out
}

fn fold_moves() -> Vec<Scenario> {
    let moves = vec![
        put(E1, &day(1, &json!({}))),
        put_text(E2, "{not json"),
        put(E3, &without(day(3, &json!({})), &["tell"])),
        put(E4, &day(4, &json!({"v": 2}))),
        commit(&[(&format!("{INBOX}/{E5}"), &day(5, &json!({})).to_string())]),
        put(E6, &day(6, &json!({}))),
        put_text(".mine-state.json", "[1]"),
    ];
    let ignoring = json!({"v": 1, "ignore": [{"file": E1, "reason": "noise"}]});
    let from_consumed = vec![
        seed_row("target-row", &json!({})),
        seed_row("done-row", &json!({"entries": [E2]})),
        consumed(E1, &day(1, &json!({"version": "3.0"}))),
        consumed(E2, &day(2, &json!({}))),
        consumed(E3, &day(3, &json!({}))),
    ];
    let assigning = json!({"v": 1,
        "assign": [{"file": E1, "id": "target-row"}, {"file": E2, "id": "done-row"}],
        "ignore": [{"file": E3, "reason": "seen"}]});
    let mut out = fold_case(
        "retro-fold-moves-consumed-and-rejected-entries",
        moves,
        &ignoring,
        &[],
        &[],
    );
    out.extend(fold_case(
        "retro-fold-assigns-from-consumed",
        from_consumed,
        &assigning,
        &[],
        &["target-row", "done-row"],
    ));
    out
}

fn fold_set() -> Vec<Scenario> {
    let dec = json!({"v": 1, "set": [
        {"id": "owned-row", "owner": "bob", "due": "2099-03-01"},
        {"id": "owned-row", "expires": "2099-12-31"}]});
    fold_case(
        "retro-fold-set",
        vec![seed_row("owned-row", &json!({}))],
        &dec,
        &[],
        &["owned-row"],
    )
}

fn fold_scenarios() -> Vec<Scenario> {
    [
        fold_create(),
        fold_assign(),
        fold_status(),
        fold_listing(),
        fold_moves(),
        fold_set(),
    ]
    .concat()
}

// --- fold refusals ---------------------------------------------------------------------

fn create_case(over: &Value) -> String {
    json!({"v": 1, "create": [create_item("new-row", over)]}).to_string()
}

fn create_refusals() -> Vec<(&'static str, String)> {
    let omit = |keys: &[&str]| {
        json!({"v": 1, "create": [without(create_item("new-row", &json!({})), keys)]}).to_string()
    };
    vec![
        ("create-not-list", json!({"create": {}}).to_string()),
        ("create-item-not-object", json!({"create": ["x"]}).to_string()),
        ("create-missing-owner", omit(&["owner"])),
        ("create-title-not-string", create_case(&json!({"title": 5}))),
        ("create-id-short", create_case(&json!({"id": "ab"}))),
        ("create-id-upper", create_case(&json!({"id": "Ab-c"}))),
        ("create-id-underscore", create_case(&json!({"id": "a_b"}))),
        ("create-id-existing", create_case(&json!({"id": "exists-row"}))),
        (
            "create-id-twice",
            json!({"v": 1, "create": [create_item("new-row", &json!({})), create_item("new-row", &json!({}))]}).to_string(),
        ),
        ("create-title-empty", create_case(&json!({"title": ""}))),
        ("create-title-long", create_case(&json!({"title": "t".repeat(121)}))),
        ("create-scope", create_case(&json!({"scope": "other"}))),
        ("create-artifact", create_case(&json!({"artifact": "Bad Name"}))),
        ("create-kind", create_case(&json!({"kind": "bogus"}))),
        ("create-owner-blank", create_case(&json!({"owner": "  "}))),
        ("create-owner-long", create_case(&json!({"owner": "o".repeat(81)}))),
        ("create-due-month", create_case(&json!({"due": "2026-13-01"}))),
        ("create-due-compact", create_case(&json!({"due": "20260101"}))),
        ("create-expires-word", create_case(&json!({"expires": "tomorrow"}))),
        ("create-due-after-expires", create_case(&json!({"due": "2099-07-01"}))),
        ("create-due-after-default-expires", omit(&["expires"]).replace("2099-01-01", "2099-12-31")),
    ]
}

fn item_refusals() -> Vec<(&'static str, String)> {
    let dec = |key: &str, items: Value| json!({"v": 1, (key): items}).to_string();
    vec![
        ("set-unknown-id", dec("set", json!([{"id": "nope-row", "owner": "x"}]))),
        ("set-no-fields", dec("set", json!([{"id": "exists-row"}]))),
        ("set-owner-blank", dec("set", json!([{"id": "exists-row", "owner": " "}]))),
        ("set-due-bad", dec("set", json!([{"id": "exists-row", "due": "soon"}]))),
        ("set-due-after-expires", dec("set", json!([{"id": "exists-row", "due": "2099-12-31"}]))),
        ("assign-slash", dec("assign", json!([{"file": "a/b.json", "id": "exists-row"}]))),
        ("assign-dotdot", dec("assign", json!([{"file": "..", "id": "exists-row"}]))),
        ("assign-hidden", dec("assign", json!([{"file": ".x.json", "id": "exists-row"}]))),
        ("assign-empty", dec("assign", json!([{"file": "", "id": "exists-row"}]))),
        ("assign-backslash", dec("assign", json!([{"file": "a\\b.json", "id": "exists-row"}]))),
        ("assign-twice", dec("assign", json!([{"file": E1, "id": "exists-row"}, {"file": E1, "id": "exists-row"}]))),
        ("assign-and-ignore", json!({"v": 1, "assign": [{"file": E1, "id": "exists-row"}], "ignore": [{"file": E1, "reason": "x"}]}).to_string()),
        ("assign-unknown-file", dec("assign", json!([{"file": "nope.json", "id": "exists-row"}]))),
        ("assign-unknown-id", dec("assign", json!([{"file": E1, "id": "nope-row"}]))),
        ("assign-bad-consumed", dec("assign", json!([{"file": E3, "id": "exists-row"}]))),
        ("assign-missing-id", dec("assign", json!([{"file": E1}]))),
        ("ignore-missing-reason", dec("ignore", json!([{"file": E1}]))),
        ("ignore-not-list", dec("ignore", json!("x"))),
        ("status-unknown-id", dec("status", json!([{"id": "nope-row", "to": "open"}]))),
        ("status-to-expired", dec("status", json!([{"id": "exists-row", "to": "expired"}]))),
        ("status-fixed-no-by", dec("status", json!([{"id": "exists-row", "to": "fixed"}]))),
        ("status-fixed-blank-by", dec("status", json!([{"id": "exists-row", "to": "fixed", "by": "  "}]))),
        ("status-shipped-string", dec("status", json!([{"id": "exists-row", "to": "fixed", "by": "b", "shipped": "yes"}]))),
        ("status-shipped-not-fixed", dec("status", json!([{"id": "exists-row", "to": "open", "shipped": true}]))),
        ("status-declined-string", dec("status", json!([{"id": "exists-row", "to": "deferred", "declined": 1}]))),
        ("status-declined-not-deferred", dec("status", json!([{"id": "exists-row", "to": "open", "declined": true}]))),
    ]
}

fn top_refusals() -> Vec<(&'static str, String)> {
    vec![
        ("not-json", "{nope".to_owned()),
        ("not-object", "[1]".to_owned()),
        ("v2", json!({"v": 2}).to_string()),
        ("v-true", json!({"v": true}).to_string()),
        ("v-string", json!({"v": "1"}).to_string()),
        ("v-float", "{\"v\": 1.0}".to_owned()),
    ]
}

fn fold_refusals() -> Vec<Scenario> {
    let cases: Vec<_> = [top_refusals(), create_refusals(), item_refusals()].concat();
    let mut steps = vec![
        put(E1, &day(1, &json!({}))),
        consumed(E2, &day(2, &json!({}))),
        write(&format!("{INBOX}/consumed/{E3}"), "{bad"),
        seed_row("exists-row", &json!({})),
    ];
    steps.extend(
        cases
            .iter()
            .map(|(slug, text)| write(&format!("d/{slug}.json"), text)),
    );
    let mut invocations: Vec<Invocation> = cases
        .iter()
        .flat_map(|(slug, _)| both(slug, &["fold", &format!("d/{slug}.json")]))
        .collect();
    for (slug, args) in [
        ("file-missing", vec!["fold", "d/missing.json"]),
        ("file-is-a-directory", vec!["fold", "d"]),
        ("usage-no-file", vec!["fold"]),
        ("usage-two-files", vec!["fold", "d/v2.json", "d/v2.json"]),
        (
            "usage-wall-word",
            vec!["fold", "d/v2.json", "--wall-min", "abc"],
        ),
        (
            "usage-wall-missing",
            vec!["fold", "d/v2.json", "--wall-min"],
        ),
    ] {
        invocations.extend(both(slug, &args));
    }
    let mut out = vec![reading("retro-fold-refusals", repo(steps), invocations)];
    out.push(fold_empty());
    out.extend(corrupt_ledgers());
    out
}

fn fold_empty() -> Scenario {
    let steps = vec![
        write("d/v-only.json", "{\"v\": 1}"),
        write("d/bare.json", "{}"),
        write(
            "d/lists.json",
            &json!({"create": [], "set": [], "assign": [], "ignore": [], "status": []}).to_string(),
        ),
    ];
    let invocations = ["v-only", "bare", "lists"]
        .iter()
        .flat_map(|slug| both(slug, &["fold", &format!("d/{slug}.json")]))
        .collect();
    reading("retro-fold-nothing-to-do", repo(steps), invocations).with_timestamps()
}

fn corrupt_ledgers() -> Vec<Scenario> {
    let bad = |over: Value| row("bad-row", &over).to_string();
    let cases: Vec<(&str, String)> = vec![
        ("not-json", "{".to_owned()),
        ("not-object", "[]".to_owned()),
        ("v2", bad(json!({"v": 2}))),
        ("status", bad(json!({"status": "weird"}))),
        ("entries", bad(json!({"entries": 3}))),
        ("occurrences", bad(json!({"occurrences": "3"}))),
        ("severity", bad(json!({"severity": "urgent"}))),
        ("fixed", bad(json!({"fixed": "yes"}))),
        ("owner", bad(json!({"owner": " "}))),
        ("due", bad(json!({"due": "soon"}))),
        ("declined-at", bad(json!({"declined_at": "x"}))),
        ("first-seen", bad(json!({"first_seen": "yesterday"}))),
    ];
    cases
        .into_iter()
        .map(|(slug, text)| {
            let steps = vec![
                write(&format!("{LEDGER}/bad-row.json"), &text),
                write("decisions.json", "{\"v\": 1}"),
            ];
            reading(
                &format!("retro-fold-corrupt-ledger-{slug}"),
                repo(steps),
                both("fold", &["fold", "decisions.json"]),
            )
        })
        .collect()
}

// --- import ----------------------------------------------------------------------------

fn seed_entry(over: &Value) -> Value {
    entry(&merged(
        json!({"source": "seed", "scope": "project", "artifact": "project"}),
        over,
    ))
}

fn item(key: &str, ts: &str) -> Value {
    json!({"key": key, "entry": seed_entry(&json!({"ts": ts}))})
}

fn entries_doc(items: &Value) -> Value {
    json!({"v": 1, "entries": items})
}

fn three_items() -> Value {
    json!([
        item("k1", "2026-01-01T00:00:00Z"),
        item("k2", "2026-01-02T03:04:05+00:00"),
        item("k3", "2026-01-03T00:00:00.500Z"),
    ])
}

fn import_case(stem: &str, seed: Vec<Step>, doc: &Value) -> Vec<Scenario> {
    let mut steps = seed;
    steps.push(write("entries.json", &doc.to_string()));
    pair(stem, &repo(steps), |mode| {
        vec![
            call("import", mode, &["import", "entries.json"]),
            call("read", J, &["read"]),
            call("again", mode, &["import", "entries.json"]),
        ]
    })
}

fn import_scenarios() -> Vec<Scenario> {
    let mut out = import_case("retro-import", vec![], &entries_doc(&three_items()));
    out.extend(import_case(
        "retro-import-duplicate-keys",
        vec![],
        &entries_doc(&json!([
            item("k1", "2026-01-01T00:00:00Z"),
            item("k1", "2026-02-01T00:00:00Z")
        ])),
    ));
    for (slug, v) in [("true", json!(true)), ("float", json!(1.0))] {
        out.extend(import_case(
            &format!("retro-import-version-as-{slug}"),
            vec![],
            &json!({"v": v, "entries": [item("k1", "2026-01-01T00:00:00Z")]}),
        ));
    }
    out.extend(import_dedupe());
    out.extend(import_all_or_nothing());
    out.push(import_refusals());
    out
}

fn import_dedupe() -> Vec<Scenario> {
    let seed = vec![
        put_text(
            "20250101T000000Z-ca978112.json",
            &day(1, &json!({})).to_string(),
        ),
        consumed("20250101T000000Z-3e23e816.json", &day(1, &json!({}))),
        seed_row(
            "ledger-row",
            &json!({"entries": ["20250101T000000Z-2e7d2c03.json"]}),
        ),
    ];
    let doc = entries_doc(&json!([
        item("a", "2026-01-01T00:00:00Z"),
        item("b", "2026-01-01T00:00:00Z"),
        item("c", "2026-01-01T00:00:00Z"),
        item("d", "2026-01-01T00:00:00Z"),
        item("d", "2026-01-02T00:00:00Z"),
    ]));
    import_case("retro-import-skips-known-keys", seed, &doc)
}

fn import_all_or_nothing() -> Vec<Scenario> {
    let doc = entries_doc(&json!([
        item("k1", "2026-01-01T00:00:00Z"),
        {"key": "k2", "entry": seed_entry(&json!({"kind": "bogus"}))},
    ]));
    pair(
        "retro-import-writes-nothing-when-one-entry-is-bad",
        &repo(vec![write("entries.json", &doc.to_string())]),
        |mode| vec![call("import", mode, &["import", "entries.json"])],
    )
}

fn import_refusals() -> Scenario {
    let one = |e: Value| entries_doc(&json!([{"key": "k", "entry": e}])).to_string();
    let wide = "\u{e9}".repeat(2000);
    let cases: Vec<(&str, String)> = vec![
        ("not-json", "{".to_owned()),
        ("not-object", "[]".to_owned()),
        (
            "v2",
            json!({"v": 2, "entries": [item("k", "2026-01-01T00:00:00Z")]}).to_string(),
        ),
        (
            "no-v",
            json!({"entries": [item("k", "2026-01-01T00:00:00Z")]}).to_string(),
        ),
        ("no-entries", json!({"v": 1}).to_string()),
        ("empty-entries", entries_doc(&json!([])).to_string()),
        ("entries-not-list", entries_doc(&json!({})).to_string()),
        ("item-string", entries_doc(&json!(["x"])).to_string()),
        (
            "key-missing",
            entries_doc(&json!([{"entry": seed_entry(&json!({}))}])).to_string(),
        ),
        (
            "key-empty",
            entries_doc(&json!([{"key": "", "entry": seed_entry(&json!({}))}])).to_string(),
        ),
        (
            "key-int",
            entries_doc(&json!([{"key": 5, "entry": seed_entry(&json!({}))}])).to_string(),
        ),
        (
            "key-null",
            entries_doc(&json!([{"key": null, "entry": seed_entry(&json!({}))}])).to_string(),
        ),
        (
            "entry-missing",
            entries_doc(&json!([{"key": "k"}])).to_string(),
        ),
        ("entry-list", one(json!([]))),
        (
            "source-missing",
            one(without(seed_entry(&json!({})), &["source"])),
        ),
        ("source-self", one(seed_entry(&json!({"source": "self"})))),
        (
            "source-trajectory",
            one(seed_entry(
                &json!({"source": "trajectory", "scope": "unknown"}),
            )),
        ),
        ("kind", one(seed_entry(&json!({"kind": "bogus"})))),
        ("ts-date", one(seed_entry(&json!({"ts": "2026-01-01"})))),
        (
            "over-16-kib",
            one(seed_entry(&json!({"what": wide, "tell": wide}))),
        ),
    ];
    let steps = cases
        .iter()
        .map(|(slug, text)| write(&format!("d/{slug}.json"), text))
        .collect();
    let mut invocations: Vec<Invocation> = cases
        .iter()
        .flat_map(|(slug, _)| both(slug, &["import", &format!("d/{slug}.json")]))
        .collect();
    for (slug, args) in [
        ("file-missing", vec!["import", "d/missing.json"]),
        ("file-is-a-directory", vec!["import", "d"]),
        ("usage-no-file", vec!["import"]),
    ] {
        invocations.extend(both(slug, &args));
    }
    reading("retro-import-refusals", repo(steps), invocations)
}

// --- route -----------------------------------------------------------------------------

fn prop(id: &str, targets: &[&str], lines: u64) -> Value {
    json!({"id": id, "targets": targets, "lines": lines})
}

fn proposals(mode: &str, sources: &[&str], list: &[Value]) -> String {
    json!({"v": 1, "mode": mode, "sources": sources, "proposals": list}).to_string()
}

fn route_files() -> Vec<(&'static str, String)> {
    let gate = |name: &str, target: &str| prop(name, &[target], 1);
    let protected = [
        gate("finalize", "hex/hex-core/references/finalize.md"),
        gate("protocol", "hex/hex-core/references/protocol.md"),
        gate("severity", "hex/hex-core/references/severity.md"),
        gate("adversary", "hex/hex-core/references/adversary.md"),
        gate("loop", "hex/hex-core/references/loop.md"),
        gate("verify", "hex/hex-core/references/verify.md"),
        gate("goal-prompt", "hex/hex-loop/assets/goal-prompt.md"),
        gate("state-rule", "hex/rules/hex-state.md"),
        gate("scripts", "hex/hex-core/scripts/hex.py"),
        gate("workflows", "hex/hex-core/workflows/x.yml"),
        gate("guard", "hex/hex-guard/guard.py"),
        gate("evals", "hex/evals/case.md"),
        gate("case-folded", "hex/HEX-CORE/References/Finalize.MD"),
        gate("long-s-file", "hex/hex-core/references/\u{17f}everity.md"),
        gate("long-s-dir", "hex/hex-core/\u{17f}cripts/x.py"),
        gate("sharp-s-dir", "hex/hex-guard/stra\u{df}e/x.py"),
        gate("backslashes", "hex\\hex-core\\references\\loop.md"),
        prop("mixed", &["hex/a.md", "hex/hex-guard/x.md"], 1),
        gate("file-named-scripts", "hex/hex-core/scripts"),
        gate("loop-elsewhere", "hex/loop.md"),
    ];
    let sizes = [
        prop("ten", &["hex/hex-plan/SKILL.md"], 10),
        prop("eleven", &["hex/hex-plan/SKILL.md"], 11),
        prop("zero", &["hex/hex-plan/SKILL.md"], 0),
        prop("two-files", &["hex/a.md", "hex/b.md"], 1),
        prop("one-file-twice", &["hex/a.md", "hex/a.md#x"], 2),
        prop("dot-segments", &["./hex/./a.md"], 1),
        prop("upper-backslash", &["HEX\\A.MD"], 1),
        prop("sibling-source", &["docs/guide/x.md"], 1),
        prop("prefix-sibling", &["docs/guidebook/x.md"], 1),
        prop("outside", &["other/x.md"], 1),
        prop("retro-skill", &["hex/hex-retro/SKILL.md"], 1),
        prop("retro-nested", &["hex/sub/hex-retro/x.md"], 1),
        prop("retro-as-file", &["hex/hex-retro"], 1),
        prop("preferences", &["hex/hex.md#preferences"], 1),
        prop("preferences-padded", &["hex/hex.md# PREFERENCES "], 1),
        prop("preferences-long-s", &["hex/hex.md#PREFERENCE\u{17f}"], 1),
        prop("other-anchor", &["hex/hex.md#Memory"], 1),
        prop("unicode-\u{e9}", &["hex/\u{e9}.md"], 1),
    ];
    let both_modes = [sizes.as_slice(), protected.as_slice()].concat();
    vec![
        ("loop-protected", proposals("loop", &["hex"], &protected)),
        (
            "loop-sizes",
            proposals("loop", &["hex", "docs/guide"], &sizes),
        ),
        (
            "interactive",
            proposals("interactive", &["hex"], &both_modes),
        ),
        ("source-dot", proposals("loop", &["."], &sizes)),
        ("source-none", proposals("loop", &[], &sizes)),
        (
            "source-folded",
            proposals("loop", &["HEX\\", "./docs//guide/"], &sizes),
        ),
        ("no-proposals", proposals("loop", &["hex"], &[])),
    ]
}

fn route_refusals() -> Vec<(&'static str, String)> {
    let doc = |over: Value| {
        merged(json!({"v": 1, "mode": "loop", "sources": ["hex"], "proposals": [prop("p1", &["hex/a.md"], 1)]}), &over).to_string()
    };
    let with = |p: Value| doc(json!({"proposals": [p]}));
    vec![
        ("not-json", "{".to_owned()),
        ("not-object", "[]".to_owned()),
        ("v2", doc(json!({"v": 2}))),
        ("v-true", doc(json!({"v": true}))),
        (
            "v-float",
            "{\"v\": 1.0, \"mode\": \"loop\", \"sources\": [], \"proposals\": []}".to_owned(),
        ),
        (
            "mode-missing",
            json!({"v": 1, "sources": [], "proposals": []}).to_string(),
        ),
        ("mode-bad", doc(json!({"mode": "batch"}))),
        ("sources-not-list", doc(json!({"sources": "hex"}))),
        ("proposals-not-list", doc(json!({"proposals": {}}))),
        ("source-absolute", doc(json!({"sources": ["/hex"]}))),
        ("source-dotdot", doc(json!({"sources": ["hex/../x"]}))),
        ("source-empty", doc(json!({"sources": [""]}))),
        ("source-int", doc(json!({"sources": [5]}))),
        ("source-drive", doc(json!({"sources": ["C:x"]}))),
        ("source-leading-backslash", doc(json!({"sources": ["\\x"]}))),
        ("source-control", doc(json!({"sources": ["hex/\u{1}x"]}))),
        ("proposal-string", doc(json!({"proposals": ["x"]}))),
        ("id-empty", with(prop("", &["hex/a.md"], 1))),
        (
            "id-int",
            with(json!({"id": 5, "targets": ["hex/a.md"], "lines": 1})),
        ),
        (
            "id-twice",
            doc(json!({"proposals": [prop("p", &["hex/a.md"], 1), prop("p", &["hex/b.md"], 1)]})),
        ),
        ("targets-missing", with(json!({"id": "p", "lines": 1}))),
        ("targets-empty", with(prop("p", &[], 1))),
        (
            "target-int",
            with(json!({"id": "p", "targets": [5], "lines": 1})),
        ),
        ("target-empty", with(prop("p", &[""], 1))),
        ("target-anchor-only", with(prop("p", &["#x"], 1))),
        ("target-dot", with(prop("p", &["./"], 1))),
        ("target-dotdot", with(prop("p", &["hex/../x.md"], 1))),
        ("target-absolute", with(prop("p", &["/hex/a.md"], 1))),
        (
            "lines-missing",
            with(json!({"id": "p", "targets": ["hex/a.md"]})),
        ),
        (
            "lines-negative",
            with(json!({"id": "p", "targets": ["hex/a.md"], "lines": -1})),
        ),
        (
            "lines-string",
            with(json!({"id": "p", "targets": ["hex/a.md"], "lines": "3"})),
        ),
        (
            "lines-true",
            with(json!({"id": "p", "targets": ["hex/a.md"], "lines": true})),
        ),
        (
            "lines-float",
            with(json!({"id": "p", "targets": ["hex/a.md"], "lines": 3.0})),
        ),
        (
            "lines-null",
            with(json!({"id": "p", "targets": ["hex/a.md"], "lines": null})),
        ),
    ]
}

fn route_scenarios() -> Vec<Scenario> {
    let valid = route_files();
    let bad = route_refusals();
    let spec = |cases: &[(&str, String)]| {
        repo(
            cases
                .iter()
                .map(|(slug, text)| write(&format!("p/{slug}.json"), text))
                .collect(),
        )
    };
    let run = |cases: &[(&str, String)]| -> Vec<Invocation> {
        cases
            .iter()
            .flat_map(|(slug, _)| both(slug, &["route", &format!("p/{slug}.json")]))
            .collect()
    };
    let mut refusing = run(&bad);
    for (slug, args) in [
        ("file-missing", vec!["route", "p/missing.json"]),
        ("file-is-a-directory", vec!["route", "p"]),
        ("usage-no-file", vec!["route"]),
    ] {
        refusing.extend(both(slug, &args));
    }
    let outside_git = plain(vec![write(
        "p/loop-sizes.json",
        &proposals("loop", &["hex"], &[prop("p", &["hex/a.md"], 1)]),
    )]);
    vec![
        reading("retro-route", spec(&valid), run(&valid)),
        reading("retro-route-refusals", spec(&bad), refusing),
        reading(
            "retro-route-outside-a-git-tree",
            outside_git,
            both("route", &["route", "p/loop-sizes.json"]),
        ),
    ]
}

// --- usage -----------------------------------------------------------------------------

fn usage_errors() -> Scenario {
    let cases: Vec<(&str, Vec<&str>)> = vec![
        ("no-command", vec![]),
        ("unknown-verb", vec!["bogus"]),
        ("unknown-flag", vec!["--bogus"]),
        ("where-extra", vec!["where", "extra"]),
        ("where-flag", vec!["where", "--bogus"]),
        ("read-extra", vec!["read", "extra"]),
        ("mine-no-value", vec!["mine", "--transcripts"]),
        ("mine-extra", vec!["mine", "extra"]),
        ("verb-prefix", vec!["wh"]),
    ];
    let invocations = cases
        .iter()
        .flat_map(|(slug, args)| both(&format!("usage-{slug}"), args))
        .collect();
    reading("retro-usage", repo(vec![]), invocations)
}

// --- two-way (C-2922) ------------------------------------------------------------------

fn two_way_capture(label: &str, by: Implementation) -> Scenario {
    let seed = setup("seed", &CAPTURE, by);
    let mut runs = vec![seed];
    runs.extend(both("read", &["read"]));
    writing(
        &format!("retro-two-way-{label}-capture-then-read"),
        repo(vec![]),
        runs,
    )
    .with_masks(vec![name_mask()])
    .with_timestamps()
}

fn two_way_import(label: &str, by: Implementation) -> Scenario {
    let steps = vec![
        write("entries.json", &entries_doc(&three_items()).to_string()),
        decisions(&json!({"v": 1,
            "create": [create_item("slow-build", &json!({}))],
            "assign": [{"file": IMP1, "id": "slow-build"}, {"file": IMP2, "id": "slow-build"}, {"file": IMP3, "id": "slow-build"}]})),
    ];
    let runs = vec![
        setup("seed", &["import", "entries.json"], by),
        call("read", J, &["read"]),
        call("import", J, &["import", "entries.json"]),
        call("fold", J, &["fold", "decisions.json"]),
        call("read", T, &["read"]),
    ];
    with_rows(
        writing(
            &format!("retro-two-way-{label}-import-then-fold"),
            repo(steps),
            runs,
        )
        .with_timestamps(),
        &["slow-build"],
    )
}

fn two_way_fold(label: &str, by: Implementation) -> Scenario {
    let steps = vec![
        write("d1.json", &json!({"v": 1, "create": [create_item("slow-build", &json!({}))]}).to_string()),
        write("d2.json", &json!({"v": 1, "status": [{"id": "slow-build", "to": "fixed", "by": "abc"}]}).to_string()),
        write("d3.json", &json!({"v": 1, "set": [{"id": "slow-build", "owner": "bob"}], "status": [{"id": "slow-build", "to": "deferred", "declined": true}]}).to_string()),
    ];
    let runs = vec![
        setup("seed", &["fold", "d1.json"], by),
        call("fold-fixed", J, &["fold", "d2.json"]),
        call("fold-set", T, &["fold", "d3.json"]),
    ];
    with_rows(
        writing(
            &format!("retro-two-way-{label}-fold-then-fold"),
            repo(steps),
            runs,
        )
        .with_timestamps(),
        &["slow-build"],
    )
}

fn two_way_mine(label: &str, by: Implementation) -> Scenario {
    let seed = mine_call("seed", J, &[]).as_setup(by);
    let runs = vec![
        seed,
        mine_call("mine", J, &[]),
        call("read", J, &["read"]),
        mine_call("again", T, &[]),
    ];
    writing(
        &format!("retro-two-way-{label}-mine-then-mine"),
        mined_repo(),
        runs,
    )
    .with_masks(vec![digest_mask()])
}

fn two_way(label: &str, by: Implementation) -> Vec<Scenario> {
    vec![
        two_way_capture(label, by),
        two_way_import(label, by),
        two_way_fold(label, by),
        two_way_mine(label, by),
    ]
}

/// Every `retro` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        where_homes(),
        where_refusals(),
        vec![not_a_git_tree()],
        read_scenarios(),
        capture_scenarios(),
        vec![capture_refusals()],
        mine_scenarios(),
        fold_scenarios(),
        fold_refusals(),
        import_scenarios(),
        route_scenarios(),
        vec![usage_errors()],
        two_way("python", Implementation::Python),
        two_way("binary", Implementation::Binary),
    ]
    .concat()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{Fixture, Oracle};

    /// The `git` stub makes `mine` find the templated transcripts: seven entries and a degraded note.
    #[test]
    fn the_mine_fixture_reaches_the_transcripts() {
        let oracle = Oracle::from_env();
        let sc = mine_scenarios()
            .into_iter()
            .find(|s| s.name == "retro-mine-json")
            .expect("scenario");
        let fixture = Fixture::build(&sc.spec).expect("fixture");
        let inv = sc.invocations.first().expect("mine call");
        let out = oracle.answer(&sc, inv, &fixture).expect("answer");
        let value: Value = serde_json::from_str(&out.stdout).expect("json");
        assert_eq!(value.pointer("/written"), Some(&json!(7)), "{value}");
        let degraded = value.pointer("/degraded/0").and_then(Value::as_str);
        assert!(degraded.is_some_and(|d| d.contains("2.0.9")), "{value}");
    }
}
