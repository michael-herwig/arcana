"""finalize: the mechanical half of /hex-finalize (adr_0025 decisions 7, 10, 16).

Source of truth: hex/hex-core/references/finalize.md (§ Force-push mechanics,
§ Backup-ref lifecycle, § Re-entry, § Degrade ladder) and
hex/hex-finalize/SKILL.md (§ Pre-flight, § Recompose). Halt texts are the
spine's own; the federation-satellite text comes from hex-core
references/memory.md § Federation satellites (finalize's own Fix variant).

Judgement stays in prose: the commit partition, message wording, the gate.
This module only resolves, refuses, routes and checks.

Shared result shape: {"ok", "command": "finalize <verb>", ...}. A halt or a
refusal carries "halt": {"id", "error": "<Error: ... text>", "fix": "<Fix: ... text>"}
and exits 1. Nothing here pushes, merges or writes a forge; `finalize git push`
passes a validated push through to git, which the caller invokes only after
the gate.

Names
    armed ref  refs/heads/backup/<branch>-pre-finalize      (branch `/` kept)
    inert ref  refs/heads/backup/<branch>-<short sha of the armed ref's target>
               (`git rev-parse --short`, git's default length)

Verbs
    preflight [--target T] [--remote origin]
        Resolutions, then the six halts in order; the first failing halt is reported.
        (a) forge.detect + forge.probe -> "rung": "full" or "local-only" (absent or
            unauthenticated CLI; never a halt).
        (b) branch = current branch (detached HEAD -> halt "detached"); target by
            precedence: --target, the open PR's base field (forge.pr_for), the trunk
            (refs/remotes/<remote>/HEAD, else main, else master). "target_source" names
            which. --target contradicting the PR base -> halt "target-contradicts-pr"
            (finalize.md § The act set: names both values and sources, two exits).
        (c) git fetch <remote> +refs/heads/<branch>:refs/remotes/<remote>/<branch>
            +refs/heads/<target>:refs/remotes/<remote>/<target>; pin = the fetched
            branch SHA, "target_sha" = the fetched target SHA. A branch the remote does
            not have yet: fetch the target alone, pin null, "remote_branch": "absent",
            no ancestry test. Fetch failure is recorded and reported at halt 6(i).
        Halts (ids): 1 "on-target" (branch == target); 2 "not-primary" (toplevel !=
        first `git worktree list` entry); 3 "dirty-armed" (armed ref + any unclean
        path) taking precedence over "dirty-fold" (no armed ref; the dirty set is
        exactly one file under the specs home plus one plan under the plans home that
        carries a `Folded:` line; both paths listed) over "dirty-hex" (no armed ref; every
        unclean path is a tracked, modified plan file under the plans home or the resolved hex.md,
        the status writes /hex-execute and /hex-review leave uncommitted; the Fix is the exact
        `python3 hex.py plan commit <plan>` command, one per dirty plan, bare for hex.md alone) over
        "dirty" (any other unclean tree; generic text, the prose gives none: an open point); untracked files
        under <retro home>/inbox/ never count; 4 "no-commits" (no commit in
        <target_sha or target>..<branch>); 5 "satellite" (resolved hex.md carries a
        `Federation lead:` bullet); 6 "fetch-failed" (6 i) or "pin-not-ancestor"
        (6 ii: git merge-base --is-ancestor <pin> <branch> fails).
        A rebase in progress (HEAD detached, .git/rebase-merge or rebase-apply present)
        resolves the branch from its head-name, in every verb that needs a branch, and
        counts as an unclean tree: with the armed ref it is halt "dirty-armed" (whose Fix
        has `git rebase --abort`). A failing `git status` is halt "status-failed". When the
        fetch failed, halt 4 is skipped (never counted against the stale local target ref)
        and halt 6 (i) reports.
        Result adds: branch, target, target_source, remote, rung, forge, probe, pin,
        target_sha, local_sha, remote_branch ("present"|"absent"), armed, checks:
        [{"id", "passed"}...] in halt order up to the first failure. Writes nothing
        except the fetch's remote-tracking refs.
    arm [--branch B] [--target T] [--remote origin]
        git update-ref <armed ref> <branch tip> "" (the empty old value refuses an
        existing ref atomically). Existing armed ref -> halt "armed-exists" with the
        § Backup-ref lifecycle Error/Fix (inspect with range-diff, reset --hard onto
        it then rename, or reconcile by hand; never re-arm). Result: ref, sha, and the recompose base:
        "onto" = the fetched target `refs/remotes/<remote>/<T>` (T default: the remote trunk; the
        pre-flight fetched it), "merge_base" = `git merge-base <onto> <branch>`. Both come from the
        fetched ref, never from a local branch name, and are null (with "base_note") when that ref is
        absent: re-run pre-flight. `recompose rebase` takes exactly these two values.
    inert [--branch B]
        Rename armed -> inert. No armed ref -> ok, changed false. Inert name exists at
        the same SHA -> delete the armed ref, ok (silent success). Inert name exists at
        another SHA -> halt "inert-collision" (Error/Fix: inspect both refs, move the
        stray aside by hand, then run the printed `git branch -m` yourself). Result:
        from, to, sha, changed, "command_line": the one `git branch -m` release command.
    route [--remote origin] [--full-suite WORKFLOW[:JOB]] [--gate-passed SHA]
        The re-entry chain of finalize.md § Re-entry, from git and the forge only:
          armed  = armed ref exists for the current branch
          local  = rev-parse <branch>; remote = git ls-remote <remote> refs/heads/<branch>
                   (never the tracking ref; absent -> null)
          published_rewrite = armed and remote is not null and local == remote
          start = "RESUME_PUBLISHED" if published_rewrite else "PREFLIGHT"
        Only under RESUME_PUBLISHED: step = DISPATCH (no own run for remote SHA),
        WATCH (own run not green), FLIP (green and PR draft), POST (green and PR
        ready). "green" = own run completed+success AND, with a full-suite row in
        effect (--full-suite, else the Pointers `Full suite:` row), the full-suite
        read green on that SHA. "gate_required": true unless start is RESUME_PUBLISHED and
        --gate-passed equals the remote SHA (the session-local flag, keyed on the pushed SHA;
        it never waives the gate under PREFLIGHT).
        Every own run for the SHA counts: "green" needs all of them completed+success; any
        other state is WATCH. One-run-per-documented-workflow completeness is NOT checked
        here (the documented set is judgement input, forge.md). A failed read of own runs
        (forge.own_dispatch_runs -> None) is step "UNKNOWN" with a "reason", never DISPATCH;
        a full-suite read that is "unknown" or "absent" holds the flip (WATCH). A MERGED or
        CLOSED PR is dropped like in preflight. Local-only rung:
        pr and run are always absent. "acts": the reduced act set under
        RESUME_PUBLISHED (no rewrite, no force-push). Result: armed, local, remote,
        pr, run, full_suite, published_rewrite, start, step, gate_required.
    recompose rebase --onto SHA --merge-base SHA | recompose reset --onto SHA
        Mechanical recompose steps 1 and 2 (rebase, reset --soft) on the current branch; both refuse (halt
        "not-armed") unless the armed ref exists. rebase: git rebase --onto <onto>
        <merge-base> <branch>; a conflict leaves the rebase in progress and reports
        halt "conflict" with the conflicting paths. reset: git reset --soft <onto>.
        Steps 3 and 4 are judgement; verify-series checks their result.
    verify-series [--target SHA] [--tree TREE]
        Mechanical checks of the recomposed series in <target>..<branch> against the
        armed ref. --target default: refs/remotes/origin/<trunk> (the fetched target);
        neither given nor resolvable -> exit 2. Checks (ids, each passed true|false|null):
          "armed"        the armed ref exists (else nothing else runs)
          "tree"         with --tree: tip tree id == TREE (the last green gate's tree)
          "diff"         the stable patch-id of `git diff <target> <branch>` equals that of
                         `git diff <merge-base(target, armed)> <armed>`; when the base moved
                         a mismatch is a warning, not a failure (stray-commit floor)
          "authors"      every original author (`%an <%ae>` over <merge-base>..<armed>) is among
                         the authors and `Co-authored-by:` trailers over <target>..<branch>;
                         the only identity that may be added is the recomposer's (`git config
                         user.name` and `user.email`, as `name <email>`)
          "no-fixups"    no subject starts with fixup!, squash!, amend!, WIP or wip
          "trailers"     no Signed-off-by / Co-authored-by trailer is copied verbatim from an
                         original commit message other than the identities derived above
                         (warning only)
        ok false (exit 1) when any non-warning check fails.
    forge [--reads]
        forge.detect + forge.probe, plus the command map for the detected forge
        ("commands": {act: argv}). --reads also runs the read-only discovery queries:
        pr_for, required_checks (GitLab: a boolean, not a list), merge strategy,
        protection. Never a write.
    git [--json] -- ARGS...   (a leading `--` in the captured argv is dropped)
        Logged pass-through for every mutation of a branch under finalize. Allowed
        subcommands: add, commit, rebase, reset, push (anything else, `merge` included,
        -> exit 2 "refused"). Validation before git runs:
          - refnames and revisions (non-option arguments of rebase, reset, push) must
            not start with `-`; `--end-of-options` is inserted before them (git >= 2.24);
            for add, `--` before pathspecs.
          - push only the branch finalize runs on: <branch> must equal the current branch (or
            the branch a rebase in progress is rewriting) and the refspec sha must equal that
            branch's local tip. Never the target, the PR base or any other branch.
          - push: exactly `push --force-with-lease=<branch>:<pin> <remote> <sha>:refs/heads/<branch>`
            pin is 40 or 64 lowercase hex, or empty (`<branch>:`, the git form for
            "must not exist yet", allowed only for a branch the remote does not carry:
            an open point); one refspec; both <branch> equal and pass
            `git check-ref-format --branch`; <branch> is not the trunk; rejects --force,
            -f, unpinned --force-with-lease, --all, --mirror, --tags, --force-if-includes,
            --delete, a second refspec.
        Log: one JSON line per call (ts, argv, exit, head before and after) appended to
        <git common dir>/hex/finalize.log. Audit only: no route reads it (git stays
        the only state; recorded as an open point). Exit: git's 0 -> 0, git
        non-zero -> 1 with "git_exit", refused -> 2. With --json, git's stdout and
        stderr are captured into the object.

Decisions where the prose is silent or the contract was open (as implemented)
    - check ids in preflight: off-target, primary-checkout, clean-tree, has-commits,
      not-satellite, fetch, pin-ancestor (passed true = the halt did not fire). The
      fetch runs after halts 1-3 (so an early halt touches no remote) and uses --no-tags.
      A PR whose state is MERGED or CLOSED is not an "open PR": it never sets or
      contradicts the target.
    - extra halt ids (text is ours, not finalize.md's): not-git, detached, no-target,
      not-armed (recompose, verify-series), conflict / git-failed (recompose),
      arm-failed, inert-failed, target-contradicts-pr (text ours, exits per prose).
    - route: "rung" and "acts" are added; with a green own run and an absent PR the step
      is FLIP (the caller creates the PR first; "pr" is null). Under local-only the
      chain still yields DISPATCH (run is always absent), with "rung": "local-only".
    - git: `reset` gets no --end-of-options (git 2.43 rejects it there; revisions
      never start with `-`). Accepted options are whitelists per subcommand (add:
      -A/-u/-N/-v/-n; reset: mode + -q; rebase: --onto, --abort/--continue/--skip, -q,
      --no-verify; commit: anything). push's remote must be a configured remote name, and
      the trunk set blocked is {resolved trunk, main, master}; the branch must be the
      checked-out one and the sha its tip (finalize.md § Force-push mechanics). GIT_EDITOR=true and no
      stdin, so nothing prompts.
    - verify-series: the recomposed series is target..HEAD; "authors" is a superset test
      (owner decision: the human recomposing may be a new identity), not set equality: a
      missing original fails, and so does any added identity other than the recomposer.
    - every printed shell command substitutes placeholders as shlex.quote'd arguments.
    - selftest() runs in a temp repo with git config isolated, in well under a second.
"""

