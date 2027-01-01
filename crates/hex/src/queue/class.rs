//! One-way-door classification of paths, commit ranges and commands.
//!
//! A scope is `one_way` when any default rule, project glob, protected path or
//! listed act matches it, or when it cannot be judged (`uncertain`); otherwise
//! `two_way`. The rule set comes from the goal session's snapshot when it
//! holds one, so a mid-run edit of the Preferences changes nothing.

use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::session::{self, Session};
use super::types::Class;
use crate::config::doors::one_way_doors;
use crate::py::py_strip;
use crate::{git, glob};

const UNCERTAIN: &str = "uncertain";
const PROJECT: &str = "project";
const PROTECTED: &str = "goal.protected";

/// The default path rules, each a rule id and its globs. A bare entry is
/// anchored at the repository root, `**/` makes it match at any depth, and
/// a trailing `/**` matches everything under a directory.
const PATH_RULES: &[(&str, &[&str])] = &[
    (
        "dep.manifest",
        &[
            "**/Cargo.toml",
            "**/package.json",
            "**/pyproject.toml",
            "**/setup.py",
            "**/go.mod",
            "**/Gemfile",
            "**/ocx.toml",
            "**/grimoire.toml",
            "**/requirements*.txt",
        ],
    ),
    (
        "dep.lock",
        &[
            "**/*.lock",
            "**/package-lock.json",
            "**/pnpm-lock.yaml",
            "**/go.sum",
        ],
    ),
    (
        "build.config",
        &["**/build.rs", "**/.cargo/config.toml", "**/.npmrc"],
    ),
    (
        "ci.config",
        &[
            ".github/workflows/**",
            ".gitlab-ci.yml",
            ".gitlab/ci/**",
            ".circleci/**",
            ".travis.yml",
            "azure-pipelines.yml",
            ".azure-pipelines/**",
            "Jenkinsfile",
            ".buildkite/**",
            "bitbucket-pipelines.yml",
            ".drone.yml",
            ".woodpecker.yml",
            ".woodpecker/**",
            ".forgejo/workflows/**",
            ".gitea/workflows/**",
            "appveyor.yml",
            ".appveyor.yml",
            ".cirrus.yml",
        ],
    ),
    (
        "gate.files",
        &[
            "Taskfile.yml",
            "taskfiles/**",
            ".pre-commit-config.yaml",
            ".githooks/**",
        ],
    ),
    (
        "agent.config",
        &[
            ".claude/**",
            ".mcp.json",
            "**/CLAUDE.md",
            "**/AGENTS.md",
            ".agents/memory/hex.md",
        ],
    ),
    (
        "iface.schema",
        &[
            "**/*.proto",
            "**/*.schema.json",
            "**/openapi.*",
            "**/migrations/**",
        ],
    ),
    ("licence", &["**/LICENSE*", "**/COPYING*", "**/NOTICE*"]),
];

/// The listed acts: rule id and the program with its leading positional words.
const ACTS: &[(&str, &[&str])] = &[
    ("act.push", &["git", "push"]),
    ("act.push", &["gh", "pr", "merge"]),
    ("act.push", &["glab", "mr", "merge"]),
    ("act.push", &["gh", "workflow", "run"]),
    ("act.release", &["git", "tag"]),
    ("act.release", &["gh", "release"]),
    ("act.release", &["cargo", "publish"]),
    ("act.release", &["npm", "publish"]),
    ("act.release", &["grim", "publish"]),
    ("act.release", &["grim", "release"]),
    ("act.release", &["ocx", "push"]),
    ("act.release", &["ocx", "index"]),
    ("act.release", &["twine", "upload"]),
];

/// A program that runs another command given as its following words, with
/// the options it knows. An option outside these lists cannot be skipped
/// safely, so the command reads as `uncertain`.
struct Wrapper {
    name: &'static str,
    /// Short options without a value.
    flags: &'static str,
    /// Short options whose value is the rest of the word or the next word.
    values: &'static str,
    /// Short options that take the rest of the word as an optional value.
    attached: &'static str,
    long_flags: &'static [&'static str],
    long_values: &'static [&'static str],
    /// Positional words between the options and the command.
    positionals: usize,
}

