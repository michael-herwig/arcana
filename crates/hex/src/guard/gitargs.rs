//! One `git` command line as the guard reads it: the directory it runs in, its
//! subcommand and arguments, and which of them need a git call at all.

use std::collections::BTreeSet;
use std::path::Path;

/// Subcommands that move the current branch.
pub(super) const MUTATE: [&str; 8] = [
    "commit",
    "merge",
    "rebase",
    "reset",
    "cherry-pick",
    "revert",
    "am",
    "pull",
];
/// Subcommands whose `--abort` restores the branch.
const ABORTABLE: [&str; 5] = ["merge", "rebase", "cherry-pick", "revert", "am"];
/// Global options without a value.
const GIT_FLAGS: [&str; 11] = [
    "-p",
    "-P",
    "--paginate",
    "--no-pager",
    "--no-replace-objects",
    "--literal-pathspecs",
    "--glob-pathspecs",
    "--noglob-pathspecs",
    "--icase-pathspecs",
    "--no-optional-locks",
    "--bare",
];
/// `git push` options that take a value.
pub(super) const PUSH_VALUE: [&str; 5] =
    ["-o", "--push-option", "--repo", "--receive-pack", "--exec"];
/// `git rebase` options that take a value.
pub(super) const REBASE_VALUE: [&str; 7] = [
    "--onto",
    "-s",
    "--strategy",
    "-X",
    "--strategy-option",
    "-x",
    "--exec",
];

/// Python's `posixpath.normpath`.
pub(super) fn normpath(path: &str) -> String {
    // A `\`-separated Windows cwd would stay one part, so `..` would drop it whole; a
    // verbatim `\\?\` path is no longer verbatim once its `\` become `/`.
    let path = &if cfg!(windows) && !path.starts_with(r"\\") {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    let slashes = if path.starts_with("//") && !path.starts_with("///") {
        2
    } else {
        usize::from(path.starts_with('/'))
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part != ".." || (slashes == 0 && parts.is_empty()) || parts.last() == Some(&"..") {
            parts.push(part);
        } else {
            parts.pop();
        }
    }
    let joined = format!("{}{}", "/".repeat(slashes), parts.join("/"));
    if joined.is_empty() {
        ".".to_owned()
    } else {
        joined
    }
}

/// Python's `os.path.join(base, tail)` for two parts.
pub(super) fn join(base: &str, tail: &str) -> String {
    if Path::new(tail).has_root() || base.is_empty() {
        tail.to_owned()
    } else if base.ends_with('/') {
        format!("{base}{tail}")
    } else {
        format!("{base}/{tail}")
    }
}

/// The directory after `cd`. A target that cannot be known (`cd`, `cd -`, `~`,
/// `$(...)`) keeps the last known directory.
pub(super) fn cd(dir: &str, argv: &[String]) -> String {
    match argv {
        [_, target] if !target.starts_with(['-', '~']) && !target.contains('$') => {
            normpath(&join(dir, target))
        }
        _ => dir.to_owned(),
    }
}

/// A `git` segment after its global options.
pub(super) struct Op<'a> {
    /// The directory git runs in, after every `-C`.
    pub(super) dir: String,
    /// The subcommand.
    pub(super) sub: &'a str,
    /// Everything after the subcommand.
    pub(super) args: &'a [String],
}

/// The directory, subcommand and arguments of a `git` segment, `None` when a
/// global option the guard cannot follow (`--git-dir`, `--work-tree`) comes first.
pub(super) fn git_op<'a>(argv: &'a [String], dir: &str) -> Option<Op<'a>> {
    let mut dir = dir.to_owned();
    let mut i = 1;
    while let Some(arg) = argv.get(i) {
        match arg.as_str() {
            "-C" => {
                dir = normpath(&join(&dir, argv.get(i + 1)?));
                i += 2;
            }
            "-c" | "--config-env" | "--namespace" => i += 2,
            a if a.starts_with("--config-env=")
                || a.starts_with("--namespace=")
                || a.starts_with("--exec-path")
                || GIT_FLAGS.contains(&a) =>
            {
                i += 1;
            }
            a if a.starts_with('-') => return None,
            a => {
                return Some(Op {
                    dir,
                    sub: a,
                    args: argv.get(i + 1..).unwrap_or_default(),
                });
            }
        }
    }
    None
}

/// The option letters and long option names of `args`: `-fD` is `f` and `D`,
/// `--force=x` is `--force`.
pub(super) fn flags(args: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for arg in args {
        if arg.starts_with("--") {
            out.insert(arg.split('=').next().unwrap_or_default().to_owned());
        } else if arg.starts_with('-') && arg.chars().count() > 1 {
            out.extend(arg.chars().skip(1).map(String::from));
        }
    }
    out
}

/// True when `set` holds any of `names`.
pub(super) fn has_any(set: &BTreeSet<String>, names: &[&str]) -> bool {
    names.iter().any(|name| set.contains(*name))
}

/// The arguments that are not options, skipping the value of every option in `value_opts`.
pub(super) fn positionals<'a>(args: &'a [String], value_opts: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        if value_opts.contains(&arg.as_str()) {
            i += 2;
            continue;
        }
        if !arg.starts_with('-') {
            out.push(arg.as_str());
        }
        i += 1;
    }
    out
}

