//! `hex finalize` through the binary where sessions live: a primary checkout that stays on
//! `main` and linked worktrees that hold the branches, against a bare local `origin`.

#[cfg(test)]
mod support {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use serde_json::Value;

    /// `HEX_INVOCATION` makes a debug binary print itself in a Fix, so [`follow_fix`] can run it.
    pub(crate) const ENV: [(&str, &str); 5] = [
        ("HEX_INVOCATION", env!("CARGO_BIN_EXE_hex")),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_EDITOR", "true"),
        ("GIT_TERMINAL_PROMPT", "0"),
    ];

    pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .envs(ENV)
            .output()
            .expect("git runs");
        assert!(
            out.status.success(),
            "git {args:?} in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// Writes `path` and commits it, answering the new tip.
    pub(crate) fn commit(dir: &Path, path: &str, text: &str, subject: &str) -> String {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().expect("a parent")).expect("create the directory");
        std::fs::write(file, text).expect("write the file");
        git(dir, &["add", "--", path]);
        git(dir, &["commit", "-q", "-m", subject]);
        git(dir, &["rev-parse", "HEAD"])
    }

    pub(crate) fn hex_command(dir: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        command.arg("--root").arg(dir).envs(ENV);
        command
    }

    /// `hex finalize <args> --json` in `dir`.
    pub(crate) fn finalize(dir: &Path, args: &[&str]) -> Value {
        let mut call = vec!["finalize", args[0], "--json"];
        call.extend_from_slice(&args[1..]);
        let out = hex_command(dir).args(&call).output().expect("hex runs");
        serde_json::from_slice(&out.stdout).unwrap_or_else(|error| {
            panic!(
                "{call:?}: {error}: {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
        })
    }

    /// [`finalize`], which must answer `ok`.
    pub(crate) fn done(dir: &Path, args: &[&str]) -> Value {
        let res = finalize(dir, args);
        assert_eq!(res["ok"], true, "{args:?}: {res:#}");
        res
    }

    pub(crate) fn text(value: &Value) -> &str {
        value
            .as_str()
            .unwrap_or_else(|| panic!("not text: {value}"))
    }

    pub(crate) fn halt_id(res: &Value) -> &str {
        res["halt"]["id"].as_str().unwrap_or("none")
    }

    /// A primary checkout on `main` and its bare `origin`, below one temp directory.
    pub(crate) struct Repo {
        pub(crate) dir: tempfile::TempDir,
    }

    impl Repo {
        pub(crate) fn new() -> Self {
            let repo = Self {
                dir: tempfile::tempdir().expect("a temp dir"),
            };
            let primary = repo.primary();
            std::fs::create_dir(&primary).expect("the primary checkout");
            git(&primary, &["init", "-q", "-b", "main"]);
            git(&primary, &["config", "user.name", "Dana"]);
            git(&primary, &["config", "user.email", "dana@example.test"]);
            commit(&primary, "README.md", "base\n", "chore: base");
            commit(
                &primary,
                ".gitignore",
                ".agents/worktrees/\n",
                "chore: ignore",
            );
            let origin = repo.dir.path().join("origin.git");
            git(
                &primary,
                &[
                    "init",
                    "-q",
                    "--bare",
                    "-b",
                    "main",
                    &origin.to_string_lossy(),
                ],
            );
            git(
                &primary,
                &["remote", "add", "origin", &origin.to_string_lossy()],
            );
            git(&primary, &["push", "-q", "origin", "main"]);
            repo
        }

        pub(crate) fn primary(&self) -> PathBuf {
            self.dir.path().join("primary")
        }

        /// A linked worktree at `path` below the temp directory, with `branch` created from `main`.
        pub(crate) fn linked(&self, path: &str, branch: &str) -> PathBuf {
            let at = self.dir.path().join(path);
            git(
                &self.primary(),
                &[
                    "worktree",
                    "add",
                    "-q",
                    "-b",
                    branch,
                    &at.to_string_lossy(),
                    "main",
                ],
            );
            at
        }

        /// A commit another clone pushes to `branch` on the remote.
        pub(crate) fn remote_commit(&self, branch: &str, path: &str, body: &str) -> String {
            let other = self.dir.path().join("other");
            if !other.exists() {
                let origin = self.dir.path().join("origin.git");
                git(
                    self.dir.path(),
                    &["clone", "-q", &origin.to_string_lossy(), "other"],
                );
                git(&other, &["config", "user.name", "Sam"]);
                git(&other, &["config", "user.email", "sam@example.test"]);
            }
            git(&other, &["fetch", "-q", "origin"]);
            git(
                &other,
                &["checkout", "-q", "-B", branch, &format!("origin/{branch}")],
            );
            let sha = commit(&other, path, body, "feat: from another clone");
            git(&other, &["push", "-q", "origin", branch]);
            sha
        }
    }

    /// Arms, rebases, resets and commits the branch of `dir` as one commit; answers the arm result.
    pub(crate) fn recompose(dir: &Path) -> Value {
        let armed = done(dir, &["arm", "--target", "main"]);
        let (onto, base) = (text(&armed["onto"]), text(&armed["merge_base"]));
        done(
            dir,
            &["recompose", "rebase", "--onto", onto, "--merge-base", base],
        );
        done(dir, &["recompose", "reset", "--onto", onto]);
        done(
            dir,
            &["git", "commit", "-q", "--no-verify", "-m", "feat: one"],
        );
        armed
    }

    /// Pushes the branch of `dir` under the lease of `pin`.
    pub(crate) fn publish(dir: &Path, branch: &str, pin: &str) -> String {
        let tip = git(dir, &["rev-parse", "HEAD"]);
        done(
            dir,
            &[
                "git",
                "push",
                &format!("--force-with-lease={branch}:{pin}"),
                "origin",
                &format!("{tip}:refs/heads/{branch}"),
            ],
        );
        tip
    }

    /// Runs the commands a halt prints, then a pre-flight, in one shell that starts in `dir`.
    #[cfg(unix)]
    pub(crate) fn follow_fix(dir: &Path, fix: &str) -> Value {
        let commands = fix.strip_prefix("Fix:").expect("a Fix text");
        let script = format!(
            "set -e\n{{ {commands}\n}} >&2\n'{}' finalize preflight --json",
            env!("CARGO_BIN_EXE_hex")
        );
        let out = Command::new("sh")
            .args(["-c", &script])
            .current_dir(dir)
            .envs(ENV)
            .output()
            .expect("sh runs");
        serde_json::from_slice(&out.stdout).unwrap_or_else(|error| {
            panic!("{error}: {}", String::from_utf8_lossy(&out.stderr));
        })
    }
}

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[cfg(unix)]
use support::follow_fix;
use support::{
    ENV, Repo, commit, done, finalize, git, halt_id, hex_command, publish, recompose, text,
};

#[test]
fn the_whole_local_flow_runs_in_the_linked_worktree_that_has_the_branch() {
    for home in ["sessions/one", "primary/.agents/worktrees/one"] {
        let repo = Repo::new();
        let wt = repo.linked(home, "feat/x");
        commit(&wt, "a.txt", "1\n", "wip: a");
        git(&wt, &["push", "-q", "origin", "feat/x"]);
        commit(&wt, "a.txt", "1\n2\n", "fixup! wip: a");
        repo.remote_commit("main", "m.txt", "m\n");

        assert_eq!(done(&wt, &["route"])["start"], "PREFLIGHT");
        let pre = done(&wt, &["preflight"]);
        assert_eq!(pre["branch"], "feat/x");

        let before = git(&wt, &["rev-parse", "HEAD"]);
        let armed = recompose(&wt);
        assert_eq!(armed["onto"], pre["target_sha"]);
        assert!(
            wt.join("m.txt").exists(),
            "the moved target was rebased onto"
        );
        let tree = git(&wt, &["rev-parse", "HEAD^{tree}"]);
        let series = done(
            &wt,
            &["verify-series", "--target", "origin/main", "--tree", &tree],
        );
        assert_eq!(series["branch"], "feat/x");

        let tip = publish(&wt, "feat/x", text(&pre["pin"]));
        let route = done(&wt, &["route", "--gate-passed", &tip]);
        assert_eq!(route["start"], "RESUME_PUBLISHED");
        assert_eq!(done(&wt, &["inert"])["changed"], true);

        // The audit log lies in the common git directory and holds the real rebase first.
        let primary = repo.primary();
        let log = std::fs::read_to_string(primary.join(".git/hex/finalize.log")).expect("the log");
        let entries: Vec<Value> = log
            .lines()
            .map(|line| serde_json::from_str(line).expect("a JSON line"))
            .collect();
        let ran: Vec<&str> = entries.iter().map(|e| text(&e["argv"][0])).collect();
        assert_eq!(ran, ["rebase", "reset", "commit", "push"]);
        assert!(entries.iter().all(|e| e["exit"] == 0), "{log}");
        assert_eq!(entries[0]["head_before"], before.as_str());
        assert_ne!(entries[0]["head_after"], before.as_str());

        assert_eq!(git(&primary, &["branch", "--show-current"]), "main");
        assert_eq!(git(&primary, &["status", "--porcelain"]), "");
    }
}

#[cfg(unix)]
#[test]
fn a_pipeline_worktree_is_refused_and_its_fix_reaches_the_feature_branch() {
    for (feature, recorded) in [("hex/plan-x", false), ("feat/x", true)] {
        let repo = Repo::new();
        let session = repo.linked("sessions/one", feature);
        let line = if recorded {
            format!("- Feature-branch: {feature}\n")
        } else {
            String::new()
        };
        let plan = format!("# Plan\n\n## Status\n\n- State: executing\n{line}");
        commit(&session, ".agents/plans/plan_x.md", &plan, "docs: plan");
        let pipe = repo.dir.path().join("primary/.agents/worktrees/plan-x--p1");
        git(
            &session,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "hex/plan-x--p1",
                &pipe.to_string_lossy(),
                feature,
            ],
        );
        commit(&pipe, "a.txt", "1\n", "feat: a step");

        let halted = finalize(&pipe, &["preflight"]);
        assert_eq!(halt_id(&halted), "not-primary", "{halted:#}");
        let after = follow_fix(&pipe, text(&halted["halt"]["fix"]));
        assert_eq!(
            (&after["ok"], &after["branch"]),
            (&true.into(), &feature.into())
        );

        // The plan copy that names the feature branch may exist only where the pipeline was opened.
        if recorded {
            let plan = "# Plan\n\n## Status\n\n- State: executing\n";
            commit(
                &pipe,
                ".agents/plans/plan_x.md",
                plan,
                "docs: an older copy",
            );
            let halted = finalize(&pipe, &["preflight"]);
            assert_eq!(halt_id(&halted), "not-primary", "{halted:#}");
            assert!(text(&halted["halt"]["fix"]).contains("sessions/one"));
            commit(&session, ".agents/plans/plan_x.md", plan, "docs: no name");
            let halted = finalize(&pipe, &["preflight"]);
            assert_eq!(halt_id(&halted), "not-primary", "{halted:#}");
            assert!(text(&halted["halt"]["fix"]).contains("git worktree list"));
            git(&session, &["reset", "-q", "--hard", "HEAD~1"]);
        }

        // With the feature branch checked out nowhere, the pipeline worktree itself takes it.
        git(&session, &["switch", "-q", "--detach"]);
        let halted = finalize(&pipe, &["preflight"]);
        let after = follow_fix(&pipe, text(&halted["halt"]["fix"]));
        assert_eq!(
            (&after["ok"], &after["branch"]),
            (&true.into(), &feature.into())
        );
    }
}