const WRAPPERS: &[Wrapper] = &[
    Wrapper {
        name: "sudo",
        flags: "AbEeHiKklnPSsVvBN",
        values: "ughpCrtUDRT",
        attached: "",
        long_flags: &[
            "askpass",
            "background",
            "preserve-env",
            "edit",
            "set-home",
            "login",
            "remove-timestamp",
            "reset-timestamp",
            "list",
            "non-interactive",
            "preserve-groups",
            "stdin",
            "shell",
            "version",
            "validate",
            "help",
            "bell",
            "no-update",
        ],
        long_values: &[
            "user",
            "group",
            "host",
            "prompt",
            "close-from",
            "role",
            "type",
            "other-user",
            "chdir",
            "chroot",
            "command-timeout",
        ],
        positionals: 0,
    },
    Wrapper {
        name: "doas",
        flags: "nsL",
        values: "uCa",
        attached: "",
        long_flags: &[],
        long_values: &[],
        positionals: 0,
    },
    Wrapper {
        name: "env",
        flags: "i0v",
        values: "uCa",
        attached: "",
        long_flags: &[
            "ignore-environment",
            "null",
            "debug",
            "version",
            "help",
            "block-signal",
            "default-signal",
            "ignore-signal",
            "list-signal-handling",
        ],
        long_values: &["unset", "chdir", "argv0"],
        positionals: 0,
    },
    Wrapper {
        name: "command",
        flags: "pvV",
        values: "",
        attached: "",
        long_flags: &[],
        long_values: &[],
        positionals: 0,
    },
    Wrapper {
        name: "time",
        flags: "pavl",
        values: "fo",
        attached: "",
        long_flags: &[
            "portability",
            "append",
            "verbose",
            "quiet",
            "help",
            "version",
        ],
        long_values: &["format", "output"],
        positionals: 0,
    },
    Wrapper {
        name: "nohup",
        flags: "",
        values: "",
        attached: "",
        long_flags: &["help", "version"],
        long_values: &[],
        positionals: 0,
    },
    Wrapper {
        name: "exec",
        flags: "cl",
        values: "a",
        attached: "",
        long_flags: &[],
        long_values: &[],
        positionals: 0,
    },
    Wrapper {
        name: "nice",
        flags: "",
        values: "n",
        attached: "",
        long_flags: &["help", "version"],
        long_values: &["adjustment"],
        positionals: 0,
    },
    Wrapper {
        name: "timeout",
        flags: "fpv",
        values: "sk",
        attached: "",
        long_flags: &[
            "foreground",
            "preserve-status",
            "verbose",
            "help",
            "version",
        ],
        long_values: &["signal", "kill-after"],
        positionals: 1,
    },
    Wrapper {
        name: "setsid",
        flags: "cfwVh",
        values: "",
        attached: "",
        long_flags: &["ctty", "fork", "wait", "version", "help"],
        long_values: &[],
        positionals: 0,
    },
    Wrapper {
        name: "stdbuf",
        flags: "",
        values: "ioe",
        attached: "",
        long_flags: &["help", "version"],
        long_values: &["input", "output", "error"],
        positionals: 0,
    },
    Wrapper {
        name: "ionice",
        flags: "tPhV",
        values: "cnpu",
        attached: "",
        long_flags: &["ignore", "help", "version"],
        long_values: &["class", "classdata", "pid", "pgid", "uid"],
        positionals: 0,
    },
    Wrapper {
        name: "flock",
        flags: "sxunoFhV",
        values: "wE",
        attached: "",
        long_flags: &[
            "shared",
            "exclusive",
            "unlock",
            "nonblock",
            "nb",
            "close",
            "no-fork",
            "help",
            "version",
        ],
        long_values: &["timeout", "wait", "conflict-exit-code"],
        positionals: 1,
    },
    Wrapper {
        name: "xargs",
        flags: "0oprtx",
        values: "adEILnPs",
        attached: "eil",
        long_flags: &[
            "null",
            "open-tty",
            "interactive",
            "no-run-if-empty",
            "verbose",
            "exit",
            "show-limits",
            "version",
            "help",
            "eof",
            "replace",
            "max-lines",
        ],
        long_values: &[
            "arg-file",
            "delimiter",
            "max-args",
            "max-procs",
            "max-chars",
            "process-slot-var",
        ],
        positionals: 0,
    },
];

