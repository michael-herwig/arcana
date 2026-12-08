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
RULES = (HEX_DIR / "hex-loop" / "assets" / "goal-prompt.md").resolve()
VERSION = re.search(r'^version = "([^"]+)"', (HEX_DIR.parent / "Cargo.toml").read_text(encoding="utf-8"), re.M).group(1)
COMPILED = "Bash(ocx package exec ocx.sh/arcana/hex:%s -- hex *)" % VERSION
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

## Autonomy

- Granted acts (authority: the pasted prompt): deploy-to-prod-now

## Context

None.
"""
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


def test_render_guard_carrier_is_the_bare_pointer(g, hex_run):
    code, d = run(hex_run, g, "render", GOAL, "--carrier", "guard")
    assert code == 0 and not d["paste"].startswith("/goal") and "Done when" not in d["paste"]
    assert len(d["paste"].splitlines()) == 6


def test_render_auto_without_guard_is_goal(g, hex_run):
    code, d = run(hex_run, g, "render", GOAL)
    assert code == 0 and d["carrier"] == "goal" and d["carrier_source"] == "guard-not-armed"


def test_render_withhold(g, hex_run):
    code, d = run(hex_run, g, "render", GOAL, "--withhold", "pr")
    assert code == 0 and "one PR" not in d["paste"] and "draft → ready" not in d["paste"]
    assert "force-push with lease" in d["paste"]
    args = []
    for act in ("force-push", "pr", "ready", "dispatch"):
        args += ["--withhold", act]
    code, d = run(hex_run, g, "render", GOAL, *args)
    assert code == 0 and "(never through a sub-orchestrator): none." in d["paste"]


def test_render_over_limit_refuses_with_the_count(g, hex_run):
    code, d, out, err = hex_run("--root", g.path, "goal", "render", GOAL, "--limit", "100", cwd=g.path)
    assert code == 1 and "/100 characters (grants 4)" in out and "Autonomous goal loop" not in out


@pytest.mark.parametrize("extra", [["--branch", "bad branch"], ["--branch", "x" * 101], ["--branch", "a..b"],
                                   ["--grant", "two\nlines"]])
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


def accept(hex_run, g, *ids):
    """Record the human's answer (the ids selected) the way the skill does before it prints the paste."""
    code, d = run(hex_run, g, "needs", GOAL, "--select", *ids, "--record") if ids else \
        run(hex_run, g, "needs", GOAL, "--record")
    assert code == 0, d
    return d


def test_unprotect_removes_the_containing_default(g, hex_run):
    ci_repo(g)
    accept(hex_run, g, "ci:.github/workflows/")
    code, d = run(hex_run, g, "start", GOAL, "--unprotect", ".github/workflows/ci.yml")
    assert code == 0 and d["unprotected"] == [".github/workflows/"]
    s = session(g)
    assert ".github/workflows/" not in s["protected"] and ".gitlab-ci.yml" in s["protected"]
    assert s["unprotected"] == [".github/workflows/"]


@pytest.mark.parametrize("path", ["tests/", "test.sh", "src/other.py", ".circleci/"])
def test_unprotect_refuses_protected_entries_and_unknown_paths(g, hex_run, path):
    ci_repo(g)
    code, d = run(hex_run, g, "start", GOAL, "--unprotect", path)
    assert code == 1 and not d["ok"] and not session_path(g).exists()


def test_unprotect_refuses_a_default_the_goal_file_also_names(g, hex_run):
    ci_repo(g)
    g.commit({GOAL: GOAL_TEXT.replace("Protected: `test.sh`", "Protected: .gitlab-ci.yml, `test.sh`")}, "chore: own")
    assert run(hex_run, g, "start", GOAL, "--unprotect", ".gitlab-ci.yml")[0] == 1


def test_unprotect_survives_a_rerun(g, hex_run):
    ci_repo(g)
    accept(hex_run, g, "ci:.gitlab-ci.yml")
    assert run(hex_run, g, "start", GOAL, "--unprotect", ".gitlab-ci.yml")[0] == 0
    code, d = run(hex_run, g, "start", GOAL, "--rebind", sid="S2")
    s = session(g)
    assert code == 0 and s["unprotected"] == [".gitlab-ci.yml"] and ".gitlab-ci.yml" not in s["protected"]
    assert ".github/workflows/" in s["protected"]


def test_render_puts_unprotect_on_the_start_line(g, hex_run):
    code, d = run(hex_run, g, "render", GOAL, "--grant", "you may change the CI workflows",
                  "--unprotect", ".github/workflows/")
    assert code == 0 and "goal start %s --unprotect .github/workflows/" % GOAL in d["paste"]
    assert run(hex_run, g, "render", GOAL, "--unprotect", "a b")[0] == 1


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