#[test]
fn a_feature_branch_with_a_double_dash_in_its_name_is_not_a_pipeline() {
    for branch in ["feat/a--b", "hex/own--work"] {
        let repo = Repo::new();
        let wt = repo.linked("sessions/one", branch);
        commit(&wt, "a.txt", "1\n", "feat: a");
        assert_eq!(done(&wt, &["preflight"])["branch"], branch);
    }
}

#[cfg(unix)]
#[test]
fn a_lesson_archive_beside_the_memory_file_is_cleared_by_plan_commit() {
    const MEMORY: &str = ".agents/memory/hex.md";
    const LESSONS: &str = ".agents/memory/hex-archive.md";
    let write = |dir: &Path, path: &str, body: &str| {
        std::fs::create_dir_all(dir.join(".agents/memory")).expect("create the directory");
        std::fs::write(dir.join(path), body).expect("write");
    };
    let repo = Repo::new();
    let wt = repo.linked("sessions/one", "feat/x");
    commit(&wt, MEMORY, "# hex\n", "chore: memory");

    // The first lesson leaves the file untracked, the next one modifies it.
    for body in ["- one\n", "- one\n- two\n"] {
        write(&wt, LESSONS, body);
        let halted = finalize(&wt, &["preflight"]);
        assert_eq!(halt_id(&halted), "dirty-hex", "{halted:#}");
        let after = follow_fix(&wt, text(&halted["halt"]["fix"]));
        assert_eq!(after["ok"], true, "{after:#}");
        assert_eq!(git(&wt, &["show", &format!("HEAD:{LESSONS}")]), body.trim());
    }

    // `plan commit` leaves a new archive alone where git does not hold the memory file.
    let wt = repo.linked("sessions/two", "feat/y");
    commit(&wt, "a.txt", "1\n", "feat: a");
    let exclude = repo.primary().join(".git/info/exclude");
    std::fs::write(exclude, "hex.md\n").expect("write");
    write(&wt, MEMORY, "# hex\n");
    write(&wt, LESSONS, "- one\n");
    assert_eq!(halt_id(&finalize(&wt, &["preflight"])), "dirty");
}