/// Shell words that precede a command without being one.
const RESERVED: &[&str] = &[
    "then", "do", "else", "elif", "if", "while", "until", "!", "{", "(",
];

/// Command lines `scan` follows into one another before the line is
/// uncertain; unbounded recursion overflows the stack (an abort, not a class).
const MAX_NESTING: usize = 16;

/// Shells, and `su`, whose `-c` argument is a command line of its own.
const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "su"];

/// `find` primaries that run a command up to a `;` or `+` word.
const EXEC_PRIMARIES: &[&str] = &["-exec", "-execdir", "-ok", "-okdir"];

/// Options whose next word is their value, not a positional.
const VALUE_OPTIONS: &[&str] = &["-C", "-c", "-R", "--repo", "--git-dir", "--work-tree"];

/// What to classify.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope<'a> {
    /// Repository-relative paths.
    Paths(&'a [String]),
    /// A commit range `a..b`; its diff is classified.
    Range(&'a str),
    /// A command line.
    Command(&'a str),
}

/// A rule that matched and the path or command text it matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reason {
    /// The rule id, such as `dep.manifest`.
    pub rule: String,
    /// What it matched.
    #[serde(rename = "match")]
    pub matched: String,
}

/// The result of a classification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Classification {
    /// The larger class over every input.
    pub class: Class,
    /// Every rule that matched.
    pub reasons: Vec<Reason>,
    /// The hash of the rule set used; `None` when the rule set could not be read.
    pub doors_sha: Option<String>,
    /// Matched rules the human pre-authorised. They do not lower `class`.
    pub preauthorised: Vec<String>,
}

/// The default path rules plus the `project` globs, as the list a goal
/// session snapshots: `[{"rule": id, "globs": [...]}]`.
#[must_use]
pub fn default_doors(project: &[String]) -> Value {
    let mut rules: Vec<Value> = PATH_RULES
        .iter()
        .map(|(rule, globs)| json!({"rule": rule, "globs": globs}))
        .collect();
    if !project.is_empty() {
        rules.push(json!({"rule": PROJECT, "globs": project}));
    }
    Value::Array(rules)
}

