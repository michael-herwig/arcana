"""The harness reaches the spine through the test-only ocx shim: PATH, HEX_SHIM_VERSION, HEX_SPINE_BIN."""
import json
import os
import subprocess
from pathlib import Path

import pytest

import case_run
import e2e
import plugin_eval
import run

META = {"target_directory": "/t", "packages": [{"name": "other", "version": "9.9.9"},
                                              {"name": "hex", "version": "1.2.3"}]}


@pytest.fixture
def fake_cargo(monkeypatch):
    calls = []
    monkeypatch.setattr(run, "cargo_metadata", lambda root=run.REPO_ROOT: META)
    monkeypatch.setattr(run, "build_spine", lambda meta, root=run.REPO_ROOT: calls.append(root) or "/t/debug/hex")
    return calls


def test_shim_dir_holds_an_executable_ocx():
    assert os.access(run.SHIM_DIR / "ocx", os.X_OK)


def test_use_shim_puts_the_shim_first_and_sets_version_and_binary(fake_cargo):
    env = {"PATH": "/usr/bin:/bin"}
    run.use_shim(env)
    assert env["PATH"].split(os.pathsep)[:2] == [str(run.SHIM_DIR), "/usr/bin"]
    assert env["HEX_SHIM_VERSION"] == "1.2.3"
    assert env["HEX_SPINE_BIN"] == "/t/debug/hex"
    assert len(fake_cargo) == 1


def test_use_shim_keeps_a_given_binary_and_never_builds(fake_cargo):
    env = {"PATH": "/bin", "HEX_SPINE_BIN": "/mine/hex"}
    run.use_shim(env)
    run.use_shim(env)
    assert env["HEX_SPINE_BIN"] == "/mine/hex" and fake_cargo == []
    assert env["PATH"].split(os.pathsep).count(str(run.SHIM_DIR)) == 1


def test_use_shim_without_cargo_exits_with_a_message(monkeypatch):
    def boom(root=run.REPO_ROOT):
        raise FileNotFoundError("cargo")
    monkeypatch.setattr(run, "cargo_metadata", boom)
    with pytest.raises(SystemExit, match="cargo"):
        run.use_shim({"PATH": "/bin"})


def test_build_spine_runs_the_documented_cargo_build(tmp_path):
    seen = []
    exe = run.build_spine({"target_directory": str(tmp_path)}, tmp_path, runner=lambda argv, **kw: seen.append(argv))
    assert seen == [["cargo", "build", "-p", "hex", "--manifest-path", str(tmp_path / "Cargo.toml"), "-j", "4"]]
    assert exe == str(tmp_path / "debug" / "hex")


def test_spine_argv_is_the_c2901_form_through_the_real_shim(tmp_path):
    env = {"PATH": "/usr/bin:/bin", "HEX_SPINE_BIN": "/bin/echo"}
    env["HEX_SHIM_VERSION"] = "1.2.3"
    os_env = dict(os.environ)
    os.environ.update(env | {"PATH": f"{run.SHIM_DIR}{os.pathsep}/usr/bin:/bin"})
    try:
        argv = run.spine_argv("goal", "render", "g.md")
        assert argv == ["ocx", "package", "exec", "ocx.sh/arcana/hex:1.2.3", "--", "hex", "goal", "render", "g.md"]
        r = subprocess.run(argv, capture_output=True, text=True)
        assert (r.returncode, r.stdout) == (0, "goal render g.md\n")
        os.environ["HEX_SHIM_VERSION"] = "0.0.1"
        assert subprocess.run(argv, capture_output=True, text=True).returncode == 79
    finally:
        os.environ.clear()
        os.environ.update(os_env)


def test_expand_prompt_fills_the_version_token(monkeypatch):
    monkeypatch.setenv("HEX_SHIM_VERSION", "1.2.3")
    assert run.expand_prompt("ocx.sh/arcana/hex:{{HEX_SHIM_VERSION}} -- hex") == "ocx.sh/arcana/hex:1.2.3 -- hex"


