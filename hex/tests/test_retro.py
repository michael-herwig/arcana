"""Black-box tests for the spine's retro verb (inbox, ledger, import, mine).

Each test builds a temporary git repository (the spine `repo` fixture, with the
isolated HOME / git identity / PATH from conftest) and runs `$HEX_SPINE_BIN retro`.
They characterise exit codes, `Error:` stderr lines, stdout JSON and the file tree.
"""

import hashlib
import json
import os
import re
import subprocess
from datetime import date, timedelta
from pathlib import Path

import pytest

def entry(**over):
    e = {"v": 1, "ts": "2026-01-01T00:00:00Z", "kind": "pitfall", "scope": "harness",
         "artifact": "hex-plan", "what": "what happened", "tell": "the observable tell"}
    e.update(over)
    return e


def traj(**over):
    return entry(**{"kind": "slow", "scope": "unknown", "source": "trajectory", **over})


def fname(i):
    return "20260101T00%02d00Z-%08x.json" % (i, i)


def new_row(rid, **kw):
    return {"id": rid, "title": rid, "scope": "harness", "artifact": "hex-plan", "kind": "pitfall",
            "owner": "alice", **kw}


def day(at, days=0):
    """The date `days` after the date part of a fold `at` stamp."""
    return (date.fromisoformat(at[:10]) + timedelta(days=days)).isoformat()


class Sandbox:
    """A repo, an isolated config dir, and run/fold helpers over the binary."""

    def __init__(self, repo, tmp):
        self.repo, self.tmp, self.root, self.n = repo, tmp, repo.path, 0
        self.cfg = tmp / "cfg"
        self.cfg.mkdir()
        self.env = dict(os.environ, CLAUDE_CONFIG_DIR=str(self.cfg))
        self.inbox = self.root / ".agents" / "retro" / "inbox"
        self.ledger = self.root / ".agents" / "retro" / "ledger"

    def run(self, *args, cwd=None):
        cmd = [os.environ["HEX_SPINE_BIN"], "retro", *[str(a) for a in args]]
        return subprocess.run(cmd, cwd=str(cwd or self.root), env=self.env, capture_output=True,
                              text=True, encoding="utf-8", timeout=120)

    def ok(self, *args, **kw):
        p = self.run(*args, **kw)
        assert p.returncode == 0, p.stderr
        return json.loads(p.stdout)

    def tree(self):
        """Snapshot of every file and symlink under tmp, .git and the decisions scratch dir excluded."""
        snap = {}
        for dirpath, dirs, files in os.walk(self.tmp):
            dirs[:] = [d for d in dirs if d != ".git" and Path(dirpath, d) != self.tmp / "scratch"]
            snap.update({str(Path(dirpath, d)): None for d in dirs})
            for f in files:
                p = Path(dirpath, f)
                snap[str(p)] = os.readlink(p).encode() if p.is_symlink() else p.read_bytes()
        return snap

    def refused(self, code, *args, **kw):
        """Run, expect `code` and one `Error:` stderr line, and prove nothing was written."""
        before = self.tree()
        p = self.run(*args, **kw)
        lines = p.stderr.strip().splitlines()
        assert p.returncode == code, p.stderr
        assert len(lines) == 1 and lines[0].startswith("Error: "), p.stderr
        assert self.tree() == before
        return p

    def scratch(self, obj):
        self.n += 1
        p = self.tmp / "scratch" / ("%d.json" % self.n)
        p.parent.mkdir(exist_ok=True)
        p.write_text(json.dumps(obj), encoding="utf-8")
        return p

    def put(self, name, obj, where=None):
        p = (where or self.inbox) / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(obj if isinstance(obj, str) else json.dumps(obj), encoding="utf-8")
        return name

    def fold(self, decisions, *extra):
        return self.ok("fold", self.scratch(decisions), *extra)

    def bad_fold(self, decisions):
        return self.refused(2, "fold", self.scratch(decisions))

    def row(self, rid):
        return json.loads((self.ledger / ("%s.json" % rid)).read_text(encoding="utf-8"))

    def pointers(self, home):
        self.put("hex.md", "## Pointers\n\n- Retro: `%s`\n" % home, self.root / ".agents" / "memory")

    def plant(self, path):
        """git-track `path` (force-added past the inbox .gitignore)."""
        self.repo.git("add", "-f", str(path))
        self.repo.git("commit", "-q", "--no-verify", "-m", "plant")


@pytest.fixture
def sandbox(repo, tmp_path):
    return Sandbox(repo, tmp_path)


@pytest.fixture
def sb(sandbox):
    """A sandbox whose inbox already exists (`where` ran)."""
    sandbox.ok("where")
    return sandbox


# --- where -------------------------------------------------------------------

def test_where_reports_paths_and_creates_inbox(sandbox):
    out = sandbox.ok("where")
    assert out == {"main": str(sandbox.root), "toplevel": str(sandbox.root), "home": ".agents/retro/",
                   "inbox": str(sandbox.inbox), "ledger": str(sandbox.ledger),
                   "reports": str(sandbox.root / ".agents/retro/reports"), "ignored": True}
    assert (sandbox.inbox / "consumed").is_dir() and (sandbox.inbox / "rejected").is_dir()
    assert (sandbox.inbox / ".gitignore").read_text() == "*\n"
    assert not sandbox.ledger.exists()  # ledger and reports are not created by `where`


def test_where_honours_hex_md_retro_row(sandbox):
    sandbox.pointers("custom/retro/")
    out = sandbox.ok("where")
    assert out["home"] == "custom/retro/" and out["inbox"] == str(sandbox.root / "custom/retro/inbox")


def test_where_outside_git_tree_exits_3(sandbox):
    plain = sandbox.tmp / "plain"
    plain.mkdir()
    p = sandbox.refused(3, "where", cwd=plain)
    assert p.stderr.strip() == "Error: not a git work tree"  # SKILL.md says "not inside a git work tree"


@pytest.mark.parametrize("home", ["/abs/retro/", "../escape/", ".claude/retro/", ".Claude/retro/",
                                  ".git/retro/"])
def test_where_refuses_unsafe_home(sandbox, home):
    sandbox.pointers(home)
    p = sandbox.refused(3, "where")
    assert p.stderr.startswith("Error: unsafe retro home")


def test_where_refuses_symlinked_home(sandbox):
    (sandbox.tmp / "elsewhere").mkdir()
    (sandbox.root / "linked").symlink_to(sandbox.tmp / "elsewhere")
    sandbox.pointers("linked/retro/")
    assert "symlink" in sandbox.refused(3, "where").stderr