/// Does a [`MUTATE`] subcommand move the branch? `--abort` restores it, `commit
/// --dry-run` writes nothing, and `reset` with paths only changes the index.
fn mutates(sub: &str, args: &[String]) -> bool {
    let has = |word: &str| args.iter().any(|a| a == word);
    if ABORTABLE.contains(&sub) && has("--abort") {
        return false;
    }
    if sub == "commit" && has("--dry-run") {
        return false;
    }
    let paths = args
        .iter()
        .position(|a| a == "--")
        .is_some_and(|at| at + 1 < args.len());
    !(sub == "reset" && (paths || has("-p") || has("--patch")))
}

/// Does this git segment need any git call? Plain read-only git needs none.
pub(super) fn relevant(sub: &str, args: &[String]) -> bool {
    match sub {
        s if MUTATE.contains(&s) => mutates(s, args),
        "push" | "update-ref" => true,
        "branch" => has_any(
            &flags(args),
            &["f", "D", "d", "M", "C", "--force", "--delete"],
        ),
        "checkout" => args.iter().any(|a| a.starts_with("-B")),
        "switch" => args
            .iter()
            .any(|a| a.starts_with("-C") || a.starts_with("--force-create")),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn normpath_matches_posixpath() {
        for (path, want) in [
            ("", "."),
            ("/", "/"),
            ("//", "//"),
            ("///a", "/a"),
            ("//a/../..", "//"),
            ("/a/./b//c/", "/a/b/c"),
            ("/a/b/../../..", "/"),
            ("a/../..", ".."),
            ("../a/..", ".."),
            ("a/b/..", "a"),
        ] {
            assert_eq!(normpath(path), want, "{path}");
        }
    }

    #[test]
    fn join_replaces_on_an_absolute_tail() {
        assert_eq!(join("/a", "b"), "/a/b");
        assert_eq!(join("/a/", "b"), "/a/b");
        assert_eq!(join("/a", "/b"), "/b");
        assert_eq!(join("/a", ""), "/a/");
    }

    #[test]
    fn cd_keeps_the_directory_for_a_target_it_cannot_know() {
        let argv = |t: &[&str]| words(&[&["cd"], t].concat());
        assert_eq!(cd("/r", &argv(&["sub/../x"])), "/r/x");
        assert_eq!(cd("/r", &argv(&["/abs"])), "/abs");
        for odd in [&[][..], &["-"], &["~/x"], &["$HOME"], &["a", "b"]] {
            assert_eq!(cd("/r", &argv(odd)), "/r", "{odd:?}");
        }
    }

    #[test]
    fn git_op_skips_global_options_and_follows_dash_c() {
        let argv = words(&[
            "git",
            "-C",
            "a",
            "-c",
            "x=y",
            "--no-pager",
            "-C",
            "../b",
            "commit",
            "-m",
        ]);
        let op = git_op(&argv, "/r").expect("op");
        assert_eq!(
            (op.dir.as_str(), op.sub, op.args),
            ("/r/b", "commit", &argv[9..])
        );
        for unknown in [
            &["git", "--git-dir=x", "status"][..],
            &["git", "-C"],
            &["git", "-c", "x=y"],
            &["git"],
        ] {
            assert!(git_op(&words(unknown), "/r").is_none(), "{unknown:?}");
        }
        let exec = words(&["git", "--exec-path=/x", "status"]);
        assert_eq!(git_op(&exec, "/r").expect("op").sub, "status");
    }

    #[test]
    fn flags_split_short_clusters_and_long_values() {
        let got = flags(&words(&["-fD", "--force=x", "name", "-", "--"]));
        let want: BTreeSet<String> = ["f", "D", "--force", "--"].map(String::from).into();
        assert_eq!(got, want);
    }

    #[test]
    fn positionals_skip_option_values() {
        let args = words(&["--onto", "x", "up", "-q", "br"]);
        assert_eq!(positionals(&args, &REBASE_VALUE), ["up", "br"]);
        assert_eq!(positionals(&args, &[]), ["x", "up", "br"]);
    }

    #[test]
    fn relevance_follows_what_each_subcommand_can_change() {
        for (sub, args, want) in [
            ("commit", &[][..], true),
            ("commit", &["--dry-run"], false),
            ("merge", &["--abort"], false),
            ("reset", &["--", "f"], false),
            ("reset", &["--"], true),
            ("reset", &["-p"], false),
            ("reset", &["--hard"], true),
            ("push", &[], true),
            ("branch", &[], false),
            ("branch", &["-m", "x"], false),
            ("branch", &["-D", "x"], true),
            ("branch", &["--force"], true),
            ("checkout", &["-B", "x"], true),
            ("checkout", &["-b", "x"], false),
            ("switch", &["-Cx"], true),
            ("switch", &["--force-create=x"], true),
            ("status", &[], false),
        ] {
            assert_eq!(relevant(sub, &words(args)), want, "{sub} {args:?}");
        }
    }
}
