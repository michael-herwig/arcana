import json
import subprocess
from datetime import datetime, timedelta, timezone

import pytest

import run

T0 = datetime(2026, 1, 1, tzinfo=timezone.utc)


def iso(s):
    return (T0 + timedelta(seconds=s)).isoformat().replace("+00:00", "Z")


# ---- synthetic transcript helpers
def use(i, name, inp, t):
    return {"type": "assistant", "timestamp": iso(t),
            "message": {"content": [{"type": "tool_use", "id": i, "name": name, "input": inp}]}}


def res(i, t, content="ok", err=False):
    return {"type": "user", "timestamp": iso(t),
            "message": {"content": [{"type": "tool_result", "tool_use_id": i, "content": content,
                                     "is_error": err}]}}


CASE = {"model": "sonnet", "effort": "high", "max_budget_usd": 5, "allowed_tools": ["Bash", "Read"],
        "disallowed_tools": ["WebFetch"]}


# ---- record schema
def full_record():
    return {"cost_usd": 0.0, "wall_s": 1.0, "tokens": {"input": 1}, "model_usage": {"m": {}},
            "outcome": {"status": "success"}, "fixture": {"name": "f"}, "commit": "abc",
            "harness": {"name": "claude-p"}, "flags": ["claude"], "model": "sonnet",
            "effort": "high", "case": "c"}


def test_validate_record_complete():
    assert run.validate_record(full_record())["measured"] is True  # zero cost is a value


@pytest.mark.parametrize("field", run.REQUIRED)
def test_validate_record_missing_field(field):
    r = full_record()
    r[field] = None
    assert run.validate_record(r)["measured"] is False
    del r[field]
    assert run.validate_record(r)["measured"] is False


# ---- caps and tiers
def test_resolve_cap_defaults_and_lowering():
    assert run.resolve_cap("smoke", None, None) == ("smoke", 30.0)
    assert run.resolve_cap("baseline", None, 100) == ("baseline", 100.0)
    assert run.resolve_cap("decision-grade", "bakeoff", None) == ("bakeoff", 150.0)


def test_resolve_cap_rejects():
    with pytest.raises(ValueError):
        run.resolve_cap("smoke", None, 31)  # above ADR value
    with pytest.raises(ValueError):
        run.resolve_cap("decision-grade", "decision", None)  # no default
    with pytest.raises(ValueError):
        run.resolve_cap("decision-grade", None, 10)  # no cap name
    assert run.resolve_cap("decision-grade", "decision", 999) == ("decision", 999.0)


def test_batch_stops_before_exceeding():
    done = []

    def fn(i, c):
        done.append(i)
        return {"cost_usd": 4.0, "max_budget_usd": 5.0}

    recs, stop = run.run_batch(["a"] * 5, 10, 5.0, fn)
    # after 2 runs spent=8; 8+5 > 10 -> stop
    assert len(recs) == 2 and stop == {"spent": 8.0, "cap": 10, "done": 2, "skipped": 3}


def test_null_cost_counts_budget():
    recs = [{"cost_usd": None, "max_budget_usd": 5.0}, {"cost_usd": 1.5, "max_budget_usd": 5.0}]
    assert run.batch_spent(recs) == 6.5
    assert run.cap_allows(recs, 3.5, 10) and not run.cap_allows(recs, 3.6, 10)


def test_batch_completes_under_cap():
    recs, stop = run.run_batch(["a"] * 3, 100, 5.0, lambda i, c: {"cost_usd": 1.0, "max_budget_usd": 5.0})
    assert len(recs) == 3 and stop is None


def _write_records(d, name, recs):
    (d / name).write_text("\n".join(json.dumps(r) for r in recs) + "\n")


def test_recorded_spend_is_per_cap_name_and_skips_rederived(tmp_path):
    _write_records(tmp_path, "a.jsonl", [
        {"cap_name": "baseline", "cost_usd": 10.0, "max_budget_usd": 5.0},
        {"cap_name": "baseline", "cost_usd": None, "max_budget_usd": 5.0},   # no cost: the budget counts
        {"cap_name": "smoke", "cost_usd": 3.0, "max_budget_usd": 5.0}])
    _write_records(tmp_path, "a.rederived.jsonl", [{"cap_name": "baseline", "cost_usd": 10.0}])
    _write_records(tmp_path, "old.jsonl", [{"cost_usd": 99.0}, {"cap_name": "baseline", "cost_usd": 1.0}])
    assert run.recorded_spend(tmp_path) == {"baseline": 16.0, "smoke": 3.0}
    assert run.recorded_spend(tmp_path / "missing") == {}


def test_batch_starts_from_prior_spend():
    done = []

    def fn(i, c):
        done.append(i)
        return {"cost_usd": 1.0, "max_budget_usd": 5.0}

    recs, stop = run.run_batch(["a"] * 3, 10, 5.0, fn, prior=5.0)
    assert done == [0] and stop == {"spent": 6.0, "cap": 10, "done": 1, "skipped": 2, "prior": 5.0}
    recs, stop = run.run_batch(["a"], 10, 5.0, fn, prior=6.0)  # 6+5 > 10: nothing launches
    assert done == [0] and recs == [] and stop["done"] == 0 and stop["spent"] == 6.0


def test_main_spend_flag_prints_totals_without_running(tmp_path, monkeypatch, capsys):
    (tmp_path / "records").mkdir()
    _write_records(tmp_path / "records", "a.jsonl", [{"cap_name": "smoke", "cost_usd": 2.5}])
    monkeypatch.setattr(run, "HERE", tmp_path)
    assert run.main(["--spend"]) == 0
    out = capsys.readouterr().out
    assert "smoke: 2.50 USD of 30.00" in out and "baseline: 0.00 USD of 300.00" in out


def test_main_refuses_a_batch_over_the_cumulative_cap(tmp_path, monkeypatch, capsys):
    rd = tmp_path / "records"
    rd.mkdir()
    _write_records(rd, "a.jsonl", [{"cap_name": "smoke", "cost_usd": 29.0}])
    for sub in ("cases", "fixtures"):
        (tmp_path / sub).symlink_to(run.HERE / sub)
    monkeypatch.setattr(run, "HERE", tmp_path)
    monkeypatch.setattr(run, "execute_run", lambda *a: pytest.fail("launched"))
    assert run.main(["--case", "review-builtin", "--commit", "HEAD"]) == run.EXIT_CAP
    out = capsys.readouterr().out
    assert "STOPPED by cap" in out and "before launching" in out and "29.00" in out


def test_tier_run_counts_and_alternation():
    assert run.plan_runs("smoke", 28, "A", None) == ["A"]
    assert run.plan_runs("baseline", 28, "A", None) == ["A"] * 5
    d = run.plan_runs("decision-grade", 3, "A", "B")
    assert d == ["A", "B", "A", "B", "A", "B"]
    assert len(run.plan_runs("decision-grade", 28, "A", "B")) == 56
    with pytest.raises(ValueError):
        run.plan_runs("decision-grade", 3, "A", None)