#[test]
fn recompose_skips_the_rebase_of_a_branch_that_already_holds_the_target() {
    let repo = Repo::new();
    let wt = repo.linked("sessions/one", "feat/x");
    commit(&wt, "a.txt", "ours\n", "feat: a");
    repo.remote_commit("main", "a.txt", "theirs\n");
    git(&wt, &["fetch", "-q", "origin"]);
    // A conflict solved in a merge commit: a linear replay meets it again.
    git(
        &wt,
        &["merge", "-q", "-s", "ours", "--no-edit", "origin/main"],
    );
    std::fs::write(wt.join("a.txt"), "both\n").expect("solve the conflict");
    git(&wt, &["commit", "-q", "-a", "--amend", "--no-edit"]);
    let tip = git(&wt, &["rev-parse", "HEAD"]);

    let armed = done(&wt, &["arm", "--target", "main"]);
    let onto = text(&armed["onto"]);
    assert_eq!(armed["merge_base"], armed["onto"]);
    let argv = ["recompose", "rebase", "--onto", onto, "--merge-base", onto];
    let skipped = done(&wt, &argv);
    assert_eq!(skipped["head_after"], tip.as_str());
    assert_eq!(git(&wt, &["rev-parse", "HEAD"]), tip);
    assert!(
        text(&skipped["skipped"]).contains("has not moved"),
        "{skipped:#}"
    );
    let out = hex_command(&wt)
        .arg("finalize")
        .args(argv)
        .output()
        .expect("hex runs");
    let line = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(line.contains("recompose rebase skipped: "), "{line}");

    done(&wt, &["recompose", "reset", "--onto", onto]);
    done(
        &wt,
        &["git", "commit", "-q", "--no-verify", "-m", "feat: a"],
    );
    let tree = git(&wt, &["rev-parse", &format!("{tip}^{{tree}}")]);
    done(&wt, &["verify-series", "--target", onto, "--tree", &tree]);
}

