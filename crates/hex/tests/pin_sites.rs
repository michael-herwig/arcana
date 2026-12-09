//! Pin gate: every `ocx.sh/arcana/hex:<token>` literal in the six pin sites
//! names this crate's version, the first five sites carry one, the console
//! hook carries exactly three (its command entries), and no other shipped file
//! carries one. `task hex:pin` rewrites the literals.

use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;

/// Pin sites that must carry at least one literal.
const REQUIRED_SITES: &[&str] = &[
    "hex/hex-core/references/protocol.md",
    "hex/hex-state.md",
    "hex/hex-guard/hook.toml",
    "hex/hex-mcp.toml",
    "hex/settings/hex-permissions.toml",
];

/// The sixth site: one literal in each of its three command entries.
const CONSOLE_HOOK: &str = "hex/hex-console-hooks/hook.toml";

const CONSOLE_HOOK_LITERALS: usize = 3;

/// Tracked files under `hex/` that are not shipped text.
const UNSHIPPED_PREFIXES: &[&str] = &["hex/tests/", "hex/evals/", "hex/CHANGELOG.md"];

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|error| panic!("the repository root resolves: {error}"))
}

/// Tracked files in shipped scope, relative to the root, sorted.
fn shipped_files(root: &Path) -> Vec<String> {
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
            path.starts_with("hex/") && !UNSHIPPED_PREFIXES.iter().any(|p| path.starts_with(p))
        })
        .map(str::to_owned)
        .collect();
    files.sort();
    files
}

/// The tokens of every `ocx.sh/arcana/hex:<token>` in `text`, trailing prose punctuation trimmed.
fn pin_tokens(text: &str) -> Vec<String> {
    let pattern = Regex::new(r#"ocx\.sh/arcana/hex:([^\s"'`)\]>,;]+)"#)
        .unwrap_or_else(|error| panic!("the pattern builds: {error}"));
    pattern
        .captures_iter(text)
        .map(|caps| caps[1].trim_end_matches('.').to_owned())
        .collect()
}

/// One finding per violated rule over the six sites and every other shipped file.
fn findings(root: &Path) -> Vec<String> {
    let shipped = shipped_files(root);
    assert!(
        shipped.iter().any(|path| path == "hex/DESIGN.md"),
        "the scan covers no shipped file: {} listed",
        shipped.len()
    );
    let sites = REQUIRED_SITES.iter().copied().chain([CONSOLE_HOOK]);
    let mut out = Vec::new();
    for path in sites {
        out.extend(path_findings(path, &read_text(root, path)));
    }
    for path in &shipped {
        if path == CONSOLE_HOOK || REQUIRED_SITES.contains(&path.as_str()) {
            continue;
        }
        // A tracked file deleted in the work tree, or one that is not text, has no literal.
        let Ok(text) = std::fs::read_to_string(root.join(path)) else {
            continue;
        };
        out.extend(path_findings(path, &text));
    }
    out
}

fn read_text(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("{path} reads: {error}"))
}

/// The findings of one file: a pin site by its rule, any other file for carrying a literal.
fn path_findings(path: &str, text: &str) -> Vec<String> {
    let tokens = pin_tokens(text);
    if path == CONSOLE_HOOK {
        return console_hook_findings(&tokens);
    }
    if REQUIRED_SITES.contains(&path) {
        let mut out = Vec::new();
        if tokens.is_empty() {
            out.push(format!(
                "{path}: carries no ocx.sh/arcana/hex:<version> literal (expected {VERSION})"
            ));
        }
        out.extend(mismatches(path, &tokens));
        return out;
    }
    if tokens.is_empty() {
        return Vec::new();
    }
    vec![format!(
        "{path}: carries an ocx.sh/arcana/hex:<version> literal outside the six pin sites"
    )]
}

/// The console hook pins its three command entries, one literal each.
fn console_hook_findings(tokens: &[String]) -> Vec<String> {
    let mut out = mismatches(CONSOLE_HOOK, tokens);
    if tokens.len() != CONSOLE_HOOK_LITERALS {
        out.push(format!(
            "{CONSOLE_HOOK}: carries {} ocx.sh/arcana/hex:<version> literal(s), expected {CONSOLE_HOOK_LITERALS} (one per command entry)",
            tokens.len()
        ));
    }
    out
}

fn mismatches(path: &str, tokens: &[String]) -> Vec<String> {
    tokens
        .iter()
        .filter(|token| token.as_str() != VERSION)
        .map(|token| format!("{path}: pins {token}, the crate version is {VERSION}"))
        .collect()
}

#[test]
fn the_pin_sites_carry_the_crate_version() {
    let found = findings(&repo_root());
    assert!(found.is_empty(), "pin gate:\n{}", found.join("\n"));
}