# ---- argv and env
def test_argv_and_elision():
    argv = run.build_argv(CASE, "SECRET PROMPT", "sid")
    assert argv[:3] == ["claude", "-p", "SECRET PROMPT"]
    for flag in ("--strict-mcp-config", "--permission-mode", "--session-id"):
        assert flag in argv
    assert argv[argv.index("--allowedTools") + 1] == "Bash,Read"
    assert argv[argv.index("--disallowedTools") + 1] == "WebFetch"
    flags = run.elide_prompt(argv)
    assert flags[2] == "<prompt>" and "SECRET PROMPT" not in flags
    assert argv[2] == "SECRET PROMPT"  # original untouched


def test_argv_overrides():
    argv = run.build_argv(CASE, "p", "s", model="opus", effort="low", max_budget=1.5)
    assert argv[argv.index("--model") + 1] == "opus"
    assert argv[argv.index("--max-budget-usd") + 1] == "1.5"


def test_env_stripped():
    env = run.build_env({**{k: "x" for k in run.STRIP_ENV}, "PATH": "/bin"})
    assert env["PATH"] == "/bin" and not set(run.STRIP_ENV) & set(env)
    assert env["CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS"] == "0"


def test_findings_instruction_goes_to_system_prompt():
    base = {"prompt": "/hex-review x", "model": "m", "effort": "e", "max_budget_usd": 1,
            "allowed_tools": ["Read"]}
    assert run.case_prompt({**base, "append_findings_instruction": True}) == "/hex-review x"
    argv = run.build_argv({**base, "append_findings_instruction": True}, "/hex-review x", "sid")
    assert argv[argv.index("--append-system-prompt") + 1] == run.FINDINGS_INSTRUCTION
    assert "--append-system-prompt" not in run.build_argv(base, "/hex-review x", "sid")


# ---- result parsing
def test_parse_result_and_tokens():
    out = json.dumps({"type": "result", "subtype": "error_max_budget_usd", "errors": ["budget hit"],
                      "modelUsage": {"a": {"inputTokens": 3, "outputTokens": 4},
                                     "b": {"inputTokens": 1, "cacheReadInputTokens": 9}}})
    r = run.parse_result(out)
    assert run.sum_tokens(r["modelUsage"]) == {"input": 4, "output": 4, "cache_read": 9,
                                              "cache_creation": 0}
    assert run.result_text(r) == "budget hit"
    assert run.outcome_status(r, False, True) == "error_max_budget_usd"
    assert run.outcome_status({"subtype": "success"}, False, True) == "success"
    assert run.outcome_status(r, True, True) == "timeout"
    assert run.outcome_status(None, False, True) == "harness_error"
    assert run.parse_result("not json") is None
    assert run.parse_result(json.dumps([{"type": "system"}, {"type": "result", "x": 1}]))["x"] == 1


# ---- findings and review scoring
def test_parse_findings():
    txt = ('```findings\n[{"file":"a","line":1}]\n```\nmore\n'
           '```findings\n[{"file":"b","line":2}]\n```')
    assert run.parse_findings(txt) == [{"file": "b", "line": 2}]
    assert run.parse_findings("```findings\n[]\n```") == []
    assert run.parse_findings("no block") is None
    assert run.parse_findings("```findings\n{bad\n```") is None
    assert run.parse_findings('```findings\n{"a":1}\n```') is None


KEY = {"line_tolerance": 3, "defects": [
    {"id": "D1", "severity": "high", "locations": [{"file": "p/a.py", "lines": [10, 12], "anchor": "x"}]},
    {"id": "D2", "severity": "block", "locations": [{"file": "p/b.py", "lines": [5, 5], "anchor": "x"}]},
    {"id": "D3", "severity": "warn", "locations": [{"file": "p/c.py", "lines": [1, 1], "anchor": "x"},
                                                   {"file": "p/d.py", "lines": [20, 20], "anchor": "x"}]},
    {"id": "D4", "severity": "warn", "locations": [{"file": "p/e.py", "lines": [1, 1], "anchor": "x"}]}],
    "decoys": [{"id": "X1", "locations": [{"file": "p/z.py", "lines": [7, 9], "anchor": "x"}]}]}


def f(file, line, sev="high"):
    return {"file": file, "line": line, "severity": sev, "kind": "k", "summary": "s"}


def test_score_review_mixed():
    s = run.score_review([
        f("./p/a.py", 15, "high"),   # tolerance edge: 12 + 3, matches D1, severity agrees
        f("p/a.py", 11, "high"),     # duplicate of D1
        f("p/b.py", 9, "warn"),      # 5 + 3 = 8 < 9, no match -> unmatched
        f("p/d.py", 22, "warn"),     # contract break matched via its second location
        f("p/z.py", 8),              # decoy hit
        f("p/q.py", 1),              # unmatched
    ], KEY)
    assert s["matched"] == 2 and s["missed"] == ["D2", "D4"]
    assert s["duplicates"] == 1 and s["decoy_hits"] == ["X1"] and s["unmatched"] == 2
    assert s["false_positives"] == 3
    assert s["recall"] == 0.5 and s["precision"] == pytest.approx(2 / 5)
    assert s["severity"]["agree"] == 2 and s["findings_block"] is True


def test_score_review_tolerance_boundary():
    assert run.score_review([f("p/b.py", 8)], KEY)["matched"] == 1
    assert run.score_review([f("p/b.py", 9)], KEY)["matched"] == 0


def test_score_review_severity_disagree_and_bad_line():
    s = run.score_review([f("p/b.py", 5, "warn"), {"file": "p/a.py", "line": "x"}], KEY)
    assert s["severity"]["agree"] == 0 and s["unmatched"] == 1


def test_score_review_missing_block():
    s = run.score_review(None, KEY)
    assert s["findings_block"] is False and s["matched"] == 0 and len(s["missed"]) == 4
    assert s["recall"] == 0.0 and s["precision"] is None


# ---- hidden-test parsing
SPEC = {"test_prefix": "hidden_", "expected_hidden_tests": 4}
CARGO = """
running 3 tests
test tests::visible_one ... ok
test visible_two ... FAILED
test hidden_a ... ok
test mod::hidden_b ... ok
test hidden_c ... FAILED
test hidden_d ... ignored
test result: FAILED
"""


def test_hidden_scoring():
    s = run.score_hidden(CARGO, "HEAD", SPEC)
    assert (s["passed"], s["failed"], s["expected"]) == (2, 2, 4)
    assert s["score"] == 0.5 and s["visible_passed"] == 1 and s["visible_failed"] == 1


def test_hidden_compile_failure():
    s = run.score_hidden("error[E0432]: unresolved import\nerror: could not compile", "HEAD", SPEC)
    assert (s["passed"], s["failed"], s["score"]) == (0, 4, 0.0)


