"""Characterisation tests for the spine's finalize verb (finalize.md:460-505 re-entry, :677ff halts).

Written from the prose before the implementation (adr_0025 item 16). Temporary
git repos, a local bare `origin` and fake forge CLIs only: nothing contacts a
real forge and nothing pushes anywhere but a temp bare repository.
"""
import json
import subprocess



SHA40 = "a" * 40
SHA64 = "b" * 64


# --- helpers ---------------------------------------------------------------------

def feature(repo, name="feat"):
    repo.git("switch", "-q", "-c", name)
    repo.commit({"a.txt": "a\n"}, "feat: add a")
    return name


def replace(fake_forge, cli, args, **kw):
    """Override an earlier rule: the fake CLI takes the first of equally long matches."""
    rules = json.loads(fake_forge.rules_path.read_text(encoding="utf-8"))
    rules[cli] = [r for r in rules.get(cli, []) if r["args"] != list(args)]
    fake_forge.rules_path.write_text(json.dumps(rules), encoding="utf-8")
    fake_forge.respond(cli, args, **kw)


def memory(repo, *rows):
    """Commit a hex.md carrying Pointers rows (on the current branch)."""
    text = "# hex\n\n## Pointers\n\n" + "".join(r + "\n" for r in rows)
    return repo.commit({".agents/memory/hex.md": text}, "chore: hex memory")


def gh_up(fake_forge):
    fake_forge.respond("gh", ["auth", "status"], stderr="  ✓ Logged in to github.com account me (keyring)\n"
                                                         "  - Token scopes: 'repo', 'workflow'\n")


def pr(fake_forge, base="main", draft=False, state_="OPEN", branch="feat"):
    replace(fake_forge, "gh", ["pr", "view", branch], stdout=json.dumps({
        "number": 3, "baseRefName": base, "isDraft": draft, "autoMergeRequest": None, "state": state_,
        "url": "https://example/pull/3"}))


def forge_repo(repo, remote, fake_forge):
    """main carries a `Forge: github` pointer and a logged-in fake gh."""
    memory(repo, "- Forge: github")
    repo.git("push", "-q", "origin", "main")
    gh_up(fake_forge)


def own_runs(fake_forge, sha, runs):
    replace(fake_forge, "gh", ["run", "list", "--commit", sha, "--event", "workflow_dispatch"], stdout=json.dumps(runs))


RUN_OK = {"databaseId": 11, "status": "completed", "conclusion": "success", "url": "u"}


def halt_id(res):
    assert res["ok"] is False, res
    return res["halt"]["id"]


# --- pre-flight halts, in order ------------------------------------------------------


SATELLITE = ["- Federation lead: `../acme` — this repo participates as satellite key",
             "  `mirror` for plan(s): `acme-lib-v050`. Run hex orchestrators from the",
             "  lead, not here."]


# --- target precedence ------------------------------------------------------------------


# --- arm / inert lifecycle ---------------------------------------------------------------


# --- arm hands over the recompose base ----------------------------------------------------

def advance_remote_main(tmp_path, remote):
    """Another clone pushes a commit to origin/main: the local main falls behind the remote."""
    other = tmp_path / "other"
    subprocess.run(["git", "clone", "-q", str(remote), str(other)], check=True)
    (other / "n.txt").write_text("n\n", encoding="utf-8")
    subprocess.run(["git", "-C", str(other), "add", "n.txt"], check=True)
    subprocess.run(["git", "-C", str(other), "commit", "-q", "-m", "chore: advance"], check=True)
    subprocess.run(["git", "-C", str(other), "push", "-q", "origin", "main"], check=True)
    return subprocess.run(["git", "-C", str(other), "rev-parse", "HEAD"], capture_output=True, text=True, encoding="utf-8").stdout.strip()


# --- re-entry (finalize.md:467-505) ----------------------------------------------------------


def suite_jobs(fake_forge, sha, status, conclusion=""):
    replace(fake_forge, "gh", ["run", "list", "--commit", sha, "--workflow", "ci.yml"], stdout=json.dumps(
        [{"databaseId": 5, "event": "push", "status": "completed", "conclusion": "success", "url": "su"}]))
    replace(fake_forge, "gh", ["run", "view", "5", "--json", "jobs"], stdout=json.dumps(
        {"jobs": [{"name": "full", "status": status, "conclusion": conclusion}]}))


# --- recompose --------------------------------------------------------------------------------


# --- verify-series ------------------------------------------------------------------------------

ALICE = "Alice <alice@example.com>"


def recommit(repo, msg):
    repo.git("commit", "-q", "--no-verify", "-m", msg)


def check(res, cid):
    return next(c for c in res["checks"] if c["id"] == cid)


# --- finalize git: validation --------------------------------------------------------------------

