//! The console rules of the guard: the agent stays out of the console's run
//! files and user state files, and best effort off its loopback port. The
//! guard is hardening; the boundary is the console's own checks.

use std::fs;
use std::path::Path;

use super::bounded::Session;
use super::gitargs::{cd, git_op, join, normpath};
use super::queue::{command_texts, pattern_in, placed, reaches};
use super::segments::{segments, strip, tokens};
use super::{Context, Decision, Failure};
use crate::console::activity::lock::pid_alive;
use crate::console::model::Registration;
use crate::console::{paths, runfiles};

/// The registration schema version this reader understands.
const REGISTRATION_VERSION: u32 = 1;
/// What addresses the loopback interface in a command or URL.
const HOSTS: [&str; 4] = ["127.0.0.1", "localhost", "[::1]", "0.0.0.0"];
/// Names whose appearance in a path or command is a touch of the console's files.
const GUARDED: [&str; 3] = ["hex/console", "console-prefs.json", "idle-probe.json"];
/// The entries `hex/console` holds, as `console::paths` names them; a glob that can match one is a touch.
const ENTRIES: [&str; 6] = [
    "servers",
    "sessions",
    "inbox",
    "witness",
    "comments",
    "gate-head.json",
];

const FILES: &str =
    "hex-guard: the console's run files and user state are off limits to the agent.";
const ANCESTOR: &str = "hex-guard: this search, copy or archive would read the console's run files under .git. \
Leave .git out (grep --exclude-dir=.git, rsync or tar --exclude=.git) or name a narrower path.";
const PORT: &str = "hex-guard: the console's port is off limits to the agent.";

/// The live registrations under `common_dir`, oldest first, never failing: a
/// missing directory, an unreadable file or a dead server is simply absent.
pub(crate) fn live_registrations(common_dir: &Path) -> Vec<Registration> {
    let Ok(entries) = fs::read_dir(paths::servers_dir(common_dir)) else {
        return Vec::new();
    };
    let mut found: Vec<Registration> = entries
        .flatten()
        .filter_map(|entry| {
            runfiles::read_versioned::<Registration>(&entry.path(), REGISTRATION_VERSION).ok()
        })
        .filter(|found| pid_alive(found.pid))
        .collect();
    found.sort_by(|left, right| {
        (&left.started, &left.server_id).cmp(&(&right.started, &right.server_id))
    });
    found
}

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// True when `word` stands alone in `text`: no name character on either side.
pub(super) fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text.get(..at).and_then(|head| head.chars().next_back());
        let after = text
            .get(at + word.len()..)
            .and_then(|tail| tail.chars().next());
        !before.is_some_and(name_char) && !after.is_some_and(name_char)
    })
}

/// True when `text`, a resolved path or a command, names the run-file tree
/// (`<git common dir>/hex/console`) or a user state file.
fn names_console(text: &str) -> bool {
    let text = text.replace('\\', "/").to_lowercase();
    GUARDED.iter().any(|word| has_word(&text, word))
}

/// True when `text` addresses the loopback interface on one of `ports`,
/// as `host:port` or `host port`.
fn addresses(text: &str, ports: &[u16]) -> bool {
    let text = text.to_lowercase();
    HOSTS.iter().any(|host| {
        text.match_indices(host).any(|(at, _)| {
            let rest = text.get(at + host.len()..).unwrap_or_default();
            let rest = rest
                .strip_prefix(':')
                .unwrap_or_else(|| rest.trim_start_matches([' ', '\t']));
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits
                .parse::<u16>()
                .is_ok_and(|port| ports.contains(&port))
        })
    })
}

/// True when the resolved path `text` ends at a directory that holds the run files: `.git/hex`, or a
/// `.git` directory. A `.git` file, a worktree's pointer, is not one. Only a file tool's path is
/// read this way; in a command line `ls .git/hex` ends there too and stays open.
fn ends_above_console(text: &str) -> bool {
    let lower = text.replace('\\', "/").to_lowercase();
    let parts: Vec<&str> = lower.split('/').filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        [.., ".git", "hex"] => true,
        [.., ".git"] => Path::new(text).is_dir(),
        _ => false,
    }
}

/// The deny for a file tool call whose resolved path (or glob text) touches the console's files, or
/// is a directory above them: a `Grep` or `Glob` rooted at `.git` or `.git/hex` reads them without
/// naming one. A glob that can match a run-file entry counts too.
pub(super) fn path(text: &str) -> Option<Decision> {
    (names_console(text) || ends_above_console(text) || word_reaches("/", text))
        .then(|| Decision::deny(FILES))
}