/// The SHA-256 of a rule set in its compact JSON form, as lower-case hex.
#[must_use]
pub fn doors_sha(doors: &Value) -> String {
    Sha256::digest(doors.to_string().as_bytes())
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// A `one_way` result whose only reason is `uncertain`, for a scope that cannot be judged.
#[must_use]
pub fn uncertain(why: impl Into<String>) -> Classification {
    Classification {
        class: Class::OneWay,
        reasons: vec![reason(UNCERTAIN, why.into())],
        doors_sha: None,
        preauthorised: Vec::new(),
    }
}

/// Classifies `scope` in the repository at `root`, using the door snapshot of
/// the current goal session when there is one (`adr_0036` C-3608), else the live project
/// rules. Any failure reads as `uncertain`: this never fails.
#[must_use]
pub fn classify(root: &Path, scope: Scope<'_>) -> Classification {
    match session::current(root, session::client_id().as_deref()) {
        Ok(found) => classify_in(root, found.unwrap_or_default(), scope),
        Err(error) => uncertain(format!("session snapshot: {error}")),
    }
}

/// [`classify`] under the rules of `session`.
pub(crate) fn classify_in(root: &Path, session: Session, scope: Scope<'_>) -> Classification {
    classify_with(root, session, scope).unwrap_or_else(uncertain)
}

fn reason(rule: &str, matched: String) -> Reason {
    Reason {
        rule: rule.to_owned(),
        matched,
    }
}

/// The rule set in force and what the session pre-authorised.
struct Rules {
    path: Vec<(String, Vec<String>)>,
    sha: String,
    preauthorised: Vec<String>,
}

fn classify_with(
    root: &Path,
    session: Session,
    scope: Scope<'_>,
) -> Result<Classification, String> {
    let rules = load(root, session)?;
    let mut reasons = Vec::new();
    match scope {
        Scope::Paths(given) => {
            let real_root = root
                .canonicalize()
                .map_err(|error| format!("{}: {error}", root.display()))?;
            let fold = ignores_case(root);
            if given.is_empty() {
                return Err("no paths given".to_owned());
            }
            for path in given {
                match normalise(&real_root, path) {
                    Ok(rel) => rules.match_path(&rel, fold, &mut reasons),
                    Err(why) => push(&mut reasons, reason(UNCERTAIN, why)),
                }
            }
        }
        Scope::Range(range) => {
            let fold = ignores_case(root);
            for path in diff_paths(root, range)? {
                rules.match_path(&path, fold, &mut reasons);
            }
        }
        Scope::Command(text) => {
            for matched in acts(text)? {
                push(&mut reasons, matched);
            }
        }
    }
    Ok(rules.finish(reasons))
}

fn push(reasons: &mut Vec<Reason>, new: Reason) {
    if !reasons.contains(&new) {
        reasons.push(new);
    }
}

impl Rules {
    fn match_path(&self, path: &str, fold: bool, reasons: &mut Vec<Reason>) {
        for (rule, globs) in &self.path {
            if globs.iter().any(|glob| glob::matches(glob, path, fold)) {
                push(reasons, reason(rule, path.to_owned()));
            }
        }
    }

    fn finish(&self, reasons: Vec<Reason>) -> Classification {
        let mut preauthorised: Vec<String> = reasons
            .iter()
            .filter(|r| self.preauthorised.contains(&r.rule) && r.rule != UNCERTAIN)
            .map(|r| r.rule.clone())
            .collect();
        preauthorised.sort();
        preauthorised.dedup();
        Classification {
            class: if reasons.is_empty() {
                Class::TwoWay
            } else {
                Class::OneWay
            },
            reasons,
            doors_sha: Some(self.sha.clone()),
            preauthorised,
        }
    }
}

/// Reads the rule set: the session snapshot when it has one, else the default
/// rules and the live project globs. The snapshot is never mixed with live
/// Preferences.
fn load(root: &Path, session: Session) -> Result<Rules, String> {
    let protected = protected_globs(
        &session
            .protected()
            .map_err(|error| format!("session snapshot: {error}"))?,
    );
    let doors = if let Some(snapshot) = session.doors {
        let stated = session.doors_sha.as_deref();
        if stated.is_some_and(|stated| stated != doors_sha(&snapshot)) {
            return Err("session snapshot: doors_sha does not match doors".to_owned());
        }
        snapshot
    } else {
        let project = one_way_doors(root).map_err(|error| format!("one-way-doors: {error}"))?;
        default_doors(&project)
    };
    let mut path = parse_rules(&doors)?;
    if !protected.is_empty() {
        path.push((PROTECTED.to_owned(), protected));
    }
    Ok(Rules {
        path,
        sha: doors_sha(&doors),
        preauthorised: session.preauthorised.unwrap_or_default(),
    })
}

/// `[{rule, globs}]` with every glob well formed.
fn parse_rules(doors: &Value) -> Result<Vec<(String, Vec<String>)>, String> {
    let bad = || "the door rule set is not a list of {rule, globs} with valid globs".to_owned();
    let list = doors.as_array().ok_or_else(bad)?;
    list.iter()
        .map(|entry| {
            let rule = entry.get("rule").and_then(Value::as_str);
            let globs: Option<Vec<String>> =
                entry
                    .get("globs")
                    .and_then(Value::as_array)
                    .and_then(|globs| {
                        globs
                            .iter()
                            .map(|glob| glob.as_str().map(str::to_owned))
                            .collect()
                    });
            match (rule, globs) {
                (Some(rule), Some(globs)) if globs.iter().all(|glob| glob::is_valid(glob)) => {
                    Ok((rule.to_owned(), globs))
                }
                _ => Err(bad()),
            }
        })
        .collect()
}

/// The protected set as globs: a directory entry (trailing `/`) covers
/// everything under it.
fn protected_globs(entries: &[String]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| {
            if entry.ends_with('/') {
                format!("{entry}**")
            } else {
                entry.clone()
            }
        })
        .collect()
}