#[test]
fn a_literal_is_read_through_quotes_backticks_and_prose() {
    let text = "args = [\"exec\", \"ocx.sh/arcana/hex:0.7.0\", \"--\"]\n\
                run `ocx package exec ocx.sh/arcana/hex:0.7.0 -- hex *`.\n\
                See ocx.sh/arcana/hex:0.7.0-rc.1. The bare ocx.sh/arcana/hex has none.";
    assert_eq!(pin_tokens(text), ["0.7.0", "0.7.0", "0.7.0-rc.1"]);
}

#[test]
fn a_stale_literal_names_the_file_and_both_versions() {
    let found = mismatches(
        "hex/hex-mcp.toml",
        &["0.6.9".to_owned(), VERSION.to_owned()],
    );
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("hex/hex-mcp.toml") && found[0].contains("0.6.9"));
    assert!(found[0].contains(VERSION));
}

#[test]
fn the_console_hook_needs_exactly_three_literals() {
    let two = [VERSION.to_owned(), VERSION.to_owned()];
    let three = [VERSION.to_owned(), VERSION.to_owned(), VERSION.to_owned()];
    let four = [
        VERSION.to_owned(),
        VERSION.to_owned(),
        VERSION.to_owned(),
        VERSION.to_owned(),
    ];
    assert_eq!(console_hook_findings(&[]).len(), 1);
    assert_eq!(console_hook_findings(&two).len(), 1);
    assert_eq!(console_hook_findings(&three), Vec::<String>::new());
    assert_eq!(console_hook_findings(&four).len(), 1);
}

#[test]
fn a_first_five_site_must_carry_a_current_literal() {
    let site = REQUIRED_SITES[0];
    let current = format!("run ocx.sh/arcana/hex:{VERSION} -- hex");
    assert_eq!(path_findings(site, &current), Vec::<String>::new());
    let none = path_findings(site, "no literal here");
    assert_eq!(none.len(), 1);
    assert!(
        none[0].starts_with(site) && none[0].contains("carries no"),
        "{none:?}"
    );
    let stale = path_findings(site, "run ocx.sh/arcana/hex:0.0.1 -- hex");
    assert_eq!(stale.len(), 1);
    assert!(stale[0].contains("pins 0.0.1"), "{stale:?}");
}

#[test]
fn a_literal_outside_the_six_sites_is_a_finding() {
    let other = "hex/hex-core/references/queue.md";
    let found = path_findings(other, "see ocx.sh/arcana/hex:0.7.0");
    assert_eq!(found.len(), 1);
    assert!(
        found[0].starts_with(other) && found[0].contains("outside the six"),
        "{found:?}"
    );
    assert_eq!(path_findings(other, "no pin here"), Vec::<String>::new());
}

#[test]
fn the_console_hook_path_takes_the_three_literal_rule() {
    let two = format!("a ocx.sh/arcana/hex:{VERSION}\nb ocx.sh/arcana/hex:{VERSION}");
    assert_eq!(path_findings(CONSOLE_HOOK, &two).len(), 1);
    let three = format!("{two}\nc ocx.sh/arcana/hex:{VERSION}");
    assert_eq!(path_findings(CONSOLE_HOOK, &three), Vec::<String>::new());
}

fn toml_of(path: &str) -> toml::Value {
    toml::from_str(&read_text(&repo_root(), path))
        .unwrap_or_else(|error| panic!("{path} parses: {error}"))
}

/// The one auto-approval shipped to every user, written as `hex doctor`'s
/// `allow-rule-version` row looks for it: `Bash(<compiled invocation> *)`.
#[test]
fn the_allow_rule_is_exactly_the_pinned_hex_call() {
    let table = toml_of("hex/settings/hex-permissions.toml");
    let allow: Vec<&str> = table
        .get("claude")
        .and_then(|v| v.get("permissions"))
        .and_then(|v| v.get("allow"))
        .and_then(toml::Value::as_array)
        .unwrap_or_else(|| panic!("claude.permissions.allow is an array"))
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    let rule = format!("Bash(ocx package exec ocx.sh/arcana/hex:{VERSION} -- hex *)");
    assert_eq!(allow, [rule.as_str()]);
}