#[test]
fn a_recomposed_series_that_waits_for_its_push_passes_pre_flight_again() {
    let repo = Repo::new();
    let wt = repo.linked("sessions/one", "feat/x");
    commit(&wt, "a.txt", "1\n", "wip: a");
    git(&wt, &["push", "-q", "origin", "feat/x"]);
    commit(&wt, "a.txt", "1\n2\n", "wip: more");
    repo.remote_commit("main", "m.txt", "m\n");
    let pin = done(&wt, &["preflight"])["pin"].clone();
    recompose(&wt);

    let again = done(&wt, &["preflight"]);
    assert_eq!((&again["armed"], &again["pin"]), (&true.into(), &pin));

    // The target moves once more while the gate is open.
    repo.remote_commit("main", "m2.txt", "m\n");
    done(&wt, &["preflight"]);
}

/// A rewrite that a merge driver has robbed of `log: ours`, after `setting` put that driver in place.
#[cfg(test)]
fn robbed_rewrite(repo: &Repo, setting: &dyn Fn(&Path)) -> (PathBuf, String) {
    let primary = repo.primary();
    git(&primary, &["config", "merge.ours.driver", "true"]);
    commit(&primary, "log", "base\n", "chore: log");
    git(&primary, &["push", "-q", "origin", "main"]);
    setting(&primary);
    let wt = repo.linked("sessions/one", "feat/x");
    commit(&wt, "a.txt", "1\n", "wip: a");
    let original = commit(&wt, "log", "ours\n", "wip: log");
    git(&wt, &["push", "-q", "origin", "feat/x"]);
    repo.remote_commit("main", "log", "theirs\n");
    done(&wt, &["preflight"]);
    recompose(&wt);
    assert_eq!(git(&wt, &["show", "HEAD:log"]), "theirs");
    (wt, original)
}

