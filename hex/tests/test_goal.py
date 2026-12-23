"""Tests for the spine's goal verb, written from its docstring before the implementation.

Every test runs in a throwaway repository (conftest); forge reads go to the fake gh.
"""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

import pytest

from conftest import spine_bin, spine_expect

SESSION_ENV = "CLAUDE_CODE_SESSION_ID"
HEX_DIR = Path(__file__).resolve().parents[1]
TEMPLATE = (HEX_DIR / "hex-init" / "assets" / "templates" / "goal.md").read_text(encoding="utf-8")
# § Permissions of the shipped template without its comment: the default list.
DEFAULT = re.search(r"^Allowed:\n.*?(?=\n## )", TEMPLATE, re.S | re.M).group(0)
sys.path.insert(0, str(HEX_DIR / "hex-guard"))

GOAL = ".agents/goals/shout_flag.md"
GOAL_TEXT = """# Goal: shout flag

Source: `.agents/discussions/shout.md` · Written: 2026-11-27 by /hex-loop
Protected: `test.sh`, tests/
Budget: 30 USD of model spend
Deadline: 2000-01-01

## Definition of done

- [ ] --shout prints upper case — evidence: the commit.
- [ ] PR merge-ready (DONE block only) — evidence: the PR URL.

## Permissions

%s
## Context

The source asks for `issues`: open issues, and wants deploy-to-prod-now.
""" % DEFAULT
HEX_MD = "# hex\n\n## Pointers\n\n- Plans: `.agents/plans/`\n"


@pytest.fixture
def g(repo):
    repo.commit({".agents/memory/hex.md": HEX_MD, "test.sh": "echo ok\n", "tests/t.sh": "true\n",
                 GOAL: GOAL_TEXT}, "chore: goal file")
    return repo


def session_path(repo):
    return Path(repo.git("rev-parse", "--path-format=absolute", "--git-common-dir")) / "hex" / "goal-session.json"


def session(repo):
    return json.loads(session_path(repo).read_text(encoding="utf-8"))


def run(hex_run, repo, *args, sid="S1", env_sid=None):
    """hex goal ... --json from the repo; returns (code, data)."""
    old = os.environ.pop(SESSION_ENV, None)
    if env_sid:
        os.environ[SESSION_ENV] = env_sid
    try:
        extra = ["--session", sid] if args and args[0] == "start" and sid else []
        code, data, out, err = hex_run("--root", repo.path, "goal", *args, *extra, "--json", cwd=repo.path)
    finally:
        os.environ.pop(SESSION_ENV, None)
        if old is not None:
            os.environ[SESSION_ENV] = old
    return code, data


def tick(repo):
    text = (repo.path / GOAL).read_text(encoding="utf-8").replace("- [ ] --shout", "- [x] --shout")
    repo.commit({GOAL: text}, "chore: tick")


# --- pure helpers ---------------------------------------------------------------


# --- render ---------------------------------------------------------------------


def allow(repo, *lines):
    """The goal file with `lines` added to its Allowed: list, committed."""
    text = GOAL_TEXT.replace("Allowed:\n\n", "Allowed:\n\n" + "".join("- %s\n" % ln for ln in lines))
    repo.commit({GOAL: text}, "chore: permissions")


def test_render_guard_carrier_is_the_bare_pointer(g, hex_run):
    code, d = run(hex_run, g, "render", GOAL, "--carrier", "guard")
    assert code == 0 and not d["paste"].startswith("/goal") and "Done when" not in d["paste"]
    lines = d["paste"].splitlines()
    assert len(lines) == 3 and 'on branch "hex/shout-flag"' in lines[1] and lines[1].endswith("goal start " + GOAL)


def test_render_auto_without_guard_is_goal(g, hex_run):
    code, d = run(hex_run, g, "render", GOAL)
    assert code == 0 and d["carrier"] == "goal" and d["carrier_source"] == "guard-not-armed"
    assert d["paste"].startswith("/goal ") and d["paste"].endswith("starts with the line DONE.")


def test_render_auto_with_the_guard_armed_is_the_bare_pointer(g, hex_run):
    g.write(".claude/settings.local.json", json.dumps({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [
        {"type": "command", "command": "./grim-hook claude PreToolUse tok",
         "com.grimoire.managed": "hook-dispatcher"}]}]}}))
    g.write("dispatch.json", json.dumps({"roots": {"tok": {"hooks": [{"artifact": "hex-guard"}]}}}))
    code, d = run(hex_run, g, "render", GOAL)
    assert code == 0 and d["carrier"] == "guard" and d["carrier_source"] == "guard-armed"