def test_hidden_scoring_picks_first_existing_ref(tmp_path):
    repo = tmp_path / "r"
    repo.mkdir()
    run.git(repo, "init", "-q", "-b", "main")
    run.git(repo, "-c", "user.name=t", "-c", "user.email=t@e.invalid", "commit", "-q", "--allow-empty", "-m", "x")
    fx = tmp_path / "fx" / "hidden"
    fx.mkdir(parents=True)
    (fx / "t.txt").write_text("1")
    spec = {**SPEC, "refs": ["nope", "HEAD"], "timeout_s": 20,
            "command": ["python3", "-c", "print('test hidden_a ... ok')"]}
    s = run.run_hidden_score(repo, tmp_path / "fx", spec)
    assert s["ref"] == "HEAD" and s["passed"] == 1 and (repo / "t.txt").exists()


def test_hidden_score_records_plan_state_from_working_tree(tmp_path):
    repo = tmp_path / "r"
    (repo / ".agents" / "plans").mkdir(parents=True)
    run.git(repo, "init", "-q", "-b", "main")
    plan = repo / ".agents" / "plans" / "plan_x.md"
    plan.write_text("## Status\n\n- State:   plan-approved\n")
    run.git(repo, "add", "-A")
    run.git(repo, "-c", "user.name=t", "-c", "user.email=t@e.invalid", "commit", "-q", "-m", "x")
    plan.write_text("## Status\n\n- State:   review\n")  # uncommitted, as execute leaves it
    spec = {**SPEC, "refs": ["HEAD"], "timeout_s": 20,
            "command": ["python3", "-c", "print('test hidden_a ... ok')"]}
    assert run.run_hidden_score(repo, tmp_path / "fx", spec)["plan_state"] == "review"
    assert run.read_plan_state(tmp_path) is None


# ---- derived metrics
def test_gate_time_share_union_with_overlap_pattern_fallback():
    main = [use("1", "Bash", {"command": "cargo test"}, 0), res("1", 10),
            use("2", "Bash", {"command": "ls"}, 20), res("2", 30)]
    sub = [use("3", "Bash", {"command": "cargo build"}, 5), res("3", 15),   # overlaps main 0-10
           use("4", "Bash", {"command": "task x:verify"}, 50), res("4", 60)]
    gate = run.gate_matcher({"gate_pattern": r"cargo (test|build)|task .*verify"})
    d = run.gate_time_share([main, sub], gate, 100)
    assert d["value"] == pytest.approx(0.25) and "undercount" in d["method"]
    assert "gate_pattern" in d["method"] and "fallback" in d["method"]
    assert run.gate_time_share(None, gate, 100)["value"] is None


def test_gate_time_share_counts_only_declared_commands():
    t = [use("1", "Bash", {"command": "cd /w/repo && cargo test --workspace --offline 2>&1"}, 0), res("1", 10),
         use("2", "Bash", {"command": "cargo build --workspace"}, 20), res("2", 30),
         use("3", "Bash", {"command": "cargo test -p ledger-model --offline"}, 40), res("3", 50),
         use("4", "Bash", {"command": "echo hi; FOO=1 cargo test --workspace | tail -3"}, 60), res("4", 70)]
    gate = run.gate_matcher({"gate_commands": ["cargo test --workspace"], "gate_pattern": "cargo"})
    d = run.gate_time_share([t], gate, 100)
    assert d["value"] == pytest.approx(0.2)
    assert "gate_commands" in d["method"] and "fallback" not in d["method"]
    assert run.gate_matcher({}) is None


@pytest.mark.parametrize("cmd,hit", [
    ("cargo test --workspace --offline", True),
    ("cd /x && cargo test --workspace", True),
    ("cd /x; cargo test --workspace", True),
    ("false || cargo test --workspace", True),
    ("echo a\ncargo test --workspace", True),
    ("cargo test --workspace-ish", False),
    ("cargo testing", False),
    ("echo cargo test --workspace", False),
    ("grep 'cargo test --workspace' x", False),
    ("cargo build", False),
    ("(cd w && cargo test --workspace)", True),
    ("{ cargo test --workspace; }", True),
    ("time cargo test --workspace", True),
    ("time -p cargo test --workspace", True),
    ("timeout 900 cargo test --workspace --offline", True),
    ("timeout -s KILL 900 cargo test --workspace", True),
    ("nohup cargo test --workspace > out.log 2>&1", True),
    ("env VAR=1 cargo test --workspace", True),
    ("env -i VAR=1 cargo test --workspace", True),
    ("nice -n 5 cargo test --workspace", True),
    ("bash -c 'cd w && cargo test --workspace'", True),
    ('sh -c "cargo test --workspace --offline"', True),
    ("bash -lc 'time cargo test --workspace'", True),
    ("time cargo build", False),
    ("timeout 900 cargo build", False),
    ("bash -c 'cargo build'", False),
    ("bash -c 'echo cargo test --workspace'", False),
    ("echo time cargo test --workspace", False),
])
def test_gate_matcher_segments(cmd, hit):
    fn, _ = run.gate_matcher({"gate_commands": ["cargo test --workspace"]})
    assert fn(cmd) is hit


def test_tool_calls_dedupe_by_id():
    row = use("1", "Bash", {"command": "sleep 30"}, 0)
    t = [row, dict(row), res("1", 1), res("1", 1),
         use("2", "TaskOutput", {}, 2), use("2", "TaskOutput", {}, 2), res("2", 3)]
    calls = run.tool_calls(t)
    assert [c["id"] for c in calls] == ["1", "2"]
    d = run.sleep_poll_calls([t])
    assert (d["sleep"], d["poll"]) == (1, 1)


def test_ts_accepts_trailing_z():
    assert run._ts("2026-01-01T00:00:00Z") == run._ts("2026-01-01T00:00:00+00:00") is not None
    assert run._ts("2026-01-01T00:00:00.767Z") is not None and run._ts(None) is None


def test_sleep_poll():
    t = [use("1", "Bash", {"command": "sleep 30"}, 0), res("1", 1),
         use("2", "Bash", {"command": "until [ -f x ]; do sleep 2; done"}, 2), res("2", 3),
         use("3", "Bash", {"command": "pgrep cargo"}, 4), res("3", 5),
         use("4", "Bash", {"command": "echo sleeping"}, 6), res("4", 7),
         use("5", "TaskOutput", {}, 8), res("5", 9),
         use("6", "BashOutput", {}, 10), res("6", 11)]
    d = run.sleep_poll_calls([t])
    assert (d["sleep"], d["poll"]) == (3, 2)


def test_adversary():
    t = [use("1", "Bash", {"command": "codex exec review"}, 0), res("1", 1, "findings"),
         use("2", "Bash", {"command": "nox review"}, 2), res("2", 3, "bash: nox: command not found", True),
         use("3", "Bash", {"command": "codex exec -s read-only x"}, 4), res("3", 5, "usage limit reached"),
         use("4", "Bash", {"command": "ls"}, 6), res("4", 7),
         use("5", "Bash", {"command": "which codex; sed -n 1,9p adversary.md"}, 8), res("5", 9),
         use("6", "Skill", {"skill": "nox-review"}, 10), res("6", 11, "ok")]
    d = run.adversary([t])
    assert (d["attempts"], d["available"]) == (4, 2)


