//! Rule H, the decision queue: the agent stays out of `<git common dir>/hex/queue/`
//! and leaves `queue answer` to the human; a running loop may not edit the paths
//! a parked or frozen decision blocks. The rule has no Python twin and fires only
//! on those three cases, so every other call keeps the answer of rules A to G.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::bounded::Session;
use super::console::has_word;
use super::gitargs::cd;
use super::segments::{segments, strip, tokens};
use super::{Context, Decision, Failure};
use crate::glob;
use crate::py::resolve;
use crate::queue::store::{self, Stored};
use crate::queue::types::State;
use crate::queue::{fold, session as goal_session};
use crate::rundir::{self, RunDirError};

/// Non-terminal records one decision may read.
const MAX_RECORDS: usize = 256;
/// Directories `hex/queue/` may hold, settled ones included, before a running loop's edit is refused.
/// Every record is read on every edit at about 85 us (1,000 records: 88 ms, 5,000: 406 ms, release build),
/// so the cap holds one edit near 90 ms; raising it moves the cost of every edit linearly.
const MAX_ENTRIES: usize = 1024;
/// The words that name the queue directory under the git common directory.
const TREE: &str = "hex/queue";
/// Shells whose `-c` text can carry a command the segment parser sees as one word.
pub(super) const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "eval", "ksh"];

const FILES: &str = "hex-guard: the decision queue's files are written only by the `queue` verbs; the agent may not touch them.";
const ANSWER: &str =
    "hex-guard: a subagent may not run `queue answer`; only the human's words answer a decision.";

/// The git common directory of the project, `None` outside a git repository.
pub(super) fn common(session: &Session, ctx: &Context<'_>) -> Result<Option<PathBuf>, Failure> {
    let found = rundir::common_dir(&ctx.root);
    session.check()?;
    match found {
        Ok(dir) => Ok(Some(dir)),
        Err(RunDirError::NoCommonDir(_)) => Ok(None),
        Err(other) => Err(Failure::new(other.to_string())),
    }
}

/// `path` as comparison text: `/` separators, lower case, no `.` or empty segment.
pub(super) fn norm(path: &str) -> String {
    // `resolve` yields a verbatim `\\?\C:\..` path where a command names `C:\..`; both must compare equal.
    let path = path
        .strip_prefix(r"\\?\")
        .filter(|_| cfg!(windows))
        .unwrap_or(path);
    let mut text = path.replace('\\', "/").to_lowercase();
    for (from, to) in [("/./", "/"), ("//", "/")] {
        while text.contains(from) {
            text = text.replace(from, to);
        }
    }
    text
}

/// The comparison text of the queue directory under `common`.
fn queue_dir(common: &Path) -> String {
    norm(&resolve(&common.join("hex").join("queue")).to_string_lossy())
}

/// True when the normalised `path` is the queue directory or inside it.
fn within(queue: &str, path: &Path) -> bool {
    let path = norm(&path.to_string_lossy());
    path == queue || path.strip_prefix(queue).is_some_and(|r| r.starts_with('/'))
}

/// The non-empty `agent_id` of the envelope, set by the client for a subagent's call.
fn from_subagent(ctx: &Context<'_>) -> bool {
    let set = |value: Option<&Value>| value.and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    set(ctx.envelope.get("agent_id"))
        || set(ctx.envelope.get("raw").and_then(|raw| raw.get("agent_id")))
}

/// The client session id of the envelope, as rule F reads it.
fn client<'a>(ctx: &Context<'a>) -> Option<&'a str> {
    let id = ctx.envelope.get("session_id").filter(|id| !id.is_null());
    id.or_else(|| ctx.envelope.get("raw")?.get("session_id"))?
        .as_str()
}

/// True when a segment of `command` runs `queue answer`, options in between allowed.
fn runs_answer(command: &str) -> bool {
    let squash = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some(segs) = segments(command) else {
        // An unparseable command is read as text, so a subagent cannot hide the verb behind a quote.
        return squash(command).contains("queue answer");
    };
    segs.iter().any(|seg| {
        let argv = strip(seg);
        let verb = argv.iter().position(|a| a == "queue").and_then(|at| {
            argv.get(at + 1..)?
                .iter()
                .find(|a| !a.starts_with('-'))
                .map(String::as_str)
        });
        let first = argv
            .first()
            .map_or("", |f| f.rsplit('/').next().unwrap_or(f));
        verb == Some("answer")
            || (SHELLS.contains(&first)
                && argv
                    .iter()
                    .skip(1)
                    .any(|a| squash(a).contains("queue answer")))
    })
}

