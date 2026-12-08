"""Tests for the spine's config verb: the YAML reader, resolve, check and the seven workflow checks."""
import re
from pathlib import Path



REPO = Path(__file__).resolve().parents[2]
CONFIG_MD = REPO / "hex" / "hex-core" / "references" / "config.md"

BLOCK = """# hex

## Preferences

```yaml
# hex config, vocabulary v5.
limits:
  max-workers: 6
  adversary-timeout: 45
  loop-rounds: 0
perspective:
  always: []
```

- prose
"""


def mem(tmp_path, text):
    p = tmp_path / ".agents" / "memory" / "hex.md"
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")


def prefs(yaml_text, header="# hex config, vocabulary v5.\n"):
    return "# hex\n\n## Preferences\n\n```yaml\n" + header + yaml_text + "```\n\n- prose\n"


def checks(items):
    return [i["check"] for i in items]


def warn_for(res, key):
    return [w for w in res["warnings"] if w["key"] == key]


# --- the YAML reader ---------------------------------------------------------


# --- block extraction ----------------------------------------------------------


# --- defaults and the real repo --------------------------------------------------


# --- the Complete example ------------------------------------------------------

def complete_example():
    md = CONFIG_MD.read_text(encoding="utf-8")
    m = re.search(r"## Complete example\n+````markdown\n(.*?)\n````", md, re.S)
    return m.group(1)


# --- dotted keys (C-222) ----------------------------------------------------------


# --- clamps, floors, types -------------------------------------------------------------


# --- unknown keys and legacy vocabulary -------------------------------------------


# --- perspectives ---------------------------------------------------------------------


# --- config check: ids -----------------------------------------------------------------


# --- config check: the seven workflow checks --------------------------------------------

PLAN_PHASES = ["Discover", "Classify", "Design", "Decompose", "Review"]


def fork_text(rows, sections=None, stamp="Forked from tier-medium.md @ hex 0.6.0", skill="hex-plan"):
    """rows: [(phase, depends, roles, count, gate)]; sections default to one body per row."""
    out = ["# Fork", "", stamp, "", "| Phase | Depends on | Roles | Count | Gate |", "|---|---|---|---|---|"]
    out += ["| %s | %s | %s | %s | %s |" % r for r in rows]
    out.append("")
    for name in (sections if sections is not None else [r[0] for r in rows]):
        out += ["## Phase: %s" % name, "", "Body of %s." % name, ""]
    return "\n".join(out)


def plan_rows():
    return [("Discover", "\u2014", "explorer", "1", "files listed"),
            ("Classify", "Discover", "\u2014", "\u2014", "tier set"),
            ("Design", "Classify", "\u2014", "\u2014", "design written"),
            ("Decompose", "Design", "\u2014", "\u2014", "pipelines emitted"),
            ("Review", "Decompose", "reviewer", "1", "verdict recorded")]


def wf_items(res, n):
    return [i for i in res["errors"] + res["warnings"] if i["check"] == "workflow-%d" % n]


# --- CLI -----------------------------------------------------------------------------------

def test_cli_config_resolve(hex_run, tmp_path):
    mem(tmp_path, prefs("limits:\n  max-workers: 7\n"))
    code, data, _, _ = hex_run("--root", tmp_path, "config", "resolve", "--json")
    assert code == 0 and data["ok"] and data["command"] == "config resolve"
    assert data["values"]["limits.max-workers"] == {"value": 7, "source": "block", "line": 8, "note": None}
    code, _, out, _ = hex_run("--root", tmp_path, "config", "resolve")
    assert code == 0 and "limits.max-workers = 7" in out


def test_cli_config_check(hex_run, tmp_path):
    mem(tmp_path, prefs("limits:\n  max-workers: 7\n"))
    code, data, _, _ = hex_run("--root", tmp_path, "config", "check", "--json")
    assert code == 0 and data["ok"] and data["command"] == "config check" and data["errors"] == []
    mem(tmp_path, prefs("perspectives:\n  never:\n    - reviewer:spec\n"))
    code, data, _, _ = hex_run("--root", tmp_path, "config", "check", "--json")
    assert code == 1 and not data["ok"] and data["errors"][0]["check"] == "config-never-spec"
    code, _, out, _ = hex_run("--root", tmp_path, "config", "check")
    assert code == 1 and "[config-never-spec]" in out


# --- review round: regression tests ----------------------------------------------------------


def fork_without_research(tmp_path):
    wf = tmp_path / ".agents" / "workflows" / "fork.md"
    wf.parent.mkdir(parents=True, exist_ok=True)
    wf.write_text(fork_text(plan_rows()), encoding="utf-8")


# --- finder (vocabulary v6) -----------------------------------------------------

FINDER = "finder:\n  skill: code-review\n  high: high --max-findings all\n  xhigh: xhigh --max-findings all\n"
FINDER_VALUE = {"skill": "code-review", "high": "high --max-findings all", "xhigh": "xhigh --max-findings all"}