/// True when git recorded a case-insensitive file system for the repository.
fn ignores_case(root: &Path) -> bool {
    let out = git::run(root, &["config", "--bool", "core.ignorecase"]);
    out.success() && py_strip(&out.stdout) == "true"
}

/// `given` as a `/`-separated path relative to the real repository root:
/// `.` and `..` resolved, symlinks followed.
fn normalise(real_root: &Path, given: &str) -> Result<String, String> {
    if given.is_empty() || given.contains('\0') {
        return Err(format!("not a path: {given:?}"));
    }
    let rel = real_path(&real_root.join(given));
    let rel = rel
        .strip_prefix(real_root)
        .map_err(|_| format!("outside the repository: {given}"))?;
    let words: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
    match words {
        Some(words) if !words.is_empty() => Ok(words.join("/")),
        Some(_) => Err(format!("names the repository root: {given}")),
        None => Err(format!("not UTF-8: {given}")),
    }
}

/// The real path of `path`, which may not exist: its deepest existing
/// ancestor is made real and the rest is appended after lexical clean-up.
fn real_path(path: &Path) -> PathBuf {
    if let Ok(real) = path.canonicalize() {
        return real;
    }
    let clean = lexical(path);
    let mut tail = Vec::new();
    let mut head = clean.as_path();
    loop {
        if let Ok(real) = head.canonicalize() {
            return tail.iter().rev().fold(real, |acc, part| acc.join(part));
        }
        match (head.parent(), head.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_owned());
                head = parent;
            }
            _ => return clean,
        }
    }
}

fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Every path a range touches: both sides of a rename and a deleted path included.
fn diff_paths(root: &Path, range: &str) -> Result<Vec<String>, String> {
    // A leading `-` would read as a git option; a bare commit would diff the work tree.
    if range.starts_with('-') || !range.contains("..") {
        return Err(format!("not a commit range a..b: {range}"));
    }
    let out = git::run(
        root,
        &[
            "diff",
            "--name-status",
            "-z",
            "-M",
            "--no-ext-diff",
            range,
            "--",
        ],
    );
    if !out.success() {
        let why = py_strip(&out.stderr)
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned();
        return Err(format!("git diff {range} failed: {why}"));
    }
    let mut tokens = out.stdout.split('\0').filter(|token| !token.is_empty());
    let mut paths = Vec::new();
    while let Some(status) = tokens.next() {
        let count = if status.starts_with(['R', 'C']) { 2 } else { 1 };
        for _ in 0..count {
            let path = tokens
                .next()
                .ok_or_else(|| format!("git diff {range} ended inside an entry"))?;
            paths.push(path.to_owned());
        }
    }
    Ok(paths)
}

/// The listed acts a command line runs, one reason per act.
fn acts(text: &str) -> Result<Vec<Reason>, String> {
    let segments = segments(text)?;
    if segments.is_empty() {
        return Err("empty command".to_owned());
    }
    let mut found = Vec::new();
    for words in &segments {
        scan(words, &mut found, 0)?;
    }
    Ok(found)
}