/// The ports of the live console servers of the project, empty outside a git repository.
fn ports(session: &Session, ctx: &Context<'_>) -> Result<Vec<u16>, Failure> {
    let common = paths::common_dir(&ctx.root);
    session.check()?;
    Ok(common.map_or_else(
        |_| Vec::new(),
        |dir| live_registrations(&dir).iter().map(|r| r.port).collect(),
    ))
}

/// The deny for a `Bash` command or a `WebFetch` URL that addresses a live console port.
/// The git call for the registrations runs only when `text` mentions a loopback host.
pub(super) fn port(
    session: &Session,
    ctx: &Context<'_>,
    text: &str,
) -> Result<Option<Decision>, Failure> {
    let lower = text.to_lowercase();
    if !HOSTS.iter().any(|host| lower.contains(host)) {
        return Ok(None);
    }
    let open = ports(session, ctx)?;
    Ok(addresses(&lower, &open).then(|| Decision::deny(PORT)))
}

/// True when `word`, resolved against `dir`, is a path inside `hex/console`, or a glob that can
/// match a run-file entry there. A glob must name an entry: `hex/c*/x` stays open, as the queue rule's
/// `hex/c*` cases need, so a glob ending at the directory itself is a miss.
fn word_reaches(dir: &str, word: &str) -> bool {
    let parts = pattern_in(dir, word);
    let glob = word.contains(['*', '?', '[']);
    // A tail starting at `**` would let it swallow `hex/console` from any root, so `**` only
    // counts after a named component.
    let tails = (0..parts.len()).filter_map(|at| {
        parts
            .get(at..)
            .filter(|t| t.first().is_some_and(|p| p != "**"))
    });
    tails.into_iter().any(|tail| {
        if glob {
            ENTRIES
                .iter()
                .any(|entry| reaches(tail, &["hex", "console", entry]))
        } else {
            reaches(tail, &["hex", "console"])
        }
    })
}

/// True when a word of `command` or of a shell's `-c` text, placed after the `cd` before it,
/// reaches `hex/console` under any directory. Variables, `$(...)` and brace expansion stay misses.
fn reaches_console(cwd: &str, command: &str) -> bool {
    command_texts(command).iter().any(|text| {
        placed(cwd, &tokens(text).unwrap_or_default())
            .iter()
            .any(|(dir, token)| {
                [token.as_str(), token.split_once('=').map_or("", |(_, v)| v)]
                    .iter()
                    .any(|word| word_reaches(dir, word))
            })
    })
}

/// Where a path argument sits against the run-file directory.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// At or inside the git common directory, up to `hex/console`: `.git`, `.git/hex`.
    Within,
    /// Above the git common directory: the work tree, a parent of it, `/`, the home directory.
    Above,
}

/// The run-file directory as path components, and how many of them make the git common directory.
struct Tree {
    run: Vec<String>,
    common: usize,
}

impl Tree {
    /// `None` outside a git repository, where there are no run files to protect.
    fn open(session: &Session, ctx: &Context<'_>) -> Result<Option<Self>, Failure> {
        let common = paths::common_dir(&ctx.root);
        session.check()?;
        Ok(common.ok().map(|dir| Self {
            run: pattern_in("/", &paths::console_dir(&dir).to_string_lossy()),
            common: pattern_in("/", &dir.to_string_lossy()).len(),
        }))
    }

    /// How `word`, resolved against `dir`, sits above the run-file directory; `None` when it is not
    /// an ancestor of it. A word with a glob stays a miss: `grep -r x .*` would be one, but the rule
    /// H tests pin `.*` as no opinion and a shell expands it into every sibling of `.git` too.
    fn reach(&self, dir: &str, word: &str) -> Option<Reach> {
        if word.contains(['*', '?', '[']) {
            return None;
        }
        let (dir, word) = plain(dir, &home(word));
        let pattern = pattern_in(&dir, &word);
        if pattern.len() > self.run.len() {
            return None;
        }
        let head: Vec<&str> = self
            .run
            .iter()
            .take(pattern.len())
            .map(String::as_str)
            .collect();
        reaches(&pattern, &head).then_some(if pattern.len() >= self.common {
            Reach::Within
        } else {
            Reach::Above
        })
    }
}