def test_where_refuses_unignored_inbox(sb):
    (sb.inbox / ".gitignore").write_text("", encoding="utf-8")
    assert "not gitignored" in sb.refused(3, "where").stderr


def test_unknown_subcommand_is_exit_2(sandbox):
    assert sandbox.refused(2, "bogus").stderr.startswith("Error: ")


# --- capture -----------------------------------------------------------------

CAPTURE = ("capture", "--kind", "pitfall", "--scope", "harness", "--artifact", "hex-plan",
           "--what", "a retry was needed", "--tell", "second attempt passed")


def test_capture_writes_one_entry_that_read_returns(sandbox):
    out = sandbox.ok(*CAPTURE, "--severity", "high", "--proposed-change", "say it", "--evidence", "a.md")
    assert re.fullmatch(r"\d{8}T\d{6}Z-[0-9a-f]{8}\.json", out["file"])
    assert (sandbox.inbox / ".gitignore").read_text() == "*\n"
    assert [p.name for p in sandbox.inbox.glob("*.json")] == [out["file"]]
    assert not list(sandbox.inbox.glob(".*.tmp"))
    got = sandbox.ok("read")
    assert got["skipped"] == [] and [e["file"] for e in got["entries"]] == [out["file"]]
    e = got["entries"][0]["entry"]
    assert e["v"] == 1 and e["ts"].endswith("Z") and e["severity"] == "high"
    assert (e["kind"], e["scope"], e["artifact"], e["what"], e["tell"]) == (
        "pitfall", "harness", "hex-plan", "a retry was needed", "second attempt passed")
    assert (e["proposed_change"], e["evidence"]) == ("say it", "a.md")
    assert "source" not in e
    sandbox.ok(*CAPTURE)  # a second capture leaves the first entry alone
    assert len(list(sandbox.inbox.glob("*.json"))) == 2


@pytest.mark.parametrize("flag,bad", [("--kind", "bogus"), ("--scope", "unknown"),
                                      ("--severity", "huge"), ("--artifact", "Bad Name"),
                                      ("--what", " "), ("--tell", "x" * 2001)])
def test_capture_invalid_writes_nothing_and_exits_2(sandbox, flag, bad):
    sandbox.ok("where")
    opts = dict(zip(CAPTURE[1::2], CAPTURE[2::2]))
    opts[flag] = bad
    args = ["capture"] + [x for kv in opts.items() for x in kv]
    before = sandbox.tree()
    p = sandbox.run(*args)
    assert p.returncode == 2 and p.stderr.startswith("Error: ")
    assert sandbox.tree() == before


def test_capture_from_linked_worktree_writes_to_main_inbox(sandbox):
    wt = sandbox.tmp / "linked"
    sandbox.repo.git("worktree", "add", "-q", str(wt), "-b", "side")
    out = sandbox.ok(*CAPTURE, cwd=wt)
    assert (sandbox.inbox / out["file"]).is_file()
    assert not (wt / ".agents" / "retro").exists()


# --- read ------------------------------------------------------------------------

def test_read_lists_valid_entry_and_ignores_non_entries(sb):
    sb.put(fname(1), entry(extra="unknown keys are ignored"))
    sb.put(".hidden.json", entry())
    sb.put("notes.txt", "x")
    (sb.inbox / "subdir.json").mkdir()
    out = sb.ok("read")
    assert [e["file"] for e in out["entries"]] == [fname(1)] and out["skipped"] == []
    assert out["entries"][0]["entry"]["what"] == "what happened"


def test_read_skips_bad_entries_with_reason_never_fatal(sb):
    no_tell = entry()
    del no_tell["tell"]
    bad = {fname(1): "{not json", fname(2): no_tell, fname(3): entry(kind="nope"),
           fname(4): entry(pad="x" * 17000), fname(5): entry(v=2), fname(6): entry(v="1"),
           fname(7): entry(ts="2026-01-01T00:00:00"), fname(8): "[1]"}
    for name, obj in bad.items():
        sb.put(name, obj)
    sb.put(fname(20), entry())
    sb.put(fname(21), entry())
    sb.plant(sb.inbox / fname(21))
    (sb.inbox / fname(22)).symlink_to(sb.put("outside.json", entry(), sb.tmp))
    out = sb.ok("read")
    assert [e["file"] for e in out["entries"]] == [fname(20)]
    reasons = {s["file"]: s["reason"] for s in out["skipped"]}
    assert reasons == {fname(1): "bad JSON", fname(2): "missing or invalid tell",
                       fname(3): "missing or invalid kind", fname(4): "over 16 KiB",
                       fname(5): "unsupported v", fname(6): "missing or invalid v",
                       fname(7): "missing or invalid ts", fname(8): "not a JSON object",
                       fname(21): "tracked in git (planted)", fname(22): "symlink"}


# --- fold: create, assign, ignore ------------------------------------------------------