def test_derive_and_subagent_count():
    d = run.derive([use("1", "Bash", {"command": "ls"}, 0), res("1", 1)], [[], []], 10, {})
    assert d["subagents"]["value"] == 2
    assert d["gate_time_share"]["value"] is None and "not_derivable" in d["gate_time_share"]
    assert "not_derivable" in run.derive(None, [], 10, {"gate_pattern": "x"})["adversary"]


def test_tool_result_list_content():
    t = [use("1", "Bash", {"command": "codex exec review"}, 0), res("1", 1, [{"type": "text", "text": "fine"}])]
    assert run.adversary([t])["available"] == 1


# ---- transcripts
def test_find_and_copy_transcripts(tmp_path):
    proj = tmp_path / ".claude" / "projects" / "-tmp-x"
    (proj / "sid" / "subagents").mkdir(parents=True)
    (proj / "sid.jsonl").write_text(json.dumps(use("1", "Bash", {"command": "ls"}, 0)) + "\n")
    (proj / "sid" / "subagents" / "agent-1.jsonl").write_text("{}\n")
    assert run.copy_transcripts("sid", tmp_path / "out", home=tmp_path)
    main, subs = run.load_transcripts(tmp_path / "out")
    assert len(main) == 1 and len(subs) == 1
    assert not run.copy_transcripts("other", tmp_path / "out2", home=tmp_path)


# ---- repo preparation (real git, synthetic fixture)
def test_prepare_review_repo_and_install(tmp_path):
    fx = tmp_path / "fx"
    (fx / "repo").mkdir(parents=True)
    (fx / "repo" / "a.txt").write_text("base")
    (fx / "repo" / "gone.txt").write_text("x")
    (fx / "head").mkdir()
    (fx / "head" / "b.txt").write_text("new")
    man = {"head_branch": "feature", "head_delete": ["gone.txt"]}
    repo = run.prepare_repo(fx, man, tmp_path / "w")
    assert run.git(repo, "branch", "--show-current").stdout.strip() == "feature"
    assert run.git(repo, "diff", "--name-status", "main..feature").stdout.split() == [
        "A", "b.txt", "D", "gone.txt"]

    src = tmp_path / "src"
    (src / "hex" / "hex-x").mkdir(parents=True)
    (src / "hex" / "hex-x" / "SKILL.md").write_text("skill")
    (src / "hex" / "hex-core").mkdir()
    (src / "hex" / "hex-core" / "ref.md").write_text("no skill file")
    (src / "hex" / "hex-state.md").write_text("rule")
    run.git(src, "init", "-q", "-b", "main")
    run.git(src, "add", "-A")
    run.git(src, "-c", "user.name=t", "-c", "user.email=t@e.invalid", "commit", "-q", "-m", "x")
    run.install_skills(repo, "HEAD", repo_root=src)
    assert (repo / ".claude" / "skills" / "hex-x" / "SKILL.md").read_text() == "skill"
    assert not (repo / ".claude" / "skills" / "hex-core").exists()
    assert (repo / ".claude" / "rules" / "hex-state.md").read_text() == "rule"
    assert ".claude" not in run.git(repo, "status", "--porcelain").stdout


def test_fixture_sha_stable_and_content_sensitive(tmp_path):
    (tmp_path / "a").write_text("1")
    h = run.fixture_sha256(tmp_path)
    assert h == run.fixture_sha256(tmp_path)
    (tmp_path / "a").write_text("2")
    assert h != run.fixture_sha256(tmp_path)


def test_run_process_timeout_kills_group():
    rc, out, err, timed = run.run_process(["sleep", "30"], None, None, 0.5)
    assert timed


# ---- case files and optional fixture validation
def test_case_files_valid():
    for path in sorted((run.HERE / "cases").glob("*.json")):
        c = json.loads(path.read_text())
        assert c["name"] == path.stem and c["fixture"]
        if c.get("runner") == "nox":
            assert c["max_budget_usd"] == 0 and c["install_skills"] is False
            continue
        assert "Bash(git push:*)" in c["disallowed_tools"]
        argv = run.build_argv(c, run.case_prompt(c), "sid")
        if c["name"] in ("review-panel", "review-builtin", "review-builtin-all", "review-builtin-xhigh", "review-rebuild"):
            assert {"Bash(codex:*)", "Bash(codex *)"} <= set(c["disallowed_tools"])
            assert "--append-system-prompt" in argv
    assert "Workflow" in json.loads((run.HERE / "cases" / "review-rebuild.json").read_text())["allowed_tools"]


@pytest.mark.parametrize("name", ["review-panel", "review-builtin", "review-builtin-all", "review-builtin-xhigh", "review-adversary", "review-rebuild"])
def test_new_cases_dry_run(name, capsys):
    assert run.main(["--case", name, "--dry-run"]) == 0
    out = capsys.readouterr().out
    if name == "review-adversary":
        assert '"python3", "<nox.pyz>", "review"' in out and '"claude", "-p"' not in out
    else:
        assert '"claude", "-p"' in out
    assert ("install_skills: False" in out) == (name != "review-panel")


def test_real_fixtures_validate_when_present():
    fx = run.HERE / "fixtures"
    found = False
    for name, kind in (("exec-rust", "execute"), ("review-seeded", "review")):
        m = fx / name / "fixture.json"
        if not m.is_file():
            continue
        found = True
        man = json.loads(m.read_text())
        assert man["name"] == name and man["kind"] == kind and "score" in man
        if kind == "review":
            key = json.loads((fx / name / man["score"]["key"]).read_text())
            assert key["defects"] and all(
                {"id", "kind", "severity", "locations"} <= set(d) for d in key["defects"])
            assert all(d["severity"] in ("block", "high", "warn", "suggest") for d in key["defects"])
        else:
            assert man["score"]["type"] == "hidden-tests" and man["score"]["expected_hidden_tests"] > 0
    if not found:
        pytest.skip("fixtures not present")


def test_incidental_is_neither_match_nor_false_positive():
    key = {"line_tolerance": 1,
           "defects": [{"id": "D1", "severity": "high", "locations": [{"file": "a.py", "lines": [1, 1]}]}],
           "incidental": [{"id": "I1", "locations": [{"file": "a.py", "lines": [20, 20]}]}],
           "decoys": [{"id": "X1", "locations": [{"file": "a.py", "lines": [19, 21]}]}]}
    s = run.score_review([{"file": "a.py", "line": 20}], key)
    assert s["incidental"] == ["I1"] and s["false_positives"] == 0 and s["matched"] == 0


# ---- severity-ordered scoring, precision_warn, buckets
SKEY = {"line_tolerance": 1, "defects": [
    {"id": "D1", "severity": "block", "class": "secret", "difficulty": "easy",
     "locations": [{"file": "a.py", "lines": [10, 10]}]},
    {"id": "D2", "severity": "high", "class": "secret", "difficulty": "hard",
     "locations": [{"file": "b.py", "lines": [10, 10]}]},
    {"id": "D3", "severity": "warn", "locations": [{"file": "c.py", "lines": [10, 10]}]}],
    "decoys": [{"id": "X1", "locations": [{"file": "z.py", "lines": [1, 1]}]}]}