/// `dir` and `word` as `pattern_in` reads them: without the `\\?\` prefix a canonical Windows path
/// carries (the run directory has none, so no component would line up), and a drive-absolute word
/// resolved from `/` instead of from `dir`.
fn plain(dir: &str, word: &str) -> (String, String) {
    let bare = |text: &str| text.strip_prefix(r"\\?\").unwrap_or(text).to_owned();
    let (dir, word) = (bare(dir), bare(word));
    let drive = matches!(word.as_bytes(), [d, b':', b'/' | b'\\', ..] if d.is_ascii_alphabetic());
    (if drive { "/".to_owned() } else { dir }, word)
}

/// `word` with a leading `~` as the home directory, as a shell expands it.
fn home(word: &str) -> String {
    match (word.strip_prefix('~'), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            // The real path, as the run directory is: a Windows 8.3 `RUNNER~1` home never lines up with it.
            let home = dunce::canonicalize(&home).unwrap_or_else(|_| home.into());
            format!("{}{rest}", home.to_string_lossy())
        }
        _ => word.to_owned(),
    }
}

/// The options and operands after a program name. A short option listed in `short_value` takes the
/// rest of its cluster, or the next word; a long option in `long_value` takes the next word when it
/// has no `=`.
struct Args<'a> {
    flags: Vec<(String, Option<&'a str>)>,
    operands: Vec<&'a str>,
}

impl<'a> Args<'a> {
    fn parse(args: &'a [String], short_value: &str, long_value: &[&str]) -> Self {
        let mut found = Self {
            flags: Vec::new(),
            operands: Vec::new(),
        };
        let mut words = args.iter().map(String::as_str);
        let mut options = true;
        while let Some(word) = words.next() {
            if !options || word == "-" || !word.starts_with('-') {
                found.operands.push(word);
            } else if word == "--" {
                options = false;
            } else if let Some(long) = word.strip_prefix("--") {
                let (name, value) = match long.split_once('=') {
                    Some((name, value)) => (name, Some(value)),
                    None if long_value.contains(&long) => (long, words.next()),
                    None => (long, None),
                };
                found.flags.push((format!("--{name}"), value));
            } else {
                let cluster = word.get(1..).unwrap_or_default();
                for (at, letter) in cluster.char_indices() {
                    if short_value.contains(letter) {
                        let attached = cluster.get(at + letter.len_utf8()..).unwrap_or_default();
                        let value = if attached.is_empty() {
                            words.next()
                        } else {
                            Some(attached)
                        };
                        found.flags.push((format!("-{letter}"), value));
                        break;
                    }
                    found.flags.push((format!("-{letter}"), None));
                }
            }
        }
        found
    }

    fn has(&self, names: &[&str]) -> bool {
        self.flags
            .iter()
            .any(|(name, _)| names.contains(&name.as_str()))
    }

    fn count(&self, names: &[&str]) -> usize {
        self.flags
            .iter()
            .filter(|(name, _)| names.contains(&name.as_str()))
            .count()
    }

    fn values(&self, names: &[&str]) -> Vec<&'a str> {
        self.flags
            .iter()
            .filter(|(name, _)| names.contains(&name.as_str()))
            .filter_map(|(_, value)| *value)
            .collect()
    }

    /// The operands after the pattern one: a search takes its pattern first unless an option gave it.
    fn paths(&self, pattern_given: bool) -> Vec<&'a str> {
        let skip = usize::from(!pattern_given);
        self.operands.get(skip..).unwrap_or_default().to_vec()
    }
}

/// True when the exclusion `value` leaves `.git` out: `.git`, `.git/`, `.git/*`, `**/.git`, `.git*`.
fn excludes_git(value: &str) -> bool {
    let value = value
        .trim_start_matches("./")
        .trim_start_matches('/')
        .trim_start_matches("**/")
        .trim_start_matches("*/")
        .trim_end_matches("/**")
        .trim_end_matches("/*")
        .trim_end_matches('/');
    matches!(value, ".git" | ".git*" | ".g*" | ".*")
}

/// True when a verb run in `dir` over `paths` reaches the run files: a path at or inside `.git`
/// always does, one above it does unless `spared` says the verb leaves `.git` out. No path means
/// the directory itself.
fn touches(tree: &Tree, dir: &str, paths: &[&str], spared: bool) -> bool {
    let paths = if paths.is_empty() { &["."][..] } else { paths };
    paths.iter().any(|path| match tree.reach(dir, path) {
        Some(Reach::Within) => true,
        Some(Reach::Above) => !spared,
        None => false,
    })
}