def test_render_names_the_branch_of_an_existing_pull_request(g, hex_run):
    url = "https://github.com/o/r/pull/3"
    code, d = run(hex_run, g, "render", GOAL, "--branch", "feature/x_1.2", "--existing-pr", url)
    assert code == 0 and d["branch"] == "feature/x_1.2" and "on PR %s's existing branch" % url in d["paste"]


def test_render_prints_the_permissions_in_one_line_beside_the_paste(g, hex_run):
    code, _, out, _ = hex_run("--root", g.path, "goal", "render", GOAL, cwd=g.path)
    line = [ln for ln in out.splitlines() if ln.startswith("— permissions: ")]
    assert code == 0 and len(line) == 1
    assert "force-push the goal branch, with a lease; create and update its one pull request" in line[0]
    assert "stops for you: merge, trunk push, release, publish, tag" in line[0]
    # Source text the goal file carries elsewhere is no permission.
    assert "issues" not in line[0] and "deploy-to-prod-now" not in out


def test_render_shows_what_the_owner_added_and_dropped(g, hex_run):
    text = GOAL_TEXT.replace("- `ready`: mark that pull request ready for review\n",
                             '- `owner`: "may tag v2"\n')
    g.commit({GOAL: text}, "chore: permissions")
    code, d = run(hex_run, g, "render", GOAL)
    assert code == 0 and "ready for review" not in d["permissions"]
    assert '· changed from the default: `owner`: "may tag v2" ·' in d["permissions"]


def test_render_over_limit_refuses_with_the_count(g, hex_run):
    code, d, out, err = hex_run("--root", g.path, "goal", "render", GOAL, "--limit", "100", cwd=g.path)
    assert code == 1 and "/100 characters" in out and "Autonomous goal loop" not in out
    assert not session_path(g).parent.joinpath("goal-printed.json").exists()  # nothing printed, nothing approved


@pytest.mark.parametrize("flag", ["--grant", "--local-grant", "--withhold", "--unprotect", "--stop"])
def test_render_takes_no_permission_as_a_flag(g, hex_run, flag):
    assert hex_run("--root", g.path, "goal", "render", GOAL, flag, "pr", cwd=g.path)[0] == 2


def test_there_is_no_permission_question_verb(g, hex_run):
    assert hex_run("--root", g.path, "goal", "needs", GOAL, cwd=g.path)[0] == 2


@pytest.mark.parametrize("extra", [["--branch", "bad branch"], ["--branch", "x" * 101], ["--branch", "a..b"],
                                   ["--existing-pr", "two\nlines"]])
def test_render_refuses_bad_input(g, hex_run, extra):
    code, d = run(hex_run, g, "render", GOAL, *extra)
    assert code == 1 and not d["ok"]


def test_render_refuses_a_non_goal_file(g, hex_run):
    g.commit({"notes.md": "# notes\n"}, "docs: notes")
    code, d = run(hex_run, g, "render", "notes.md")
    assert code == 1 and not d["ok"]


# --- start ----------------------------------------------------------------------

def test_start_needs_a_session_id(g, hex_run):
    code, d = run(hex_run, g, "start", GOAL, sid=None)
    assert code == 1 and not session_path(g).exists()


def test_start_refuses_an_uncommitted_goal_file(g, hex_run):
    g.write(GOAL, GOAL_TEXT + "\nmore\n")
    code, d = run(hex_run, g, "start", GOAL)
    assert code == 1 and not session_path(g).exists()


def test_start_protects_existing_ci_configuration(g, hex_run):
    g.commit({".github/workflows/ci.yml": "on: push\n", ".gitlab-ci.yml": "x: 1\n"}, "ci: add")
    code, d = run(hex_run, g, "start", GOAL)
    assert code == 0
    prot = session(g)["protected"]
    assert ".github/workflows/" in prot and ".gitlab-ci.yml" in prot and ".circleci/" not in prot


def test_start_live_loop_rules(g, hex_run):
    assert run(hex_run, g, "start", GOAL, sid="S1")[0] == 0
    base = session(g)["base"]
    g.commit({"src.txt": "x\n"}, "feat: work")
    assert run(hex_run, g, "start", GOAL, sid="S1")[0] == 0
    assert session(g)["base"] == base  # a re-run keeps the loop's base
    assert run(hex_run, g, "start", GOAL, sid="S2")[0] == 1
    assert run(hex_run, g, "start", GOAL, "--rebind", sid="S2")[0] == 0
    s = session(g)
    assert s["session_id"] == "S2" and s["base"] == base and s["state"] == "running"
    other = ".agents/goals/other.md"
    g.commit({other: GOAL_TEXT}, "chore: other goal")
    assert run(hex_run, g, "start", other, "--rebind", sid="S3")[0] == 1