fn is_separator(token: &str) -> bool {
    token.chars().all(|c| "();<>|&\n".contains(c))
}

/// How many shells deep `-c` text is read.
pub(super) const MAX_SHELL_DEPTH: usize = 3;

/// The texts a shell segment is given to run: each argument after the program, and
/// for `eval` all of them as one line. Empty when the segment's program is not a shell.
pub(super) fn shell_texts(argv: &[String]) -> Vec<String> {
    let program = argv.first().map(|first| {
        first
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(first)
            .to_lowercase()
    });
    let program = program.as_deref().map(|name| name.trim_end_matches(".exe"));
    if !program.is_some_and(|name| SHELLS.contains(&name)) {
        return Vec::new();
    }
    let given = argv.get(1..).unwrap_or_default();
    let mut texts = given.to_vec();
    texts.push(given.join(" "));
    texts
}

/// `command`, and to [`MAX_SHELL_DEPTH`] levels every text a shell in it is given to run.
pub(super) fn command_texts(command: &str) -> Vec<String> {
    let mut found = vec![command.to_owned()];
    let mut from = 0;
    for _ in 0..MAX_SHELL_DEPTH {
        let to = found.len();
        let layer = found.get(from..to).unwrap_or_default().to_vec();
        for text in &layer {
            for seg in segments(text).unwrap_or_default() {
                found.extend(shell_texts(strip(&seg)));
            }
        }
        from = to;
    }
    found
}

/// Each word of `tokens` with the directory its command runs in. A leading `cd <dir>`
/// moves the directory for the words after it; redirect targets count as words.
pub(super) fn placed(cwd: &str, tokens: &[String]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut dir = cwd.to_owned();
    let mut start = true;
    let mut at = 0;
    while let Some(token) = tokens.get(at) {
        at += 1;
        if is_separator(token) {
            start = true;
            continue;
        }
        if start && token == "cd" {
            if let Some(target) = tokens.get(at) {
                dir = cd(&dir, &[token.clone(), target.clone()]);
                at += 1;
            }
            start = false;
            continue;
        }
        start = false;
        found.push((dir.clone(), token.clone()));
    }
    found
}

/// The path components of `path`: lower case, `.` and `..` folded lexically.
fn components(path: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for part in norm(path).split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name.to_owned()),
        }
    }
    parts
}

/// True when `word` has a character a shell expands as a glob.
fn is_glob(word: &str) -> bool {
    word.contains(['*', '?', '['])
}

/// A `[...]` set of a glob: whether it is negated, its ranges and the pattern after it.
struct Set<'a> {
    negated: bool,
    ranges: Vec<(char, char)>,
    after: &'a [char],
}

/// The set whose `[` was just read; `None` when it never closes, which makes the `[` a plain character.
fn set(rest: &[char]) -> Option<Set<'_>> {
    let (negated, mut body) = match rest.split_first() {
        Some(('!' | '^', tail)) => (true, tail),
        _ => (false, rest),
    };
    let mut ranges = Vec::new();
    let mut first = true;
    loop {
        let (&c, tail) = body.split_first()?;
        if c == ']' && !first {
            return Some(Set {
                negated,
                ranges,
                after: tail,
            });
        }
        first = false;
        match tail {
            ['-', high, ..] if *high != ']' => {
                ranges.push((c, *high));
                body = tail.get(2..)?;
            }
            _ => {
                ranges.push((c, c));
                body = tail;
            }
        }
    }
}