/// Recursive `grep` descends into `.git` like any directory; the only way out is `--exclude-dir`.
fn grep_hit(tree: &Tree, dir: &str, name: &str, args: &[String]) -> bool {
    const LONG: [&str; 14] = [
        "regexp",
        "file",
        "max-count",
        "after-context",
        "before-context",
        "context",
        "directories",
        "devices",
        "include",
        "exclude",
        "exclude-from",
        "exclude-dir",
        "label",
        "binary-files",
    ];
    let args = Args::parse(args, "efmABCdD", &LONG);
    let recursive = name == "rgrep"
        || args.has(&["-r", "-R", "--recursive", "--dereference-recursive"])
        || args.values(&["-d", "--directories"]).contains(&"recurse");
    let given = args.has(&["-e", "-f", "--regexp", "--file"]);
    let spared = args
        .values(&["--exclude-dir"])
        .into_iter()
        .any(excludes_git);
    recursive && touches(tree, dir, &args.paths(given), spared)
}

/// `rg` skips hidden directories, `.git` among them, until a root names one or hidden files are
/// switched on (`--hidden`, `-.`, `-uu`) without a glob that leaves `.git` out.
fn rg_hit(tree: &Tree, dir: &str, args: &[String]) -> bool {
    const LONG: [&str; 20] = [
        "regexp",
        "file",
        "glob",
        "iglob",
        "type",
        "type-not",
        "type-add",
        "after-context",
        "before-context",
        "context",
        "max-count",
        "max-depth",
        "max-filesize",
        "threads",
        "replace",
        "sort",
        "sortr",
        "color",
        "encoding",
        "engine",
    ];
    let args = Args::parse(args, "ABCEMTdefgjmrt", &LONG);
    let hidden = args.has(&["--hidden", "-."]) || args.count(&["-u", "--unrestricted"]) >= 2;
    let given = args.has(&["-e", "-f", "--regexp", "--file", "--files"]);
    let left_out = args
        .values(&["-g", "--glob", "--iglob"])
        .into_iter()
        .any(|glob| glob.strip_prefix('!').is_some_and(excludes_git));
    touches(tree, dir, &args.paths(given), left_out || !hidden)
}

/// `git grep --no-index` run inside `.git` searches what is there; from the work tree it skips `.git`.
fn git_hit(tree: &Tree, dir: &str, argv: &[String]) -> bool {
    git_op(argv, dir)
        .is_some_and(|op| op.sub == "grep" && tree.reach(&op.dir, ".") == Some(Reach::Within))
}

/// A recursive copy takes `.git` with it; `rsync` can leave it out with `--exclude`, `cp` cannot.
fn copy_hit(tree: &Tree, dir: &str, name: &str, args: &[String]) -> bool {
    let rsync = name == "rsync";
    let args = if rsync {
        Args::parse(
            args,
            "eBTfM",
            &[
                "exclude",
                "include",
                "exclude-from",
                "include-from",
                "filter",
                "rsh",
                "files-from",
            ],
        )
    } else {
        Args::parse(args, "tS", &["target-directory", "suffix"])
    };
    if !args.has(&["-r", "-R", "-a", "--recursive", "--archive"]) {
        return false;
    }
    // The last operand is the destination unless `cp -t DIR` named it.
    let into = args.has(&["-t", "--target-directory"]);
    let all = args.operands.len();
    let sources = args
        .operands
        .get(..if into { all } else { all.saturating_sub(1) })
        .unwrap_or_default();
    let spared = rsync && args.values(&["--exclude"]).into_iter().any(excludes_git);
    !sources.is_empty() && touches(tree, dir, sources, spared)
}

/// `tar` that creates an archive takes `.git` with the directory unless `--exclude` leaves it out.
fn tar_hit(tree: &Tree, dir: &str, args: &[String]) -> bool {
    let mut words = args.to_vec();
    // The old style bundles the options in the first word: `tar czf out.tgz .`.
    if let Some(first) = words.first_mut()
        && first.chars().all(|c| c.is_ascii_alphabetic())
    {
        first.insert(0, '-');
    }
    let args = Args::parse(
        &words,
        "fCTXIbLN",
        &[
            "file",
            "directory",
            "files-from",
            "exclude-from",
            "exclude",
            "transform",
        ],
    );
    if !args.has(&["-c", "-r", "-u", "--create", "--append", "--update"]) {
        return false;
    }
    let base = args
        .values(&["-C", "--directory"])
        .last()
        .map_or_else(|| dir.to_owned(), |sub| normpath(&join(dir, sub)));
    let spared =
        args.has(&["--exclude-vcs"]) || args.values(&["--exclude"]).into_iter().any(excludes_git);
    touches(tree, &base, &args.operands, spared)
}

