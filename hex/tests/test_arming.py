"""Unit checks of `arming.py`'s helpers: the live run needs docker and grim, these do not."""
import importlib.util
import json
import subprocess
import tomllib
from pathlib import Path
from types import SimpleNamespace

import pytest

SPEC = importlib.util.spec_from_file_location("arming", Path(__file__).with_name("arming.py"))
arming = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(arming)


ROOT = Path(__file__).resolve().parents[2]
# The version every pin site carries (`task hex:pin` rewrites them to it).
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
RULE = "Bash(ocx package exec ocx.sh/arcana/hex:%s -- hex *)" % VERSION


def test_hook_toml_pins_one_package_id():
    assert arming.guard_pins() == ["ocx.sh/arcana/hex:%s" % VERSION]


def test_shipped_allow_rule_is_the_arming_rule():
    shipped = tomllib.loads((ROOT / "hex/settings/hex-permissions.toml").read_text())
    assert shipped["claude"]["permissions"]["allow"] == [arming.allow_rule(VERSION)] == [RULE]


def test_the_pinned_hex_call_is_auto_approved():
    assert arming.auto_approved([RULE], arming.allow_call(VERSION) + " status --json")


def test_every_s2906_negative_needs_a_fresh_approval():
    assert [c for c in arming.allow_negatives(VERSION) if arming.auto_approved([RULE], c)] == []


@pytest.mark.parametrize("widened", ["Bash(*)", "Bash(ocx *)", "Bash(ocx package exec *)",
                                     "Bash(ocx package exec ocx.sh/arcana/hex:%s -- *)" % VERSION])
def test_a_widened_allow_rule_approves_a_negative(widened):
    assert [c for c in arming.allow_negatives(VERSION) if arming.auto_approved([widened], c)]


@pytest.mark.parametrize("stdout, want", [
    ("", (None, True)),
    ('{"hookSpecificOutput": {"permissionDecision": "deny"}}', ("deny", True)),
    ("Error: ocx shim: unexpected arguments", (None, False)),
])
def test_parse_decision_flags_unparsed_output(stdout, want):
    assert arming.parse_decision(stdout) == want


def test_start_registry_removes_the_container_when_docker_port_fails(monkeypatch):
    monkeypatch.delenv("HEX_ARMING_REGISTRY", raising=False)
    calls = []

    def fake_run(cmd, **_kw):
        if cmd[:2] == ["docker", "port"]:
            raise RuntimeError("no port")
        return SimpleNamespace(stdout="")

    monkeypatch.setattr(arming, "run", fake_run)
    monkeypatch.setattr(subprocess, "run", lambda cmd, **_kw: calls.append(cmd))
    with pytest.raises(RuntimeError):
        arming.start_registry()
    assert calls and calls[0][:3] == ["docker", "rm", "-f"]


def test_spine_resolves_a_relative_binary(monkeypatch, tmp_path):
    meta = {"packages": [{"name": "hex", "version": "1.2.3"}], "target_directory": str(tmp_path)}
    monkeypatch.setattr(arming.shutil, "which", lambda _name: "cargo")
    monkeypatch.setattr(arming, "run", lambda *_a, **_kw: SimpleNamespace(stdout=json.dumps(meta)))
    monkeypatch.setenv("HEX_SPINE_BIN", "rel/hex")
    monkeypatch.chdir(tmp_path)
    binary, version = arming.spine()
    assert Path(binary) == (tmp_path / "rel" / "hex").resolve()
    assert version == "1.2.3"