def test_matching_is_severity_ordered():
    s = run.score_review([f("a.py", 10, "suggest"), f("a.py", 10, "block")], SKEY)
    assert s["matched"] == 1 and s["duplicates"] == 1
    assert s["severity"]["per_defect"][0]["reported"] == "block" and s["severity"]["agree"] == 1
    assert s["severity"]["agree_share"] == 1.0
    # missing or unknown severity ranks as warn (as precision counts it): before suggest, after high
    s = run.score_review([f("a.py", 10, "suggest"), {"file": "a.py", "line": 10}], SKEY)
    assert s["severity"]["per_defect"][0]["reported"] is None
    s = run.score_review([f("a.py", 10, "bogus"), f("a.py", 10, "suggest"), f("a.py", 10, "high")], SKEY)
    assert s["severity"]["per_defect"][0]["reported"] == "high"
    s = run.score_review([f("a.py", 10, "suggest"), f("a.py", 10, "bogus")], SKEY)
    assert s["severity"]["per_defect"][0]["reported"] == "bogus"


def test_precision_warn_excludes_suggest_unmatched():
    s = run.score_review([
        f("a.py", 10, "block"),      # matched
        f("q.py", 1, "suggest"),     # unmatched, suggest: not in precision_warn
        f("q.py", 20, "warn"),       # unmatched warn
        {"file": "q.py", "line": 40},  # no severity: counts as warn and above
        f("z.py", 1, "high"),        # decoy at high
    ], SKEY)
    assert s["unmatched"] == 3 and s["unmatched_suggest"] == 1 and s["unmatched_warn"] == 2
    assert s["decoy_hits_warn"] == 1 and len(s["decoy_hits"]) == 1
    assert s["precision_warn"] == pytest.approx(1 / 4)
    assert s["precision"] == pytest.approx(1 / 5)  # all severities, unchanged
    assert run.score_review([f("q.py", 1, "suggest")], SKEY)["precision_warn"] is None


def test_a_repeated_decoy_hit_or_unmatched_finding_counts_once():
    # a union of two arms joins their findings: both arms hit the decoy and report the same stray finding
    s = run.score_review([f("z.py", 1, "suggest"), f("z.py", 2, "high"), f("q.py", 5, "warn"),
                          f("q.py", 6, "suggest"), f("q.py", 20, "suggest"), f("a.py", 10, "block"),
                          f("a.py", 10, "warn")], SKEY)
    assert s["decoy_hits"] == ["X1"] and s["decoy_hits_warn"] == 1  # the strongest of the two counts
    assert s["unmatched"] == 2 and s["unmatched_warn"] == 1 and s["unmatched_suggest"] == 1  # q.py 5 and 6 once
    assert s["duplicates"] == 3  # the repeats, the repeated true positive included
    assert s["false_positives"] == 3 and s["precision"] == pytest.approx(1 / 4)
    assert s["precision_warn"] == pytest.approx(1 / 3)  # matched 1, decoy 1, unmatched warn 1
    # the same finding from two arms scores as it does from one
    one = [f("z.py", 1, "high"), f("q.py", 5, "warn")]
    assert run.score_review(one + one, SKEY)["precision"] == run.score_review(one, SKEY)["precision"]


def test_recall_buckets_and_agree_share():
    s = run.score_review([f("a.py", 10, "block"), f("c.py", 10, "suggest")], SKEY)
    assert s["recall_by_class"] == {"secret": [1, 2], "unclassified": [1, 1]}
    assert s["recall_by_difficulty"] == {"easy": [1, 1], "hard": [0, 1], "unclassified": [1, 1]}
    assert s["severity"]["agree_share"] == 0.5
    assert s["findings_list"] == [f("a.py", 10, "block"), f("c.py", 10, "suggest")]
    n = run.score_review([], SKEY)
    assert n["severity"]["agree_share"] is None and n["findings_list"] == []
    assert run.score_review(None, SKEY)["findings_list"] is None
    # a key without the new fields still scores
    u = run.score_review([f("p/b.py", 5, "block")], KEY)
    assert u["recall_by_class"] == {"unclassified": [1, 4]}


# ---- nox output
NOX_OUT = """status: ok  verdict: needs-attention  reason: none
harness: codex  model: harness default

summary: Block this change. [block/harness] not a header.

[block/harness] Administrator authentication is enabled by a hard-coded default (blobstore/config.py:7)
    Both Config construction and ... (x/y.py:99)
    confidence: high
    recommendation: Default the dedicated ...

[warn/harness] The new Store.list return type breaks maintenance (blobstore/storage.py:103)
    Store.list now returns ObjectInfo entries, but prune_temp calls ...
    confidence: high

[suggest/nox] Range finding (blobstore/handler.py:70-72)
[high/harness] En-dash range (blobstore/handler.py:104\u2013106)
[warn/harness] Finding without a location

containment: mechanism=os-sandbox  write=os  network=os  secrets=False  truncated=False  read-only=True  env-scrubbed=True
counts: neutralized=0 of 0  omitted=0 of 0  filtered=0 of 0
"""


def test_parse_nox_findings():
    p = run.parse_nox_findings(NOX_OUT)
    assert (p["status"], p["verdict"], p["reason"]) == ("ok", "needs-attention", "none")
    assert (p["harness"], p["model"]) == ("codex", "harness default")
    assert p["containment"]["secrets"] is False and p["containment"]["read-only"] is True
    assert p["containment"]["mechanism"] == "os-sandbox"
    assert [(x["severity"], x["kind"], x["file"], x["line"]) for x in p["findings"]] == [
        ("block", "harness", "blobstore/config.py", 7),
        ("warn", "harness", "blobstore/storage.py", 103),
        ("suggest", "nox", "blobstore/handler.py", 70),
        ("high", "harness", "blobstore/handler.py", 104),
        ("warn", "harness", None, None)]
    assert p["findings"][0]["summary"] == "Administrator authentication is enabled by a hard-coded default"
    assert p["findings"][4]["summary"] == "Finding without a location"
    assert run.score_review(p["findings"], SKEY)["matched"] == 0  # a None line never matches


def test_parse_nox_findings_unparsable():
    p = run.parse_nox_findings("")
    assert p["status"] is None and p["findings"] == [] and p["containment"] is None
    assert run.parse_nox_findings(None)["status"] is None


def test_nox_fields_shape():
    ok = run.nox_fields(run.parse_nox_findings(NOX_OUT), False)
    assert ok["cost_usd"] is None and ok["tokens"] is None
    assert ok["cost_note"] == "not counted: Codex subscription quota"
    assert ok["not_counted"] == ["cost_usd", "tokens"]
    assert ok["model_usage"] == {"codex": {"model": "harness default"}}
    assert ok["outcome"] == "success"
    assert ok["derived"]["adversary"]["attempts"] == 1 and ok["derived"]["adversary"]["available"] == 1
    assert "not_derivable" in ok["derived"]["gate_time_share"]
    bad = run.nox_fields(run.parse_nox_findings(
        "status: unavailable  verdict: none  reason: usage limit\nharness: codex  model: m\n"), False)
    assert bad["outcome"] == "nox_unavailable:usage limit" and bad["derived"]["adversary"]["available"] == 0
    assert run.nox_fields(run.parse_nox_findings(""), False)["outcome"] == "harness_error"
    assert run.nox_fields(run.parse_nox_findings(NOX_OUT), True)["outcome"] == "timeout"