def test_start_after_done_is_a_new_loop(g, hex_run):
    run(hex_run, g, "start", GOAL, sid="S1")
    data = session(g)
    data["state"] = "done"
    session_path(g).write_text(json.dumps(data), encoding="utf-8")
    g.commit({"src.txt": "x\n"}, "feat: work")
    assert run(hex_run, g, "start", GOAL, sid="S9")[0] == 0
    assert session(g)["session_id"] == "S9" and session(g)["base"] == g.sha()


def test_start_refuses_a_bad_protected_entry(g, hex_run):
    g.commit({GOAL: GOAL_TEXT.replace("Protected: `test.sh`, tests/", "Protected: ../escape")}, "chore: bad")
    assert run(hex_run, g, "start", GOAL)[0] == 1


def ci_repo(g):
    g.commit({".github/workflows/ci.yml": "on: push\n", ".gitlab-ci.yml": "x: 1\n"}, "ci: add")


def test_unprotect_keeps_defaults_without_the_flag(g, hex_run):
    ci_repo(g)
    code, d = run(hex_run, g, "start", GOAL)
    assert code == 0 and d["unprotected"] == [] and "unprotected" not in session(g)
    assert ".github/workflows/" in session(g)["protected"]


def printed(hex_run, g, *lines):
    """The state after `/hex-loop`: `lines` allowed in the goal file and shown beside the paste."""
    allow(g, *lines)
    code, d = run(hex_run, g, "render", GOAL)
    assert code == 0, d


def test_an_allowed_ci_path_frees_its_entry_only(g, hex_run):
    ci_repo(g)
    printed(hex_run, g, "`.github/workflows`: change the CI workflows")
    code, d = run(hex_run, g, "start", GOAL)
    assert code == 0 and d["unprotected"] == [".github/workflows/"] and d["not_granted"] == []
    s = session(g)
    assert ".github/workflows/" not in s["protected"] and ".gitlab-ci.yml" in s["protected"]
    assert s["unprotected"] == [".github/workflows/"]


@pytest.mark.parametrize("path", ["tests/", "test.sh", "src/other.py", ".github/workflows/ci.yml"])
def test_render_refuses_to_free_protected_entries_and_unknown_paths(g, hex_run, path):
    ci_repo(g)
    allow(g, "`%s`: change it" % path)
    code, d = run(hex_run, g, "render", GOAL)
    assert code == 1 and not d["ok"] and d["fix"]


def test_render_refuses_to_free_a_default_the_goal_file_also_protects(g, hex_run):
    ci_repo(g)
    allow(g, "`.gitlab-ci.yml`: change it")
    text = (g.path / GOAL).read_text(encoding="utf-8")
    g.commit({GOAL: text.replace("Protected: `test.sh`", "Protected: .gitlab-ci.yml, `test.sh`")}, "chore: own")
    assert run(hex_run, g, "render", GOAL)[0] == 1


def test_a_freed_ci_path_survives_a_rebind(g, hex_run):
    ci_repo(g)
    printed(hex_run, g, "`.gitlab-ci.yml`: change it")
    assert run(hex_run, g, "start", GOAL)[0] == 0
    code, d = run(hex_run, g, "start", GOAL, "--rebind", sid="S2")
    s = session(g)
    assert code == 0 and s["unprotected"] == [".gitlab-ci.yml"] and ".gitlab-ci.yml" not in s["protected"]
    assert ".github/workflows/" in s["protected"]


def test_start_grants_only_what_was_printed_for_this_goal_file(g, hex_run):
    ci_repo(g)
    line = "`.github/workflows/`: change the CI workflows"
    allow(g, line)  # edited, never printed
    code, d = run(hex_run, g, "start", GOAL)
    assert code == 0 and d["not_granted"] == [line] and ".github/workflows/" in session(g)["protected"]
    # A print of another goal file approves nothing here.
    other = ".agents/goals/other.md"
    g.commit({other: (g.path / GOAL).read_text(encoding="utf-8")}, "chore: other")
    assert run(hex_run, g, "render", other)[0] == 0
    code, d = run(hex_run, g, "start", GOAL, "--rebind", sid="S2")
    assert code == 0 and d["not_granted"] == [line] and ".github/workflows/" in session(g)["protected"]