/// Shell glob `pattern` (`*`, `?`, `[set]`) against `name`, whole.
fn glob_chars(pattern: &[char], name: &[char]) -> bool {
    let Some((symbol, rest)) = pattern.split_first() else {
        return name.is_empty();
    };
    match symbol {
        '*' => (0..=name.len()).any(|skip| name.get(skip..).is_some_and(|t| glob_chars(rest, t))),
        '?' => name.split_first().is_some_and(|(_, t)| glob_chars(rest, t)),
        '[' => match (set(rest), name.split_first()) {
            (Some(chosen), Some((c, t))) => {
                let inside = chosen
                    .ranges
                    .iter()
                    .any(|(low, high)| (low..=high).contains(&c));
                inside != chosen.negated && glob_chars(chosen.after, t)
            }
            (Some(_), None) => false,
            (None, _) => name
                .split_first()
                .is_some_and(|(c, t)| c == symbol && glob_chars(rest, t)),
        },
        literal => name
            .split_first()
            .is_some_and(|(c, t)| c == literal && glob_chars(rest, t)),
    }
}

/// True when the shell would match the path component `name` with `part`: a leading dot
/// is matched only by a dot in the pattern.
fn component_matches(part: &str, name: &str) -> bool {
    if name.starts_with('.') && !part.starts_with('.') {
        return false;
    }
    let (part, name): (Vec<char>, Vec<char>) = (part.chars().collect(), name.chars().collect());
    glob_chars(&part, &name)
}

/// True when the glob `pattern`, as components, can match the directory `queue`, or a path inside it.
/// `**` matches any run of components that do not start with a dot.
pub(super) fn reaches(pattern: &[String], queue: &[&str]) -> bool {
    let Some((want, queue_rest)) = queue.split_first() else {
        return true;
    };
    match pattern.split_first() {
        None => false,
        Some((part, rest)) if part == "**" => {
            reaches(rest, queue) || (!want.starts_with('.') && reaches(pattern, queue_rest))
        }
        Some((part, rest)) => component_matches(part, want) && reaches(rest, queue_rest),
    }
}

/// The components of `word` taken as a path from `dir`.
pub(super) fn pattern_in(dir: &str, word: &str) -> Vec<String> {
    components(
        &if word.starts_with('/') || (cfg!(windows) && drive_absolute(word)) {
            word.to_owned()
        } else {
            format!("{dir}/{word}")
        },
    )
}