def test_loop_cases_call_the_c2901_form_not_the_python_spine():
    loops = [c for c in case_run.load_cases() if c["name"].startswith("loop-")]
    rendering = [c for c in loops if "goal render" in c["prompt"]]
    assert len(rendering) == 11
    for c in loops:
        assert "hex.py" not in c["prompt"], c["name"]
    for c in rendering:
        assert "`ocx package exec ocx.sh/arcana/hex:{{HEX_SHIM_VERSION}} -- hex goal render" in c["prompt"], c["name"]


def test_no_scaffold_or_lib_calls_the_python_spine():
    root = case_run.CASES_DIR
    for p in list(root.glob("*/scaffold.sh")) + list((root / "_lib").glob("*.sh")):
        assert "scripts/hex.py" not in p.read_text(), p


def test_case_run_build_argv_expands_the_version(monkeypatch):
    monkeypatch.setenv("HEX_SHIM_VERSION", "1.2.3")
    case = {"prompt": "run ocx.sh/arcana/hex:{{HEX_SHIM_VERSION}}", "max_turns": 3, "tools": None, "graders": []}
    a = type("A", (), {"model": "m", "effort": "e", "max_budget_usd": 1})()
    argv = case_run.build_argv(case, "sid", a)
    assert argv[2] == "run ocx.sh/arcana/hex:1.2.3"


def _argv_for(name):
    case = {"name": name, "prompt": "p", "max_turns": 3, "tools": None, "graders": []}
    a = type("A", (), {"model": "m", "effort": "e", "max_budget_usd": 1})()
    return case_run.build_argv(case, "sid", a)


def test_every_loop_case_denies_schedule_wakeup():
    argv = _argv_for("loop-misrouted-notice")
    assert argv[argv.index("--disallowedTools") + 1] == "ScheduleWakeup"
    for c in case_run.load_cases():
        if c["name"].startswith("loop-"):
            assert "ScheduleWakeup" not in case_run.tool_grants(c), c["name"]


def test_other_cases_carry_no_deny():
    assert "--disallowedTools" not in _argv_for("review-red-gate")


def test_case_run_main_sets_up_the_shim_except_on_dry_run(monkeypatch, tmp_path):
    seen = []
    monkeypatch.setattr(case_run, "RECORDS", tmp_path / "records")
    monkeypatch.setattr(run, "use_shim", lambda *a, **k: seen.append("shim"))
    monkeypatch.setattr(run, "resolve_commit", lambda c: "0" * 40)
    monkeypatch.setattr(case_run, "stage_evals", lambda d: Path(d))
    monkeypatch.setattr(case_run, "run_all", lambda *a, **k: [])
    assert case_run.main(["--case", "loop-all-parked", "--dry-run"]) == 0
    assert seen == []
    case_run.main(["--case", "loop-all-parked"])
    assert seen == ["shim"]


def test_plugin_eval_main_sets_up_the_shim_and_launches_with_it(monkeypatch, tmp_path):
    seen, launched = [], []
    monkeypatch.setattr(run, "use_shim", lambda *a, **k: seen.append("shim"))
    monkeypatch.setattr(run, "resolve_commit", lambda c: "0" * 40)
    monkeypatch.setattr(plugin_eval, "stage", lambda commit, dest: (Path(dest) / "skills").mkdir(parents=True) or Path(dest))
    monkeypatch.setattr(run, "HERE", tmp_path)
    monkeypatch.setattr(plugin_eval.subprocess, "run",
                        lambda argv, **kw: launched.append(kw) or subprocess.CompletedProcess(argv, 0))
    assert plugin_eval.main(["--dry-run"]) == 0 and seen == []
    assert plugin_eval.main([]) == 0
    assert seen == ["shim"] and launched


def test_e2e_spine_uses_the_shim_form(monkeypatch, tmp_path):
    got = []
    monkeypatch.setenv("HEX_SHIM_VERSION", "1.2.3")
    monkeypatch.setattr(e2e, "sh", lambda cwd, *cmd: got.append(cmd) or json.dumps({"ok": 1}))
    assert e2e.spine(tmp_path, "plan", "lint", "p.md", "--json") == {"ok": 1}
    assert got == [("ocx", "package", "exec", "ocx.sh/arcana/hex:1.2.3", "--", "hex", "plan", "lint", "p.md", "--json")]
    assert "hex.py" not in e2e.plan_prompt("task")
