"""Tests for the spine's width verb: the derived worker width."""

import pytest


BIG = {"cores": 64, "ram_gb": 256.0, "disk_free_gb": 2000.0, "disk_path": "/", "wsl": False}


# --- preference from config --------------------------------------------------------

def write_prefs(tmp_path, yaml_text):
    p = tmp_path / ".agents" / "memory" / "hex.md"
    p.parent.mkdir(parents=True)
    p.write_text("## Preferences\n\n```yaml\n" + yaml_text + "```\n", encoding="utf-8")


# --- --plan ------------------------------------------------------------------------


# --- machine() -----------------------------------------------------------------------


# --- CLI --------------------------------------------------------------------------------

def test_cli_width_free(hex_run, tmp_path):
    code, data, _, _ = hex_run("--root", tmp_path, "width", "--kind", "free", "--items", "5", "--preference", "3",
                               "--json")
    assert code == 0 and data["ok"] and data["command"] == "width" and data["width"] == 3
    assert data["bound_by"] == ["preference"]
    code, _, out, _ = hex_run("--root", tmp_path, "width", "--kind", "free", "--items", "5")
    assert code == 0 and out.startswith("width: 5 (free)")


def test_cli_width_build_has_machine_figures(hex_run, tmp_path):
    code, data, _, _ = hex_run("--root", tmp_path, "width", "--items", "2", "--preference", "auto", "--json")
    assert code == 0 and data["kind"] == "build" and 1 <= data["width"] <= 2
    assert set(data["bounds"]) == {"items", "preference", "cores", "ram", "disk"}


def test_cli_missing_items_is_usage_error(hex_run, tmp_path):
    code, data, _, _ = hex_run("--root", tmp_path, "width", "--json")
    assert code == 2 and data["ok"] is False and data["command"] == "width" and "--items" in data["error"]


def test_cli_bad_preference_is_usage_error(hex_run, tmp_path):
    code, data, _, _ = hex_run("--root", tmp_path, "width", "--items", "2", "--preference", "many", "--json")
    assert code == 2 and not data["ok"]


# --- review round: regression tests ------------------------------------------------------------


def test_cli_plan_not_ok_is_usage_error(hex_run, tmp_path):
    code, data, _, _ = hex_run("--root", tmp_path, "width", "--kind", "free", "--plan", "nope.md", "--json")
    assert code == 2 and data["ok"] is False and "nope.md" in data["error"]


@pytest.mark.parametrize("flag,value", [
    ("--preference", "\u00b2"), ("--preference", "-3"), ("--preference", "0"),
    ("--cores-per-worker", "nan"), ("--cores-per-worker", "inf"), ("--ram-per-worker-gb", "-inf"),
    ("--disk-per-worker-gb", "0")])
def test_cli_bad_numbers_are_usage_errors(hex_run, tmp_path, flag, value):
    code, data, _, err = hex_run("--root", tmp_path, "width", "--items", "2", flag + "=" + value, "--json")
    assert code == 2 and data["ok"] is False and data["error"] and "Traceback" not in err