def push_argv(branch="feat", pin=SHA40, sha=SHA40, remote_name="origin"):
    return ["push", "--force-with-lease=%s:%s" % (branch, pin), remote_name, "%s:refs/heads/%s" % (sha, branch)]


# --- rebase in progress, gate flag, own runs, verbatim halts ------------------------------------------


# Expected halt texts, frozen as literals from the finalize.md and memory.md
# blocks they were printed from before the prose rewrite (adr_0025 decision 16):
# the spine owns these texts now, and the tests pin them byte for byte.

HALT_ON_TARGET = """\
Error: /hex-finalize was invoked on `<branch>`, which is its own target.
       finalize rewrites and force-pushes the branch it runs on.
Fix:   switch to the branch you meant to finalize, then re-run."""

HALT_NOT_PRIMARY = """\
Error: this is an agent worktree (`<worktree-path>`), not the primary
       checkout. Finalizing here would rewrite a branch this session did
       not open.
Fix:   cd <primary-checkout> && git switch <branch>   # then re-run"""

HALT_DIRTY_ARMED = """\
Error: an armed backup ref `backup/<branch>-pre-finalize` exists and the
       working tree is not clean — a recomposition was interrupted between
       `reset --soft` and its last commit.
Fix:   git status                    # inspect FIRST: the reset below discards
                                     # every uncommitted change, including any
                                     # edit unrelated to the interrupted run
       git stash push -u             # if anything there is worth keeping
       git rebase --abort            # if a rebase is in progress
       git reset --hard backup/<branch>-pre-finalize   # then re-run"""

HALT_DIRTY_FOLD = """\
Error: the working tree is not clean, and the dirty paths are /hex-review's
       fold write: `<spec-path>` (the resolved spec) and `<plan-path>`
       (the `Folded:` receipt).
Fix:   git add <spec-path> <plan-path>
       git commit -m "docs(spec): fold back the approved deltas"   # then re-run"""

HALT_NO_COMMITS = """\
Error: `<branch>` has no commits that `<target>` lacks — there is nothing to
       recompose and nothing to open a pull request for.
Fix:   git log --oneline <target>..<branch>   # confirm it is empty, then
                                              # commit the work, or switch to
                                              # the branch that carries it"""

HALT_SATELLITE = """\
Error: this repo is a federation satellite (key `mirror`) for active
       plan(s) `acme-lib-v050`; /hex-finalize is single-repo, and this
       branch may be a row in the lead's `Repos:` ledger.
Fix:   finalize this branch by hand — the recomposition and the push are
       yours until federated finalize exists. Keep a backup ref before
       the rewrite and pin your own `--force-with-lease`. Do not re-run
       from the lead; that finalizes the lead's own branch, not this one."""

HALT_FETCH_FAILED = """\
Error: the pre-flight fetch of `<remote>/<branch>` and `<remote>/<target>`
       failed: <transport error>. With no fetched target there is nothing
       trustworthy to rebase onto.
Fix:   restore remote access, then re-run. The local target ref is not a
       fallback — a stale base publishes commits the remote has never seen."""

HALT_PIN_NOT_ANCESTOR = """\
Error: the fetched tip of `<remote>/<branch>` (<pinned-sha>) is not an
       ancestor of `<branch>` (<local-sha>). This checkout has not
       integrated what the remote already carries, so a force-push would
       discard it.
Fix:   git log --oneline <branch>..<remote>/<branch>   # exactly what is at risk
       # someone else's work → reconcile by hand, then re-run
       # work this checkout lost track of (fresh clone, hard reset, dropped
       #   reflog) → establish integration locally, e.g.
       #   git rebase <remote>/<branch>, then re-run
       # never force past this halt"""


def sub(block, **kv):
    for k, v in kv.items():
        block = block.replace("<%s>" % k, v)
    return block


def full(res):
    return res["halt"]["error"] + "\n" + res["halt"]["fix"]


# --- CLI (one per verb family, through the binary) --------------------------------------------------------

def cli(hex_run, repo, *args):
    return hex_run("--root", repo.path, "finalize", *args)


def test_cli_preflight_json(repo, remote, hex_run):
    code, data, out, _ = cli(hex_run, repo, "preflight", "--json")
    assert code == 1 and data["ok"] is False and data["command"] == "finalize preflight"
    assert data["halt"]["id"] == "on-target" and out.count("\n{") == 0 and out.lstrip().startswith("{")
    feature(repo)
    code, data, _, _ = cli(hex_run, repo, "preflight", "--json")
    assert code == 0 and data["ok"] is True and data["target"] == "main"


def test_cli_preflight_text_prints_error_and_fix(repo, remote, hex_run):
    code, _, out, _ = cli(hex_run, repo, "preflight")
    assert code == 1 and "Error:" in out and "Fix:" in out