/// Looks for a listed act at the head of one command, through wrappers and `sh -c`;
/// `depth` counts the command lines entered on the way here.
fn scan(words: &[String], found: &mut Vec<Reason>, depth: usize) -> Result<(), String> {
    let mut rest = words;
    while let Some((head, tail)) = rest.split_first() {
        if is_assignment(head) || RESERVED.contains(&head.as_str()) {
            rest = tail;
        } else if let Some(wrapper) = WRAPPERS.iter().find(|w| w.name == program(head)) {
            let (after, shell) = skip_options(wrapper, tail)?;
            if shell {
                return scan_line(&after.join(" "), found, depth);
            }
            rest = after;
            // `flock <file> -c <line>` runs the line in a shell.
            if wrapper.name == "flock"
                && rest.first().is_some_and(|w| w == "-c" || w == "--command")
            {
                return scan_line(&rest.get(1..).unwrap_or_default().join(" "), found, depth);
            }
        } else {
            break;
        }
    }
    let Some((head, args)) = rest.split_first() else {
        return Ok(());
    };
    let name = program(head);
    if name == "eval" {
        return scan_line(&args.join(" "), found, depth);
    }
    if SHELLS.contains(&name) {
        if let Some(script) = command_string(args) {
            scan_line(script, found, depth)?;
        }
        return Ok(());
    }
    if name == "find" {
        let mut words = args;
        while let Some((word, rest)) = words.split_first() {
            words = rest;
            if EXEC_PRIMARIES.contains(&word.as_str()) {
                let end = rest
                    .iter()
                    .position(|w| w == ";" || w == "+")
                    .ok_or_else(|| format!("find: {word} lacks its terminator"))?;
                nested(depth)?;
                scan(rest.get(..end).unwrap_or_default(), found, depth + 1)?;
                // Resume after the terminator: the command's own words are not
                // primaries, and rescanning them is quadratic in its length.
                words = rest.get(end + 1..).unwrap_or_default();
            }
        }
        return Ok(());
    }
    let words = positionals(args);
    if name == "gh" && words.first() == Some(&"api") && gh_api_writes(args) {
        push(found, reason("act.push", "gh api".to_owned()));
    }
    for (rule, sequence) in ACTS {
        let Some((first, subs)) = sequence.split_first() else {
            continue;
        };
        if *first == name
            && words.len() >= subs.len()
            && words.iter().zip(subs).all(|(a, b)| a == b)
        {
            push(found, reason(rule, sequence.join(" ")));
        }
    }
    Ok(())
}

/// Scans every command of a command line that a shell, `eval` or a wrapper runs.
fn scan_line(line: &str, found: &mut Vec<Reason>, depth: usize) -> Result<(), String> {
    nested(depth)?;
    for inner in segments(line)? {
        scan(&inner, found, depth + 1)?;
    }
    Ok(())
}

/// Refuses a command line entered more than `MAX_NESTING` deep.
fn nested(depth: usize) -> Result<(), String> {
    if depth >= MAX_NESTING {
        return Err(format!(
            "the command nests command lines more than {MAX_NESTING} deep"
        ));
    }
    Ok(())
}

/// The command line after the `-c` (or `--command`) of a shell or `su`.
fn command_string(args: &[String]) -> Option<&str> {
    let at = args.iter().position(|arg| {
        arg.starts_with("--command")
            || (arg.starts_with('-') && !arg.starts_with("--") && arg.contains('c'))
    })?;
    match args.get(at)?.strip_prefix("--command=") {
        Some(line) => Some(line),
        None => args.get(at + 1).map(String::as_str),
    }
}