import json
import os
import re
import shlex
import subprocess
import tempfile
from datetime import datetime, timezone
from pathlib import Path

from hexlib import forge, state

LEASE_PIN = r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$"
GIT_ALLOWED = ("add", "commit", "rebase", "reset", "push")
HEX_RE = re.compile(r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$")
LEASE_RE = re.compile(r"^--force-with-lease=([^:]+):([0-9a-f]{40}|[0-9a-f]{64}|)$")
REFSPEC_RE = re.compile(r"^([0-9a-f]{40}|[0-9a-f]{64}):refs/heads/(.+)$")
FOLDED_RE = re.compile(r"^\W*Folded:", re.M)
FIXUP_RE = re.compile(r"^(?:fixup!|squash!|amend!)|^(?:WIP|wip)\b")
TRAILER_RE = re.compile(r"^(Signed-off-by|Co-authored-by):\s*(.+?)\s*$", re.I | re.M)
FULL_SUITE_WORKFLOW_SEP = ":"

q = shlex.quote


class Refused(Exception):
    pass


# --- small helpers -------------------------------------------------------------------

def armed_ref(branch):
    return "refs/heads/backup/%s-pre-finalize" % branch


def _short(ref):
    return ref[len("refs/heads/"):] if ref.startswith("refs/heads/") else ref


def _g(root, *args):
    return state.git(root, *args)


def _rev(root, rev):
    """Full sha of a revision, or None."""
    r = _g(root, "rev-parse", "--verify", "--quiet", rev + "^{commit}")
    return r.stdout.strip() if r.returncode == 0 and r.stdout.strip() else None


def _echo(text):
    """finalize.md / protocol.md § Untrusted-text echoes: quoted, bounded, one line."""
    t = re.sub(r"[\x00-\x1f\x7f]+", " ", str(text)).replace('"', "'").strip()
    if len(t) > 120:
        t = t[:120] + "…"
    return '"%s"' % t


def _block(prefix, lines):
    pad = " " * len(prefix)
    return "\n".join((prefix if i == 0 else pad) + ln for i, ln in enumerate(lines))


def _error(*lines):
    return _block("Error: ", lines)


def _fix(*lines):
    return _block("Fix:   ", lines)


def _halt(cmd, hid, error, fix, **extra):
    res = {"ok": False, "command": "finalize " + cmd}
    res.update(extra)
    res["halt"] = {"id": hid, "error": error, "fix": fix}
    return res


def _valid_branch(root, name):
    return bool(name) and not name.startswith("-") and "@{" not in name and name != "HEAD" and \
        _g(root, "check-ref-format", "--branch", name).returncode == 0


def _need_branch(root, name, what="branch"):
    if not _valid_branch(root, name):
        raise ValueError("invalid %s name: %r" % (what, name))
    return name


def _rebase_branch(root):
    """The branch being rebased (a rebase in progress detaches HEAD), else None."""
    for d in ("rebase-merge", "rebase-apply"):
        r = _g(root, "rev-parse", "--git-path", d)
        p = Path(r.stdout.strip()) if r.returncode == 0 and r.stdout.strip() else None
        if p is None:
            continue
        p = p if p.is_absolute() else Path(root) / p
        if p.is_dir():
            try:
                name = (p / "head-name").read_text(encoding="utf-8").strip()
            except OSError:
                return None
            return name[len("refs/heads/"):] if name.startswith("refs/heads/") else None
    return None


def _cur_branch(root):
    """The checked-out branch, or the one a rebase in progress is rewriting, else None."""
    return state.current_branch(root) or _rebase_branch(root)


def _armed_for(root, branch):
    return any(r["kind"] == "armed" and r["branch"] == branch for r in state.backup_refs(root))


def _trunk(root, remote="origin"):
    r = _g(root, "symbolic-ref", "--quiet", "refs/remotes/%s/HEAD" % remote)
    prefix = "refs/remotes/%s/" % remote
    if r.returncode == 0 and r.stdout.strip().startswith(prefix):
        return r.stdout.strip()[len(prefix):]
    for name in ("main", "master"):
        for ref in ("refs/heads/" + name, prefix + name):
            if _g(root, "rev-parse", "--verify", "--quiet", ref).returncode == 0:
                return name
    return None


def _ls_remote(root, remote, *refs):
    """-> (rc, {refname: sha}, stderr)."""
    r = _g(root, "ls-remote", remote, *refs)
    found = {}
    for ln in r.stdout.splitlines():
        sha, _, name = ln.partition("\t")
        found[name.strip()] = sha.strip()
    return r.returncode, found, r.stderr.strip()


def _identity(root):
    r = _g(root, "var", "GIT_COMMITTER_IDENT")
    m = re.match(r"^(.*?<[^>]*>)", r.stdout.strip())
    return m.group(1) if m else None


def _recomposer(root):
    """`name <email>` from the repository's `git config user.name` and `user.email`, else None."""
    name = _g(root, "config", "user.name").stdout.strip()
    email = _g(root, "config", "user.email").stdout.strip()
    return "%s <%s>" % (name, email) if name and email else None


# --- pre-flight ------------------------------------------------------------------------

def _dirty_paths(root, retro_home):
    """[(status code, path)] of unclean paths; untracked retro-inbox files never count."""
    r = _g(root, "status", "--porcelain=v1", "-z", "--untracked-files=all")
    if r.returncode != 0:
        return None
    entries = r.stdout.split("\0")
    out, i = [], 0
    while i < len(entries):
        e = entries[i]
        i += 1
        if len(e) < 4:
            continue
        code, path = e[:2], e[3:]
        if code[0] in "RC":
            i += 1  # the original path follows as its own entry
        if code == "??" and path.startswith(retro_home.rstrip("/") + "/inbox/"):
            continue
        out.append((code, path))
    return out


def _dirty_hex(root, homes, dirty):
    """Fix lines when every unclean path is a tracked, modified plan under the plans home or hex.md, else None."""
    top = state.toplevel(root)
    mem = state.find_memory(root)
    mem_rel = None
    if top and mem:
        try:
            mem_rel = Path(os.path.realpath(str(mem))).relative_to(Path(os.path.realpath(str(top)))).as_posix()
        except ValueError:
            pass
    plans_home = homes["plans"]["path"].rstrip("/") + "/"
    plans = []
    for code, path in dirty:
        if code not in (" M", "M ", "MM"):
            return None
        if path == mem_rel:
            continue
        if path.startswith(plans_home) and path.endswith(".md"):
            plans.append(path)
            continue
        return None
    return ["python3 hex.py plan commit %s" % q(p) for p in plans] or ["python3 hex.py plan commit"]


def _satellite_text(value):
    key = re.search(r"satellite key\s+`([^`]+)`", value)
    plans = re.search(r"plan\(s\):\s*((?:`[^`]+`[,\s]*)+)", value)
    slugs = re.findall(r"`([^`]+)`", plans.group(1)) if plans else []
    return (key.group(1) if key else "unknown"), (", ".join("`%s`" % s for s in slugs) if slugs else "`unknown`")


def preflight(root, target=None, remote="origin"):
    root = Path(root)
    cmd = "preflight"
    if remote.startswith("-"):
        raise ValueError("invalid remote name: %r" % remote)
    if target is not None:
        _need_branch(root, target, "target")
    if not state.is_git(root):
        return _halt(cmd, "not-git", _error("`%s` is not inside a git repository." % root),
                     _fix("run /hex-finalize from the primary checkout of the project."))
    homes = state.homes(root, state.find_memory(root))
    branch = _cur_branch(root)
    if branch is None:
        return _halt(cmd, "detached", _error("HEAD is detached: /hex-finalize rewrites and force-pushes a named branch."),
                     _fix("git switch <the branch you meant to finalize>, then re-run."))
    res = {"ok": False, "command": "finalize " + cmd, "branch": branch, "remote": remote}
    checks = []
    res["checks"] = checks

    def fail(check_id, hid, error, fix):
        checks.append({"id": check_id, "passed": False})
        res["halt"] = {"id": hid, "error": error, "fix": fix}
        return res

    # (a) forge probe -> rung
    det = forge.detect(root, homes)
    pr_probe = forge.probe(det)
    rung = "full" if pr_probe["present"] and pr_probe["authenticated"] else "local-only"
    res.update({"rung": rung, "forge": det, "probe": pr_probe})
    # (b) target: argument, then the open PR's base field, then the trunk
    pr = forge.pr_for(root, det, branch) if rung == "full" else None
    open_pr = pr if pr and pr.get("state") not in ("MERGED", "CLOSED") else None
    res["pr"] = open_pr
    if target:
        source = "argument"
    elif open_pr and open_pr.get("base"):
        target, source = open_pr["base"], "pr-base"
    else:
        target, source = _trunk(root, remote), "trunk"
    if not target:
        return _halt(cmd, "no-target", _error("no target branch could be resolved: no argument, no open pull",
                                              "request base and no remote trunk."),
                     _fix("re-run with the target branch as the argument."), **{k: res[k] for k in ("branch", "rung")})
    res.update({"target": target, "target_source": source})
    if source == "argument" and open_pr and open_pr.get("base") and open_pr["base"] != target:
        retarget = " ".join(q(a) for a in forge.command(det, "pr-retarget", number=open_pr["number"], base=target))
        return fail("target-agrees-with-pr", "target-contradicts-pr",
                    _error("the target argument `%s` (source: the explicit argument) contradicts the open" % target,
                           "pull request's base `%s` (source: the pull request's base field)." % open_pr["base"],
                           "Acting would rebase the branch onto one target while readying a pull",
                           "request that lands another."),
                    _fix("re-invoke without the argument (the base field wins by precedence), or",
                         "retarget the pull request by hand, then re-invoke:",
                         "      %s   # a human's act; finalize never retargets" % retarget))

    # halt 1
    if branch == target:
        return fail("off-target", "on-target",
                    _error("/hex-finalize was invoked on `%s`, which is its own target." % branch,
                           "finalize rewrites and force-pushes the branch it runs on."),
                    _fix("switch to the branch you meant to finalize, then re-run."))
    checks.append({"id": "off-target", "passed": True})
    # halt 2
    top = state.toplevel(root)
    wts = state.worktrees(root)
    if top and wts and os.path.realpath(str(top)) != os.path.realpath(wts[0]["path"]):
        return fail("primary-checkout", "not-primary",
                    _error("this is an agent worktree (`%s`), not the primary" % top,
                           "checkout. Finalizing here would rewrite a branch this session did",
                           "not open."),
                    _fix("cd %s && git switch %s   # then re-run" % (q(wts[0]["path"]), q(branch))))
    checks.append({"id": "primary-checkout", "passed": True})
    # halt 3
    armed = _armed_for(root, branch)
    res["armed"] = armed
    dirty = _dirty_paths(root, homes["retro"]["path"])
    if dirty is None:
        return fail("clean-tree", "status-failed",
                    _error("`git status` failed, so the working tree cannot be shown to be clean."),
                    _fix("git status   # read the error, repair the checkout, then re-run"))
    rebasing = state.current_branch(root) is None  # detached with a branch: a rebase is in progress
    if rebasing:
        dirty = dirty + [("  ", "(a rebase is in progress)")]
    if dirty:
        paths = [p for _, p in dirty]
        ref = "backup/%s-pre-finalize" % branch
        if armed:
            return fail("clean-tree", "dirty-armed",
                        _error("an armed backup ref `%s` exists and the" % ref,
                               "working tree is not clean — a recomposition was interrupted between",
                               "`reset --soft` and its last commit."),
                        _fix("git status".ljust(30) + "# inspect FIRST: the reset below discards",
                             " " * 30 + "# every uncommitted change, including any",
                             " " * 30 + "# edit unrelated to the interrupted run",
                             "git stash push -u".ljust(30) + "# if anything there is worth keeping",
                             "git rebase --abort".ljust(30) + "# if a rebase is in progress",
                             "git reset --hard %s   # then re-run" % q(ref)))
        specs = homes["specs"]["path"].rstrip("/") + "/"
        plans = homes["plans"]["path"].rstrip("/") + "/"
        spec_paths = [p for p in paths if p.startswith(specs)]
        plan_paths = [p for p in paths if p.startswith(plans) and _has_folded(root, p)]
        if len(paths) == 2 and len(spec_paths) == 1 and len(plan_paths) == 1:
            sp, pp = spec_paths[0], plan_paths[0]
            return fail("clean-tree", "dirty-fold",
                        _error("the working tree is not clean, and the dirty paths are /hex-review's",
                               "fold write: `%s` (the resolved spec) and `%s`" % (sp, pp),
                               "(the `Folded:` receipt)."),
                        _fix("git add %s %s" % (q(sp), q(pp)),
                             'git commit -m "docs(spec): fold back the approved deltas"   # then re-run'),
                        )
        hexfix = _dirty_hex(root, homes, dirty)
        if hexfix:
            return fail("clean-tree", "dirty-hex",
                        _error("the working tree is not clean, and the dirty paths are hex's own status writes,",
                               "left uncommitted by /hex-execute or /hex-review: " + ", ".join("`%s`" % p for p in paths) + "."),
                        _fix(*hexfix, "# then re-run"))
        shown = ", ".join("`%s`" % p for p in paths[:5]) + (" and %d more" % (len(paths) - 5) if len(paths) > 5 else "")
        return fail("clean-tree", "dirty",
                    _error("the working tree is not clean (%d path%s: %s)." % (len(paths), "" if len(paths) == 1 else "s", shown)),
                    _fix("git status   # inspect, then commit or stash what belongs to this work, and re-run"))
    checks.append({"id": "clean-tree", "passed": True})

    # (c) fetch the branch's upstream and the target, once; the pin is the fetched branch sha
    local = _rev(root, "refs/heads/" + branch)
    res["local_sha"] = local
    fetch_error, remote_branch, pin, target_sha = None, None, None, None
    rc, found, err = _ls_remote(root, remote, "refs/heads/" + branch, "refs/heads/" + target)
    if rc != 0:
        fetch_error = err
    else:
        remote_branch = "present" if ("refs/heads/" + branch) in found else "absent"
        specs_ = ["+refs/heads/%s:refs/remotes/%s/%s" % (t, remote, t) for t in
                  ((branch, target) if remote_branch == "present" else (target,))]
        fr = _g(root, "fetch", "--no-tags", remote, *specs_)
        if fr.returncode != 0:
            fetch_error = fr.stderr.strip() or "git fetch exited %d" % fr.returncode
        else:
            target_sha = _rev(root, "refs/remotes/%s/%s" % (remote, target))
            if remote_branch == "present":
                pin = _rev(root, "refs/remotes/%s/%s" % (remote, branch))
    res.update({"pin": pin, "target_sha": target_sha, "remote_branch": remote_branch})

    # halt 4
    # With a failed fetch the local target ref is stale: never count against it, halt 6 (i) reports.
    cnt = _g(root, "rev-list", "--count", "%s..%s" % (target_sha, branch)) if fetch_error is None else None
    if cnt is not None and cnt.returncode == 0 and cnt.stdout.strip() == "0":
        return fail("has-commits", "no-commits",
                    _error("`%s` has no commits that `%s` lacks — there is nothing to" % (branch, target),
                           "recompose and nothing to open a pull request for."),
                    _fix("git log --oneline %s   # confirm it is empty, then" % q("%s..%s" % (target, branch)),
                         " " * 39 + "# commit the work, or switch to",
                         " " * 39 + "# the branch that carries it"))
    if cnt is not None:
        checks.append({"id": "has-commits", "passed": True})
    # halt 5
    lead = homes.get("federation_lead")
    if lead:
        key, plans_txt = _satellite_text(lead["value"])
        return fail("not-satellite", "satellite",
                    _error("this repo is a federation satellite (key `%s`) for active" % key,
                           "plan(s) %s; /hex-finalize is single-repo, and this" % plans_txt,
                           "branch may be a row in the lead's `Repos:` ledger."),
                    _fix("finalize this branch by hand — the recomposition and the push are",
                         "yours until federated finalize exists. Keep a backup ref before",
                         "the rewrite and pin your own `--force-with-lease`. Do not re-run",
                         "from the lead; that finalizes the lead's own branch, not this one."))
    checks.append({"id": "not-satellite", "passed": True})
    # halt 6 (i)
    if fetch_error is not None:
        return fail("fetch", "fetch-failed",
                    _error("the pre-flight fetch of `%s/%s` and `%s/%s`" % (remote, branch, remote, target),
                           "failed: %s. With no fetched target there is nothing" % _echo(fetch_error),
                           "trustworthy to rebase onto."),
                    _fix("restore remote access, then re-run. The local target ref is not a",
                         "fallback — a stale base publishes commits the remote has never seen."))
    checks.append({"id": "fetch", "passed": True})
    # halt 6 (ii)
    if pin is not None:
        if _g(root, "merge-base", "--is-ancestor", pin, branch).returncode != 0:
            rb = q("%s..%s/%s" % (branch, remote, branch))
            return fail("pin-ancestor", "pin-not-ancestor",
                        _error("the fetched tip of `%s/%s` (%s) is not an" % (remote, branch, pin),
                               "ancestor of `%s` (%s). This checkout has not" % (branch, local),
                               "integrated what the remote already carries, so a force-push would",
                               "discard it."),
                        _fix("git log --oneline %s   # exactly what is at risk" % rb,
                             "# someone else's work → reconcile by hand, then re-run",
                             "# work this checkout lost track of (fresh clone, hard reset, dropped",
                             "#   reflog) → establish integration locally, e.g.",
                             "#   git rebase %s, then re-run" % q("%s/%s" % (remote, branch)),
                             "# never force past this halt"))
        checks.append({"id": "pin-ancestor", "passed": True})
    res["ok"] = True
    return res


def _has_folded(root, rel):
    try:
        return bool(FOLDED_RE.search((Path(root) / rel).read_text(encoding="utf-8")))
    except (OSError, UnicodeDecodeError):
        return False


# --- backup ref ------------------------------------------------------------------------------

def _branch_arg(root, cmd, branch):
    if branch is None:
        branch = _cur_branch(root)
        if branch is None:
            return None, _halt(cmd, "detached", _error("HEAD is detached: there is no current branch to use."),
                               _fix("git switch <branch>, or pass --branch."))
    return _need_branch(root, branch), None


def arm(root, branch=None, target=None, remote="origin"):
    root = Path(root)
    if remote.startswith("-"):
        raise ValueError("invalid remote name: %r" % remote)
    if target is not None:
        _need_branch(root, target, "target")
    branch, halt = _branch_arg(root, "arm", branch)
    if halt:
        return halt
    tip = _rev(root, "refs/heads/" + branch)
    if not tip:
        raise ValueError("branch %r does not exist" % branch)
    ref = armed_ref(branch)
    r = _g(root, "update-ref", ref, tip, "")
    if r.returncode != 0:
        if _g(root, "rev-parse", "--verify", "--quiet", ref).returncode == 0:
            name = _short(ref)
            held = _g(root, "rev-parse", "--short", ref).stdout.strip()
            return _halt("arm", "armed-exists",
                         _error("the armed backup ref `%s` already exists — an interrupted run's" % name,
                                "only anchor. Re-arming over it would destroy that anchor."),
                         _fix("git range-diff %s   # inspect what the armed ref holds" % q("%s...%s" % (name, branch)),
                              "# then either put the branch back and release the lock:",
                              "git reset --hard %s" % q(name),
                              "git branch -m %s %s" % (q(name), q("backup/%s-%s" % (branch, held))),
                              "# or reconcile the two by hand — never re-arm over it"),
                         branch=branch, ref=name)
        return _halt("arm", "arm-failed", _error("could not create `%s`: %s" % (_short(ref), _echo(r.stderr))),
                     _fix("inspect the ref namespace (git for-each-ref refs/heads/backup/), then re-run."))
    res = {"ok": True, "command": "finalize arm", "branch": branch, "ref": _short(ref), "sha": tip,
           "onto": None, "merge_base": None}
    target = target or _trunk(root, remote)
    onto = _rev(root, "refs/remotes/%s/%s" % (remote, target)) if target else None
    if onto:
        mb = _g(root, "merge-base", onto, tip)
        res.update(onto=onto, target=target, merge_base=mb.stdout.strip() or None)
    else:
        res["base_note"] = "no fetched target ref `refs/remotes/%s/%s`: pre-flight did not fetch it" % (remote, target)
    return res


def inert(root, branch=None):
    root = Path(root)
    branch, halt = _branch_arg(root, "inert", branch)
    if halt:
        return halt
    ref = armed_ref(branch)
    sha = _rev(root, ref)
    if not sha:
        return {"ok": True, "command": "finalize inert", "branch": branch, "from": None, "to": None, "sha": None,
                "changed": False, "command_line": None}
    src = _short(ref)
    to = "backup/%s-%s" % (branch, _g(root, "rev-parse", "--short", sha).stdout.strip())
    line = "git branch -m %s %s" % (q(src), q(to))
    res = {"ok": True, "command": "finalize inert", "branch": branch, "from": src, "to": to, "sha": sha,
           "changed": True, "command_line": line}
    existing = _rev(root, "refs/heads/" + to)
    if existing == sha:  # the repeat case: succeed silently, the armed name goes
        r = _g(root, "update-ref", "-d", ref, sha)
    elif existing:
        return _halt("inert", "inert-collision",
                     _error("cannot release the lock: `%s` already exists and points at" % to,
                            "%s, not at %s. A foreign ref occupies the inert name." % (existing, sha)),
                     _fix("git rev-parse %s %s   # inspect both refs" % (q(src), q(to)),
                          "git branch -m %s %s   # move the stray name aside by hand" % (q(to), q(to + "-stray")),
                          "%s   # then run the rename yourself" % line),
                     branch=branch, sha=sha, command_line=line, **{"from": src, "to": to})
    else:
        r = _g(root, "branch", "-m", src, to)
    if r.returncode != 0:
        return _halt("inert", "inert-failed", _error("the rename failed: %s" % _echo(r.stderr)),
                     _fix("run %s yourself after inspecting both refs." % line), branch=branch, command_line=line)
    return res


# --- re-entry ----------------------------------------------------------------------------------

def _parse_row(row):
    wf, _, job = row.partition(FULL_SUITE_WORKFLOW_SEP)
    return wf, (job or None)


def route(root, remote="origin", full_suite=None, gate_passed=None):
    root = Path(root)
    if remote.startswith("-"):
        raise ValueError("invalid remote name: %r" % remote)
    branch = _cur_branch(root)
    if branch is None:
        return _halt("route", "detached", _error("HEAD is detached: there is no branch to route."),
                     _fix("git switch <branch>, then re-run."))
    armed = _armed_for(root, branch)
    local = _rev(root, "refs/heads/" + branch)
    rc, found, err = _ls_remote(root, remote, "refs/heads/" + branch)
    remote_sha = found.get("refs/heads/" + branch) if rc == 0 else None
    published = bool(armed and remote_sha and local == remote_sha)
    res = {"ok": True, "command": "finalize route", "branch": branch, "armed": armed, "local": local,
           "remote": remote_sha, "pr": None, "run": None, "full_suite": None, "published_rewrite": published,
           "start": "RESUME_PUBLISHED" if published else "PREFLIGHT", "step": None, "rung": None,
           "acts": ["force-push", "dispatch-and-read", "pull-request"],
           "gate_required": True}
    if rc != 0:
        res["remote_error"] = _echo(err)
    if not published:
        return res
    # RESUME_PUBLISHED: no rewrite, no force-push; the session-local gate flag is keyed on the pushed sha
    res["gate_required"] = not (gate_passed and gate_passed == remote_sha)
    res["acts"] = ["dispatch-and-read", "pull-request"]
    homes = state.homes(root, state.find_memory(root))
    det = forge.detect(root, homes)
    probe = forge.probe(det)
    full = probe["present"] and probe["authenticated"]
    res["rung"] = "full" if full else "local-only"
    runs, pr = [], None
    if full:
        pr = forge.pr_for(root, det, branch)
        if pr and pr.get("state") in ("MERGED", "CLOSED"):
            pr = None
        runs = forge.own_dispatch_runs(root, det, remote_sha, branch)
    row = full_suite or ((homes.get("full_suite") or {}).get("value"))
    suite = None
    if row and full:
        wf, job = _parse_row(row)
        suite = dict(forge.full_suite_run(root, det, remote_sha, branch, wf, job), row=row)
    res.update({"pr": pr, "full_suite": suite, "runs": runs})
    if runs is None:
        res.update({"step": "UNKNOWN", "run": None, "reason": "the read of finalize's own runs failed: never "
                                                              "treated as 'no run' (no dispatch from an unread state)"})
        return res
    green = [r for r in runs if r["status"] == "completed" and r["conclusion"] == "success"]
    res["run"] = next((r for r in runs if r not in green), runs[0] if runs else None)
    if not runs:
        res["step"] = "DISPATCH"
    elif len(green) < len(runs) or (suite is not None and suite["state"] != "green"):
        res["step"] = "WATCH"
    elif pr is None or pr["draft"]:
        res["step"] = "FLIP"  # an absent PR is created before the flip: the caller sees pr null
    else:
        res["step"] = "POST"
    return res


# --- git pass-through ----------------------------------------------------------------------------

ADD_OPTS = {"-A", "--all", "-u", "--update", "-N", "--intent-to-add", "-v", "--verbose", "-n", "--dry-run"}
RESET_MODES = {"--soft", "--mixed", "--hard"}
RESET_OPTS = RESET_MODES | {"-q", "--quiet"}
REBASE_CONTROL = {"--abort", "--continue", "--skip"}
REBASE_OPTS = REBASE_CONTROL | {"-q", "--quiet", "--no-verify"}
PUSH_WHY = {
    "--force": "the bare --force flag is forbidden",
    "-f": "the bare --force flag is forbidden",
    "--force-with-lease": "the unpinned --force-with-lease form is forbidden; pin the lease",
    "--all": "--all would push refs outside the act set",
    "--mirror": "--mirror would push refs outside the act set",
    "--tags": "--tags would push refs outside the act set",
    "--force-if-includes": "--force-if-includes is deliberately not issued (a no-op beside the pinned lease)",
    "--delete": "--delete is outside the act set",
    "-d": "--delete is outside the act set",
}


def _prep_add(root, rest):
    opts, paths, after = [], [], False
    for a in rest:
        if after:
            paths.append(a)
        elif a == "--":
            after = True
        elif a.startswith("-"):
            if a not in ADD_OPTS:
                raise Refused("git add option %s is not allowed" % a)
            opts.append(a)
        else:
            paths.append(a)
    return ["add"] + opts + ["--"] + paths


def _prep_commit(root, rest):
    return ["commit"] + list(rest)


def _prep_reset(root, rest):
    opts, revs = [], []
    for a in rest:
        if a.startswith("-"):
            if a not in RESET_OPTS:
                raise Refused("git reset option %s is not allowed" % a)
            opts.append(a)
        else:
            revs.append(a)
    if len([o for o in opts if o in RESET_MODES]) > 1:
        raise Refused("git reset takes one mode")
    if len(revs) > 1:
        raise Refused("git reset takes one revision here (pathspecs are not allowed)")
    # shortcut: no --end-of-options for reset (git 2.43 rejects it there); revs never start with `-`.
    return ["reset"] + opts + revs


def _prep_rebase(root, rest):
    opts, pos, onto, i = [], [], None, 0
    while i < len(rest):
        a = rest[i]
        i += 1
        if a == "--onto":
            if i >= len(rest) or rest[i].startswith("-"):
                raise Refused("--onto needs a revision that does not start with `-`")
            onto, i = rest[i], i + 1
        elif a.startswith("--onto="):
            onto = a[len("--onto="):]
            if not onto or onto.startswith("-"):
                raise Refused("--onto needs a revision that does not start with `-`")
        elif a.startswith("-"):
            if a not in REBASE_OPTS:
                raise Refused("git rebase option %s is not allowed" % a)
            opts.append(a)
        else:
            pos.append(a)
    if len(pos) > 2:
        raise Refused("git rebase takes at most an upstream and a branch")
    if any(o in REBASE_CONTROL for o in opts) and (pos or onto):
        raise Refused("--abort, --continue and --skip take no revisions")
    return ["rebase"] + opts + (["--onto", onto] if onto else []) + (["--end-of-options"] + pos if pos else [])


def _prep_push(root, rest):
    lease, pos = None, []
    for a in rest:
        if a.startswith("-"):
            if a.startswith("--force-with-lease="):
                if lease is not None:
                    raise Refused("exactly one --force-with-lease=<branch>:<pin> is allowed")
                lease = a
            else:
                raise Refused(PUSH_WHY.get(a, "push option %s is not allowed" % a))
        else:
            pos.append(a)
    if lease is None:
        raise Refused("push needs the pinned lease --force-with-lease=<branch>:<pinned-sha>")
    m = LEASE_RE.match(lease)
    if not m:
        raise Refused("the lease must be --force-with-lease=<branch>:<40- or 64-hex lowercase sha>, got %s" % lease)
    lbranch, pin = m.group(1), m.group(2)
    if len(pos) != 2:
        raise Refused("push takes exactly one remote and one refspec <sha>:refs/heads/<branch>, got %d argument(s)"
                      % len(pos))
    remote_name, refspec = pos
    if remote_name not in _g(root, "remote").stdout.split():
        raise Refused("`%s` is not a configured remote name" % remote_name)
    rm = REFSPEC_RE.match(refspec)
    if not rm:
        raise Refused("the refspec must be <40- or 64-hex sha>:refs/heads/<branch>, got %s" % refspec)
    branch = rm.group(2)
    if branch != lbranch:
        raise Refused("the lease branch `%s` and the refspec branch `%s` differ" % (lbranch, branch))
    if not _valid_branch(root, branch):
        raise Refused("`%s` is not a valid branch name" % branch)
    blocked = {"main", "master", _trunk(root, remote_name)} - {None}
    if branch in blocked:
        raise Refused("pushing the trunk `%s` is outside the act set" % branch)
    current = _cur_branch(root)
    if branch != current:
        raise Refused("only the branch finalize runs on may be pushed (%s), not `%s`" %
                      ("`%s`" % current if current else "none is checked out", branch))
    tip = _rev(root, "refs/heads/" + branch)
    if rm.group(1) != tip:
        raise Refused("the refspec sha must equal the local tip of `%s` (%s)" % (branch, tip))
    if pin == "":
        rc, found, _ = _ls_remote(root, remote_name, "refs/heads/" + branch)
        if rc != 0 or found:
            raise Refused("an empty pin means 'must not exist yet': the remote carries `%s` (or was unreadable)" % branch)
    return ["push", lease, "--end-of-options", remote_name, refspec]


_PREP = {"add": _prep_add, "commit": _prep_commit, "reset": _prep_reset, "rebase": _prep_rebase, "push": _prep_push}


def _prepare(root, argv):
    if not argv:
        raise Refused("no git subcommand given")
    if argv[0] not in GIT_ALLOWED:
        raise Refused("git %s is not allowed under finalize (allowed: %s)" % (argv[0], ", ".join(GIT_ALLOWED)))
    return _PREP[argv[0]](root, list(argv[1:]))


def _check_git(root, argv):
    """None when argv would be accepted, else the refusal reason."""
    try:
        _prepare(Path(root), list(argv))
    except Refused as e:
        return str(e)
    return None


def _head(root):
    r = _g(root, "rev-parse", "--verify", "--quiet", "HEAD")
    return r.stdout.strip() if r.returncode == 0 else None


def _log(root, entry):
    try:
        r = _g(root, "rev-parse", "--git-common-dir")
        if r.returncode != 0:
            return
        d = Path(r.stdout.strip())
        d = (d if d.is_absolute() else Path(root) / d) / "hex"
        d.mkdir(parents=True, exist_ok=True)
        with open(str(d / "finalize.log"), "a", encoding="utf-8") as f:
            f.write(json.dumps(entry) + "\n")
    except OSError:
        pass  # audit only: a log failure never blocks the work


def _run_git(root, argv, capture=True):
    """Validate, run and log one mutation. -> result dict."""
    root = Path(root)
    base = {"command": "finalize git", "argv": list(argv)}
    before = _head(root)
    ts = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    try:
        final = _prepare(root, list(argv))
    except Refused as e:
        _log(root, {"ts": ts, "argv": list(argv), "exit": 2, "refused": str(e), "head_before": before,
                    "head_after": before})
        return dict(base, ok=False, refused=str(e), exit=2)
    env = dict(os.environ)
    env.update({"GIT_EDITOR": "true", "GIT_TERMINAL_PROMPT": "0"})
    kw = dict(capture_output=True, text=True) if capture else {}
    try:
        r = subprocess.run(["git", "-C", str(root)] + final, env=env, stdin=subprocess.DEVNULL, **kw)
        code, out, err = r.returncode, getattr(r, "stdout", None), getattr(r, "stderr", None)
    except OSError as e:
        code, out, err = 127, "", str(e)
    after = _head(root)
    _log(root, {"ts": ts, "argv": list(argv), "exit": code, "head_before": before, "head_after": after})
    res = dict(base, ok=code == 0, exit=0 if code == 0 else 1, head_before=before, head_after=after)
    if code != 0:
        res["git_exit"] = code
    if capture:
        res["stdout"], res["stderr"] = out, err
    return res


def git_passthrough(root, argv, capture=False):
    argv = list(argv)
    if argv and argv[0] == "--":
        argv = argv[1:]
    return _run_git(root, argv, capture)


# --- recompose (steps 1 and 2) ---------------------------------------------------------------

def recompose(root, step, onto, merge_base=None):
    root = Path(root)
    cmd = "recompose " + step
    if step not in ("rebase", "reset"):
        raise ValueError("step must be rebase or reset")
    for name, val in (("--onto", onto), ("--merge-base", merge_base)):
        if val is not None and (not val or val.startswith("-")):
            raise ValueError("%s must be a revision, not %r" % (name, val))
    if step == "rebase" and not merge_base:
        raise ValueError("recompose rebase needs --merge-base")
    branch = _cur_branch(root)
    if branch is None:
        return _halt(cmd, "detached", _error("HEAD is detached: there is no branch to recompose."),
                     _fix("git switch <branch>, then re-run."))
    ref = _short(armed_ref(branch))
    if not _armed_for(root, branch):
        return _halt(cmd, "not-armed",
                     _error("no armed backup ref `%s` exists: refusing to rewrite history before" % ref,
                            "the recovery anchor is armed."),
                     _fix("python3 hex.py finalize arm   # then re-run the recompose step"), branch=branch)
    argv = ["rebase", "--onto", onto, merge_base, branch] if step == "rebase" else ["reset", "--soft", onto]
    r = _run_git(root, argv, capture=True)
    out = {"ok": r["ok"], "command": "finalize " + cmd, "branch": branch, "argv": argv,
           "head_before": r.get("head_before"), "head_after": r.get("head_after")}
    if r["ok"]:
        return out
    if r.get("refused"):
        raise ValueError(r["refused"])
    if step == "rebase":
        paths = [p for p in _g(root, "diff", "--name-only", "--diff-filter=U").stdout.splitlines() if p]
        if paths:
            out["paths"] = paths
            out["halt"] = {"id": "conflict",
                           "error": _error("the rebase of `%s` onto `%s` stopped on a conflict in:" % (branch, onto),
                                           *["  `%s`" % p for p in paths]),
                           "fix": _fix("resolve the conflict and `git rebase --continue`, or",
                                       "git rebase --abort   # back to the pre-rebase tip; the armed ref still guards it")}
            return out
    out["halt"] = {"id": "git-failed", "error": _error("`git %s` failed: %s" % (argv[0], _echo(r.get("stderr", ""))),),
                   "fix": _fix("inspect `git status`; the armed backup ref `%s` still guards the original series." % ref)}
    return out


# --- verify-series ------------------------------------------------------------------------------------

def _patch_id(root, a, b):
    d = _g(root, "diff", "--no-ext-diff", a, b)
    if d.returncode != 0:
        return None
    p = subprocess.run(["git", "-C", str(root), "patch-id", "--stable"], input=d.stdout, capture_output=True, text=True)
    return (p.stdout.split() or [""])[0]


def _commits(root, rng):
    """[(author ident, message)] over a range."""
    r = _g(root, "log", "--format=%an <%ae>%x1f%B%x1e", rng)
    out = []
    for rec in r.stdout.split("\x1e"):
        rec = rec.strip("\n")
        if not rec.strip():
            continue
        who, _, msg = rec.partition("\x1f")
        out.append((who.strip(), msg))
    return out


def _trailers(msg):
    return [(m.group(1).lower(), m.group(2)) for m in TRAILER_RE.finditer(msg)]


def verify_series(root, target=None, tree=None):
    root = Path(root)
    cmd = "finalize verify-series"
    if target is not None and (not target or target.startswith("-")):
        raise ValueError("--target must be a revision, not %r" % target)
    if tree is not None and not re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", tree):
        raise ValueError("--tree must be a full tree id")
    if target is not None:
        tsha = _rev(root, target)
        if not tsha:
            raise ValueError("--target %r does not resolve" % target)
    else:
        trunk = _trunk(root, "origin")
        tsha = _rev(root, "refs/remotes/origin/%s" % trunk) if trunk else None
        if not tsha:
            raise ValueError("no --target given and no fetched origin trunk to default to")
    branch = _cur_branch(root)
    if branch is None:
        return _halt("verify-series", "detached", _error("HEAD is detached: there is no branch to verify."),
                     _fix("git switch <branch>, then re-run."))
    asha = _rev(root, armed_ref(branch))
    if not asha:
        res = {"ok": False, "command": cmd, "branch": branch, "target": tsha,
               "checks": [{"id": "armed", "passed": False}], "warnings": []}
        res["halt"] = {"id": "not-armed",
                       "error": _error("no armed backup ref `%s`: there is no original series to compare with." %
                                       _short(armed_ref(branch))),
                       "fix": _fix("run the series check between the recompose and the inert rename, while the ref is armed.")}
        return res
    checks = [{"id": "armed", "passed": True}]

    def add(cid, passed, warning=False, detail=None):
        c = {"id": cid, "passed": passed}
        if warning and passed is False:
            c["warning"] = True
        if detail:
            c["detail"] = detail
        checks.append(c)

    tip_tree = _g(root, "rev-parse", "HEAD^{tree}").stdout.strip()
    add("tree", None if tree is None else tip_tree == tree, detail=None if tree is None or tip_tree == tree else
        "tip tree %s, expected %s" % (tip_tree, tree))
    mb = _g(root, "merge-base", tsha, asha).stdout.strip() or None
    moved = mb != tsha
    if mb:
        a, b = _patch_id(root, tsha, "HEAD"), _patch_id(root, mb, asha)
        add("diff", a is not None and a == b, warning=moved,
            detail=None if a == b else "patch-ids differ%s" % (" (the base moved)" if moved else ""))
    else:
        add("diff", None, detail="no merge base between the target and the armed ref")
    orig = set(w for w, _ in _commits(root, "%s..%s" % (mb, asha))) if mb else set()
    new = _commits(root, "%s..HEAD" % tsha)
    derived = set(w for w, _ in new)
    for _, msg in new:
        derived.update(v for k, v in _trailers(msg) if k == "co-authored-by")
    me_cfg = _recomposer(root)
    missing, extra = sorted(orig - derived), sorted(derived - orig - ({me_cfg} if me_cfg else set()))
    add("authors", not missing and not extra,
        detail=None if not (missing or extra) else "missing: %s; unexpected: %s" % (missing, extra))
    subjects = _g(root, "log", "--format=%s", "%s..HEAD" % tsha).stdout.splitlines()
    bad = [s for s in subjects if FIXUP_RE.search(s)]
    add("no-fixups", not bad, detail=None if not bad else "subjects: %s" % bad)
    # trailers copied verbatim from an original message, whose identity this series does not derive
    orig_trailers = set()
    for _, msg in (_commits(root, "%s..%s" % (mb, asha)) if mb else []):
        orig_trailers.update(_trailers(msg))
    me = _identity(root)
    allowed = orig | ({me} if me else set())
    copied = []
    for _, msg in new:
        for k, v in _trailers(msg):
            if (k, v) in orig_trailers and v not in allowed:
                copied.append("%s: %s" % (k, v))
    add("trailers", not copied, warning=True, detail=None if not copied else "copied verbatim: %s" % copied)
    res = {"ok": not any(c["passed"] is False and not c.get("warning") for c in checks), "command": cmd,
           "branch": branch, "target": tsha, "armed": asha, "checks": checks,
           "warnings": [c["id"] for c in checks if c.get("warning")]}
    return res


# --- forge ------------------------------------------------------------------------------------------------

def forge_info(root, reads=False):
    root = Path(root)
    det = forge.detect(root)
    probe = forge.probe(det)
    branch = _cur_branch(root) or "<branch>"
    commands = {}
    if det["forge"] in ("github", "gitlab"):
        params = dict(branch=branch, sha="<sha>", workflow="<workflow>", run_id="<run-id>", number="<number>",
                      body="<body>", title="<title>", base="<base>")
        for act in forge.ACTS:
            try:
                commands[act] = forge.command(det, act, **{k: v for k, v in params.items()
                                                           if not (act == "pr-view" and k == "number")})
            except ValueError:
                pass
    res = {"ok": True, "command": "finalize forge", "forge": det, "probe": probe, "commands": commands}
    if reads:
        if not (probe["present"] and probe["authenticated"]):
            res["reads"] = {"skipped": "forge CLI absent or not authenticated"}
        else:
            pr = forge.pr_for(root, det, branch) if branch != "<branch>" else None
            target = (pr or {}).get("base") or _trunk(root) or "main"
            res["reads"] = {"pr": pr, "target": target,
                            "required_checks": forge.required_checks(root, det, target),
                            "merge_strategy": forge.merge_strategy(root, det),
                            "protection": forge.protection(root, det, target)}
    return res


# --- CLI -----------------------------------------------------------------------------------------------------

def _lines(res):
    if res.get("halt"):
        h = res["halt"]
        return [h["error"], h["fix"]]
    if res.get("refused"):
        return ["refused: " + res["refused"]]
    cmd = res["command"]
    if cmd == "finalize git":
        return ((res.get("stdout") or "") + (res.get("stderr") or "")).splitlines()
    if cmd == "finalize preflight":
        return ["preflight ok: %s onto %s (%s), rung %s, pin %s" % (res["branch"], res["target"], res["target_source"],
                                                                      res["rung"], res["pin"] or "none")]
    if cmd == "finalize arm":
        return ["armed %s at %s" % (res["ref"], res["sha"])]
    if cmd == "finalize inert":
        return [res["command_line"] if res["changed"] else "no armed ref: nothing to release"]
    if cmd == "finalize route":
        return ["start %s, step %s, gate %s" % (res["start"], res["step"] or "-",
                                                 "required" if res["gate_required"] else "passed this session")]
    if cmd == "finalize verify-series":
        return ["%s %s%s" % (c["id"], {True: "ok", False: "FAIL", None: "skipped"}[c["passed"]],
                             " (warning)" if c.get("warning") else "") + (": " + c["detail"] if c.get("detail") else "")
                for c in res["checks"]]
    if cmd == "finalize forge":
        out = ["forge %s (%s), cli %s, authenticated %s" % (res["forge"]["forge"], res["forge"]["source"],
                                                              res["probe"]["cli"], res["probe"]["authenticated"])]
        return out + ["%s: %s" % (a, " ".join(q(x) for x in argv)) for a, argv in res["commands"].items()]
    return ["%s ok" % cmd]


def _exit(res):
    if res.get("refused") or res.get("usage"):
        return 2
    return 0 if res.get("ok") else 1


def cli(a, root):
    cmd = "finalize " + a.fin_cmd
    try:
        if a.fin_cmd == "preflight":
            res = preflight(root, a.target, a.remote)
        elif a.fin_cmd == "arm":
            res = arm(root, a.branch, a.target, a.remote)
        elif a.fin_cmd == "inert":
            res = inert(root, a.branch)
        elif a.fin_cmd == "route":
            res = route(root, a.remote, a.full_suite, a.gate_passed)
        elif a.fin_cmd == "recompose":
            res = recompose(root, a.step, a.onto, a.merge_base)
        elif a.fin_cmd == "verify-series":
            res = verify_series(root, a.target, a.tree)
        elif a.fin_cmd == "forge":
            res = forge_info(root, a.reads)
        else:
            res = git_passthrough(root, a.argv, capture=a.json)
    except ValueError as e:
        res = {"ok": False, "command": cmd, "usage": True, "error": str(e)}
        return res, ["Error: " + str(e)], 2
    return res, _lines(res), _exit(res)


def register(sub):
    import argparse
    p = sub.add_parser("finalize", help="pre-flight, backup ref, re-entry, recompose, series check, forge, git")
    fs = p.add_subparsers(dest="fin_cmd", required=True)
    pre = fs.add_parser("preflight")
    pre.add_argument("--target")
    pre.add_argument("--remote", default="origin")
    arm_p = fs.add_parser("arm")
    arm_p.add_argument("--branch")
    arm_p.add_argument("--target")
    arm_p.add_argument("--remote", default="origin")
    in_p = fs.add_parser("inert")
    in_p.add_argument("--branch")
    ro = fs.add_parser("route")
    ro.add_argument("--remote", default="origin")
    ro.add_argument("--full-suite")
    ro.add_argument("--gate-passed")
    rc = fs.add_parser("recompose")
    rc.add_argument("step", choices=("rebase", "reset"))
    rc.add_argument("--onto", required=True)
    rc.add_argument("--merge-base")
    vs = fs.add_parser("verify-series")
    vs.add_argument("--target")
    vs.add_argument("--tree")
    fo = fs.add_parser("forge")
    fo.add_argument("--reads", action="store_true")
    gp = fs.add_parser("git")
    gp.add_argument("argv", nargs=argparse.REMAINDER)
    for x in (pre, arm_p, in_p, ro, rc, vs, fo, gp):
        x.add_argument("--json", action="store_true")
        x.set_defaults(func=cli)


# --- selftest -------------------------------------------------------------------------------------------------

def selftest():
    failures = []
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        env = {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
        ident = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"]
        for args in (["init", "-q"], ["symbolic-ref", "HEAD", "refs/heads/feat"]):
            state.git(root, *args, env=env)
        (root / "f.txt").write_text("x\n", encoding="utf-8")
        state.git(root, "add", "f.txt", env=env)
        state.git(root, *(ident + ["commit", "-q", "-m", "init"]), env=env)
        state.git(root, "remote", "add", "origin", str(root / "origin.git"), env=env)
        saved = {k: os.environ.get(k) for k in env}
        os.environ.update(env)
        try:
            if not arm(root)["ok"]:
                failures.append("finalize: arm creates the armed ref")
            if arm(root).get("halt", {}).get("id") != "armed-exists":
                failures.append("finalize: arm refuses to re-arm")
            if route(root)["start"] != "PREFLIGHT":
                failures.append("finalize: an armed branch without a remote tip routes to PREFLIGHT")
            sha = _rev(root, "HEAD")
            if _check_git(root, ["push", "--force-with-lease=feat:" + "a" * 40, "origin", sha + ":refs/heads/feat"]) is not None:
                failures.append("finalize: the pinned push form is accepted")
            for bad in (["push", "--force", "origin", "feat"], ["merge", "main"],
                        ["push", "--force-with-lease", "origin", sha + ":refs/heads/feat"]):
                if _check_git(root, bad) is None:
                    failures.append("finalize: refuses git %s" % " ".join(bad))
            if not inert(root).get("changed"):
                failures.append("finalize: inert renames the armed ref")
        finally:
            for k, v in saved.items():
                if v is None:
                    os.environ.pop(k, None)
                else:
                    os.environ[k] = v
    return failures