# --- needs: the permission preflight ----------------------------------------------

CI_GOAL = GOAL_TEXT.replace("- [ ] --shout prints upper case", "- [ ] .github/workflows/ci.yml runs the shout test")


def items(d, group):
    return {i["id"]: i for i in d[group]}


def test_needs_marks_a_ci_path_the_criteria_name_as_needed(g, hex_run):
    ci_repo(g)
    g.commit({GOAL: CI_GOAL}, "chore: ci goal")
    code, d = run(hex_run, g, "needs", GOAL)
    gr = items(d, "grants")
    assert gr["ci:.github/workflows/"]["need"] == "needed" and gr["ci:.github/workflows/"]["recommended"]
    assert gr["ci:.gitlab-ci.yml"]["need"] == "protected"
    assert gr["ci:.github/workflows/"]["state"] == "withheld"  # naming a path grants nothing


def test_needs_the_ci_editable_hint_only_preselects(g, hex_run):
    ci_repo(g)
    code, d = run(hex_run, g, "needs", GOAL, "--ci-editable")
    gr = items(d, "grants")
    assert all(gr[i]["need"] == "needed" and gr[i]["recommended"] and gr[i]["state"] == "withheld"
               for i in gr if i.startswith("ci:"))
    assert d["grants"] and "answer" not in d


def test_needs_flags_shape_the_grant_states(g, hex_run):
    code, d = run(hex_run, g, "needs", GOAL, "--withhold", "pr", "--issues", "--local-grant", "scratch in .tmp/",
                  "--grant", "push to origin")
    gr = items(d, "grants")
    assert gr["act:pr"]["state"] == "withheld" and gr["act:ready"]["state"] == "withheld"
    assert not gr["act:pr"]["ask"] and gr["act:force-push"]["ask"]
    assert gr["issues"]["state"] == "granted" and gr["local:1"]["text"] == "scratch in .tmp/"
    assert gr["words:1"]["ask"] is False and "push to origin" in gr["words:1"]["label"]


def test_needs_answer_maps_onto_render_flags(g, hex_run):
    ci_repo(g)
    code, d = run(hex_run, g, "needs", GOAL, "--local-grant", "scratch in .tmp/", "--grant", "stay on main only",
                  "--select", "act:force-push", "act:pr", "issues", "local:1", "ci:.github/workflows/")
    a = d["answer"]
    assert code == 0 and a["unprotect"] == [".github/workflows/"]
    ra = a["render_args"]
    assert ra[:4] == ["--withhold", "ready", "--withhold", "dispatch"]
    for flag in (["--issues"], ["--local-grant", "scratch in .tmp/"], ["--grant", "stay on main only"],
                 ["--unprotect", ".github/workflows/"]):
        assert any(ra[i:i + len(flag)] == flag for i in range(len(ra))), flag
    sentence = ra[ra.index("--unprotect") - 1]
    assert ".github/workflows/" in sentence and "human chose" in sentence
    assert not session_path(g).parent.joinpath("goal-needs.json").exists()  # no --record, no write


def test_needs_answer_turns_missing_client_items_into_stops_and_apply_ids(g, hex_run):
    code, d = run(hex_run, g, "needs", GOAL, "--select", "allow-rule")
    a = d["answer"]
    assert a["apply"] == ["allow-rule"] and "commit" not in a["apply"]
    assert a["render_args"].count("--stop") == len(a["stops"]) and "git add and git commit" in a["stops"]
    assert "running the hex spine" not in a["stops"]


def test_needs_refuses_an_option_that_is_not_offered(g, hex_run):
    for bad in ("act:nothing", "words:1", "ci:.github/workflows/"):
        code, d = run(hex_run, g, "needs", GOAL, "--grant", "x", "--select", bad)
        assert code == 1 and "not an option" in d["error"] and d["fix"]
    code, d = run(hex_run, g, "needs", GOAL, "--withhold", "dispatch", "--select", "act:dispatch")
    assert code == 1


def test_a_synthetic_or_empty_answer_withholds_everything(g, hex_run):
    ci_repo(g)
    d = accept(hex_run, g)  # --record with no --select: a failed, empty or synthetic question result
    a = d["answer"]
    assert a["selected"] == [] and a["unprotect"] == [] and a["apply"] == []
    assert "--issues" not in a["render_args"] and "--unprotect" not in a["render_args"]
    withheld = [a["render_args"][i + 1] for i, x in enumerate(a["render_args"]) if x == "--withhold"]
    assert withheld == ["force-push", "pr", "ready", "dispatch"]
    code, r = run(hex_run, g, "render", GOAL, *a["render_args"])
    assert code == 0 and "(never through a sub-orchestrator): none." in r["paste"]
    assert "Withheld by this paste" in r["paste"] and "changes to CI configuration." in r["paste"]
    assert "--unprotect" not in r["paste"] and "This run will stop and ask at: running the hex spine" in r["paste"]
    assert json.loads((session_path(g).parent / "goal-needs.json").read_text())["unprotect"] == []