fn program(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        name.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// `words` after the options of `wrapper`, their values and its positional
/// words, and whether an option made the rest one command line for a shell
/// (`sudo -s`, `sudo -i`, `doas -s`). An option the wrapper is not known to
/// have is an error.
fn skip_options<'a>(
    wrapper: &Wrapper,
    words: &'a [String],
) -> Result<(&'a [String], bool), String> {
    let unknown = |word: &str| format!("{}: unparsed option {word}", wrapper.name);
    let mut shell = false;
    let mut at = 0;
    while let Some(word) = words.get(at) {
        at += 1;
        if word == "--" {
            break;
        }
        if let Some(long) = word.strip_prefix("--") {
            let (name, has_value) = long
                .split_once('=')
                .map_or((long, false), |(n, _)| (n, true));
            shell |= wrapper.name == "sudo" && matches!(name, "shell" | "login");
            if wrapper.long_values.contains(&name) {
                at += usize::from(!has_value);
            } else if !wrapper.long_flags.contains(&name) {
                return Err(unknown(word));
            }
        } else if let Some(cluster) = word.strip_prefix('-').filter(|c| !c.is_empty()) {
            // `nice -5` and `env -` are options too.
            if cluster.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            for (index, flag) in cluster.char_indices() {
                shell |= matches!((wrapper.name, flag), ("sudo", 's' | 'i') | ("doas", 's'));
                if wrapper.values.contains(flag) {
                    at += usize::from(index + flag.len_utf8() == cluster.len());
                    break;
                } else if wrapper.attached.contains(flag) {
                    break;
                } else if !wrapper.flags.contains(flag) {
                    return Err(unknown(word));
                }
            }
        } else if word == "-" {
            continue;
        } else {
            at -= 1;
            break;
        }
        if at > words.len() {
            return Err(format!("{}: an option lacks its value", wrapper.name));
        }
    }
    let end = (at + wrapper.positionals).min(words.len());
    Ok((words.get(end..).unwrap_or_default(), shell))
}

/// True when a `gh api` call writes: a method other than GET, or a field or
/// input, which `gh` sends as a POST unless the method says otherwise.
fn gh_api_writes(args: &[String]) -> bool {
    let mut method: Option<String> = None;
    let mut body = false;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let word = word.as_str();
        if word == "-X" || word == "--method" {
            method = words.next().cloned();
        } else if let Some(value) = word
            .strip_prefix("--method=")
            .or_else(|| word.strip_prefix("-X"))
        {
            method = Some(value.to_owned());
        } else if word.starts_with("-f")
            || word.starts_with("-F")
            || ["--field", "--raw-field", "--input"].iter().any(|long| {
                word.strip_prefix(long)
                    .is_some_and(|r| r.is_empty() || r.starts_with('='))
            })
        {
            body = true;
        }
    }
    match method {
        Some(method) => !method.eq_ignore_ascii_case("GET"),
        None => body,
    }
}

/// The words that are neither options nor option values; a `+toolchain` is no word.
fn positionals(args: &[String]) -> Vec<&str> {
    let mut out = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if VALUE_OPTIONS.contains(&word.as_str()) {
            words.next();
        } else if !word.starts_with(['-', '+']) {
            out.push(word.as_str());
        }
    }
    out
}

/// Splits a command line into commands and words. `;`, `&`, `|`, a newline,
/// parentheses and a backtick end a command; quotes and backslashes group.
fn segments(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut out = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => word.extend(chars.next()),
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                in_word = true;
            }
            (None, '\\') => {
                word.extend(chars.next());
                in_word = true;
            }
            (None, ';' | '&' | '|' | '\n' | '(' | ')' | '`') => {
                flush(&mut word, &mut in_word, &mut words);
                if !words.is_empty() {
                    out.push(std::mem::take(&mut words));
                }
            }
            (None, c) if c.is_whitespace() => flush(&mut word, &mut in_word, &mut words),
            (None, c) => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if quote.is_some() {
        return Err("the command has an unbalanced quote".to_owned());
    }
    flush(&mut word, &mut in_word, &mut words);
    if !words.is_empty() {
        out.push(words);
    }
    Ok(out)
}

fn flush(word: &mut String, in_word: &mut bool, words: &mut Vec<String>) {
    if std::mem::take(in_word) {
        words.push(std::mem::take(word));
    }
}