def test_validate_record_not_counted():
    r = full_record()
    r["cost_usd"] = r["tokens"] = None
    assert run.validate_record(dict(r))["measured"] is False
    r["not_counted"] = ["cost_usd", "tokens"]
    assert run.validate_record(r)["measured"] is True
    r["model"] = None  # only the listed fields are excused
    assert run.validate_record(r)["measured"] is False
    # a nox run spends no budget in the batch accounting
    assert run.batch_spent([{"cost_usd": None, "max_budget_usd": 0}]) == 0


def test_validate_record_marks_failed_runs_unmeasured_with_a_reason():
    r = full_record()
    r["outcome"] = {"status": "error_max_budget_usd"}
    out = run.validate_record(r)
    assert out["measured"] is False and "error_max_budget_usd" in out["unmeasured_reason"]
    r = full_record()
    assert run.validate_record(r)["measured"] is True and "unmeasured_reason" not in r
    nox = full_record()
    nox.update({"cost_usd": None, "tokens": None, "not_counted": ["cost_usd", "tokens"]})
    nox["outcome"] = {"status": "success"}
    assert run.validate_record(dict(nox))["measured"] is True
    for status in ("nox_failed:no harness", "harness_error", "timeout"):
        nox["outcome"] = {"status": status}
        out = run.validate_record(dict(nox))
        assert out["measured"] is False and status in out["unmeasured_reason"]
    r = full_record()
    r["model"] = None  # a missing field keeps its own reason
    assert "model" in run.validate_record(r)["unmeasured_reason"]


def test_nox_argv_and_main_checkout(tmp_path):
    argv = run.nox_argv("/x/nox.pyz", "/r")
    assert argv[:3] == ["python3", "/x/nox.pyz", "review"] and argv[-2:] == ["--repo", "/r"]
    assert argv[argv.index("--exclude") + 1] == "claude" and argv[argv.index("--harness") + 1] == "codex"
    main = tmp_path / "main"
    main.mkdir()
    run.git(main, "init", "-q", "-b", "main")
    run.git(main, "-c", "user.name=t", "-c", "user.email=t@e.invalid", "commit", "-q", "--allow-empty", "-m", "x")
    wt = tmp_path / "wt"
    run.git(main, "worktree", "add", "-q", "-b", "other", str(wt))
    assert run.main_checkout(wt).resolve() == main.resolve()
    assert run.main_checkout(main).resolve() == main.resolve()
    assert run.nox_pyz_path(main) == main / "nox" / "nox-review" / "scripts" / "nox.pyz"


def test_copy_arm_files_and_exclude(tmp_path):
    evals = tmp_path / "evals"
    (evals / "arms").mkdir(parents=True)
    (evals / "arms" / "a.js").write_text("js")
    fx = tmp_path / "fx"
    (fx / "repo").mkdir(parents=True)
    (fx / "repo" / "a.txt").write_text("base")
    repo = run.prepare_repo(fx, {}, tmp_path / "w")
    run.copy_arm_files(repo, {"arms/a.js": ".hex-eval/a.js"}, evals_dir=evals)
    assert (repo / ".hex-eval" / "a.js").read_text() == "js"
    assert ".hex-eval" not in run.git(repo, "status", "--porcelain").stdout
    assert ".hex-eval/a.js" in (repo / ".git" / "info" / "exclude").read_text()
    with pytest.raises(ValueError):
        run.copy_arm_files(repo, {"arms/a.js": "../escape.js"}, evals_dir=evals)
    run.copy_arm_files(repo, None, evals_dir=evals)  # absent means nothing


def test_commit_arm_files_leaves_a_clean_tree(tmp_path):
    repo = tmp_path / "r"
    repo.mkdir()
    run.git(repo, "init", "-q", "-b", "main")
    run.git(repo, "config", "user.name", "t")
    run.git(repo, "config", "user.email", "t@e.invalid")
    (repo / "hex.md").write_text("a")
    run.git(repo, "add", "-A")
    run.git(repo, "commit", "-q", "-m", "base")
    (repo / "hex.md").write_text("b")
    run.commit_arm_files(repo, {"x": "hex.md"})
    assert run.git(repo, "status", "--porcelain").stdout == ""
    assert run.git(repo, "show", "HEAD:hex.md").stdout == "b"
    run.commit_arm_files(repo, None)  # absent means nothing


def test_execute_run_install_skills_false_and_arm_files(tmp_path, monkeypatch):
    fx = tmp_path / "fx"
    (fx / "repo").mkdir(parents=True)
    (fx / "repo" / "a.txt").write_text("base")
    (fx / "answer_key.json").write_text(json.dumps({"defects": []}))
    (tmp_path / "records").mkdir()
    seen = {}

    def boom(*a, **k):
        raise AssertionError("skills must not be installed")

    def fake_process(argv, cwd, env, timeout):
        seen["argv"], seen["cwd"] = argv, cwd
        seen["arm"] = (cwd / ".hex-eval" / "x.js").is_file()
        seen["skills"] = (cwd / ".claude").exists()
        return 0, NOX_OUT, "", False

    monkeypatch.setattr(run, "install_skills", boom)
    monkeypatch.setattr(run, "run_process", fake_process)
    monkeypatch.setattr(run, "copy_arm_files",
                        lambda repo, af, **k: (repo / ".hex-eval").mkdir() or (repo / ".hex-eval" / "x.js").write_text("j"))
    case = {"name": "n", "runner": "nox", "install_skills": False, "model": "sonnet", "effort": "high",
            "max_budget_usd": 0, "arm_files": {"a": "b"}}
    ctx = {"case": case, "manifest": {"name": "f", "score": {"type": "review-key", "key": "answer_key.json"}},
           "fixture_dir": fx, "batch_id": "b1", "tier": "smoke", "cap_name": "smoke", "model": None,
           "effort": None, "max_budget": 0, "timeout": 5, "keep": False, "records_dir": tmp_path / "records",
           "fixture_sha": "sha", "nox_pyz": tmp_path / "nox.pyz",
           "harness": {"name": "claude-p", "nox_pyz_sha256": "h", "nox_commit": "c"}}
    rec = run.execute_run(ctx, 0, "deadbeef")
    assert seen["arm"] and not seen["skills"] and seen["argv"][:3] == ["python3", str(tmp_path / "nox.pyz"), "review"]
    assert rec["measured"] is True and rec["cost_usd"] is None and rec["max_budget_usd"] == 0
    assert rec["outcome"]["status"] == "success" and rec["flags"][1] == "<nox.pyz>"
    # the [suggest/nox] completeness note is not scored
    assert rec["score"]["findings"] == 4 and rec["derived"]["adversary"]["available"] == 1
    assert (tmp_path / "records" / "b1" / rec["run_id"] / "nox.txt").read_text() == NOX_OUT


