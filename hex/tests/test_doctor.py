"""Tests for the spine's doctor verb: git version table, each check, read-only proof, CLI."""
import json
import os
from pathlib import Path

import pytest
from conftest import spine_expect


RULE_PREFIX = "Bash(python3 /"
OCX_ROWS = ["ocx-path", "ocx-verification", "ocx-env", "guard-ready", "allow-rule-version", "embedded-version"]


def home_settings(data):
    p = Path(os.path.expanduser("~")) / ".claude" / "settings.json"
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(data if isinstance(data, str) else json.dumps(data), encoding="utf-8")


def check(res, cid):
    return next(c for c in res["checks"] if c["id"] == cid)


LOCAL = ".agents/worktrees/\n.agents/retro/inbox/\n"


def memory(repo, pointers):
    repo.write(".agents/memory/hex.md", "# hex\n\n## Pointers\n\n%s\n\n## Preferences\n" % pointers)


def snapshot(*roots):
    out = {}
    for r in roots:
        for p in sorted(Path(r).rglob("*")):
            if ".git" in p.relative_to(r).parts[:1]:
                continue
            out[str(p)] = (p.stat().st_mtime_ns, p.read_bytes() if p.is_file() else None)
    return out


@pytest.fixture
def no_ocx(tmp_path, monkeypatch):
    """A PATH without any `ocx` and an empty OCX_HOME: the binary's ocx rows never spawn a host ocx."""
    dirs = [d for d in os.environ["PATH"].split(os.pathsep) if d and not (Path(d) / "ocx").exists()]
    monkeypatch.setenv("PATH", os.pathsep.join(dirs))
    monkeypatch.setenv("OCX_HOME", str(tmp_path / "ocx-home"))


def test_cli(repo, hex_run, no_ocx):
    code, data, out, _ = hex_run("--root", repo.path, "doctor", "--json")
    assert code in (0, 1) and data["command"] == "doctor" and data["ok"] == (code == 0)
    assert len(data["checks"]) == spine_expect(13, 13 + len(OCX_ROWS))
    assert data["fix"] is None and data["guard"]["state"] == "unknown"
    # adr_0029 C-2920: the oracle lacks the six ocx rows; the binary appends them after the 13.
    assert [c["id"] for c in data["checks"][13:]] == spine_expect([], OCX_ROWS)
    assert all(c["status"] != "fail" for c in data["checks"][13:])
    assert [c["status"] for c in data["checks"][13:17]] == spine_expect([], ["missing", "missing", "ok", "missing"])
    code, _, out, _ = hex_run("--root", repo.path, "doctor")
    assert out.count("doctor: ") == spine_expect(13, 13 + len(OCX_ROWS))


# ---- --fix


SETTINGS = ".claude/settings.local.json"
DRIVER = ".claude/workflows/hex-drive.js"


def read_json(repo, rel=SETTINGS):
    return json.loads((repo.path / rel).read_text(encoding="utf-8"))


# ---- rewrite-hook and guard

def pre(groups):
    return {"hooks": {"PreToolUse": groups}}


def arm(repo, tmp_path, scope="project", artifact="hex-guard", token="tok123", size=None):
    d = tmp_path / "grimdir"
    d.mkdir(exist_ok=True)
    disp = {"roots": {token: {"hooks": [{"artifact": artifact, "client": "claude", "event": "PreToolUse",
                                         "id": "bash", "matcher": "Bash"}], "root": str(repo.path)}}}
    text = json.dumps(disp)
    if size:
        text += " " * size
    (d / "dispatch.json").write_text(text, encoding="utf-8")
    entry = {"matcher": "Bash", "hooks": [{"type": "command", "command": "%s/grim-hook claude PreToolUse %s" % (d, token),
                                            "com.grimoire.managed": "hook-dispatcher"}]}
    if scope == "project":
        repo.write(SETTINGS, json.dumps(pre([entry])))
    else:
        home_settings(pre([entry]))


# --- finder and adversary state --------------------------------------------------

NOT_FOUND = "not found on disk (it may be a client built-in)"


def prefs_block(repo, yaml_text):
    repo.write(".agents/memory/hex.md", "# hex\n\n## Preferences\n\n```yaml\n# hex config, vocabulary v6.\n%s```\n" % yaml_text)