/// True when `word` starts with a drive letter and a separator (`C:/`, `C:\`), an absolute path on Windows.
fn drive_absolute(word: &str) -> bool {
    matches!(word.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

/// True when a glob `word` has a tail that can match `hex/queue`; it needs no git call.
fn may_reach(dir: &str, word: &str) -> bool {
    let parts = pattern_in(dir, word);
    (0..parts.len()).any(|at| {
        parts
            .get(at..)
            .is_some_and(|tail| reaches(tail, &["hex", "queue"]))
    })
}

/// True when `word`, resolved against `dir`, is inside the normalised `queue`, or is a glob that can match it.
/// A `--file=path` word carries its path after the first `=`.
fn names_queue(queue: &str, dir: &str, token: &str) -> bool {
    let parts: Vec<&str> = queue.split('/').filter(|part| !part.is_empty()).collect();
    [token, token.split_once('=').map_or("", |(_, v)| v)]
        .iter()
        .any(|word| {
            (norm(word).contains("queue") && within(queue, &resolve(&Path::new(dir).join(word))))
                || (is_glob(word) && reaches(&pattern_in(dir, word), &parts))
        })
}

/// True when a word of `tokens`, resolved against the directory its command runs in, is inside `queue`.
#[cfg(test)]
fn resolves_into(queue: &str, cwd: &str, tokens: &[String]) -> bool {
    placed(cwd, tokens)
        .iter()
        .any(|(dir, word)| names_queue(queue, dir, word))
}

/// Rule H for a `Bash` command: a subagent's `queue answer`, or a command naming the queue directory.
pub(super) fn bash(
    session: &Session,
    ctx: &Context<'_>,
    command: &str,
) -> Result<Option<Decision>, Failure> {
    if from_subagent(ctx) && runs_answer(command) {
        return Ok(Some(Decision::deny(ANSWER)));
    }
    let unquoted = tokens(command).unwrap_or_default();
    let literal = |text: &str| has_word(&norm(text), TREE);
    if literal(command) || literal(&unquoted.join(" ")) {
        return Ok(Some(Decision::deny(FILES)));
    }
    // The `-c` text of a shell is a command of its own: its words are placed from the same directory.
    let words: Vec<(String, String)> = command_texts(command)
        .iter()
        .flat_map(|text| placed(ctx.cwd, &tokens(text).unwrap_or_default()))
        .collect();
    let candidate = |(dir, word): &(String, String)| {
        norm(word).contains("queue") || (is_glob(word) && may_reach(dir, word))
    };
    if !words.iter().any(candidate) {
        return Ok(None);
    }
    let Some(common) = common(session, ctx)? else {
        return Ok(None);
    };
    let queue = queue_dir(&common);
    Ok(words
        .iter()
        .any(|(dir, word)| names_queue(&queue, dir, word))
        .then(|| Decision::deny(FILES)))
}

/// The records of the queue; an unreadable queue is a failure. The store caps only
/// non-terminal records, so the bound is applied to those after the fold, not to the directory.
fn records(common: &Path) -> Result<Vec<Stored>, Failure> {
    let entries = std::fs::read_dir(common.join("hex").join("queue"))
        .map_or(0, |list| list.take(MAX_ENTRIES + 1).count());
    if entries > MAX_ENTRIES {
        return Err(Failure::new(format!(
            "the decision queue holds over {MAX_ENTRIES} records, settled ones included, and the guard reads them all on every edit. Fix: move the settled decision directories out of hex/queue/"
        )));
    }
    let queue = store::read_queue(common)
        .map_err(|error| Failure::new(error.to_string()))?
        .unwrap_or_default();
    match queue.notes.first() {
        Some(note) => Err(Failure::new(format!(
            "the decision queue is unreadable: {note}"
        ))),
        None => Ok(queue.records),
    }
}

/// The deny for an edit of `target` while a running loop has a parked or frozen decision blocking it.
fn held(
    session: &Session,
    ctx: &Context<'_>,
    common: &Path,
    target: &Path,
) -> Result<Option<Decision>, Failure> {
    let found = goal_session::current(&ctx.root, client(ctx));
    // A git call that timed out inside reads as "no loop" there, so it is asked first.
    session.check()?;
    let found = found.map_err(|error| Failure::new(error.to_string()))?;
    let Some(keys) =
        found.filter(|keys| keys.queue_on() && keys.state.as_deref() == Some("running"))
    else {
        return Ok(None);
    };
    let Ok(relative) = target.strip_prefix(&ctx.root) else {
        return Ok(None);
    };
    let relative = relative.to_string_lossy().replace('\\', "/");
    let stored = records(common)?;
    let views =
        fold::fold_all(&stored, &fold::now()).map_err(|error| Failure::new(error.to_string()))?;
    let live = views
        .iter()
        .filter(|view| !view.state.is_terminal())
        .count();
    if live > MAX_RECORDS {
        return Err(Failure::new(format!(
            "the decision queue holds {live} open records, over the {MAX_RECORDS} it may hold. Fix: answer or withdraw decisions with `hex queue`"
        )));
    }
    let fold_case = cfg!(any(windows, target_os = "macos"));
    let others = goal_session::other_goals(common, Some(&keys));
    Ok(views
        .iter()
        .filter(|view| !others.contains(&view.question.goal))
        .filter(|view| matches!(view.state, State::Parked | State::Frozen))
        .find(|view| {
            view.question
                .blocks
                .paths
                .iter()
                .any(|pattern| glob::matches(pattern, &relative, fold_case))
        })
        .map(|view| {
            Decision::deny(format!(
                "hex-guard: `{relative}` is blocked by the {} decision `{}` of the running loop; answer or withdraw it first.",
                view.state.as_str(),
                view.question.id
            ))
        }))
}

/// Rule H for an edit tool: the queue directory, then a parked or frozen decision's paths.
pub(super) fn edit(
    session: &Session,
    ctx: &Context<'_>,
    target: &Path,
) -> Result<Option<Decision>, Failure> {
    let Some(common) = common(session, ctx)? else {
        return Ok(None);
    };
    if within(&queue_dir(&common), target) {
        return Ok(Some(Decision::deny(FILES)));
    }
    held(session, ctx, &common, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_letter_and_a_separator_make_a_word_drive_absolute() {
        assert!(drive_absolute("C:/a") && drive_absolute(r"d:\a"));
        assert!(!drive_absolute("C:a") && !drive_absolute("/a") && !drive_absolute("1:/a"));
    }

    #[test]
    fn a_path_is_compared_without_dots_doubles_or_case() {
        assert_eq!(norm("/R/.GIT//hex/./queue\\d1"), "/r/.git/hex/queue/d1");
    }

    #[test]
    fn a_queue_directory_contains_itself_and_its_children_only() {
        let q = "/r/.git/hex/queue";
        assert!(within(q, Path::new("/r/.git/hex/queue")));
        assert!(within(q, Path::new("/R/.git/hex/queue/d1/question.json")));
        assert!(!within(q, Path::new("/r/.git/hex/queues/d1")));
        assert!(!within(q, Path::new("/r/.git/hex")));
    }

    #[test]
    fn queue_answer_is_found_through_options_prefixes_and_shells() {
        for command in [
            "hex queue answer d1 --option a",
            "hex --json queue answer d1",
            "rtk hex queue answer d1",
            "FOO=1 python3 hex.py queue answer d1",
            "bash -c 'hex  queue answer d1'",
            "echo x && hex queue answer d1",
            "hex queue answer 'unterminated",
        ] {
            assert!(runs_answer(command), "{command}");
        }
        for command in [
            "hex queue show d1",
            "git log --grep 'queue answer'",
            "hex goal answer",
        ] {
            assert!(!runs_answer(command), "{command}");
        }
    }

    #[test]
    fn a_component_glob_is_a_shell_glob() {
        for (part, name, want) in [
            ("q*", "queue", true),
            ("queu?", "queue", true),
            ("[q]ueue", "queue", true),
            ("[a-z]ueue", "queue", true),
            ("[!a-p]ueue", "queue", true),
            ("[^q]ueue", "queue", false),
            ("[a-p]ueue", "queue", false),
            ("q*s", "queue", false),
            ("*", ".git", false),
            (".*", ".git", true),
            ("[", "[", true),
            ("[]x]", "]", true),
            ("[a-", "queue", false),
        ] {
            assert_eq!(component_matches(part, name), want, "{part} vs {name}");
        }
    }

    #[test]
    fn a_path_glob_reaches_the_queue_directory_or_what_lies_in_it() {
        let queue = ["r", ".git", "hex", "queue"];
        let pattern = |text: &str| components(text);
        for text in [
            "/r/.git/hex/q*/d1",
            "/r/.git/hex/*",
            "/r/.git/*/*",
            "/r/.git/**/x",
            "/r/.g*/h*/queue",
            "/r/sub/../.git/hex/q*",
        ] {
            assert!(reaches(&pattern(text), &queue), "{text}");
        }
        for text in [
            "/r/.git/*",
            "/r/*/hex/queue",
            "/r/**/x",
            "/r/.git/hex/c*",
            "/r/hex/q*",
        ] {
            assert!(!reaches(&pattern(text), &queue), "{text}");
        }
    }

    #[test]
    fn a_cd_moves_the_directory_of_the_words_after_it() {
        // A real directory: `resolve` roots a fake `/r` on the current drive on Windows.
        let dir = tempfile::tempdir().expect("tempdir");
        let r = dir.path().to_string_lossy().into_owned();
        let sub = dir.path().join("sub").to_string_lossy().into_owned();
        let q = &norm(&resolve(dir.path()).join(".git/hex/queue").to_string_lossy());
        let toks = |c: &str| tokens(c).expect("tokens");
        assert!(resolves_into(
            q,
            &r,
            &toks("cd .git/hex && cat queue/d1/question.json")
        ));
        assert!(resolves_into(
            q,
            &sub,
            &toks("echo x > ../.git/hex/queue/d1")
        ));
        assert!(!resolves_into(q, &r, &toks("cat queue/d1")));
        assert!(!resolves_into(q, &r, &toks("cd src && cat queue/d1")));
    }
}