#[cfg(unix)]
#[test]
fn an_armed_rewrite_that_differs_halts_and_its_fix_restores_the_series() {
    let repo = Repo::new();
    let (wt, original) = robbed_rewrite(&repo, &|primary| {
        let attributes = ".gitattributes";
        commit(primary, attributes, "log merge=ours\n", "chore: attributes");
        git(primary, &["push", "-q", "origin", "main"]);
    });
    for _ in 0..2 {
        let halted = finalize(&wt, &["preflight"]);
        assert_eq!(halt_id(&halted), "pin-not-ancestor", "{halted:#}");
        let after = follow_fix(&wt, text(&halted["halt"]["fix"]));
        assert_eq!(
            (&after["ok"], &after["armed"]),
            (&true.into(), &false.into())
        );
        assert_eq!(git(&wt, &["rev-parse", "HEAD"]), original);
        recompose(&wt);
    }
}

#[test]
fn no_merge_driver_setting_hides_lost_work() {
    let settings: [&dyn Fn(&Path); 3] = [
        &|at| std::fs::write(at.join(".git/info/attributes"), "log merge=ours\n").expect("write"),
        &|at| {
            std::fs::write(at.join(".git/mine"), "log merge=ours\n").expect("write");
            let file = at.join(".git/mine");
            git(
                at,
                &["config", "core.attributesFile", &file.to_string_lossy()],
            );
        },
        &|at| drop(git(at, &["config", "merge.default", "ours"])),
    ];
    for (n, setting) in settings.iter().enumerate() {
        let repo = Repo::new();
        let (wt, _) = robbed_rewrite(&repo, setting);
        let halted = finalize(&wt, &["preflight"]);
        assert_eq!(
            halt_id(&halted),
            "pin-not-ancestor",
            "setting {n}: {halted:#}"
        );
    }
}