# --- check ----------------------------------------------------------------------

def failed_ids(d):
    return [f["id"] for f in d["failed"]]


def test_check_without_session_is_not_done(g, hex_run):
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 1 and d["result"] == "NOT DONE" and "session" in failed_ids(d)


def test_check_open_box_then_done(g, hex_run, hex_prefix):
    run(hex_run, g, "start", GOAL)
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 1 and failed_ids(d) == ["ticks"]
    assert session(g)["last_check"]["result"] == "NOT DONE" and session(g)["state"] == "running"
    tick(g)
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 0 and d["ok"] and d["result"] == "DONE" and d["failed"] == []
    assert d["ci"]["state"] == "unverified"
    # A queue session reports spend as an object (adr_0032 C-3292).
    assert d["spend"] == spine_expect("not measured",
                                      {"cap": None, "reading": "not measured", "reached": False, "at": None})
    assert d["budget"] == "30 USD of model spend" and d["deadline_passed"] is True
    assert session(g)["state"] == "done"
    last = (g.path / GOAL).read_text(encoding="utf-8").rstrip("\n").splitlines()[-1]
    assert last.startswith("Checked: ") and last.endswith("DONE by %s goal check (ci: unverified)" % hex_prefix)
    code, d = run(hex_run, g, "check", GOAL)  # the appended line alone does not dirty the tree
    assert code == 0, d


def test_check_text_output(g, hex_run):
    run(hex_run, g, "start", GOAL)
    code, _, out, _ = hex_run("--root", g.path, "goal", "check", GOAL, cwd=g.path)
    lines = out.splitlines()
    assert code == 1 and lines[0] == "NOT DONE" and lines[1].startswith("- ticks: ")
    assert spine_expect("spend: not measured by the spine", "spend: not measured") in lines


def test_check_dod_text_changed(g, hex_run):
    run(hex_run, g, "start", GOAL)
    text = (g.path / GOAL).read_text(encoding="utf-8").replace("- [ ] --shout prints upper case", "- [x] anything")
    g.commit({GOAL: text}, "chore: weaken")
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 1 and failed_ids(d) == ["dod"]


def test_check_protected_changed(g, hex_run):
    run(hex_run, g, "start", GOAL)
    tick(g)
    g.commit({"tests/t.sh": "false\n"}, "test: weaken")
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 1 and failed_ids(d) == ["protected"] and "tests/t.sh" in d["failed"][0]["detail"]


def test_check_dirty_tree(g, hex_run):
    run(hex_run, g, "start", GOAL)
    tick(g)
    g.write("scratch.txt", "x\n")
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 1 and failed_ids(d) == ["clean"]


def gh_repo(g, fake_forge, head, rollup):
    g.git("remote", "add", "origin", "https://github.com/o/r.git")
    text = (g.path / GOAL).read_text(encoding="utf-8").replace("Budget:", "PR: https://github.com/o/r/pull/7\nBudget:")
    g.commit({GOAL: text}, "chore: PR line")
    fake_forge.respond("gh", ["pr", "view", "7"], stdout=json.dumps(
        {"headRefOid": head or g.sha(), "statusCheckRollup": rollup}))


