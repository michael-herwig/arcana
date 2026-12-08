//! Text-mode coverage: every `hex <verb> ...` call in shipped text written
//! without `--json` needs a text-mode scenario of the same call form in the
//! testkit registry. A call is read in both spellings, `hex <verb>` and the
//! Python `hex.py <verb>`, so the gate holds across the flip.
//!
//! The join key is the call form: the verb, its sub-verb, the flags that pick
//! a different text output and the value of `--mode`. Placeholders, paths and
//! other arguments are not part of it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use hex_testkit::scenarios::every;
use hex_testkit::{Mode, Program};
use regex::Regex;

/// The verbs whose text output the scenario registry covers.
const VERBS: &[&str] = &[
    "status", "kb", "agents", "config", "plan", "width", "finalize", "doctor", "worktree", "brief",
    "goal", "handoff", "review", "retro", "guard",
];

/// Verbs whose next plain word is a sub-verb (`kb lint`, `goal render`).
const SUBVERB_VERBS: &[&str] = &[
    "kb", "agents", "config", "plan", "finalize", "worktree", "goal", "review", "retro",
];

/// Flags that select a different text output.
const FORM_FLAGS: &[&str] = &[
    "--announce",
    "--check",
    "--dossier",
    "--fix",
    "--strict-budgets",
];

/// Forms the record lists as the floor; each needs a scenario and a call site.
const FLOOR: &[&str] = &[
    "status",
    "status --dossier",
    "handoff --mode execute",
    "finalize inert",
    "finalize git",
    "goal render",
    "brief",
    "config resolve --announce",
    "doctor",
    "kb lint",
];

/// Floor forms the shipped text calls only with `--json` today: each keeps a
/// text scenario whether or not a line calls it, so deleting one fails.
const SCENARIO_FLOOR: &[&str] = &[
    "handoff --mode hex-architect",
    "handoff --mode hex-discuss",
    "handoff --mode hex-finalize",
    "handoff --mode hex-init",
    "handoff --mode hex-loop",
    "handoff --mode hex-plan",
    "finalize preflight",
    "finalize arm",
    "finalize route",
    "finalize recompose",
    "finalize verify-series",
    "finalize forge",
];

/// Verbs only the client runs from `hook.toml`, never a skill's text-mode call.
const CLIENT_ONLY_VERBS: &[&str] = &["hook"];

/// Tracked files under `hex/` that are not shipped text.
const UNSHIPPED_PREFIXES: &[&str] = &["hex/tests/", "hex/evals/", "hex/CHANGELOG.md"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|error| panic!("the repository root resolves: {error}"))
}

/// Tracked markdown files in shipped scope, relative to the root, sorted.
fn shipped_markdown(root: &Path) -> Vec<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .unwrap_or_else(|error| panic!("git starts: {error}"));
    assert!(out.status.success(), "git ls-files fails");
    let mut files: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|path| {
            path.starts_with("hex/")
                && Path::new(path)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
                && !UNSHIPPED_PREFIXES.iter().any(|p| path.starts_with(p))
        })
        .map(str::to_owned)
        .collect();
    files.sort();
    files
}

fn is_word(token: &str) -> bool {
    !token.is_empty()
        && token.starts_with(|c: char| c.is_ascii_lowercase())
        && token.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

/// The call form of `tokens` (the words after `hex`), or `None` for a token
/// list that is not a call of a covered verb or that asks for `--json`.
fn call_form(tokens: &[&str]) -> Option<String> {
    let mut words = Vec::new();
    let mut iter = tokens.iter().copied();
    while let Some(token) = iter.next() {
        if token == "--root" {
            iter.next();
        } else {
            words.push(token.trim_matches(|c| matches!(c, '"' | '\'' | '*')));
        }
    }
    if words.contains(&"--json") {
        return None;
    }
    let (&verb, mut rest) = words.split_first()?;
    if CLIENT_ONLY_VERBS.contains(&verb) || !VERBS.contains(&verb) {
        return None;
    }
    let mut form = vec![verb.to_owned()];
    if SUBVERB_VERBS.contains(&verb) {
        // A call with no sub-verb is a wrapped line or a `<verb>` placeholder, not a call form.
        let sub = rest.first().filter(|token| is_word(token))?;
        form.push((*sub).to_owned());
        rest = rest.get(1..).unwrap_or_default();
    }
    let mut flags = BTreeSet::new();
    for (index, token) in rest.iter().enumerate() {
        let token = token.trim_end_matches(['.', ',', ':', ';']);
        if FORM_FLAGS.contains(&token) {
            flags.insert(token.to_owned());
        } else if token == "--mode"
            && let Some(value) = rest
                .get(index + 1)
                .map(|v| v.trim_end_matches(['.', ',', ':', ';']))
            && is_word(value)
        {
            flags.insert(format!("--mode {value}"));
        }
    }
    form.extend(flags);
    Some(form.join(" "))
}

/// Every `(line number, call form)` of a text-mode call in the markdown `text`.
fn text_calls(text: &str) -> Vec<(usize, String)> {
    let old = Regex::new(r"(?:^|[\s/(])(hex|retro|guard)\.py\s+(.*)")
        .unwrap_or_else(|error| panic!("the pattern builds: {error}"));
    let new = Regex::new(r"(?:^|[\s(])hex\s+(.*)")
        .unwrap_or_else(|error| panic!("the pattern builds: {error}"));
    let mut calls = Vec::new();
    let mut in_fence = false;
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        let segments: Vec<&str> = if in_fence {
            vec![line]
        } else {
            line.split('`').skip(1).step_by(2).collect()
        };
        for segment in segments {
            for caps in old.captures_iter(segment) {
                let prefix = match &caps[1] {
                    "hex" => "",
                    other => other,
                };
                calls.extend(form_of(index, prefix, &caps[2]));
            }
            for caps in new.captures_iter(segment) {
                calls.extend(form_of(index, "", &caps[1]));
            }
        }
    }
    calls
}