/// `find -exec` runs a program over every file under its roots; a `.git` that the expression prunes
/// or negates is left out.
fn find_hit(tree: &Tree, dir: &str, args: &[String]) -> bool {
    let options = args
        .iter()
        .take_while(|arg| matches!(arg.as_str(), "-H" | "-L" | "-P") || arg.starts_with("-O"))
        .count();
    let rest = args.get(options..).unwrap_or_default();
    let roots = rest
        .iter()
        .position(|arg| arg.starts_with('-') || matches!(arg.as_str(), "!" | "(" | ")" | ","))
        .unwrap_or(rest.len());
    let (roots, expression) = rest.split_at(roots);
    let runs = expression
        .iter()
        .any(|arg| matches!(arg.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir"));
    let spared = expression.iter().any(|arg| arg.contains(".git"))
        && expression
            .iter()
            .any(|arg| matches!(arg.as_str(), "-prune" | "!" | "-not"));
    let roots: Vec<&str> = roots.iter().map(String::as_str).collect();
    runs && touches(tree, dir, &roots, spared)
}

/// The programs that read, copy or archive what is under the paths they are given.
const READERS: [&str; 12] = [
    "grep", "egrep", "fgrep", "rgrep", "rg", "git", "cp", "rsync", "tar", "bsdtar", "gtar", "find",
];

/// True when the stripped segment `argv`, run in `dir`, is one of the [`READERS`] aimed at a directory
/// above the run files.
fn reads_ancestor(tree: &Tree, dir: &str, name: &str, argv: &[String]) -> bool {
    let rest = argv.get(1..).unwrap_or_default();
    match name {
        "grep" | "egrep" | "fgrep" | "rgrep" => grep_hit(tree, dir, name, rest),
        "rg" => rg_hit(tree, dir, rest),
        "git" => git_hit(tree, dir, argv),
        "cp" | "rsync" => copy_hit(tree, dir, name, rest),
        "tar" | "bsdtar" | "gtar" => tar_hit(tree, dir, rest),
        _ => find_hit(tree, dir, rest),
    }
}

/// False when the stripped segment `argv` cannot search a directory, so the tree need not be opened.
fn may_search(argv: &[String], dir: &str) -> bool {
    let name = argv
        .first()
        .map_or("", |first| first.rsplit('/').next().unwrap_or(first));
    match name {
        "git" => git_op(argv, dir).is_some_and(|op| op.sub == "grep"),
        "find" => argv
            .iter()
            .any(|arg| matches!(arg.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir")),
        _ => true,
    }
}

/// True when a segment of `command`, or of a shell's `-c` text, searches, copies or archives a
/// directory that holds the run files, which reads them without naming them. The git call that finds
/// the run files runs only when a segment starts with one of the [`READERS`].
fn reaches_ancestor(session: &Session, ctx: &Context<'_>, command: &str) -> Result<bool, Failure> {
    let mut opened: Option<Option<Tree>> = None;
    for text in command_texts(command) {
        let mut dir = ctx.cwd.to_owned();
        for seg in segments(&text).unwrap_or_default() {
            let argv = strip(&seg);
            let Some(first) = argv.first() else {
                continue;
            };
            if first == "cd" {
                dir = cd(&dir, argv);
                continue;
            }
            let name = first.rsplit('/').next().unwrap_or(first);
            if !READERS.contains(&name) || !may_search(argv, &dir) {
                continue;
            }
            if opened.is_none() {
                opened = Some(Tree::open(session, ctx)?);
            }
            let Some(Some(tree)) = &opened else {
                return Ok(false);
            };
            if reads_ancestor(tree, &dir, name, argv) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Rules for a `Bash` command: the run files and user state, then the port.
pub(super) fn bash(
    session: &Session,
    ctx: &Context<'_>,
    command: &str,
) -> Result<Option<Decision>, Failure> {
    if names_console(command) || reaches_console(ctx.cwd, command) {
        return Ok(Some(Decision::deny(FILES)));
    }
    if reaches_ancestor(session, ctx, command)? {
        return Ok(Some(Decision::deny(ANCESTOR)));
    }
    port(session, ctx, command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_file_tree_and_user_state_files_are_named() {
        for text in [
            "/r/.git/hex/console/servers/a.json",
            "cat .git/hex/console",
            "ls '.git/hex/console'",
            "C:\\repo\\.git\\hex\\console\\inbox",
            "cat ~/.local/state/hex/console-prefs.json",
            "cd ~/.local/state/hex; cat idle-probe.json",
            "/R/.GIT/HEX/CONSOLE/x",
        ] {
            assert!(names_console(text), "{text}");
        }
    }

    #[test]
    fn a_verbatim_or_drive_path_resolves_like_a_unix_one() {
        let tree = Tree {
            run: ["c:", "r", ".git", "hex", "console"]
                .map(str::to_owned)
                .to_vec(),
            common: 3,
        };
        for (dir, word) in [
            (r"\\?\C:\r", ".git"),
            (r"\\?\C:\r", "C:/r/.git"),
            ("/elsewhere", r"C:\r\.git\hex"),
        ] {
            assert!(tree.reach(dir, word) == Some(Reach::Within), "{dir} {word}");
        }
        assert!(tree.reach(r"\\?\C:\r", "C:/") == Some(Reach::Above));
    }

    /// A segment that cannot search a directory never opens the tree, which costs a `git` spawn.
    #[test]
    fn only_a_reader_that_can_search_opens_the_tree() {
        let words = |text: &str| -> Vec<String> { text.split(' ').map(str::to_owned).collect() };
        for text in [
            "git status",
            "git -C sub log -n 1",
            "git commit -m grep",
            "find . -name x",
            "find src -type f -print",
        ] {
            assert!(!may_search(&words(text), "/r"), "{text}");
        }
        for text in [
            "git grep x",
            "git -C sub grep x",
            "find . -exec cat {} +",
            "find . -type f -ok cat {} ;",
            "grep -r x .",
            "rg x",
            "cp -r a b",
        ] {
            assert!(may_search(&words(text), "/r"), "{text}");
        }
    }

    #[test]
    fn neighbouring_names_are_not_the_console() {
        for text in [
            "ls .git/hex",
            "crates/hex/src/console/mod.rs",
            "hex/consoles/a",
            "hex/console-ui/a",
            "my-hex/console",
            "git status",
            "not-idle-probe.json.bak",
        ] {
            assert!(!names_console(text), "{text}");
        }
    }

    #[test]
    fn an_exclusion_counts_only_when_it_leaves_dot_git_out() {
        for value in [
            ".git", "./.git", ".git/", ".git/*", "**/.git", ".git*", "/.git",
        ] {
            assert!(excludes_git(value), "{value}");
        }
        for value in [
            "src",
            "git",
            ".github",
            ".gitignore",
            "target",
            ".git-keep/x",
        ] {
            assert!(!excludes_git(value), "{value}");
        }
    }

    #[test]
    fn options_split_into_flags_values_and_operands() {
        let words: Vec<String> = [
            "-rne",
            "x",
            "--exclude-dir",
            ".git",
            "-A2",
            "src",
            "--",
            "-r",
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        let args = Args::parse(&words, "eA", &["exclude-dir"]);
        assert!(args.has(&["-r", "-n"]));
        assert_eq!(args.values(&["-e"]), ["x"]);
        assert_eq!(args.values(&["--exclude-dir"]), [".git"]);
        assert_eq!(args.values(&["-A"]), ["2"]);
        assert_eq!(args.operands, ["src", "-r"]);
    }

    #[test]
    fn only_a_listed_port_on_a_loopback_host_is_addressed() {
        let ports = [4242];
        for text in [
            "curl http://127.0.0.1:4242/healthz",
            "curl http://LOCALHOST:4242/",
            "wget -qO- 127.0.0.1:4242",
            "nc 127.0.0.1 4242",
            "curl http://[::1]:4242/",
            "curl 0.0.0.0:4242",
        ] {
            assert!(addresses(text, &ports), "{text}");
        }
        for text in [
            "curl http://127.0.0.1:4243/",
            "curl http://127.0.0.1:42421/",
            "curl http://127.0.0.1/",
            "curl http://example.com:4242/",
            "echo 4242",
        ] {
            assert!(!addresses(text, &ports), "{text}");
        }
    }
}