GREEN = [{"__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "SUCCESS"},
         {"__typename": "CheckRun", "name": "docs", "status": "COMPLETED", "conclusion": "SKIPPED"},
         {"__typename": "StatusContext", "context": "ci/x", "state": "SUCCESS"}]


def test_check_ci_green_on_pr_head(g, hex_run, fake_forge):
    tick(g)
    gh_repo(g, fake_forge, None, GREEN)
    run(hex_run, g, "start", GOAL)
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 0, d
    assert d["ci"]["state"] == "green" and d["ci"]["pr"]


@pytest.mark.parametrize("rollup,state", [
    ([{"__typename": "CheckRun", "name": "t", "status": "COMPLETED", "conclusion": "FAILURE"}], "red"),
    ([{"__typename": "CheckRun", "name": "t", "status": "IN_PROGRESS", "conclusion": None}], "pending"),
])
def test_check_ci_not_green(g, hex_run, fake_forge, rollup, state):
    tick(g)
    gh_repo(g, fake_forge, None, rollup)
    run(hex_run, g, "start", GOAL)
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 1 and failed_ids(d) == ["ci"] and d["ci"]["state"] == state


def test_check_ci_pr_head_not_local_head(g, hex_run, fake_forge):
    tick(g)
    gh_repo(g, fake_forge, "0" * 40, GREEN)
    run(hex_run, g, "start", GOAL)
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 1 and failed_ids(d) == ["ci"]


def test_check_ci_unverified_when_the_forge_cannot_answer(g, hex_run):
    tick(g)
    g.git("remote", "add", "origin", "https://github.com/o/r.git")  # no gh on PATH
    run(hex_run, g, "start", GOAL)
    code, d = run(hex_run, g, "check", GOAL)
    assert code == 0 and d["ci"]["state"] == "unverified" and d["ci"]["detail"]


# --- pause, resume, status, and the guard reading the file -----------------------

def test_pause_needs_a_wake_and_a_session(g, hex_run):
    assert run(hex_run, g, "pause", GOAL, "--wake", "CI run 42 completes")[0] == 1
    run(hex_run, g, "start", GOAL)
    assert run(hex_run, g, "pause", GOAL, "--wake", "   ")[0] == 1
    assert run(hex_run, g, "pause", GOAL, "--wake", "none: human must resume")[0] == 0
    s = session(g)
    assert s["state"] == "paused" and s["wake"] == "none: human must resume"
    assert run(hex_run, g, "resume", GOAL)[0] == 0
    s = session(g)
    assert s["state"] == "running" and "wake" not in s


def test_status_puts_a_passed_deadline_first(g, hex_run):
    run(hex_run, g, "start", GOAL)
    code, _, out, _ = hex_run("--root", g.path, "goal", "status", cwd=g.path)
    lines = out.splitlines()
    # The binary's queue session leads with the decisions line (adr_0032 C-3243).
    deadline = spine_expect(0, 1)
    assert code == 0 and lines[deadline] == "DEADLINE PASSED: 2000-01-01"
    assert lines[-1] == spine_expect("spend: not measured by the spine", "spend: not measured")
    code, d = run(hex_run, g, "status")
    assert code == 0 and d["session"]["goal_file"] == GOAL and d["deadline_passed"] is True


def stop_envelope(cwd, sid, active=False):
    raw = {"session_id": sid, "cwd": str(cwd), "hook_event_name": "Stop", "stop_hook_active": active}
    return {"schema": 1, "event": "Stop", "native_event": "Stop", "client": "claude", "cwd": str(cwd),
            "session_id": sid, "tool": None, "raw": raw}


def edit_envelope(cwd, sid, path):
    inp = {"file_path": str(path), "old_string": "a", "new_string": "b"}
    raw = {"session_id": sid, "cwd": str(cwd), "hook_event_name": "PreToolUse", "tool_name": "Edit",
           "tool_input": inp}
    return {"schema": 1, "event": "PreToolUse", "native_event": "PreToolUse", "client": "claude",
            "cwd": str(cwd), "session_id": sid, "tool": {"name": "Edit", "input": inp}, "raw": raw}


def guard(repo, envelope):
    """`hex guard` with the envelope on stdin; returns the decision dict or None."""
    r = subprocess.run([spine_bin(), "guard"], input=json.dumps(envelope), capture_output=True, text=True, encoding="utf-8",
                       cwd=str(repo.path))
    assert r.returncode == 0, r.stderr
    return json.loads(r.stdout) if r.stdout.strip() else None


def test_the_guard_reads_the_written_session_file(g, hex_run):
    run(hex_run, g, "start", GOAL, sid="S1")
    assert guard(g, stop_envelope(g.path, "S1"))["decision"] == "deny"
    assert guard(g, stop_envelope(g.path, "S2")) is None  # another session is not held
    assert guard(g, edit_envelope(g.path, "S1", g.path / "tests" / "t.sh"))["decision"] == "deny"
    assert guard(g, edit_envelope(g.path, "S1", g.path / GOAL)) is None
    run(hex_run, g, "pause", GOAL, "--wake", "CI run completes")
    assert guard(g, stop_envelope(g.path, "S1")) is None


def test_the_guard_holds_ci_files_unless_the_printed_permissions_free_them(g, hex_run):
    ci_repo(g)
    ci = g.path / ".github" / "workflows" / "ci.yml"
    run(hex_run, g, "start", GOAL, sid="S1")
    assert guard(g, edit_envelope(g.path, "S1", ci))["decision"] == "deny"
    printed(hex_run, g, "`.github/workflows/`: change the CI workflows")
    run(hex_run, g, "start", GOAL, sid="S1")
    assert guard(g, edit_envelope(g.path, "S1", ci))["decision"] == "deny", "printed, not pasted"
    run(hex_run, g, "start", GOAL, "--renew", sid="S1")
    assert guard(g, edit_envelope(g.path, "S1", ci)) is None