#[test]
fn an_armed_ref_excuses_neither_lost_work_nor_a_commit_pushed_since() {
    let repo = Repo::new();
    let wt = repo.linked("sessions/one", "feat/x");
    commit(&wt, "a.txt", "1\n", "wip: a");
    git(&wt, &["push", "-q", "origin", "feat/x"]);
    recompose(&wt);
    let rewrite = git(&wt, &["rev-parse", "HEAD"]);

    // The rewrite dropped what the remote carries.
    git(&wt, &["reset", "-q", "--hard", "main"]);
    commit(&wt, "b.txt", "1\n", "feat: something else");
    assert_eq!(halt_id(&finalize(&wt, &["preflight"])), "pin-not-ancestor");

    // The rewrite is whole, but another clone pushed after the arming.
    git(&wt, &["reset", "-q", "--hard", &rewrite]);
    done(&wt, &["preflight"]);
    repo.remote_commit("feat/x", "sam.txt", "s\n");
    assert_eq!(halt_id(&finalize(&wt, &["preflight"])), "pin-not-ancestor");
}

/// `feat/x` on the remote with two commits whose patches a rebase merge put on `main`, and a
/// linked worktree with a new `feat/x` from that `main`. Answers the worktree.
#[cfg(test)]
fn reused_name(repo: &Repo) -> PathBuf {
    let old = repo.linked("sessions/old", "feat/x");
    let a = commit(&old, "a.txt", "1\n", "feat: a");
    let b = commit(&old, "b.txt", "1\n", "feat: b");
    git(&old, &["push", "-q", "origin", "feat/x"]);
    let primary = repo.primary();
    git(&primary, &["worktree", "remove", &old.to_string_lossy()]);
    git(&primary, &["branch", "-q", "-D", "feat/x"]);
    commit(&primary, "m.txt", "m\n", "chore: main moved");
    git(&primary, &["cherry-pick", &a, &b]);
    git(&primary, &["push", "-q", "origin", "main"]);
    let wt = repo.linked("sessions/new", "feat/x");
    commit(&wt, "c.txt", "1\n", "feat: c");
    wt
}

#[test]
fn a_branch_name_reused_after_a_rebase_merge_passes_pre_flight() {
    let repo = Repo::new();
    let wt = reused_name(&repo);
    // Later work on the same lines does not undo that the old commits landed.
    repo.remote_commit("main", "a.txt", "1, later\n");
    let pre = done(&wt, &["preflight"]);
    assert_eq!(pre["remote_branch"], "present");
    recompose(&wt);
    publish(&wt, "feat/x", text(&pre["pin"]));
}

#[test]
fn a_reused_branch_name_still_halts_on_a_commit_only_the_remote_has() {
    let repo = Repo::new();
    let wt = reused_name(&repo);
    done(&wt, &["preflight"]);
    repo.remote_commit("feat/x", "late.txt", "late\n");
    assert_eq!(halt_id(&finalize(&wt, &["preflight"])), "pin-not-ancestor");
}

/// Both commits have one patch id, because a patch id ignores whitespace.
#[test]
fn a_reused_branch_name_still_halts_when_only_the_indentation_differs() {
    let repo = Repo::new();
    let wt = reused_name(&repo);
    repo.remote_commit("main", "a.txt", "1\n  indented()\n");
    repo.remote_commit("feat/x", "a.txt", "1\n    indented()\n");
    git(&wt, &["fetch", "-q", "origin"]);
    let range = "origin/main...origin/feat/x";
    let only_remote = ["rev-list", "--cherry-pick", "--right-only", range];
    assert_eq!(git(&wt, &only_remote), "", "the patch ids agree");
    assert_eq!(halt_id(&finalize(&wt, &["preflight"])), "pin-not-ancestor");
}