def test_fold_create_assign_ignore(sb):
    sb.put(fname(1), entry(ts="2026-01-01T00:00:00Z", severity="low"))
    sb.put(fname(2), entry(ts="2026-01-05T00:00:00Z", severity="high", version="1.2.3"))
    sb.put(fname(3), entry())
    sb.put(fname(4), entry())
    out = sb.fold({"v": 1, "create": [new_row("slow-build", title="Slow build")],
                   "assign": [{"file": fname(1), "id": "slow-build"}, {"file": fname(2), "id": "slow-build"}],
                   "ignore": [{"file": fname(3), "reason": "noise"}]})
    assert set(out) == {"at", "rows", "consumed", "rejected", "expired"}
    assert re.fullmatch(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ", out["at"])
    assert out["rows"] == [{"id": "slow-build", "status": "open", "occurrences": 2, "folds": 1,
                            "cost_min": 0, "big": False, "reopened": False, "declined": False,
                            "owner": "alice", "due": day(out["at"], 30), "expires": day(out["at"], 90),
                            "overdue": False, "expired": False}]
    assert out["expired"] == []
    assert (out["consumed"], out["rejected"]) == (3, 0)
    row = sb.row("slow-build")
    assert (row["v"], row["title"], row["status"], row["severity"]) == (1, "Slow build", "open", "high")
    assert row["entries"] == [fname(1), fname(2)] and row["versions"] == ["1.2.3", "unknown"]
    assert (row["first_seen"], row["last_seen"]) == ("2026-01-01T00:00:00Z", "2026-01-05T00:00:00Z")
    assert row["folded_at"] == out["at"] and row["fixed"] is None
    for i in (1, 2, 3):
        assert (sb.inbox / "consumed" / fname(i)).is_file() and not (sb.inbox / fname(i)).exists()
    assert (sb.inbox / fname(4)).is_file()  # not named in the decisions: stays
    text = (sb.ledger / "slow-build.json").read_text()
    assert text == json.dumps(json.loads(text), sort_keys=True, indent=2) + "\n"


def test_fold_cost_counts_only_trusted_mine_entries(sb):
    sb.put(fname(1), traj(cost_min=5))
    sb.put(fname(2), traj(cost_min=7))
    sb.put(fname(3), traj(cost_min=30))      # claims trajectory, never written by mine
    sb.put(fname(4), entry(cost_min=40))     # self entry: cost ignored
    sb.put(".mine-state.json", {"files": {}, "written": [fname(1), fname(2)]})
    out = sb.fold({"v": 1, "create": [new_row("cost-row")],
                   "assign": [{"file": fname(i), "id": "cost-row"} for i in (1, 2, 3, 4)]})
    assert (out["rows"][0]["occurrences"], out["rows"][0]["cost_min"]) == (4, 12)


def test_fold_cost_ignored_when_state_file_is_tracked(sb):
    sb.put(fname(1), traj(cost_min=5))
    sb.put(".mine-state.json", {"files": {}, "written": [fname(1)]})
    sb.plant(sb.inbox / ".mine-state.json")
    out = sb.fold({"v": 1, "create": [new_row("cost-row")], "assign": [{"file": fname(1), "id": "cost-row"}]})
    assert (out["rows"][0]["occurrences"], out["rows"][0]["cost_min"]) == (1, 0)


def test_fold_moves_malformed_to_rejected_and_leaves_tracked_and_v2(sb):
    sb.put(fname(1), "{not json")
    sb.put(fname(2), entry(kind="nope"))
    sb.put(fname(3), entry(v=2))
    sb.put(fname(4), entry())
    sb.plant(sb.inbox / fname(4))
    sb.put(fname(5), entry())
    out = sb.fold({"v": 1})
    assert (out["consumed"], out["rejected"], out["rows"]) == (0, 2, [])
    for i in (1, 2):
        assert (sb.inbox / "rejected" / fname(i)).is_file() and not (sb.inbox / fname(i)).exists()
    for i in (3, 4, 5):  # v 2 waits for a newer script, tracked stays put, valid is untouched
        assert (sb.inbox / fname(i)).is_file()
    assert not (sb.inbox / "rejected" / fname(3)).exists()


def test_fold_is_idempotent_for_recorded_entries(sb):
    sb.put(fname(1), entry())
    sb.fold({"v": 1, "create": [new_row("alpha-row"), new_row("beta-row")],
             "assign": [{"file": fname(1), "id": "alpha-row"}]})
    before = sb.tree()
    sb.fold({"v": 1, "assign": [{"file": fname(1), "id": "alpha-row"}]})  # crash re-run
    sb.fold({"v": 1, "assign": [{"file": fname(1), "id": "beta-row"}]})   # already in another row
    assert sb.tree() == before
    assert sb.row("alpha-row")["occurrences"] == 1 and sb.row("beta-row")["entries"] == []


# --- fold: validation first -----------------------------------------------------------

BAD_DECISIONS = {
    "unknown-assign-id": {"assign_extra": [{"file": fname(9), "id": "no-such-row"}]},
    "dotdot-file": {"assign_extra": [{"file": "../x.json", "id": "good-row"}]},
    "slash-file": {"assign_extra": [{"file": "a/b.json", "id": "good-row"}]},
    "dot-file": {"assign_extra": [{"file": ".x.json", "id": "good-row"}]},
    "file-not-in-inbox": {"assign_extra": [{"file": "nope.json", "id": "good-row"}]},
    "file-twice": {"assign_extra": [{"file": fname(2), "id": "good-row"}]},
    "unknown-status-op": {"status": [{"id": "good-row", "to": "bogus"}]},
    "reopened-is-not-an-op": {"status": [{"id": "good-row", "to": "reopened"}]},
    "unknown-status-id": {"status": [{"id": "no-such-row", "to": "open"}]},
    "fixed-without-by": {"status": [{"id": "good-row", "to": "fixed"}]},
    "shipped-on-open": {"status": [{"id": "good-row", "to": "open", "shipped": True}]},
    "shipped-on-deferred": {"status": [{"id": "good-row", "to": "deferred", "shipped": True}]},
    "shipped-not-bool": {"status": [{"id": "good-row", "to": "fixed", "by": "x", "shipped": "yes"}]},
    "declined-on-open": {"status": [{"id": "good-row", "to": "open", "declined": True}]},
    "declined-on-fixed": {"status": [{"id": "good-row", "to": "fixed", "by": "x", "declined": True}]},
    "declined-not-bool": {"status": [{"id": "good-row", "to": "deferred", "declined": "yes"}]},
    "create-bad-id": {"create_extra": [new_row("Bad_ID")]},
    "create-short-id": {"create_extra": [new_row("ab")]},
    "create-existing-id": {"create_extra": [new_row("good-row")]},
    "create-bad-kind": {"create_extra": [new_row("other-row", kind="nope")]},
    "assign-not-a-list": {"raw": {"assign": "x"}},
    "decisions-v2": {"raw": {"v": 2}},
    "status-to-expired": {"status": [{"id": "good-row", "to": "expired"}]},
    "set-unknown-id": {"raw": {"set": [{"id": "no-such-row", "owner": "bob"}]}},
    "set-no-fields": {"raw": {"set": [{"id": "good-row"}]}},
    "set-bad-owner": {"raw": {"set": [{"id": "good-row", "owner": ""}]}},
    "set-bad-date": {"raw": {"set": [{"id": "good-row", "due": "2026-13-01"}]}},
    "set-due-after-expires": {"raw": {"set": [{"id": "good-row", "due": "2030-01-02", "expires": "2030-01-01"}]}},
    "set-not-a-list": {"raw": {"set": "x"}},
}


@pytest.mark.parametrize("patch", BAD_DECISIONS.values(), ids=list(BAD_DECISIONS))
def test_fold_invalid_decisions_exit_2_and_write_nothing(sb, patch):
    sb.put(fname(1), entry())
    sb.fold({"v": 1, "create": [new_row("good-row")], "assign": [{"file": fname(1), "id": "good-row"}]})
    sb.put(fname(2), entry())
    decisions = {"v": 1, "create": [new_row("fresh-row"), *patch.get("create_extra", [])],
                 "assign": [{"file": fname(2), "id": "good-row"}, *patch.get("assign_extra", [])],
                 "status": patch.get("status", []), **patch.get("raw", {})}
    sb.bad_fold(decisions)  # a valid create + assign rides along and must not be applied


def test_fold_unreadable_decisions_and_bad_ledger_rows_exit_2(sb):
    junk = sb.tmp / "junk.json"
    junk.write_text("{nope", encoding="utf-8")
    sb.refused(2, "fold", junk)
    sb.refused(2, "fold", sb.tmp / "missing.json")
    sb.put("future-row.json", {"v": 2, "id": "future-row"}, sb.ledger)
    assert "future-row.json" in sb.bad_fold({"v": 1}).stderr


# --- fold: status, decline, reopen, big ------------------------------------------------------

def test_fold_status_ops_open_deferred_fixed(sb):
    sb.put(fname(1), entry(version="1.0.0"))
    sb.fold({"v": 1, "create": [new_row("op-row")],
                     "assign": [{"file": fname(1), "id": "op-row"}]})
    folded_at = sb.row("op-row")["folded_at"]
    sb.fold({"v": 1, "status": [{"id": "op-row", "to": "deferred"}]})
    assert sb.row("op-row")["status"] == "deferred"
    out = sb.fold({"v": 1, "status": [{"id": "op-row", "to": "fixed", "by": "abc1234"}]})
    row = sb.row("op-row")
    assert row["status"] == "fixed" and row["folded_at"] == folded_at  # status-only: folded_at kept
    assert row["fixed"] == {"at": out["at"], "by": "abc1234", "stale_versions": ["1.0.0"]}
    sb.fold({"v": 1, "status": [{"id": "op-row", "to": "fixed", "by": "def5678", "shipped": True}]})
    assert sb.row("op-row")["fixed"]["stale_versions"] == [] and sb.row("op-row")["fixed"]["by"] == "def5678"
    sb.fold({"v": 1, "status": [{"id": "op-row", "to": "open"}]})
    assert sb.row("op-row")["status"] == "open"


def test_fold_declined_sets_and_clears_declined_at(sb):
    sb.put(fname(1), entry(ts="2020-01-01T00:00:00Z"))
    sb.put(fname(2), entry(ts="2099-01-01T00:00:00Z"))
    sb.fold({"v": 1, "create": [new_row("decl-row")], "assign": [{"file": fname(1), "id": "decl-row"}]})
    out = sb.fold({"v": 1, "status": [{"id": "decl-row", "to": "deferred", "declined": True}]})
    assert out["rows"][0]["declined"] is True and sb.row("decl-row")["declined_at"] == out["at"]
    sb.fold({"v": 1, "status": [{"id": "decl-row", "to": "deferred"}]})  # plain deferred keeps it
    assert sb.row("decl-row")["declined_at"] == out["at"]
    out = sb.fold({"v": 1, "assign": [{"file": fname(2), "id": "decl-row"}]})  # newer evidence ends it
    assert out["rows"][0]["declined"] is False and "declined_at" not in sb.row("decl-row")
    for to, extra in (("open", {}), ("fixed", {"by": "x"})):
        sb.fold({"v": 1, "status": [{"id": "decl-row", "to": "deferred", "declined": True}]})
        assert "declined_at" in sb.row("decl-row")
        sb.fold({"v": 1, "status": [{"id": "decl-row", "to": to, **extra}]})
        assert "declined_at" not in sb.row("decl-row")


def test_fold_reopens_on_later_occurrence_from_unseen_version(sb):
    for i, rid in ((1, "new-ver"), (2, "stale-ver")):
        sb.put(fname(i), entry(ts="2020-01-01T00:00:00Z", version="1.0.0"))
    sb.fold({"v": 1, "create": [new_row("new-ver"), new_row("stale-ver")],
             "assign": [{"file": fname(1), "id": "new-ver"}, {"file": fname(2), "id": "stale-ver"}],
             "status": []})
    sb.fold({"v": 1, "status": [{"id": r, "to": "fixed", "by": "abc1234"} for r in ("new-ver", "stale-ver")]})
    sb.put(fname(3), entry(ts="2099-01-01T00:00:00Z", version="2.0.0"))
    sb.put(fname(4), entry(ts="2099-01-01T00:00:00Z", version="1.0.0"))
    out = sb.fold({"v": 1, "assign": [{"file": fname(3), "id": "new-ver"}, {"file": fname(4), "id": "stale-ver"}]})
    rows = {r["id"]: r for r in out["rows"]}
    assert (rows["new-ver"]["status"], rows["new-ver"]["reopened"]) == ("reopened", True)
    assert (rows["stale-ver"]["status"], rows["stale-ver"]["reopened"]) == ("fixed", False)
    assert sb.row("new-ver")["fixed"]["by"] == "abc1234"  # last fix is kept
    idle = sb.fold({"v": 1})["rows"]  # an untouched reopened row is still listed
    assert [r["id"] for r in idle] == ["new-ver"]


def test_fold_big_by_occurrences_and_folds(sb):
    for i in (1, 2, 3, 4, 5, 6):
        sb.put(fname(i), entry())
    one = sb.fold({"v": 1, "create": [new_row("busy-row"), new_row("cold-row"), new_row("once-row")],
                   "assign": [{"file": fname(1), "id": "busy-row"}, {"file": fname(2), "id": "busy-row"},
                              {"file": fname(3), "id": "once-row"}, {"file": fname(4), "id": "once-row"},
                              {"file": fname(5), "id": "once-row"}]})
    # 3 occurrences in a single fold is still folds 1: not big
    assert {r["id"]: (r["occurrences"], r["folds"], r["big"]) for r in one["rows"]} == {
        "busy-row": (2, 1, False), "once-row": (3, 1, False), "cold-row": (0, 0, False)}
    two = sb.fold({"v": 1, "assign": [{"file": fname(6), "id": "busy-row"}]})
    assert [(r["id"], r["occurrences"], r["folds"], r["big"]) for r in two["rows"]] == [("busy-row", 3, 2, True)]
    assert [r["id"] for r in sb.fold({"v": 1})["rows"]] == ["busy-row"]  # untouched big row listed, others omitted


@pytest.mark.parametrize("wall, big", [(40, True), (50, True), (51, False), (0, False)])
def test_fold_big_by_cost_fraction_of_wall_min(sb, wall, big):
    sb.put(fname(1), traj(cost_min=5))
    sb.put(".mine-state.json", {"files": {}, "written": [fname(1)]})
    out = sb.fold({"v": 1, "create": [new_row("cost-row")], "assign": [{"file": fname(1), "id": "cost-row"}]},
                  "--wall-min", wall)
    assert (out["rows"][0]["cost_min"], out["rows"][0]["big"]) == (5, big)  # bar is 0.10 * wall


# --- import ----------------------------------------------------------------------------------

def seed(key, **over):
    return {"key": key, "entry": entry(ts="2026-02-03T04:05:06Z", kind="inconvenient", source="seed",
                                       evidence=key, **over)}


def test_import_publishes_deterministic_names_and_is_idempotent(sandbox):
    path = sandbox.scratch({"v": 1, "entries": [seed("notes.md#a1"), seed("notes.md#a2")]})
    assert sandbox.ok("import", path) == {"written": 2, "skipped": 0}
    names = sorted(p.name for p in sandbox.inbox.glob("*.json"))
    assert names == sorted("20260203T040506Z-%s.json" % hashlib.sha256(k.encode()).hexdigest()[:8]
                           for k in ("notes.md#a1", "notes.md#a2"))
    assert json.loads((sandbox.inbox / names[0]).read_text())["source"] == "seed"
    before = sandbox.tree()
    assert sandbox.ok("import", path) == {"written": 0, "skipped": 2}
    moved = sandbox.scratch({"v": 1, "entries": [{"key": "notes.md#a1", "entry": {**seed("notes.md#a1")["entry"],
                                                                                   "ts": "2026-05-06T07:08:09Z"}}]})
    assert sandbox.ok("import", moved)["written"] == 0  # suffix dedupe survives a moved ts
    assert sandbox.tree() == before


def test_import_not_reimported_after_fold(sb):
    path = sb.scratch({"v": 1, "entries": [seed("notes.md#a1")]})
    sb.ok("import", path)
    name = next(p.name for p in sb.inbox.glob("*.json"))
    sb.fold({"v": 1, "create": [new_row("seed-row")], "assign": [{"file": name, "id": "seed-row"}]})
    assert sb.ok("import", path)["written"] == 0
    assert not list(sb.inbox.glob("*.json"))


@pytest.mark.parametrize("items", [
    [seed("k1"), {"key": "k2", "entry": entry()}],           # source must be seed
    [seed("k1"), {"key": "", "entry": seed("k")["entry"]}],  # empty key
    [seed("k1"), {"key": "k2", "entry": entry(source="seed", kind="nope")}],
    [seed("k1"), "not an object"],
    [],
], ids=["not-seed", "empty-key", "bad-entry", "not-object", "no-entries"])
def test_import_invalid_exits_2_and_writes_nothing(sandbox, items):
    sandbox.refused(2, "import", sandbox.scratch({"v": 1, "entries": items}))
    assert not (sandbox.root / ".agents").exists()


# --- import --from (a sibling checkout) ----------------------------------------------------------

@pytest.fixture
def sibling(tmp_path):
    """Another repository: harness entries in its inbox and its consumed/, a project entry, a bad file."""
    root = tmp_path / "acme"
    inbox = root / ".agents" / "retro" / "inbox"
    (inbox / "consumed").mkdir(parents=True)
    subprocess.run(["git", "init", "-q", str(root)], check=True)
    for name, obj in [(fname(1), entry()), (fname(2), entry(scope="project")), (fname(3), entry(version="v9")),
                      ("consumed/" + fname(4), entry()), (fname(5), entry(artifact="Not A Name"))]:
        (inbox / name).write_text(json.dumps(obj), encoding="utf-8")
    (root / "grimoire.lock").write_text('[[skill]]\nname = "hex-plan"\npinned = "acme-pin"\n', encoding="utf-8")
    return root


def under(root):
    return {p: p.read_bytes() for p in root.rglob("*") if p.is_file() and ".git" not in p.parts}


def test_import_from_a_sibling_copies_its_harness_entries_and_leaves_it_alone(sandbox, sibling):
    before = under(sibling)
    out = sandbox.ok("import", "--from", sibling)
    assert (out["written"], out["skipped"]) == (3, 0)
    assert [u["file"] for u in out["unreadable"]] == [fname(5)]
    got = {e["file"]: e["entry"] for e in sandbox.ok("read")["entries"]}
    assert sorted(got) == [fname(1), fname(3), fname(4)]
    assert {e["origin"] for e in got.values()} == {"acme"}
    # The sibling's pin, not this repository's: a fix here is judged against what ran there.
    assert [got[fname(i)]["version"] for i in (1, 3, 4)] == ["acme-pin", "v9", "acme-pin"]
    assert under(sibling) == before


def test_import_from_a_sibling_never_counts_an_entry_twice(sandbox, sibling):
    sandbox.ok("import", "--from", sibling)
    assert sandbox.ok("import", "--from", sibling)["written"] == 0
    out = sandbox.fold({"v": 1, "create": [new_row("acme-row")], "assign": [{"file": fname(1), "id": "acme-row"}],
                        "ignore": [{"file": fname(3), "reason": "r"}, {"file": fname(4), "reason": "r"}]})
    assert out["consumed"] == 3 and sandbox.row("acme-row")["occurrences"] == 1
    again = sandbox.ok("import", "--from", sibling)
    assert (again["written"], again["skipped"]) == (0, 3)
    # A fresh clone has the ledger but no consumed/: the row still knows the entry.
    (sandbox.inbox / "consumed" / fname(1)).unlink()
    assert sandbox.ok("import", "--from", sibling)["written"] == 0


def test_import_from_takes_neither_a_name_nor_an_origin_that_would_stick(sandbox, sibling):
    """`fold` refuses such a file name, so the copy could never leave this inbox."""
    inbox = sibling / ".agents" / "retro" / "inbox"
    (inbox / "x..y.json").write_text(json.dumps(entry()), encoding="utf-8")
    (inbox / ("a" * 210 + ".json")).write_text(json.dumps(entry()), encoding="utf-8")
    (inbox / fname(6)).write_text(json.dumps(entry(origin={"z": 1})), encoding="utf-8")
    out = sandbox.ok("import", "--from", sibling)
    assert {u["file"] for u in out["unreadable"]} == {fname(5), "x..y.json", "a" * 210 + ".json"}
    got = {e["file"]: e["entry"] for e in sandbox.ok("read")["entries"]}
    assert got[fname(6)]["origin"] == "acme" and len(got) == 4


def test_import_from_refuses_what_is_no_checkout(sandbox):
    p = sandbox.refused(3, "import", "--from", sandbox.tmp / "nowhere")
    assert "nowhere" in p.stderr and "not a git work tree" in p.stderr
    sandbox.refused(2, "import", "x.json", "--from", ".")
    sandbox.refused(2, "import")


# --- mine --------------------------------------------------------------------------------------

def test_mine_without_transcripts_is_degraded_not_fatal(sandbox):
    before = sandbox.tree()
    out = sandbox.ok("mine")
    assert out["written"] == 0 and out["span_min"] == 0
    assert len(out["degraded"]) == 1 and out["degraded"][0].startswith("no Claude Code transcripts for")
    assert sandbox.ok("mine", "--transcripts", sandbox.tmp / "nowhere")["written"] == 0
    assert sandbox.tree() == before


def test_mine_one_synthetic_transcript_then_fold_trusts_its_cost(sb):
    proj = sb.cfg / "projects" / re.sub(r"[^A-Za-z0-9]", "-", str(sb.root))
    proj.mkdir(parents=True)

    def rec(typ, hhmmss, block):
        return {"type": typ, "timestamp": "2026-09-01T%s.000Z" % hhmmss, "cwd": str(sb.root),
                "message": {"role": typ, "content": [block]}}

    lines = [rec("assistant", "10:00:00", {"type": "tool_use", "id": "c1", "name": "Bash",
                                           "input": {"command": "cargo test --token=SECRET"}}),
             rec("user", "10:12:00", {"type": "tool_result", "tool_use_id": "c1", "content": "ok"})]
    (proj / "5e55a0f1-0000-4000-8000-000000000001.jsonl").write_text(
        "".join(json.dumps(r) + "\n" for r in lines), encoding="utf-8")
    out = sb.ok("mine")
    assert out == {"written": 1, "span_min": 12.0, "degraded": []}
    (item,) = sb.ok("read")["entries"]
    assert re.fullmatch(r"20260901T101200Z-[0-9a-f]{8}\.json", item["file"])
    e = item["entry"]
    assert (e["kind"], e["cost_min"], e["source"], e["scope"], e["artifact"]) == ("slow", 12, "trajectory",
                                                                                 "unknown", "project")
    assert e["what"] == "`cargo test` spent 12 min of tool-busy time"
    assert not any(b"SECRET" in (v or b"") for k, v in sb.tree().items() if k.startswith(str(sb.inbox)))
    assert sb.ok("mine")["written"] == 0  # unchanged transcript: nothing re-mined
    row = sb.fold({"v": 1, "create": [new_row("mined-row", kind="slow", artifact="project")],
                   "assign": [{"file": item["file"], "id": "mined-row"}]})["rows"][0]
    assert (row["occurrences"], row["cost_min"]) == (1, 12)


# --- fold: ownership, due and expiry ----------------------------------------------------------

PAST = {"due": "2020-01-01", "expires": "2020-02-01"}


def strip_ownership(sb, rid):
    """Turn a fresh row into an old one: no owner, due or expires on disk."""
    row = sb.row(rid)
    for k in ("owner", "due", "expires"):
        row.pop(k, None)
    (sb.ledger / ("%s.json" % rid)).write_text(json.dumps(row, sort_keys=True, indent=2) + "\n")


def rows_by_id(out):
    return {r["id"]: r for r in out["rows"]}


@pytest.mark.parametrize("owner", [None, "", "   ", "x" * 81, 5], ids=["missing", "empty", "blank", "long", "not-str"])
def test_fold_create_needs_a_valid_owner(sb, owner):
    row = new_row("own-row")
    del row["owner"]
    if owner is not None:
        row["owner"] = owner
    sb.bad_fold({"v": 1, "create": [row]})
    assert not sb.ledger.exists()


def test_fold_create_defaults_due_and_expires_from_thresholds(sb):
    out = sb.fold({"v": 1, "create": [new_row("def-row"), new_row("exp-row", due="2030-01-01", expires="2030-06-01"),
                                      new_row("eq-row", due="2030-01-01", expires="2030-01-01")]})
    rows = rows_by_id(out)
    assert (rows["def-row"]["owner"], rows["def-row"]["due"], rows["def-row"]["expires"]) == (
        "alice", day(out["at"], 30), day(out["at"], 90))
    assert (rows["exp-row"]["due"], rows["exp-row"]["expires"]) == ("2030-01-01", "2030-06-01")
    assert sb.row("def-row")["expires"] == day(out["at"], 90) and sb.row("eq-row")["due"] == "2030-01-01"
    assert "expired_at" not in sb.row("def-row")


@pytest.mark.parametrize("dates", [{"due": "2030-02-01", "expires": "2030-01-01"},
                                   {"due": "2999-01-01"},  # beyond the default expires
                                   {"due": "2030-02-30"}, {"due": "20300201"}, {"expires": "soon"},
                                   {"due": 5}, {"expires": "2030-1-1"}],
                         ids=["due-after-expires", "due-after-default-expires", "no-such-day", "compact", "words",
                              "not-str", "unpadded"])
def test_fold_create_rejects_bad_dates(sb, dates):
    sb.bad_fold({"v": 1, "create": [new_row("bad-row", **dates)]})
    assert not sb.ledger.exists()


def test_fold_set_adds_fields_to_an_old_row_and_keeps_the_others(sb):
    sb.fold({"v": 1, "create": [new_row("old-row")]})
    strip_ownership(sb, "old-row")
    out = sb.fold({"v": 1, "set": [{"id": "old-row", "owner": "bob"}]})
    row = sb.row("old-row")
    assert row["owner"] == "bob" and "due" not in row and "expires" not in row
    assert (rows_by_id(out)["old-row"]["due"], rows_by_id(out)["old-row"]["expires"]) == (None, None)
    sb.fold({"v": 1, "set": [{"id": "old-row", "due": "2031-01-01"}, {"id": "old-row", "expires": "2031-02-01"}]})
    row = sb.row("old-row")
    assert (row["owner"], row["due"], row["expires"]) == ("bob", "2031-01-01", "2031-02-01")
    sb.fold({"v": 1, "create": [new_row("new-row")], "set": [{"id": "new-row", "owner": "carol"}]})
    assert sb.row("new-row")["owner"] == "carol"  # a set may target a row created in the same fold


def test_fold_old_row_folds_and_reports_nulls_without_gaining_defaults(sb):
    sb.put(fname(1), entry())
    sb.fold({"v": 1, "create": [new_row("old-row")]})
    strip_ownership(sb, "old-row")
    out = sb.fold({"v": 1, "assign": [{"file": fname(1), "id": "old-row"}]})
    r = rows_by_id(out)["old-row"]
    assert (r["owner"], r["due"], r["expires"], r["overdue"], r["expired"]) == (None, None, None, False, False)
    assert out["expired"] == []
    row = sb.row("old-row")
    assert row["occurrences"] == 1 and not {"owner", "due", "expires", "expired_at"} & set(row)


def test_fold_expires_an_untouched_past_expiry_row_but_not_a_touched_one(sb):
    first = sb.fold({"v": 1, "create": [new_row("stale-row", **PAST), new_row("live-row")]})
    assert first["expired"] == [] and sb.row("stale-row")["status"] == "open"  # touched by its own create
    sb.fold({"v": 1, "status": [{"id": "stale-row", "to": "deferred"}]})        # touched: still not expired
    assert sb.row("stale-row")["status"] == "deferred"
    out = sb.fold({"v": 1})
    assert out["expired"] == ["stale-row"]
    r = rows_by_id(out)
    assert list(r) == ["stale-row"]  # live-row is untouched, not overdue, not expired: omitted
    assert (r["stale-row"]["status"], r["stale-row"]["expired"], r["stale-row"]["overdue"]) == ("expired", True, False)
    assert sb.row("stale-row")["expired_at"] == out["at"] and sb.row("live-row")["status"] == "open"
    again = sb.fold({"v": 1})  # expired once: no longer listed, never expired twice
    assert (again["expired"], again["rows"]) == ([], [])


def test_fold_expires_open_and_reopened_rows_too_and_never_fixed_ones(sb):
    sb.put(fname(1), entry(ts="2020-01-01T00:00:00Z", version="1.0.0"))
    sb.put(fname(2), entry(ts="2099-01-01T00:00:00Z", version="2.0.0"))
    sb.fold({"v": 1, "create": [new_row("open-row", **PAST), new_row("fixed-row", **PAST),
                                new_row("reop-row", **PAST)],
             "assign": [{"file": fname(1), "id": "reop-row"}]})
    sb.fold({"v": 1, "status": [{"id": "fixed-row", "to": "fixed", "by": "abc1234"},
                                {"id": "reop-row", "to": "fixed", "by": "abc1234"}],
            "set": [{"id": "open-row", "owner": "bob"}]})  # a set op keeps open-row from expiring early
    sb.fold({"v": 1, "assign": [{"file": fname(2), "id": "reop-row"}], "set": [{"id": "open-row", "owner": "bob"}]})
    assert sb.row("reop-row")["status"] == "reopened"
    out = sb.fold({"v": 1})
    assert out["expired"] == ["open-row", "reop-row"] and sb.row("fixed-row")["status"] == "fixed"


def test_fold_row_without_expires_never_expires(sb):
    sb.fold({"v": 1, "create": [new_row("old-row")]})
    strip_ownership(sb, "old-row")
    sb.fold({"v": 1, "status": [{"id": "old-row", "to": "deferred"}]})
    out = sb.fold({"v": 1})
    assert out["expired"] == [] and sb.row("old-row")["status"] == "deferred"


@pytest.mark.parametrize("to, extra", [("open", {}), ("deferred", {}), ("fixed", {"by": "abc1234"})])
def test_fold_status_op_revives_an_expired_row(sb, to, extra):
    sb.fold({"v": 1, "create": [new_row("stale-row", **PAST)]})
    assert sb.fold({"v": 1})["expired"] == ["stale-row"]
    out = sb.fold({"v": 1, "status": [{"id": "stale-row", "to": to, **extra}]})
    row = sb.row("stale-row")
    assert row["status"] == to and "expired_at" not in row
    assert out["expired"] == [] and rows_by_id(out)["stale-row"]["expired"] is False  # touched: not re-expired


def test_fold_assigned_entry_revives_expired_row_and_restarts_the_clock(sb):
    sb.put(fname(1), entry())
    sb.fold({"v": 1, "create": [new_row("stale-row", **PAST)]})
    sb.fold({"v": 1})
    assert sb.row("stale-row")["status"] == "expired"
    out = sb.fold({"v": 1, "assign": [{"file": fname(1), "id": "stale-row"}]})
    row = sb.row("stale-row")
    assert (row["status"], row["occurrences"], row["folds"]) == ("open", 1, 1) and "expired_at" not in row
    assert (row["due"], row["expires"]) == (day(out["at"], 30), day(out["at"], 90))
    assert out["expired"] == [] and rows_by_id(out)["stale-row"]["status"] == "open"


def test_fold_set_on_expired_row_does_not_revive_it(sb):
    sb.fold({"v": 1, "create": [new_row("stale-row", **PAST)]})
    expired_at = sb.fold({"v": 1})["at"]
    sb.fold({"v": 1, "set": [{"id": "stale-row", "expires": "2999-01-01", "owner": "bob"}]})
    row = sb.row("stale-row")
    assert (row["status"], row["expired_at"], row["expires"], row["owner"]) == ("expired", expired_at, "2999-01-01", "bob")


def test_fold_overdue_flag_is_listed_touched_or_not(sb):
    out = sb.fold({"v": 1, "create": [new_row("late-row", due="2020-01-01", expires="2999-01-01"),
                                      new_row("fine-row")]})
    assert rows_by_id(out)["late-row"]["overdue"] is True and rows_by_id(out)["fine-row"]["overdue"] is False
    idle = sb.fold({"v": 1})  # untouched overdue row is still listed
    assert [(r["id"], r["overdue"], r["expired"]) for r in idle["rows"]] == [("late-row", True, False)]
    sb.fold({"v": 1, "status": [{"id": "late-row", "to": "deferred"}]})
    assert [r["id"] for r in sb.fold({"v": 1})["rows"]] == ["late-row"]  # deferred rows are overdue too
    done = sb.fold({"v": 1, "status": [{"id": "late-row", "to": "fixed", "by": "abc1234"}]})
    assert rows_by_id(done)["late-row"]["overdue"] is False and sb.fold({"v": 1})["rows"] == []


def test_fold_refuses_a_ledger_row_with_bad_ownership_fields(sb):
    sb.fold({"v": 1, "create": [new_row("bad-row")]})
    base = sb.row("bad-row")
    for patch in ({"owner": 5}, {"owner": ""}, {"due": "soon"}, {"expires": "2030-1-1"}, {"expired_at": "never"}):
        sb.put("bad-row.json", {**base, **patch}, sb.ledger)
        sb.bad_fold({"v": 1})


# --- route -------------------------------------------------------------------------------------

PROTECTED = ["hex-core/references/finalize.md", "hex-core/references/protocol.md",
             "hex-core/references/severity.md", "hex-core/references/adversary.md",
             "hex-core/references/loop.md", "hex-core/references/verify.md",
             "hex-loop/assets/goal-prompt.md", "hex-state.md"]


def route(sb, mode, proposals, sources=()):
    before = sb.tree()
    out = sb.ok("route", sb.scratch({"v": 1, "mode": mode, "sources": list(sources), "proposals": proposals}))
    assert sb.tree() == before  # route reads only
    return out


def prop(pid, *targets, lines=4):
    return {"id": pid, "targets": list(targets), "lines": lines}


def test_route_loop_protected_target_is_candidate_even_inside_a_source_dir(sandbox):
    out = route(sandbox, "loop", [prop("P-1", "hex/hex-core/references/finalize.md"),
                                  prop("P-2", ".claude/rules/hex-state.md#x"),
                                  prop("P-3", "hex/hex-loop/assets/goal-prompt.md", "hex/other/SKILL.md")],
                sources=["hex", ".claude"])
    got = {p["id"]: p for p in out["proposals"]}
    assert got["P-1"] == {"id": "P-1", "protected": ["hex/hex-core/references/finalize.md"], "outside": [],
                          "size": "small", "route": "candidate"}
    assert got["P-2"]["protected"] == [".claude/rules/hex-state.md#x"] and got["P-2"]["route"] == "candidate"
    assert got["P-3"]["protected"] == ["hex/hex-loop/assets/goal-prompt.md"]  # one such target: candidate whole
    assert (got["P-3"]["size"], got["P-3"]["route"]) == ("large", "candidate")
    assert out["mode"] == "loop"


def test_route_loop_gate_code_and_eval_cases_are_candidates(sandbox):
    targets = ["hex/hex-core/scripts/hex.py", "hex/hex-core/scripts/hexlib/state.py", "hex/hex-guard/guard.py",
               "hex/hex-core/workflows/drive.js", "hex/evals/cases/execute-plan.json", "skills/a/evals/c/case.yaml"]
    out = route(sandbox, "loop", [prop(f"P-{i}", t) for i, t in enumerate(targets)], sources=["hex", "skills/a"])
    assert [(p["protected"], p["route"]) for p in out["proposals"]] == [([t], "candidate") for t in targets]
    near = route(sandbox, "loop", [prop("P-1", "hex/hex-core/references/evals.md"), prop("P-2", "hex/evals")],
                 sources=["hex"])["proposals"]
    assert [(p["protected"], p["route"]) for p in near] == [([], "apply"), ([], "apply")]  # a file, not below one


def test_route_loop_outside_and_hex_retro_targets_are_candidates(sandbox):
    out = route(sandbox, "loop", [prop("P-1", "other/SKILL.md"), prop("P-2", "hex/hex-retro/SKILL.md"),
                                  prop("P-3", "skills/a/SKILL.md", "elsewhere/x.md"), prop("P-4", "skills/a/x.md")],
                sources=["skills/a", "hex"])
    got = {p["id"]: p for p in out["proposals"]}
    assert got["P-1"]["outside"] == ["other/SKILL.md"] and got["P-1"]["route"] == "candidate"
    assert got["P-2"]["outside"] == [] and got["P-2"]["protected"] == [] and got["P-2"]["route"] == "candidate"
    assert (got["P-3"]["outside"], got["P-3"]["route"]) == (["elsewhere/x.md"], "candidate")
    assert got["P-4"]["route"] == "apply"
    assert route(sandbox, "loop", [prop("P-5", "a.md")])["proposals"][0]["outside"] == ["a.md"]  # no sources: all outside


def test_route_loop_small_inside_applies_and_large_inside_is_large(sandbox):
    out = route(sandbox, "loop", [prop("P-1", "skills/a/SKILL.md#x", "skills/a/SKILL.md#y", lines=10),
                                  prop("P-2", "skills/a/SKILL.md", lines=11),
                                  prop("P-3", "skills/a/SKILL.md", "skills/a/refs/x.md", lines=1),
                                  prop("P-4", "./skills//a/SKILL.md", lines=0)], sources=["skills/a/"])
    assert [(p["id"], p["size"], p["route"]) for p in out["proposals"]] == [
        ("P-1", "small", "apply"), ("P-2", "large", "large"), ("P-3", "large", "large"), ("P-4", "small", "apply")]


def test_route_interactive_asks_except_for_the_preferences_section(sandbox):
    props = [prop("P-1", "skills/a/SKILL.md"), prop("P-2", "hex/hex-core/references/loop.md"),
             prop("P-3", ".agents/memory/hex.md#Preferences"), prop("P-4", ".agents/memory/hex.md#PREFERENCES"),
             prop("P-5", ".agents/memory/hex.md#Pointers")]
    inter = {p["id"]: p["route"] for p in route(sandbox, "interactive", props, sources=["skills/a"])["proposals"]}
    assert inter == {"P-1": "ask", "P-2": "ask", "P-3": "candidate", "P-4": "candidate", "P-5": "ask"}
    loop = {p["id"]: p["route"] for p in route(sandbox, "loop", props, sources=["skills/a"])["proposals"]}
    assert loop["P-3"] == loop["P-4"] == "candidate" and loop["P-1"] == "apply"


def test_route_brief_names_every_protected_file_and_the_allow_list_rule(sandbox):
    brief = route(sandbox, "loop", [])["brief"]
    assert brief.startswith("Protected gate files — %s — and every file below a directory " % ", ".join(PROTECTED))
    assert "hex-core/scripts, hex-core/workflows, hex-guard, evals are routed candidate and deferred" in brief
    assert "every target path lies inside a path-sourced skill or rule source directory" in brief
    assert brief.endswith("every other target is routed candidate and deferred.")


@pytest.mark.parametrize("doc", [
    {"v": 2, "mode": "loop", "sources": [], "proposals": []},
    {"v": 1, "mode": "batch", "sources": [], "proposals": []},
    {"v": 1, "mode": "loop", "sources": "x", "proposals": []},
    {"v": 1, "mode": "loop", "sources": ["/abs"], "proposals": []},
    {"v": 1, "mode": "loop", "sources": ["a/../b"], "proposals": []},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1", "/etc/x")]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1", "a/../x")]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1", "a\0b")]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1", "a\nb")]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1", "#only-anchor")]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1", "a.md", lines=-1)]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1", "a.md", lines="4")]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1", "a.md", lines=True)]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1", "a.md"), prop("P-1", "b.md")]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("", "a.md")]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [prop("P-1")]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": [{"id": "P-1", "targets": "a.md", "lines": 1}]},
    {"v": 1, "mode": "loop", "sources": [], "proposals": "x"},
    [],
], ids=["r%02d" % i for i in range(19)])
def test_route_invalid_input_exits_2_and_writes_nothing(sandbox, doc):
    sandbox.refused(2, "route", sandbox.scratch(doc))
    junk = sandbox.tmp / "junk.json"
    junk.write_text("{nope", encoding="utf-8")
    sandbox.refused(2, "route", junk)
    assert not (sandbox.root / ".agents").exists()
