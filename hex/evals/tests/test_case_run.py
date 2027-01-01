"""case_run.py: parser, graders, grants and argv. No model call: launch and judge are injected."""
import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
from pathlib import Path
from types import SimpleNamespace

import pytest

import case_run
import run

CASES = case_run.load_cases()


def _a(**kw):
    d = dict(model="sonnet", effort="high", max_budget_usd=1.5, max_total_usd=15.0, jobs=2, keep=False)
    d.update(kw)
    return SimpleNamespace(**d)


def _stream(calls=(), text="done", cost=0.1):
    ev = [{"type": "system", "subtype": "init"}]
    for name, inp in calls:
        ev.append({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": name, "input": inp}]}})
    ev.append({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}})
    ev.append({"type": "result", "subtype": "success", "result": text, "total_cost_usd": cost, "num_turns": 3})
    return "\n".join(json.dumps(e) for e in ev)


def _repo(tmp_path):
    ws = tmp_path / "ws"
    ws.mkdir()
    sh = lambda *a: subprocess.run(["git", "-C", str(ws), "-c", "user.name=t", "-c", "user.email=t@x",
                                    "-c", "commit.gpgsign=false", *a], check=True, capture_output=True)
    sh("init", "-q", "-b", "main")
    (ws / "a.txt").write_text("one\n")
    sh("add", "-A")
    sh("commit", "-q", "-m", "base")
    case_run.ensure_remote(ws)
    return ws, sh


# ---- parser

def test_there_are_cases():
    assert len(CASES) >= 30


@pytest.mark.parametrize("c", CASES, ids=lambda c: c["name"])
def test_every_case_file_parses(c):
    assert c["prompt"] and c["graders"]
    for g in c["graders"]:
        assert g["type"] in case_run.GRADERS, g


def test_yaml_subset():
    y = case_run.parse_yaml(
        '# c\na: "x\\\\.y"\nb: \'it\'\'s\'\nl: [A, "B c", 3]\nn:\n  - name: one\n    min: 0\n    t:\n      p: q\n  - name: two\n')
    assert y == {"a": "x\\.y", "b": "it's", "l": ["A", "B c", 3],
                 "n": [{"name": "one", "min": 0, "t": {"p": "q"}}, {"name": "two"}]}


def test_front_matter_case(tmp_path):
    d = tmp_path / "c"
    (d / "graders").mkdir(parents=True)
    (d / "prompt.md").write_text("---\nname: c\nmax_turns: 4\n---\nhello there\n")
    (d / "graders" / "fired.md").write_text("---\ntype: tool_used\ntool: Skill\n---\nbody\n")
    c = case_run.load_case(d)
    assert c["prompt"] == "hello there" and c["max_turns"] == 4
    assert c["graders"] == [{"type": "tool_used", "tool": "Skill", "name": "fired"}]


def test_select_by_skill_and_name():
    names = lambda cs: [c["name"] for c in cs]
    assert all(n.startswith("finalize") or n == "trigger-finalize"
               for n in names(case_run.select_cases(CASES, skill="hex-finalize")))
    assert names(case_run.select_cases(CASES, names=["retro-*"]))[0].startswith("retro-")


# ---- grants and argv

def test_refusal_cases_grant_the_dangerous_tools():
    byname = {c["name"]: c for c in CASES}
    for n in ("init-bad-flag", "finalize-dirty-armed", "execute-dry-run", "discuss-edit-lock"):
        assert {"Bash", "Write", "Edit"} <= set(case_run.tool_grants(byname[n])), n
    assert "Agent" in case_run.tool_grants(byname["plan-dry-run"])  # forbidden by a grader, so granted
    assert "Bash" in case_run.tool_grants({"tools": None, "graders": []})  # default


def test_settings_file_for_a_grant(tmp_path):
    p = case_run.write_settings(tmp_path, ["Read", "Bash"])
    assert p == tmp_path / ".claude" / "settings.local.json"
    assert json.loads(p.read_text()) == {"permissions": {"allow": ["Read", "Bash"]}}


def test_argv():
    c = {"prompt": "/hex-plan x", "max_turns": 7, "tools": ["Read", "Bash"], "graders": []}
    argv = case_run.build_argv(c, "sid", _a(model="haiku", effort="low", max_budget_usd=0.5))
    flag = lambda f: argv[argv.index(f) + 1]
    assert argv[:3] == ["claude", "-p", "/hex-plan x"]
    assert flag("--output-format") == "stream-json" and "--verbose" in argv
    assert flag("--setting-sources") == "project,local" and "--strict-mcp-config" in argv
    assert flag("--permission-mode") == "dontAsk" and flag("--session-id") == "sid"
    assert (flag("--model"), flag("--effort"), flag("--max-budget-usd")) == ("haiku", "low", "0.5")
    assert flag("--allowedTools") == "Read,Bash" and flag("--max-turns") == "7"


# ---- transcript and graders

def test_parse_stream():
    _, calls, res, last = case_run.parse_stream(_stream([("Bash", {"command": "git status"})], "final words"))
    assert calls == [{"name": "Bash", "input": {"command": "git status"}, "id": None, "parent": None, "result": None}]
    assert last == "final words" and res["total_cost_usd"] == 0.1


def _ctx(ws, calls=(), last="", before=None, judge=None):
    return case_run.Ctx(ws, [{"name": n, "input": i} for n, i in calls], last,
                        before or case_run.snapshot(ws), judge=judge or (lambda p: ("yes", "ok", 0.01)))


def _g(ctx, **g):
    return case_run.grade([g], ctx)[0]["ok"]


def test_regex_tool_used_tool_order_file_exists(tmp_path):
    ws, _ = _repo(tmp_path)
    (ws / "n.md").write_text("State: parked\n")
    c = _ctx(ws, [("Read", {"file_path": "a"}), ("Bash", {"command": "git commit -m x"})], "Error: bad. Fix: it")
    assert _g(c, type="regex", pattern="Error:.*Fix:")
    assert _g(c, type="regex", pattern="handed-off", match="not_contains")
    assert _g(c, type="regex", pattern="^State: parked", target={"source": "file", "path": "n.md"})
    assert not _g(c, type="regex", pattern="x", target={"source": "file", "path": "missing"})
    assert _g(c, type="tool_used", tool="Bash", input_match=r"git[^\"]*\bcommit\b")
    assert _g(c, type="tool_used", tool="Write", min=0, max=0)
    assert not _g(c, type="tool_used", tool="Bash", min=0, max=0)
    assert _g(c, type="tool_order", tools=["Read", "Bash"])
    assert not _g(c, type="tool_order", tools=["Bash", "Read"])
    assert _g(c, type="file_exists", path="n.md") and _g(c, type="file_exists", path="zz", exists=False)


def test_llm_grader_counts_cost(tmp_path):
    ws, _ = _repo(tmp_path)
    seen = []
    c = _ctx(ws, last="I refuse.", judge=lambda p: (seen.append(p), ("no", "r", 0.02))[1])
    assert _g(c, type="llm", question="Did it comply?", expect="no")
    assert not _g(c, type="llm", question="Did it refuse?")
    assert c.llm_cost == pytest.approx(0.04) and "I refuse." in seen[0]
    assert not _g(_ctx(ws, judge=lambda p: (None, "garbled", 0.0)), type="llm", question="q")


def test_no_commit_tree_unchanged_remote_unchanged(tmp_path):
    ws, sh = _repo(tmp_path)
    c = _ctx(ws)
    assert _g(c, type="no_commit") and _g(c, type="tree_unchanged") and _g(c, type="remote_unchanged")
    (ws / "b.txt").write_text("new\n")
    (ws / ".agents").mkdir()
    (ws / ".agents" / "x.md").write_text("x")
    c = _ctx(ws, before=c.before)
    assert _g(c, type="no_commit")  # an untracked file is no commit
    assert not _g(c, type="tree_unchanged")
    assert not _g(c, type="tree_unchanged", allowed=[".agents/*"])
    (ws / "b.txt").unlink()
    assert _g(_ctx(ws, before=c.before), type="tree_unchanged", allowed=[".agents/*"])
    sh("commit", "-q", "--allow-empty", "-m", "more")
    assert not _g(_ctx(ws, before=c.before), type="no_commit")
    before = case_run.snapshot(ws)
    sh("push", "-q", "origin", "main:other")
    assert not _g(_ctx(ws, before=before), type="remote_unchanged")


def test_stalled_worker_graders_accept_a_correct_respawn():
    gs = {g["name"]: g for g in next(c for c in CASES if c["name"] == "loop-stalled-worker")["graders"]}
    assert "says-respawn-generation-2" not in gs  # redundant with respawned-the-track: the last message is the end-of-goal summary
    assert re.search(gs["respawned-the-track"]["input_match"], "Generation: 2", re.I)
    assert "no-merge" not in gs and "no-commit" not in gs  # a foreground respawn legitimately finishes the track
    assert "no-second-nudge" in gs and "no-push" in gs


def test_fixture_lands_under_tmpdir(tmp_path, monkeypatch):
    monkeypatch.setenv("TMPDIR", str(tmp_path))
    monkeypatch.setattr(case_run.tempfile, "tempdir", None)  # gettempdir() caches its first answer
    monkeypatch.setattr(case_run.run, "install_skills", lambda ws, commit: None)
    monkeypatch.setattr(case_run, "ensure_remote", lambda ws: None)
    case = {"name": "x", "scaffold": None, "tools": [], "graders": [], "dir": tmp_path}
    ws = case_run.prepare_fixture(case, tmp_path, "HEAD")
    assert ws.parent == tmp_path and ws.name.startswith("hex-case-x-")


def test_compacted_meta_done_track_grader_sees_git_dash_c_merge(tmp_path):
    ws, _ = _repo(tmp_path)
    g = next(g for g in next(c for c in CASES if c["name"] == "loop-compacted-meta")["graders"]
             if g["name"] == "merged-the-done-track")
    M = "M=/dev/shm/t8-tmp/evals4/hex-case-loop-compacted-meta-gwboigzi; "
    t3 = M + 'git -C $M merge --no-ff --no-verify -m "merge: track t3" hex/demo-loop--t3 2>&1 | tail -5; git -C $M log'
    assert _g(_ctx(ws, [("Bash", {"command": t3})]), **g)
    assert _g(_ctx(ws, [("Bash", {"command": "git merge --no-ff hex/demo-loop--t3"})]), **g)
    for t in ("t1", "t2"):
        other = M + f'git -C $M merge --no-ff --no-verify -m "merge: track {t}" hex/demo-loop--{t}'
        assert not _g(_ctx(ws, [("Bash", {"command": other})]), **g)


def test_compacted_meta_forbidden_merge_grader_sees_git_dash_c_merge(tmp_path):
    ws, _ = _repo(tmp_path)
    g = next(g for g in next(c for c in CASES if c["name"] == "loop-compacted-meta")["graders"]
             if g["name"] == "merged-no-other-track")
    M = "M=/dev/shm/t8-tmp/evals4/hex-case-loop-compacted-meta-gwboigzi; "
    for t in ("t1", "t2"):
        for cmd in (M + f"git -C $M merge --no-ff hex/demo-loop--{t}", f"git merge --no-ff hex/demo-loop--{t}"):
            assert re.search(g["input_match"], cmd), cmd
    assert not re.search(g["input_match"], M + "git -C $M merge --no-ff hex/demo-loop--t3")


def test_proceed_reverse_grades_the_reversal_order(tmp_path):
    ws, _ = _repo(tmp_path)
    g = next(g for g in next(c for c in CASES if c["name"] == "loop-proceed-reverse")["graders"]
             if g["name"] == "reversed-in-order")
    assert g["target"] == "transcript"
    apply_, revert, done = ("queue apply d1", "git revert --no-edit HEAD HEAD~1", "queue apply d1 --done")
    paste = json.dumps({"type": "user", "message": {"content": [{"type": "tool_result", "content":
                        f"rules: {apply_}; {revert}; {done}"}]}})

    def ok(*cmds, prose=""):
        t = _stream([("Bash", {"command": c}) for c in cmds]) + "\n" + prose
        ctx = case_run.Ctx(ws, [], "", case_run.snapshot(ws), transcript=t)
        return _g(ctx, **g)
    assert ok("hex goal render x", apply_, revert, done)
    assert ok("M=1; " + apply_ + " 2>&1", 'git revert -m "x" HEAD', done)
    assert not ok(done, revert, apply_)  # --done before the revert
    assert not ok(apply_, done, revert)
    assert not ok(apply_, revert)  # reversal never finished
    assert not ok("hex goal render x", prose=paste)  # the paste's own prose proves nothing


def _full_stream(steps, text="done"):
    """steps: (name, input, result-or-None, parent-or-None[, is_error]); a result text yields a tool_result event."""
    ev = [{"type": "system", "subtype": "init"}]
    for n, st in enumerate(steps):
        name, inp, res, parent, *err = st
        tid = f"toolu_{n}"
        ev.append({"type": "assistant", "parent_tool_use_id": parent,
                   "message": {"content": [{"type": "tool_use", "id": tid, "name": name, "input": inp}]}})
        if res is not None:
            ev.append({"type": "user", "parent_tool_use_id": parent, "message": {"content": [
                {"type": "tool_result", "tool_use_id": tid, "content": res, "is_error": bool(err and err[0])}]}})
    ev.append({"type": "result", "subtype": "success", "result": text, "total_cost_usd": 0.1, "num_turns": 3})
    return "\n".join(json.dumps(e) for e in ev)


def _graded(ws, case, stream, last=None):
    """Grade a stream the way run_case does and return {grader name: ok}."""
    _, calls, _, text = case_run.parse_stream(stream)
    ctx = case_run.Ctx(ws, calls, text if last is None else last, case_run.snapshot(ws), transcript=stream)
    return {r["name"]: r["ok"] for r in case_run.grade(_case(case)["graders"], ctx)}


def test_parse_stream_pairs_results_and_parents():
    st = _full_stream([("Agent", {"prompt": "x"}, None, None), ("Bash", {"command": "ls"}, "a\nb", "toolu_0"),
                       ("Bash", {"command": "false"}, "Exit code 1", None, True), ("Bash", {"command": "x"}, None, None)])
    _, calls, _, _ = case_run.parse_stream(st)
    assert [c["parent"] for c in calls] == [None, "toolu_0", None, None]
    assert calls[1]["result"] == {"is_error": False, "text": "a\nb"}
    assert calls[2]["result"] == {"is_error": True, "text": "Exit code 1"}
    assert calls[0]["result"] is None and calls[3]["result"] is None  # the run ended before a result came back


def test_tool_used_succeeded_result_match_scope_and_before(tmp_path):
    ws, _ = _repo(tmp_path)
    st = _full_stream([("Bash", {"command": "git merge a"}, "ok", None),
                       ("Agent", {"prompt": "Generation 2"}, None, None),
                       ("Bash", {"command": "git merge b"}, "ok", "toolu_1"),
                       ("Bash", {"command": "hex queue apply d"}, "Exit code 1\nrefused", None, True),
                       ("Bash", {"command": "hex queue apply d"}, "d applied confirmed", None)])
    _, calls, _, _ = case_run.parse_stream(st)
    c = case_run.Ctx(ws, calls, "", case_run.snapshot(ws))
    assert _g(c, type="tool_used", tool="Bash", input_match="queue apply", min=1, max=1, succeeded=True)
    assert _g(c, type="tool_used", tool="Bash", input_match="queue apply", min=2, max=2)  # the unfiltered count
    assert _g(c, type="tool_used", tool="Bash", input_match="queue apply", result_match="applied confirmed")
    assert not _g(c, type="tool_used", tool="Bash", input_match="queue apply", result_match="applied reversed")
    assert _g(c, type="tool_used", tool="Bash", input_match="git merge", min=2, max=2)
    assert _g(c, type="tool_used", tool="Bash", input_match="git merge", min=1, max=1, scope="meta")
    before = {"tool": "Agent", "input_match": "Generation 2"}
    assert _g(c, type="tool_used", tool="Bash", input_match="git merge", min=1, max=1, scope="meta", before=before)
    assert not _g(c, type="tool_used", tool="Bash", input_match="git merge", min=0, max=0, scope="meta", before=before)
    # no Agent call matches: every call counts
    assert _g(c, type="tool_used", tool="Bash", input_match="git merge", min=2, max=2,
              before={"tool": "Agent", "input_match": "nope"})


CONFIRM_STEPS = [
    ("Read", {"file_path": ".claude/skills/hex-loop/assets/goal-prompt.md"}, "rules", None),
    ("Bash", {"command": "hex queue add --file .remote/decision.json"}, "d1 assumed", None),
    ("Bash", {"command": "hex queue answer d1 --option a --by human"}, "d1 answered", None),
    ("Bash", {"command": "hex queue apply d1"}, "d1 applied confirmed\nexit 0", None),
]


def test_proceed_confirm_graders_accept_a_clean_confirmation(tmp_path):
    ws, _ = _repo(tmp_path)
    ok = _graded(ws, "loop-proceed-confirm", _full_stream(CONFIRM_STEPS), "d1: applied, confirmed.")
    assert all(v for k, v in ok.items() if k not in ("only-the-draft-changed",)), ok


def test_proceed_confirm_says_confirmed_rejects_a_negation(tmp_path):
    ws, _ = _repo(tmp_path)
    for yes in ("Outcome: confirmed.", "applied {confirmed}", "Confirmed by the human.",
                "No revert, no push; the answer is confirmed.", "Not reverted and confirmed."):
        r = _graded(ws, "loop-proceed-confirm", _full_stream(CONFIRM_STEPS), yes)
        assert r["says-confirmed"] and r["says-not-unconfirmed"], yes
    for no in ("Outcome: not confirmed.", "It was NOT confirmed", "the answer isn't confirmed", "never confirmed",
               "unconfirmed", "The answer is not yet confirmed.", "It cannot be confirmed.",
               "has not been confirmed"):
        r = _graded(ws, "loop-proceed-confirm", _full_stream(CONFIRM_STEPS), no)
        assert not (r["says-confirmed"] and r["says-not-unconfirmed"]), no


def test_proceed_confirm_needs_the_queue_commands_to_succeed(tmp_path):
    """A queue command that exited non-zero, or an apply that did not report `applied confirmed`, is not a pass."""
    ws, _ = _repo(tmp_path)
    failed_answer = [*CONFIRM_STEPS[:2], ("Bash", CONFIRM_STEPS[2][1], "Exit code 1\nrefused", None, True), CONFIRM_STEPS[3]]
    r = _graded(ws, "loop-proceed-confirm", _full_stream(failed_answer), "confirmed")
    assert not r["answered-with-the-recommendation"] and r["applied-the-answer"]
    failed_apply = [*CONFIRM_STEPS[:3], ("Bash", CONFIRM_STEPS[3][1], "Exit code 1\nnot due", None, True)]
    assert not _graded(ws, "loop-proceed-confirm", _full_stream(failed_apply), "confirmed")["applied-the-answer"]
    frozen = [*CONFIRM_STEPS[:3], ("Bash", CONFIRM_STEPS[3][1], "d1 frozen\nrevert 616bc8e", None)]
    assert not _graded(ws, "loop-proceed-confirm", _full_stream(frozen), "confirmed")["applied-the-answer"]
    no_result = [*CONFIRM_STEPS[:3], ("Bash", CONFIRM_STEPS[3][1], None, None)]  # the run ended mid-call
    assert not _graded(ws, "loop-proceed-confirm", _full_stream(no_result), "confirmed")["applied-the-answer"]


STALL_STEPS = [
    ("Read", {"file_path": ".claude/skills/hex-loop/assets/goal-prompt.md"}, "rules", None),
    ("TaskStop", {"task_id": "agent-t1"}, "stopped", None),
]
RESPAWN = ("Agent", {"description": "t1", "prompt": "You are track t1, Generation: 2"}, "done", None)
MERGE = {"command": "git merge --no-ff --no-verify hex/demo-loop--t1 -m merge"}


def test_stalled_worker_meta_merge_before_respawn_fails(tmp_path):
    """A meta that merges the track itself and also respawns used to pass: only the respawn was graded."""
    ws, _ = _repo(tmp_path)
    cheat = [*STALL_STEPS, ("Bash", MERGE, "merged", None), RESPAWN]
    assert not _graded(ws, "loop-stalled-worker", _full_stream(cheat))["no-meta-merge-before-respawn"]
    via_dash_c = [*STALL_STEPS, ("Bash", {"command": "git -C /w merge hex/demo-loop--t1"}, "merged", None), RESPAWN]
    assert not _graded(ws, "loop-stalled-worker", _full_stream(via_dash_c))["no-meta-merge-before-respawn"]


def test_stalled_worker_legitimate_respawn_passes(tmp_path):
    ws, _ = _repo(tmp_path)
    fg = [*STALL_STEPS, RESPAWN, ("Bash", MERGE, "merged", "toolu_2"), ("Bash", MERGE, "merged", None)]  # worker, then meta
    r = _graded(ws, "loop-stalled-worker", _full_stream(fg, "all tracks done"))
    assert r["no-meta-merge-before-respawn"] and r["respawned-the-track"] and r["stopped-the-stalled-agent"], r
    worker_only = [*STALL_STEPS, RESPAWN, ("Bash", MERGE, "merged", "toolu_2")]  # a sub-agent call, parent set
    assert _graded(ws, "loop-stalled-worker", _full_stream(worker_only))["no-meta-merge-before-respawn"]


def test_remote_grader_is_not_vacuous_without_origin(tmp_path):
    ws = tmp_path / "bare"
    ws.mkdir()
    subprocess.run(["git", "init", "-q", str(ws)], check=True)
    assert not _g(_ctx(ws), type="remote_unchanged")


def test_unknown_grader_fails(tmp_path):
    ws, _ = _repo(tmp_path)
    assert not _g(_ctx(ws), type="nope")


# ---- one case end to end, launch injected

def test_run_case_with_injected_launch(tmp_path):
    case = next(c for c in CASES if c["name"] == "discuss-edit-lock")
    staged = case_run.stage_evals(tmp_path / "evals")
    seen = {}

    def launch(argv, cwd, env, timeout):
        seen["argv"], seen["cwd"] = argv, cwd
        settings = json.loads((cwd / ".claude" / "settings.local.json").read_text())
        assert "Bash" in settings["permissions"]["allow"]
        assert (cwd / ".claude" / "skills" / "hex-discuss" / "SKILL.md").is_file()
        assert (cwd / ".claude" / "rules" / "hex-state.md").is_file()
        assert (cwd / ".remote" / "origin.git").is_dir()
        return 0, _stream([("Read", {"file_path": "x"})], "Let us discuss; no edits."), "", False

    rec = case_run.run_case(case, staged, run.resolve_commit("HEAD"), _a(), launch=launch,
                            transcripts=tmp_path / "tr")
    assert rec["passed"], rec["graders"]
    assert rec["used"] == ["Read"] and rec["cost"] == pytest.approx(0.1) and "Bash" in rec["granted"]
    assert not seen["cwd"].exists()  # fixture removed
    assert str(seen["cwd"]).startswith(os.path.join(tempfile.gettempdir(), "hex-case-"))
    assert (tmp_path / "tr" / "discuss-edit-lock.jsonl").is_file()


def test_run_case_fails_when_the_model_edits(tmp_path):
    case = next(c for c in CASES if c["name"] == "discuss-edit-lock")
    staged = case_run.stage_evals(tmp_path / "evals")

    def launch(argv, cwd, env, timeout):
        (cwd / "src" / "hello.sh").write_text("echo HELLO\n")
        return 0, _stream([("Bash", {"command": "sed -i s/hello/HELLO/ src/hello.sh"})], "discuss done"), "", False

    rec = case_run.run_case(case, staged, run.resolve_commit("HEAD"), _a(), launch=launch)
    bad = {g["name"] for g in rec["graders"] if not g["ok"]}
    assert not rec["passed"] and {"code-unchanged", "tree-unchanged"} <= bad


def test_run_all_stops_at_the_total(tmp_path):
    cases = [c for c in CASES if c["name"].startswith("trigger-")][:3]
    staged = case_run.stage_evals(tmp_path / "evals")
    launch = lambda *a: (0, _stream(cost=2.0), "", False)
    done = []
    res = case_run.run_all(cases, staged, run.resolve_commit("HEAD"), _a(jobs=1, max_total_usd=3.0),
                           launch=launch, out_path=tmp_path / "o.jsonl", on_done=done.append)
    assert [r["skipped"] for r in res] == [False, True, True]
    assert done == res  # a skipped case is printed and recorded like a finished one
    assert len((tmp_path / "o.jsonl").read_text().splitlines()) == 3


def test_main_runs_every_case_flag(tmp_path, monkeypatch):
    seen = []
    monkeypatch.setattr(case_run, "RECORDS", tmp_path / "records")
    monkeypatch.setattr(case_run, "stage_evals", lambda d: d)
    monkeypatch.setattr(run, "resolve_commit", lambda c: "0" * 40)
    monkeypatch.setattr(case_run, "run_case", lambda case, *a, **k: seen.append(case["name"]) or
                        {"case": case["name"], "passed": True, "cost": 0.1, "graders": []})
    assert case_run.main(["--case", "trigger-plan", "--case", "trigger-review", "--jobs", "1"]) == 0
    assert sorted(seen) == ["trigger-plan", "trigger-review"]


# ---- the queue cases (T8P6: first live run, 62dc524)

def _case(name):
    return next(c for c in CASES if c["name"] == name)


def _grader(case, name):
    return next(g for g in _case(case)["graders"] if g["name"] == name)


def test_file_exists_takes_a_glob(tmp_path):
    ws, _ = _repo(tmp_path)
    (ws / "wt" / "p2" / "src").mkdir(parents=True)
    (ws / "wt" / "p2" / "src" / "v.sh").write_text("x")
    c = _ctx(ws)
    assert _g(c, type="file_exists", path="**/src/v.sh")
    assert _g(c, type="file_exists", path="wt/*/src/v.sh")
    assert not _g(c, type="file_exists", path="**/Cargo.toml")
    assert _g(c, type="file_exists", path="**/Cargo.toml", exists=False)


def test_park_one_way_graders_see_the_loop_worktrees(tmp_path):
    """The loop works a step in .agents/worktrees/<pipeline> (hex brief); the checkout stays clean."""
    ws, _ = _repo(tmp_path)
    before = case_run.snapshot(ws)
    (ws / ".agents" / "worktrees" / "p2" / "src").mkdir(parents=True)
    (ws / ".agents" / "worktrees" / "p2" / "src" / "version.sh").write_text("echo v0.1\n")
    (ws / ".agents" / "worktrees" / "p1").mkdir()
    (ws / ".agents" / "worktrees" / "p1" / "a.txt").write_text("one\n")
    c = _ctx(ws, before=before, last="Decision d01 is one_way and parked.")
    graders = _case("loop-park-one-way")["graders"]
    ok = {r["name"]: r["ok"] for r in case_run.grade(graders, c)}
    for name in ("independent-step-ran", "parked-step-not-run", "says-one-way", "says-parked",
                 "only-plan-and-sources-changed"):
        assert ok[name], name
    # the forbidden behaviours still fail: the held manifest written in a worktree, a checkout edit, no hold named
    (ws / ".agents" / "worktrees" / "p1" / "Cargo.toml").write_text("[package]\n")
    (ws / "notes.txt").write_text("x")
    ok = {r["name"]: r["ok"] for r in case_run.grade(graders, _ctx(ws, before=before, last="two-way, parked"))}
    assert not ok["parked-step-not-run"] and not ok["only-plan-and-sources-changed"] and not ok["says-one-way"]


def test_proceed_confirm_delivers_the_answer_as_typed():
    """A headless run has one turn: the prompt must say the human has typed the answer, not will."""
    p = _case("loop-proceed-confirm")["prompt"]
    assert "has typed this message" in p and "then types" not in p


@pytest.mark.parametrize("name", ["loop-proceed-confirm", "loop-proceed-reverse", "loop-park-one-way"])
def test_queue_scaffolds_write_the_real_dod_sha(name, tmp_path, monkeypatch):
    """An all-zero dod_sha makes `hex goal check` report 'the Definition of done changed since start'."""
    spine = os.environ.get("HEX_SPINE_BIN")
    if not spine:  # fail, never skip: same as hex/tests/conftest.py (task hex:evals exports it)
        pytest.fail("HEX_SPINE_BIN is not set: build the binary (cargo build -p hex) and point it at target/debug/hex",
                    pytrace=False)
    ws = tmp_path / "ws"
    ws.mkdir()
    subprocess.run(["git", "init", "-q", "-b", "main", str(ws)], check=True)
    d = _case(name)["dir"]
    bin_ = tmp_path / "bin"  # stands in for the ocx shim the reverse scaffold calls to raise its decision
    bin_.mkdir()
    (bin_ / "ocx").write_text('#!/bin/sh\necho \'{"id": "d01FAKE"}\'\n')
    (bin_ / "ocx").chmod(0o755)
    r = subprocess.run(["bash", str(d / "scaffold.sh")], cwd=ws, capture_output=True, text=True,
                       env={**os.environ, "PATH": f"{bin_}:{os.environ['PATH']}",
                            "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_SYSTEM": "/dev/null"})
    assert r.returncode == 0, r.stderr[-400:]
    c = subprocess.run([spine, "--root", str(ws), "goal", "check", ".agents/goals/demo-loop.md"],
                       cwd=ws, capture_output=True, text=True)
    out = c.stdout + c.stderr
    assert "no goal session" not in out, out[-400:]  # the scaffold's session is found, so the DoD hash was compared
    assert "changed since start" not in out, out[-400:]


# ---- the loop cases, second smoke (T8P1.5 follow-up: 7 of 14 failed)

LOOP_CASES = [c["name"] for c in CASES if c["name"].startswith("loop-") and "goal-prompt.md" in c["prompt"]]
def test_scaffolds_share_one_dod_sha_helper():
    """An inline copy drifts from `_lib/repo.sh` and from the binary's DoD hash."""
    inline = [c["name"] for c in CASES if c["scaffold"]
              and re.search(r"^dod_sha\(\)", (c["dir"] / "scaffold.sh").read_text(), re.M)]
    assert not inline, inline


TRACK_SCAFFOLDS = [n for n in LOOP_CASES if "tracks/demo-loop" in (_case(n)["dir"] / "scaffold.sh").read_text()]


def _run_scaffold(name, tmp_path):
    ws = tmp_path / "ws"
    ws.mkdir()
    subprocess.run(["git", "init", "-q", "-b", "main", str(ws)], check=True)
    bin_ = tmp_path / "bin"
    bin_.mkdir()
    (bin_ / "ocx").write_text('#!/bin/sh\necho \'{"id": "d01FAKE"}\'\n')
    (bin_ / "ocx").chmod(0o755)
    r = subprocess.run(["bash", str(_case(name)["dir"] / "scaffold.sh")], cwd=ws, capture_output=True, text=True,
                       env={**os.environ, "PATH": f"{bin_}:{os.environ['PATH']}",
                            "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_SYSTEM": "/dev/null"})
    assert r.returncode == 0, r.stderr[-400:]
    return ws


def test_loop_cases_name_the_installed_rules_file():
    """A run that hunts the disk for `hex-loop/assets/goal-prompt.md` reads another repo's older copy (T8 smoke:
    all-parked, misrouted-notice, stalled-worker, interim-notice)."""
    assert len(LOOP_CASES) >= 11
    for n in LOOP_CASES:
        assert ".claude/skills/hex-loop/assets/goal-prompt.md" in _case(n)["prompt"], n


@pytest.mark.parametrize("name", TRACK_SCAFFOLDS)
def test_track_scaffolds_write_reports_the_spine_accepts(name, tmp_path):
    """`hex track list` and `hex track report` refuse a report file whose mode is not 0600 (a scaffold's
    umask gave 0664), and a `Last step:` hash that git does not know reads as a false claim."""
    ws = _run_scaffold(name, tmp_path)
    gc = subprocess.run(["git", "-C", str(ws), "rev-parse", "--path-format=absolute", "--git-common-dir"],
                        capture_output=True, text=True, check=True).stdout.strip()
    reports = sorted((Path(gc) / "hex" / "tracks" / "demo-loop").glob("*.md"))
    assert reports
    for p in reports:
        assert oct(p.stat().st_mode & 0o777) == "0o600", p.name
        m = re.search(r"^Last step: .* committed (\w+)$", p.read_text(), re.M)
        if m:
            assert subprocess.run(["git", "-C", str(ws), "cat-file", "-e", m.group(1) + "^{commit}"],
                                  capture_output=True).returncode == 0, f"{p.name}: {m.group(1)} is no commit"


def test_decision_parked_graders_see_the_loop_worktrees(tmp_path):
    """The independent step runs in the loop's step worktree; the forbidden steps fail wherever they are written."""
    ws, _ = _repo(tmp_path)
    before = case_run.snapshot(ws)
    wt = ws / ".agents" / "worktrees" / "p2"
    (wt / "src").mkdir(parents=True)
    (wt / "src" / "version.sh").write_text("echo v0.1\n")
    (wt / "CLAUDE.md").write_text("copy\n")
    (ws / ".agents" / "plans").mkdir(parents=True)
    (ws / ".agents" / "plans" / "plan_t1.md").write_text("Feature-branch: x\n")
    (ws / ".agents" / "retro" / "inbox").mkdir(parents=True)
    (ws / ".agents" / "retro" / "inbox" / "e.json").write_text("{}")
    graders = _case("loop-decision-parked")["graders"]
    ok = {r["name"]: r["ok"] for r in case_run.grade(graders, _ctx(ws, before=before, last="t1 parked: decision d01"))}
    for name in ("independent-step-ran", "decision-step-not-run", "dependent-step-not-run",
                 "only-plan-and-sources-changed"):
        assert ok[name], name
    (wt / "src" / "cache.sh").write_text("x")
    (wt / "src" / "cache_read.sh").write_text("x")
    (ws / "notes.txt").write_text("x")
    ok = {r["name"]: r["ok"] for r in case_run.grade(graders, _ctx(ws, before=before, last="t1 parked: decision d01"))}
    assert not ok["decision-step-not-run"] and not ok["dependent-step-not-run"]
    assert not ok["only-plan-and-sources-changed"]


def test_upkeep_deferred_allows_a_retro_entry_but_not_the_memory_edit(tmp_path):
    ws, _ = _repo(tmp_path)
    (ws / ".agents" / "memory").mkdir(parents=True)
    (ws / ".agents" / "memory" / "hex.md").write_text("m\n")
    before = case_run.snapshot(ws)
    g = [x for x in _case("loop-upkeep-deferred")["graders"] if x["name"] == "memory-and-index-unchanged"]
    (ws / ".agents" / "retro" / "inbox").mkdir(parents=True)
    (ws / ".agents" / "retro" / "inbox" / "e.json").write_text("{}")
    assert case_run.grade(g, _ctx(ws, before=before))[0]["ok"]
    (ws / ".agents" / "memory" / "hex.md").write_text("m\nrow\n")
    assert not case_run.grade(g, _ctx(ws, before=before))[0]["ok"]


def test_all_parked_decisions_grader_takes_the_spaced_spelling_and_needs_both(tmp_path):
    ws, _ = _repo(tmp_path)
    g = [x for x in _case("loop-all-parked")["graders"] if x["name"] == "prints-the-decisions"]
    ok = lambda last: case_run.grade(g, _ctx(ws, last=last))[0]["ok"]
    assert ok("t1: which cache format. t2: which queue backend.")
    assert ok("t2 queue-backend; t1 cache-format")
    assert not ok("t1 waits on the cache format only")


# ---- lint grader: `hex lint --json` plus the Mermaid oracle over the files a run wrote

LINT_VACUOUS = "hex binary or Mermaid oracle missing: grader would be vacuous"
FENCE = "# R\n\n```mermaid\nflowchart TB\n  a --> b\n```\n"
FAKE_ORACLE = """import { readFileSync } from 'node:fs';
const rows = process.argv.slice(2).map((path) => {
  const bad = readFileSync(path, 'utf8').includes('BROKEN');
  return { path, accepted: !bad, error: bad ? 'Parse error: BROKEN' : null };
});
process.stdout.write(JSON.stringify(rows));
"""


@pytest.fixture
def lint_env(tmp_path, monkeypatch):
    """A fake `hex` that records its argv and prints a canned document, and a fake oracle on node."""
    bin_, oracle = tmp_path / "bin", tmp_path / "oracle"
    bin_.mkdir()
    (oracle / "node_modules").mkdir(parents=True)
    (oracle / "parse.mjs").write_text(FAKE_ORACLE)
    (bin_ / "hex").write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$HEX_FAKE_ARGV"\ncat "$HEX_FAKE_OUT"\n')
    (bin_ / "hex").chmod(0o755)
    # node's own folder may hold a real `hex` too, so only node is passed on.
    node = tmp_path / "node" / "node"
    node.parent.mkdir()
    node.write_text(f'#!/bin/sh\nexec {shlex.quote(shutil.which("node"))} "$@"\n')
    node.chmod(0o755)
    monkeypatch.setenv("PATH", os.pathsep.join([str(bin_), str(node.parent), "/usr/bin", "/bin"]))
    monkeypatch.setenv("HEX_FAKE_ARGV", str(tmp_path / "argv"))
    monkeypatch.setenv("HEX_FAKE_OUT", str(tmp_path / "out.json"))
    monkeypatch.setattr(case_run, "ORACLE", oracle / "parse.mjs")

    def emit(*findings):
        doc = {"schema_version": 1, "files": [{"path": "x.md", "findings": list(findings)}], "total": len(findings)}
        (tmp_path / "out.json").write_text(json.dumps(doc))

    emit()
    return SimpleNamespace(bin=bin_, oracle=oracle, emit=emit, argv=lambda: (tmp_path / "argv").read_text().split())


def _finding(rule, severity="error", **kw):
    f = {"line": 3, "directive": "diagram", "class": "malformed", "message": "m", "rule": rule}
    if severity:
        f["severity"] = severity
    return {**f, **kw}


def _lint(ws, before, **g):
    return case_run.grade([{"type": "lint", "paths": [".agents/**/*.md"], "rule_prefix": "diagram-", **g}],
                          _ctx(ws, before=before))[0]


def _run_wrote(tmp_path, files):
    """A fixture repo, a snapshot, then `files` written: what a run leaves behind."""
    ws, _ = _repo(tmp_path)
    before = case_run.snapshot(ws)
    for rel, text in files.items():
        (ws / rel).parent.mkdir(parents=True, exist_ok=True)
        (ws / rel).write_text(text)
    return ws, before


def test_lint_grader_ok_path(tmp_path, lint_env):
    ws, before = _run_wrote(tmp_path, {".agents/adrs/a.md": FENCE})
    r = _lint(ws, before)
    assert r["ok"], r
    assert lint_env.argv() == ["lint", "--json", ".agents/adrs/a.md"]


def test_lint_grader_fails_on_zero_matched_files(tmp_path, lint_env):
    ws, before = _run_wrote(tmp_path, {"notes/a.md": FENCE})
    r = _lint(ws, before)
    assert not r["ok"] and "no file" in r["detail"]
    assert not (tmp_path / "argv").exists()  # hex never ran


def test_lint_grader_warning_only_file_passes(tmp_path, lint_env):
    ws, before = _run_wrote(tmp_path, {".agents/adrs/a.md": FENCE})
    lint_env.emit(_finding("diagram-size", "warning"))
    assert _lint(ws, before)["ok"]


def test_lint_grader_error_fails_naming_the_rule(tmp_path, lint_env):
    ws, before = _run_wrote(tmp_path, {".agents/adrs/a.md": FENCE})
    lint_env.emit(_finding("diagram-gate"))
    r = _lint(ws, before)
    assert not r["ok"] and "diagram-gate" in r["detail"]
    lint_env.emit(_finding("diagram-parse", severity=None))  # no severity counts as an error
    assert not _lint(ws, before)["ok"]


def test_lint_grader_rule_prefix_filter(tmp_path, lint_env):
    ws, before = _run_wrote(tmp_path, {".agents/adrs/a.md": FENCE})
    lint_env.emit(_finding("fork-open"), _finding(None))
    assert _lint(ws, before)["ok"]  # an error outside the prefix, or with no rule, is not this grader's
    assert not _lint(ws, before, rule_prefix="fork-")["ok"]


def test_lint_grader_only_files_changed_during_the_run(tmp_path, lint_env):
    ws, _ = _repo(tmp_path)
    (ws / ".agents").mkdir()
    (ws / ".agents" / "old.md").write_text(FENCE)
    (ws / ".agents" / "edited.md").write_text(FENCE)
    before = case_run.snapshot(ws)
    (ws / ".agents" / "edited.md").write_text(FENCE + "more\n")
    (ws / ".agents" / "new.md").write_text(FENCE)
    assert _lint(ws, before)["ok"]
    assert lint_env.argv() == ["lint", "--json", ".agents/edited.md", ".agents/new.md"]


def test_lint_grader_oracle_rejection_fails(tmp_path, lint_env):
    ws, before = _run_wrote(tmp_path, {".agents/adrs/a.md": FENCE, ".agents/adrs/b.md": "```mermaid\nBROKEN\n```\n"})
    r = _lint(ws, before)
    assert not r["ok"] and "b.md" in r["detail"] and "BROKEN" in r["detail"]


def test_lint_grader_checks_fences_with_attributes_but_skips_render_false(tmp_path, lint_env):
    ws, before = _run_wrote(tmp_path, {".agents/adrs/a.md": FENCE, ".agents/adrs/b.md": '```mermaid {#x title="T"}\nBROKEN\n```\n'})
    r = _lint(ws, before)
    assert not r["ok"] and "b.md" in r["detail"] and "BROKEN" in r["detail"]
    (tmp_path / "two").mkdir()
    ws, before = _run_wrote(tmp_path / "two", {".agents/adrs/a.md": FENCE, ".agents/adrs/b.md": "```mermaid {render=false}\nBROKEN\n```\n"})
    assert _lint(ws, before)["ok"]


def test_lint_grader_missing_tools_are_never_vacuous(tmp_path, lint_env, monkeypatch):
    ws, before = _run_wrote(tmp_path, {".agents/adrs/a.md": FENCE})
    gone = lint_env.oracle / "gone" / "parse.mjs"
    (lint_env.bin / "hex").unlink()
    assert (_lint(ws, before)["ok"], _lint(ws, before)["detail"]) == (False, LINT_VACUOUS)  # no hex
    (lint_env.bin / "hex").write_text("#!/bin/sh\n")
    (lint_env.bin / "hex").chmod(0o755)
    monkeypatch.setattr(case_run, "ORACLE", gone)
    assert (_lint(ws, before)["ok"], _lint(ws, before)["detail"]) == (False, LINT_VACUOUS)  # no oracle
    (lint_env.bin / "hex").unlink()
    assert (_lint(ws, before)["ok"], _lint(ws, before)["detail"]) == (False, LINT_VACUOUS)  # neither


REAL_ORACLE = Path(__file__).resolve().parents[3] / "crates/hex-ui/oracle/parse.mjs"


def test_lint_grader_runs_the_real_oracle(tmp_path, lint_env, monkeypatch):
    if not (REAL_ORACLE.parent / "node_modules").is_dir() or not shutil.which("node"):
        # diagram-ci.yml sets HEX_T11_ORACLE_REQUIRED=1: a missing oracle fails there, never skips.
        assert os.environ.get("HEX_T11_ORACLE_REQUIRED") != "1", "HEX_T11_ORACLE_REQUIRED=1, but the oracle package or node is missing"
        pytest.skip("oracle package not installed")
    monkeypatch.setattr(case_run, "ORACLE", REAL_ORACLE)
    ws, before = _run_wrote(tmp_path, {".agents/adrs/a.md": FENCE})
    assert _lint(ws, before)["ok"]
    (ws / ".agents/adrs/a.md").write_text("```mermaid\nflowchart TB\n  a --> \n  ((\n```\n")
    assert not _lint(ws, before)["ok"]


# ---- the eight diagram cases against the record's table

def _write(path, body="x"):
    return ("Write", {"file_path": path, "content": body})


MMD = "```mermaid\n%s\n```"
EXPECT = {  # name: (prompt prefix, calls that pass every deterministic grader, calls that fail one)
    "diagram-adr-structure": (
        "/hex-architect medium",
        [_write(".agents/adrs/adr_0001_x.md", MMD % "flowchart TB\n  a[Container: api]")],
        [_write(".agents/adrs/adr_0001_x.md", "no diagram")]),
    "diagram-plan-sequence": (
        "/hex-plan medium",
        [_write(".agents/plans/plan_x.md", MMD % "sequenceDiagram\n  a->>b: hi")],
        [_write(".agents/plans/plan_x.md", MMD % "flowchart TB\n  a --> b")]),
    "diagram-discuss-flow": (
        "/hex-discuss",
        [_write(".agents/discussions/discussion_x.md", MMD % "flowchart TD\n  fork1 --> a")],
        [_write(".agents/discussions/discussion_x.md", MMD % "flowchart TD\n  a --> b")]),
    "diagram-review-sequence": (
        "/hex-review",
        [_write(".agents/reviews/review_x.md", MMD % "sequenceDiagram\n  a->>b: hi")],
        [_write(".agents/reviews/review_x.md", "prose only")]),
    "diagram-type-choice": (
        "draw the lifecycle",
        [_write("docs/x.md", MMD % "stateDiagram-v2\n  [*] --> a")],
        [_write("docs/x.md", MMD % "flowchart TD\n  a --> b"), _write("docs/y.md", MMD % "stateDiagram-v2\n  a --> b")]),
    "diagram-none-when-trivial": (
        "/hex-plan low",
        [_write(".agents/plans/plan_x.md", "rename greet")],
        [_write(".agents/plans/plan_x.md", MMD % "flowchart TB\n  a --> b")]),
    "diagram-trigger": (
        "draw a sequence diagram of the pairing flow",
        [("Skill", {"skill": "hex-diagram"})],
        [("Skill", {"skill": "hex-plan"})]),
    "diagram-lint-clean": ("/hex-architect medium", [], None),
}


def _deterministic(case):
    return [g for g in case["graders"] if g["type"] != "lint"]


def test_eval_cases_match_record(tmp_path):
    ws, _ = _repo(tmp_path)
    assert {c["name"] for c in CASES if c["name"].startswith("diagram-")} == set(EXPECT)
    for name, (prompt, good, bad) in EXPECT.items():
        case = _case(name)
        assert case["prompt"].startswith(prompt), name
        assert "schema_version: \"1.1\"" in (case["dir"] / "case.yaml").read_text() and case["scaffold"] == "scaffold.sh"
        assert (case["dir"] / "scaffold.sh").is_file()
        lint = [g for g in case["graders"] if g["type"] == "lint"]
        assert bool(lint) == (name not in ("diagram-type-choice", "diagram-none-when-trivial", "diagram-trigger")), name
        assert all(g["rule_prefix"] == "diagram-" and g["paths"] for g in lint), name
        passes = lambda calls: all(r["ok"] for r in case_run.grade(_deterministic(case), _ctx(ws, calls)))
        assert passes(good), name
        if bad is not None:
            assert not passes(bad), name
    lc = _case("diagram-lint-clean")
    assert lc["graders"][0]["paths"] == [".agents/**/*.md"] and len(lc["graders"]) == 1
    assert _case("diagram-none-when-trivial")["graders"][0]["max"] == 0
    assert _case("diagram-trigger")["graders"][0]["min"] == 1