/// The browser-automation tool names rule I reads, per server prefix, from
/// the research the guard follows (§ 3). The client calls the hook only for a
/// name listed exactly; the opt-in Playwright tool groups are not listed.
const BROWSER_TOOLS: &[(&str, &[&str])] = &[
    (
        "mcp__claude-in-chrome__",
        &[
            "computer",
            "navigate",
            "read_page",
            "form_input",
            "find",
            "get_page_text",
            "javascript_tool",
            "tabs_context",
            "tabs_create",
            "tabs_context_mcp",
            "tabs_create_mcp",
            "read_console_messages",
            "read_network_requests",
            "upload_image",
            "file_upload",
            "resize_window",
            "gif_creator",
            "shortcuts_list",
            "shortcuts_execute",
            "update_plan",
            "turn_answer_start",
            "switch_browser",
            "browser_batch",
        ],
    ),
    (
        "mcp__playwright__",
        &[
            "browser_navigate",
            "browser_navigate_back",
            "browser_tabs",
            "browser_evaluate",
            "browser_run_code_unsafe",
            "browser_click",
            "browser_type",
            "browser_fill_form",
            "browser_press_key",
            "browser_snapshot",
            "browser_take_screenshot",
            "browser_wait_for",
            "browser_network_requests",
            "browser_network_request",
            "browser_console_messages",
            "browser_file_upload",
            "browser_handle_dialog",
            "browser_hover",
            "browser_drag",
            "browser_drop",
            "browser_select_option",
            "browser_resize",
            "browser_close",
            "browser_find",
            "browser_annotate",
            "browser_emulate_media",
        ],
    ),
    (
        "mcp__chrome-devtools__",
        &[
            "navigate_page",
            "new_page",
            "select_page",
            "close_page",
            "list_pages",
            "wait_for",
            "click",
            "click_at",
            "fill",
            "fill_form",
            "drag",
            "hover",
            "press_key",
            "type_text",
            "upload_file",
            "handle_dialog",
            "evaluate_script",
            "take_snapshot",
            "take_screenshot",
            "list_network_requests",
            "get_network_request",
            "list_console_messages",
            "emulate",
            "resize_page",
        ],
    ),
];

/// The entry ids that are not browser lists, with their event and exact matcher.
const FIXED_GUARD_ENTRIES: &[(&str, &str, Option<&str>)] = &[
    ("bash", "PreToolUse", Some("Bash")),
    (
        "edit",
        "PreToolUse",
        Some("Edit|Write|MultiEdit|NotebookEdit"),
    ),
    ("read", "PreToolUse", Some("Read|Grep|Glob")),
    ("webfetch", "PreToolUse", Some("WebFetch")),
    ("stop", "Stop", None),
];

/// grim caps a matcher at this many bytes.
const MATCHER_CAP: usize = 256;

fn guard_entries() -> Vec<toml::Value> {
    toml_of("hex/hex-guard/hook.toml")
        .get("hooks")
        .and_then(toml::Value::as_array)
        .unwrap_or_else(|| panic!("hook.toml has a hooks array"))
        .clone()
}

fn str_field<'a>(entry: &'a toml::Value, key: &str) -> Option<&'a str> {
    entry.get(key).and_then(toml::Value::as_str)
}

#[test]
fn every_guard_entry_runs_hex_guard_through_ocx_at_the_crate_version() {
    let want = [
        "ocx",
        "--offline",
        "package",
        "exec",
        &format!("ocx.sh/arcana/hex:{VERSION}"),
        "--",
        "hex",
        "guard",
    ];
    let entries = guard_entries();
    assert_ne!(entries.len(), 0, "the guard has entries");
    for entry in &entries {
        let id = str_field(entry, "id").unwrap_or("?");
        let argv: Vec<&str> = entry
            .get("argv")
            .and_then(toml::Value::as_array)
            .unwrap_or_else(|| panic!("{id} has an argv"))
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        assert_eq!(argv, want, "{id}: argv");
        let timeout = entry.get("timeout").and_then(toml::Value::as_integer);
        assert_eq!(timeout, Some(10), "{id}: timeout");
        assert_eq!(str_field(entry, "tier"), Some("gatekeeper"), "{id}: tier");
    }
}

#[test]
fn the_guard_matchers_are_the_exact_names_rules_h_and_i_read() {
    let entries = guard_entries();
    for (id, event, matcher) in FIXED_GUARD_ENTRIES {
        let entry = entries
            .iter()
            .find(|e| str_field(e, "id") == Some(id))
            .unwrap_or_else(|| panic!("guard entry {id} exists"));
        assert_eq!(str_field(entry, "event"), Some(*event), "{id}: event");
        assert_eq!(str_field(entry, "matcher"), *matcher, "{id}: matcher");
    }
    let mut listed: Vec<String> = Vec::new();
    for entry in &entries {
        let id = str_field(entry, "id").unwrap_or("?");
        if FIXED_GUARD_ENTRIES.iter().any(|(fixed, ..)| *fixed == id) {
            continue;
        }
        assert!(id.starts_with("browser-"), "unexpected guard entry {id}");
        assert_eq!(str_field(entry, "event"), Some("PreToolUse"), "{id}: event");
        let matcher = str_field(entry, "matcher").unwrap_or_else(|| panic!("{id} has a matcher"));
        assert!(
            matcher.len() <= MATCHER_CAP,
            "{id}: matcher is {} bytes",
            matcher.len()
        );
        listed.extend(matcher.split('|').map(str::to_owned));
    }
    let mut want: Vec<String> = BROWSER_TOOLS
        .iter()
        .flat_map(|(prefix, tools)| tools.iter().map(move |tool| format!("{prefix}{tool}")))
        .collect();
    listed.sort();
    want.sort();
    assert_eq!(
        listed, want,
        "the browser matchers list exactly the research names, once each"
    );
}