/// `git cherry` skips merge commits, so work that lives only in one would be lost unseen.
#[test]
fn a_reused_branch_name_still_halts_on_work_inside_a_remote_merge_commit() {
    let repo = Repo::new();
    let wt = reused_name(&repo);
    let side = repo.dir.path().join("sessions/side");
    let side_text = side.to_string_lossy().into_owned();
    git(&wt, &["fetch", "-q", "origin"]);
    git(
        &wt,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            &side_text,
            "origin/feat/x~1",
        ],
    );
    let z = commit(&side, "z.txt", "1\n", "feat: z");
    git(&side, &["checkout", "-q", "origin/feat/x"]);
    git(&side, &["merge", "-q", "--no-ff", "--no-commit", &z]);
    std::fs::write(side.join("a.txt"), "only in the merge\n").expect("write");
    git(&side, &["commit", "-q", "-a", "-m", "merge z"]);
    git(&side, &["push", "-q", "origin", "HEAD:refs/heads/feat/x"]);
    // Every plain commit of the remote branch is on the target; the merge commit is not.
    git(&repo.primary(), &["cherry-pick", &z]);
    git(&repo.primary(), &["push", "-q", "origin", "main"]);
    assert_eq!(halt_id(&finalize(&wt, &["preflight"])), "pin-not-ancestor");
}

#[test]
fn route_resumes_a_published_series_whose_backup_ref_is_released() {
    let repo = Repo::new();
    let wt = repo.linked("sessions/one", "feat/x");
    let start = |args: &[&str]| done(&wt, args)["start"].clone();
    commit(&wt, "a.txt", "1\n", "wip: a");
    git(&wt, &["push", "-q", "origin", "feat/x"]);
    assert_eq!(
        start(&["route"]),
        "PREFLIGHT",
        "a draft push is no finalize"
    );

    repo.remote_commit("main", "m.txt", "m\n");
    let pre = done(&wt, &["preflight"]);
    recompose(&wt);
    let tip = publish(&wt, "feat/x", text(&pre["pin"]));
    let released = text(&done(&wt, &["inert"])["to"]).to_owned();
    let route = done(&wt, &["route"]);
    assert_eq!(
        (&route["start"], &route["armed"], &route["gate_required"]),
        (&"RESUME_PUBLISHED".into(), &false.into(), &true.into())
    );

    // The gate this session passed for the pushed sha is proof without any backup ref.
    git(&wt, &["branch", "-m", &released, "kept-elsewhere"]);
    assert_eq!(start(&["route"]), "PREFLIGHT");
    assert_eq!(start(&["route", "--gate-passed", &tip]), "RESUME_PUBLISHED");
    git(&wt, &["branch", "-m", "kept-elsewhere", &released]);

    // New work is rebuilt, pushed or not.
    let more = commit(&wt, "b.txt", "1\n", "feat: more");
    assert_eq!(start(&["route", "--gate-passed", &tip]), "PREFLIGHT");
    git(&wt, &["push", "-q", "origin", "feat/x"]);
    assert_eq!(start(&["route"]), "PREFLIGHT");
    assert_eq!(git(&wt, &["rev-parse", "HEAD"]), more);

    // So is a later commit that changes nothing, or a reworded one.
    for change in [["--allow-empty", "ci: again"], ["--amend", "feat: two"]] {
        git(&wt, &["reset", "-q", "--hard", &tip]);
        let mut later = Command::new("git");
        later.args(["commit", "-q", change[0], "-m", change[1]]);
        later.current_dir(&wt).envs(ENV);
        // One second is git's resolution, so the clock of this commit runs ahead.
        later.env("GIT_COMMITTER_DATE", "2099-01-01T00:00:00Z");
        assert!(later.status().is_ok_and(|status| status.success()));
        git(&wt, &["push", "-q", "--force", "origin", "feat/x"]);
        assert_eq!(start(&["route"]), "PREFLIGHT", "{change:?}");
    }

    // A branch put back on its backup was never recomposed, also after a rebase by hand.
    for by_hand in [false, true] {
        git(&wt, &["reset", "-q", "--hard", &released]);
        if by_hand {
            git(&wt, &["rebase", "-q", "origin/main"]);
        }
        git(&wt, &["push", "-q", "--force", "origin", "feat/x"]);
        assert_eq!(start(&["route"]), "PREFLIGHT");
    }
}