def test_cli_preflight_bad_target_exits_2(repo, remote, hex_run):
    feature(repo)
    code, data, _, _ = cli(hex_run, repo, "preflight", "--target=--evil", "--json")
    assert code == 2


def test_cli_arm_and_inert_json(repo, hex_run):
    feature(repo)
    code, data, _, _ = cli(hex_run, repo, "arm", "--json")
    assert code == 0 and data["command"] == "finalize arm" and data["ref"] == "backup/feat-pre-finalize"
    code, data, _, _ = cli(hex_run, repo, "arm", "--json")
    assert code == 1 and data["halt"]["id"] == "armed-exists"
    code, data, _, _ = cli(hex_run, repo, "inert", "--json")
    assert code == 0 and data["changed"] is True and data["command"] == "finalize inert"


def test_cli_route_json(repo, remote, hex_run):
    feature(repo)
    code, data, _, _ = cli(hex_run, repo, "route", "--json")
    assert code == 0 and data["start"] == "PREFLIGHT" and data["command"] == "finalize route"


def test_cli_forge_json(repo, remote, fake_forge, hex_run):
    forge_repo(repo, remote, fake_forge)
    code, data, _, _ = cli(hex_run, repo, "forge", "--json")
    assert code == 0 and data["command"] == "finalize forge" and data["forge"]["forge"] == "github"
    assert data["probe"]["authenticated"] is True
    assert data["commands"]["pr-ready"][:3] == ["gh", "pr", "ready"]
    assert "reads" not in data


def test_cli_forge_reads(repo, remote, fake_forge, hex_run):
    forge_repo(repo, remote, fake_forge)
    feature(repo)
    pr(fake_forge, base="main", draft=True)
    fake_forge.respond("gh", ["api", "repos/{owner}/{repo}/rules/branches/main"], stdout="[]")
    fake_forge.respond("gh", ["api", "repos/{owner}/{repo}"], stdout=json.dumps({"allow_squash_merge": True}))
    code, data, _, _ = cli(hex_run, repo, "forge", "--reads", "--json")
    assert code == 0
    assert data["reads"]["pr"]["number"] == 3
    assert data["reads"]["required_checks"]["state"] == "unknown"
    assert data["reads"]["merge_strategy"]["value"] == ["squash"]
    assert data["reads"]["protection"]["state"] == "unknown"
    writes = [c for c in fake_forge.calls("gh") if c["args"][:2] in (["pr", "create"], ["pr", "ready"], ["pr", "edit"],
                                                                      ["workflow", "run"])]
    assert writes == []


def test_cli_forge_text_quotes_every_argv_element(repo, remote, fake_forge, hex_run):
    forge_repo(repo, remote, fake_forge)
    feature(repo, "feat$(x)")
    code, _, out, _ = cli(hex_run, repo, "forge")
    assert code == 0
    assert "pr-view: gh pr view 'feat$(x)' --json " in out
    assert "workflow-dispatch: gh workflow run '<workflow>' --ref 'feat$(x)'" in out


def test_cli_forge_without_a_forge(repo, hex_run):
    code, data, _, _ = cli(hex_run, repo, "forge", "--json")
    assert code == 0 and data["forge"]["forge"] == "none" and data["commands"] == {}


def test_cli_git_refusal_exits_2_with_one_json_object(repo, hex_run):
    feature(repo)
    code, data, out, _ = cli(hex_run, repo, "git", "--json", "--", "merge", "main")
    assert code == 2 and data["ok"] is False and data["command"] == "finalize git" and data["refused"]
    code, data, _, _ = cli(hex_run, repo, "git", "--json", "--", "push", "--force", "origin", "feat")
    assert code == 2


def test_cli_git_pass_through_json_and_text(repo, hex_run):
    base = repo.sha()
    feature(repo)
    code, data, _, _ = cli(hex_run, repo, "git", "--json", "--", "reset", "--soft", base)
    assert code == 0 and data["ok"] is True and data["exit"] == 0
    code, data, _, _ = cli(hex_run, repo, "git", "--json", "--", "reset", "--soft", "nope")
    assert code == 1 and data["git_exit"] != 0 and "nope" in data["stderr"]
    code, _, out, err = cli(hex_run, repo, "git", "--", "reset", "--soft", base)
    assert code == 0


def test_cli_git_push_updates_the_bare_origin(repo, remote, hex_run):
    feature(repo)
    sha = repo.sha()
    code, data, _, _ = cli(hex_run, repo, "git", "--json", "--", "push", "--force-with-lease=feat:", "origin",
                           sha + ":refs/heads/feat")
    assert code == 0 and data["ok"], data
    assert subprocess.run(["git", "-C", str(remote), "rev-parse", "feat"], capture_output=True, text=True, encoding="utf-8").stdout.strip() == sha