def test_score_review_adjacent_incidental_and_decoy_nearest_wins():
    key = {"line_tolerance": 3, "defects": [],
           "incidental": [{"id": "I", "locations": [{"file": "s.py", "lines": [87, 87]}]}],
           "decoys": [{"id": "X", "locations": [{"file": "s.py", "lines": [82, 86]}]}]}
    s = run.score_review([{"file": "s.py", "line": 85, "severity": "warn"},
                          {"file": "s.py", "line": 87, "severity": "warn"}], key)
    assert s["decoy_hits"] == ["X"] and s["incidental"] == ["I"]


def test_build_argv_harness_note_joins_findings_instruction():
    base = {"prompt": "p", "model": "m", "effort": "e", "max_budget_usd": 1, "allowed_tools": ["Bash"]}
    argv = run.build_argv({**base, "append_findings_instruction": True, "harness_note": True}, "p", "sid")
    sp = argv[argv.index("--append-system-prompt") + 1]
    assert sp == run.FINDINGS_INSTRUCTION + "\n\n" + run.HARNESS_NOTE
    argv = run.build_argv({**base, "harness_note": True}, "p", "sid")
    assert argv[argv.index("--append-system-prompt") + 1] == run.HARNESS_NOTE


# ---- whole-run derived counts
def asst(mid, t, blocks, model="claude-x"):
    return {"type": "assistant", "timestamp": iso(t),
            "message": {"id": mid, "model": model, "content": blocks}}


def tu(i, name, inp):
    return {"type": "tool_use", "id": i, "name": name, "input": inp}


def test_permission_denials_counted_from_transcripts():
    msg = "Permission to use Bash has been denied because Claude Code is running in don't ask mode."
    t = [use("1", "Bash", {"command": "x"}, 0), res("1", 1, msg, True), res("1", 1, msg, True),
         use("2", "Bash", {"command": "y"}, 2), res("2", 3, "Exit code 1\nboom", True),
         use("3", "Bash", {"command": "z"}, 4), res("3", 5, "mentions Permission to use Bash has been denied", False),
         use("4", "Read", {}, 6), res("4", 7, [{"type": "text", "text": msg}], True)]
    sub = [use("5", "Edit", {}, 8), res("5", 9, msg.replace("Bash", "Edit"), True)]
    assert run.permission_denials([t, sub]) == 3


def test_whole_run_span():
    main = [{"type": "queue-operation", "timestamp": iso(0)},
            asst("m1", 1, [tu("1", "Bash", {})]), asst("m1", 2, [tu("2", "Bash", {})]),
            res("1", 50), asst("m2", 100, []), {"type": "last-prompt"}]
    assert run.whole_run(main) == {"duration_ms": 100000, "num_turns": 2}
    assert run.whole_run(None) is None and run.whole_run([{"type": "x"}]) is None


def test_load_transcripts_counts_agents_once(tmp_path):
    sa = tmp_path / "session" / "subagents"
    wf = sa / "workflows" / "wf_1"
    wf.mkdir(parents=True)
    (tmp_path / "main.jsonl").write_text("{}\n")
    (sa / "agent-a.jsonl").write_text("{}\n")
    (sa / "agent-a.meta.json").write_text("{}")
    (wf / "agent-b.jsonl").write_text("{}\n")
    (wf / "agent-b.meta.json").write_text("{}")
    (wf / "journal.jsonl").write_text('{"type":"launched"}\n')   # a log, not an agent
    (sa / "agent-c.meta.json").write_text("{}")                   # meta without a transcript
    main, subs = run.load_transcripts(tmp_path)
    assert len(subs) == 3
    assert sorted(run.is_workflow_agent(t) for t in subs) == [False, False, True]  # a, c, and wf/agent-b


def test_derive_splits_workflow_agents_from_subagents():
    wf = run.Transcript([asst("w", 1, [], "claude-sonnet")], workflow=True)
    d = run.derive([use("1", "Bash", {"command": "ls"}, 0), res("1", 1)], [[], [], wf, run.Transcript([], True)],
                   10, {})
    assert (d["subagents"]["value"], d["workflow_agents"]["value"], d["agents_total"]["value"]) == (2, 2, 4)
    assert "workflows/" in d["workflow_agents"]["method"]
    n = run.derive(None, [], 10, {})
    assert all(n[k]["value"] is None and "not_derivable" in n[k]
               for k in ("subagents", "workflow_agents", "agents_total"))
    assert all("not_derivable" in run.nox_fields({}, False)["derived"][k]
               for k in ("subagents", "workflow_agents", "agents_total"))


def test_counts_full_gate_review_fix_and_models():
    gate = run.gate_matcher({"gate_commands": ["cargo test --workspace"]})
    main = [use("1", "Bash", {"command": "cargo test --workspace"}, 0), res("1", 1),
            use("2", "Skill", {"skill": "hex-review"}, 10), res("2", 11),
            use("3", "Agent", {"description": "Review P1 spec seat"}, 12), res("3", 13),
            use("4", "Agent", {"description": "Fix P1 review findings"}, 14), res("4", 15),
            use("5", "Agent", {"description": "Step P1.1 build"}, 16), res("5", 17),
            use("6", "Workflow", {"scriptPath": ".x/review-rebuild.js"}, 40), res("6", 41),
            use("7", "Skill", {"skill": "code-review"}, 60), res("7", 61)]
    sub = [use("8", "Edit", {"file_path": "a"}, 20), res("8", 21),
           use("9", "Bash", {"command": "cd w && cargo test --workspace --offline"}, 30), res("9", 31),
           use("10", "Write", {"file_path": "b"}, 45), res("10", 46)]
    subs = [sub, [asst("a", 1, [], "claude-sonnet"), asst("b", 2, [], "claude-opus")],
            [asst("c", 1, [], "claude-sonnet")], []]
    d = run.derive(main, subs, 100, {"gate_commands": ["cargo test --workspace"]})
    assert d["full_gate_runs"]["value"] == 2 and "method" in d["full_gate_runs"]
    # Skill hex-review, Agent "Review ... seat", Workflow review-rebuild, Skill code-review; the fixer is not one
    assert d["review_calls"]["value"] == 4 and "method" in d["review_calls"]
    # hex-review(10) and seat(12): edit at 20 follows; workflow(40): Write at 45; code-review(60): none
    assert d["fix_rounds"]["value"] == 2 and "method" in d["fix_rounds"]
    # model = first assistant message's message.model; none found -> "unknown"
    assert d["subagents_by_model"]["value"] == {"claude-sonnet": 2, "unknown": 2}
    assert d["subagents"]["value"] == 4


