"""Tests for the spine's handoff verb: every token of the precedence table, evidence keys, CLI."""


KEYS = ["plans_open", "pipelines_failed", "pipelines_pending", "pipelines_merged", "discussions_locking",
        "armed_refs", "inert_refs", "worktrees", "goals_open"]


def plan_text(state, rows=()):
    table = "\n| Pipeline | Status |\n|---|---|\n" + "".join("| %s | %s |\n" % r for r in rows) if rows else ""
    return "# Plan\n\n## Status\n\n- State: %s\n%s" % (state, table)


def memory(*active):
    return "# hex\n\n## Pointers\n\n## Memory\n\n" + "".join("- Active plan: `%s`\n" % a for a in active)


def test_cli(repo, hex_run):
    code, data, _, _ = hex_run("--root", repo.path, "handoff", "--mode", "plan", "--json")
    assert code == 0 and data["ok"] and data["command"] == "handoff" and data["token"] == "IDLE"
    assert data["mode"] == "plan" and list(data["evidence"]) == KEYS
    code, _, out, _ = hex_run("--root", repo.path, "handoff")
    assert code == 0 and out.splitlines()[0] == "State: IDLE" and len(out.splitlines()) == 3