fn form_of(index: usize, prefix: &str, rest: &str) -> Option<(usize, String)> {
    let call = rest.split(['|', ';', ')', '&']).next().unwrap_or_default();
    let mut tokens: Vec<&str> = call.split_whitespace().collect();
    if !prefix.is_empty() {
        tokens.insert(0, prefix);
    }
    call_form(&tokens).map(|form| (index + 1, form))
}

/// The call forms of every text-mode scenario invocation in the registry.
fn scenario_forms() -> BTreeSet<String> {
    let mut forms = BTreeSet::new();
    for scenario in every() {
        for invocation in scenario.invocations {
            if invocation.mode != Mode::Text || invocation.setup.is_some() {
                continue;
            }
            let prefix = match invocation.program {
                Program::Spine => None,
                Program::Retro => Some("retro"),
                Program::Guard => Some("guard"),
            };
            let tokens: Vec<&str> = prefix
                .into_iter()
                .chain(invocation.argv.iter().map(String::as_str))
                .collect();
            forms.extend(call_form(&tokens));
        }
    }
    forms
}

/// Each call form of the shipped text with the `path:line` sites that carry it.
fn shipped_forms(root: &Path) -> BTreeMap<String, Vec<String>> {
    let mut forms: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in shipped_markdown(root) {
        let Ok(text) = std::fs::read_to_string(root.join(&path)) else {
            continue;
        };
        for (line, form) in text_calls(&text) {
            forms
                .entry(form)
                .or_default()
                .push(format!("{path}:{line}"));
        }
    }
    forms
}

#[test]
fn every_text_mode_call_has_a_text_scenario() {
    let have = scenario_forms();
    let missing: Vec<String> = shipped_forms(&repo_root())
        .into_iter()
        .filter(|(form, _)| !have.contains(form))
        .map(|(form, sites)| format!("`{form}` (first at {})", sites[0]))
        .collect();
    assert!(
        missing.is_empty(),
        "{} text-mode call form(s) have no text scenario:\n{}",
        missing.len(),
        missing.join("\n")
    );
}

#[test]
fn the_floor_forms_are_called_in_shipped_text_and_have_a_scenario() {
    let have = scenario_forms();
    let called = shipped_forms(&repo_root());
    let lacking: Vec<String> = FLOOR
        .iter()
        .filter(|form| !have.contains(**form) || !called.contains_key(**form))
        .map(|form| {
            format!(
                "`{form}`: scenario {}, call site {}",
                have.contains(*form),
                called.contains_key(*form)
            )
        })
        .collect();
    assert!(
        lacking.is_empty(),
        "floor forms lack coverage:\n{}",
        lacking.join("\n")
    );
}

#[test]
fn the_scenario_floor_forms_have_a_text_scenario() {
    let have = scenario_forms();
    let lacking: Vec<&str> = SCENARIO_FLOOR
        .iter()
        .copied()
        .filter(|form| !have.contains(*form))
        .collect();
    assert!(
        lacking.is_empty(),
        "floor forms lack a text scenario: {lacking:?}"
    );
}

#[test]
fn a_call_is_normalised_to_its_form() {
    let forms: Vec<String> = text_calls(
        "Run `python3 <dir>/scripts/hex.py handoff --mode hex-plan --root .` then `hex kb lint <x>`.\n\
         `hex.py status --json` is JSON. Use `retro.py capture --kind slow` or `hex goal render <goal>`.\n\
         ```sh\nhex config resolve --announce\nhex doctor | head\n```\n\
         Prose says hex status without code.",
    )
    .into_iter()
    .map(|(_, form)| form)
    .collect();
    assert_eq!(
        forms,
        [
            "handoff --mode hex-plan",
            "kb lint",
            "retro capture",
            "goal render",
            "config resolve --announce",
            "doctor"
        ]
    );
}

#[test]
fn a_client_only_verb_is_not_a_text_mode_call() {
    let calls = text_calls(
        "`ocx --offline package exec ocx.sh/arcana/hex:0.7.0 -- hex hook UserPromptSubmit` runs from hook.toml.",
    );
    assert!(calls.is_empty(), "{calls:?}");
}