def test_render_lists_granted_and_withheld_under_one_heading(g, hex_run):
    code, d = run(hex_run, g, "render", GOAL, "--withhold", "dispatch", "--issues", "--grant", "CI ok",
                  "--unprotect", ".github/workflows/", "--stop", "git add and git commit", "--carrier", "guard")
    ln = d["paste"].splitlines()
    assert code == 0 and ln[2] == "Permissions of this run, granted and withheld:"
    assert ln[3].startswith("Granted by this paste") and ln[4].startswith("Withheld by this paste")
    assert "dispatching release-grade workflows" in ln[4] and "opening issues" not in ln[4]
    assert "outside .github/workflows/" in ln[4] and ln[4].endswith("This run will stop and ask at: git add and git commit.")


def test_render_refuses_a_control_character_in_a_stop(g, hex_run):
    assert run(hex_run, g, "render", GOAL, "--stop", "a\nb")[0] == 1


def test_start_refuses_a_wider_unprotect_than_the_recorded_answer(g, hex_run):
    ci_repo(g)
    code, d = run(hex_run, g, "start", GOAL, "--unprotect", ".github/workflows/")  # nothing recorded
    assert code == 1 and "not accepted" in d["error"] and "--record" in d["fix"] and not session_path(g).exists()
    accept(hex_run, g, "ci:.gitlab-ci.yml")
    assert run(hex_run, g, "start", GOAL, "--unprotect", ".github/workflows/")[0] == 1
    assert run(hex_run, g, "start", GOAL, "--unprotect", ".gitlab-ci.yml")[0] == 0
    assert run(hex_run, g, "start", GOAL, "--rebind", "--unprotect", ".gitlab-ci.yml", sid="S2")[0] == 0
    # a record for another goal file accepts nothing here
    other = ".agents/goals/other.md"
    g.commit({other: GOAL_TEXT}, "chore: other")
    code, d = run(hex_run, g, "needs", other, "--select", "ci:.github/workflows/", "--record")
    assert code == 0
    assert run(hex_run, g, "start", GOAL, "--unprotect", ".github/workflows/", "--rebind", sid="S3")[0] == 1


def test_apply_refuses_an_unknown_id_and_writes_nothing(g, hex_run):
    for bad in ("act:pr", "mode", "guard", "ci:.github/workflows/", "settings"):
        code, d = run(hex_run, g, "needs", GOAL, "--apply", "allow-rule", bad)
        assert code == 1 and not d["ok"] and d["fix"]
        assert not (g.path / ".claude" / "settings.local.json").exists()


def test_apply_refuses_bad_settings_and_a_symlink_out(g, hex_run, tmp_path):
    g.write(".claude/settings.local.json", "{not json")
    code, d = run(hex_run, g, "needs", GOAL, "--apply", "allow-rule")
    assert code == 1 and "not valid JSON" in d["error"]
    assert (g.path / ".claude/settings.local.json").read_text() == "{not json"
    (g.path / ".claude" / "settings.local.json").unlink()
    outside = tmp_path / "outside.json"
    outside.write_text("{}")
    (g.path / ".claude" / "settings.local.json").symlink_to(outside)
    code, d = run(hex_run, g, "needs", GOAL, "--apply", "allow-rule")
    assert code == 1 and "outside the project root" in d["error"] and outside.read_text() == "{}"


def test_check_fails_for_a_missing_permission_unless_the_answer_accepted_the_stop(g, hex_run):
    code, d = run(hex_run, g, "needs", GOAL, "--check")
    assert code == 1 and "allow-rule" in d["check"]["failed"] and "commit" in d["check"]["failed"]
    accept(hex_run, g)  # everything declined: each missing item is a recorded stop
    code, d = run(hex_run, g, "needs", GOAL, "--check")
    assert code == 0 and d["check"]["failed"] == []


def test_needs_text_output_lists_every_item(g, hex_run):
    code, d, out, err = hex_run("--root", g.path, "goal", "needs", GOAL, cwd=g.path)
    assert code == 0 and "grants:" in out and "client:" in out and "- act:force-push [granted] recommended" in out
    assert "    risk: " in out and "    how: " in out