@pytest.mark.parametrize("inp,hit", [
    ({"description": "Stage 1 spec review"}, True),
    ({"description": "Stage 2 doc-reviewer"}, True),
    ({"description": "Documentation drift review"}, True),
    ({"description": "Review P1 spec seat"}, True),
    ({"description": "Spec seat", "subagent_type": "reviewer"}, True),
    ({"description": "Docs seat", "subagent_type": "doc-reviewer"}, True),
    ({"description": "Address review findings"}, False),
    ({"description": "Apply review fixes"}, False),
    ({"description": "Fix P1 review findings"}, False),
    ({"description": "Resolve the review comments", "subagent_type": "general-purpose"}, False),
    ({"description": "Implement review feedback"}, False),
    ({"description": "Step P1.1 build"}, False),
])
def test_review_call_names_the_seat_not_the_fixer(inp, hit):
    assert run._review_call({"name": "Agent", "input": inp}) is hit


def test_fix_rounds_ignore_a_fixer_described_as_review_work():
    calls = [{"name": "Agent", "input": {"description": "Stage 1 spec review"}, "ts": 1},
             {"name": "Agent", "input": {"description": "Address review findings"}, "ts": 2},
             {"name": "Edit", "input": {}, "ts": 3},
             {"name": "Agent", "input": {"description": "Apply review fixes"}, "ts": 4},
             {"name": "Agent", "input": {"description": "Stage 2 quality review"}, "ts": 5},
             {"name": "Edit", "input": {}, "ts": 6}]
    assert sum(run._review_call(c) for c in calls) == 2 and run._fix_rounds(calls) == 2


def test_derive_new_counts_not_derivable_without_transcript_or_gate():
    d = run.derive(None, [], 10, {"gate_commands": ["x"]})
    for k in ("full_gate_runs", "review_calls", "fix_rounds", "subagents_by_model"):
        assert d[k]["value"] is None and "not_derivable" in d[k]
    d = run.derive([use("1", "Bash", {"command": "ls"}, 0)], [], 10, {})
    assert "not_derivable" in d["full_gate_runs"] and d["review_calls"]["value"] == 0
    assert d["subagents_by_model"]["value"] == {}


# ---- rederive
def _write_run(records, batch, run_id, main, subs, rec_extra=None):
    d = records / batch / run_id
    (d / "session" / "subagents").mkdir(parents=True)
    (d / "main.jsonl").write_text("\n".join(json.dumps(e) for e in main) + "\n")
    for i, sub in enumerate(subs):
        (d / "session" / "subagents" / f"agent-{i}.jsonl").write_text("\n".join(json.dumps(e) for e in sub) + "\n")
    rec = {"run_id": run_id, "batch_id": batch, "case": "c", "fixture": {"name": "fx"}, "wall_s": 100.0,
           "duration_ms": 5, "num_turns": 1, "transcript": f"{batch}/{run_id}",
           "outcome": {"status": "success", "permission_denials": 0},
           "derived": {"subagents": {"value": 99}}, **(rec_extra or {})}
    return rec


def test_rederive_file_writes_new_file_and_keeps_original(tmp_path):
    msg = "Permission to use Bash has been denied because Claude Code is running in don't ask mode."
    main = [asst("m1", 0, [tu("1", "Bash", {"command": "cargo test --workspace"})]), res("1", 10, msg, True),
            asst("m2", 20, [])]
    rec = _write_run(tmp_path, "b1", "r1", main, [[asst("s", 1, [], "claude-x")]],
                     {"outcome": {"status": "success", "permission_denials": 1}})
    nox = {"run_id": "n", "case": "c", "transcript": None, "derived": {"subagents": {"value": None}}}
    other = {"cases": 3}
    src = tmp_path / "b1.jsonl"
    src.write_text("\n".join(json.dumps(x) for x in (rec, nox, other)) + "\n")
    before = src.read_text()
    fx = {"fx": {"gate_commands": ["cargo test --workspace"]}}
    out = run.rederive_file(src, fx)
    assert out == tmp_path / "b1.rederived.jsonl" and src.read_text() == before
    new = [json.loads(line) for line in out.read_text().splitlines()]
    r = new[0]
    assert r["derived"]["subagents"]["value"] == 1 and r["derived"]["full_gate_runs"]["value"] == 1
    assert r["outcome"]["permission_denials"] == 1 and r["outcome"]["permission_denials_result"] == 1
    assert r["duration_ms"] == 20000 and r["duration_ms_last_query"] == 5
    assert r["num_turns"] == 2 and r["num_turns_last_query"] == 1
    assert new[1] == nox and new[2] == other


def test_rederive_reports_pass_through_and_warns_on_missing_files(tmp_path, capsys):
    rec = _write_run(tmp_path, "b1", "r1", [asst("m1", 0, [])], [], {"fixture": {"name": "nofx"}, "case": "nocase"})
    rec2 = dict(rec, run_id="r2")
    nox = {"run_id": "n", "case": "c", "transcript": None}
    lost = {"run_id": "l", "case": "c", "transcript": "b1/gone"}  # transcript dir without a main.jsonl
    src = tmp_path / "b1.jsonl"
    src.write_text("\n".join(json.dumps(x) for x in (rec, rec2, nox, lost)) + "\n")
    run.rederive_file(src)
    cap = capsys.readouterr()
    assert "2 of 4 records passed through unchanged" in cap.out
    assert cap.err.count("nofx") == 1 and cap.err.count("nocase") == 1  # once per name, not per record
    assert "fixtures/nofx/fixture.json not found" in cap.err and "cases/nocase.json not found" in cap.err
    run.rederive_file(src, {"nofx": {}})  # manifests given: no file lookup, no warning
    assert capsys.readouterr().err == ""


def test_apply_transcripts_without_transcript_keeps_result_values():
    rec = {"duration_ms": 7, "num_turns": 2, "outcome": {"permission_denials": 3}}
    run.apply_transcripts(rec, None, [], {}, 10)
    assert rec["duration_ms"] == 7 and rec["num_turns"] == 2 and rec["outcome"]["permission_denials"] == 3
    assert "not_derivable" in rec["derived"]["review_calls"]


def test_rederive_cli_and_dry_run_unchanged(tmp_path, capsys):
    src = tmp_path / "x.jsonl"
    src.write_text(json.dumps({"case": "c"}) + "\n")
    assert run.main(["--rederive", str(src)]) == 0
    assert (tmp_path / "x.rederived.jsonl").is_file()
    assert run.parse_args(["--case", "review-builtin", "--dry-run"]).rederive is None


def test_claude_cases_declare_gate_commands_from_the_fixture_verify():
    for f in sorted((run.HERE / "cases").glob("*.json")):
        c = json.loads(f.read_text())
        if c.get("runner") == "nox":
            continue
        man = json.loads((run.HERE / "fixtures" / c["fixture"] / "fixture.json").read_text())
        assert " ".join(man["verify"][0]).startswith(c["gate_commands"][0]), f.name
        assert run.gate_spec(c, man)["gate_commands"] == c["gate_commands"]
    assert run.gate_spec({}, {"gate_pattern": "x"}) == {"gate_pattern": "x"}
