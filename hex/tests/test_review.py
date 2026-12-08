"""Tests for the spine's review verb, written from its docstring before the implementation.

Every test runs in a throwaway repository (conftest). Secrets are assembled at run time so this file
never holds a credential-shaped literal.
"""
import argparse
import json
import os
import re
import shutil
from pathlib import Path

import pytest



AWS_KEY = "AKIA" + "QWERTYUIOPASDF12"
SECRET_VALUE = "Zq8Lw3Rt6Yp1Vn5Kd2Hs"
SHA40 = "0123456789abcdef0123456789abcdef01234567"


# --- helpers ----------------------------------------------------------------------

def rv(hex_run, repo, verb, *args):
    """hex review <verb> ... --json -> (exit code, parsed object)."""
    code, data, _, _ = hex_run("--root", repo.path, "review", verb, *args, "--json", cwd=repo.path)
    return code, data


def raw(hex_run, repo, verb, *args):
    """No --json: (code, stdout, stderr)."""
    code, _, out, err = hex_run("--root", repo.path, "review", verb, *args, cwd=repo.path)
    return code, out, err


def make(repo, files, msg="c"):
    """Write (text) or delete (None) files, commit everything, return the new HEAD sha."""
    for rel, text in files.items():
        if text is None:
            (repo.path / rel).unlink()
        else:
            repo.write(rel, text)
    repo.git("add", "-A")
    repo.git("commit", "-q", "--no-verify", "-m", msg)
    return repo.sha()


def feature(repo, base_files, head_files):
    """base_files committed on main, head_files on branch `feature`; -> (base sha, head sha)."""
    base = make(repo, base_files, "base") if base_files else repo.sha()
    repo.git("checkout", "-q", "-b", "feature")
    return base, make(repo, head_files, "head")


def gates(hex_run, repo, base, head=None):
    return rv(hex_run, repo, "gates", "--base", base, *(["--head", head] if head else []))


def found(data):
    return sorted((f["gate"], f["file"]) for f in data["findings"])


def write_findings(tmp_path, findings, name="f.json"):
    p = tmp_path / name
    p.write_text(json.dumps(findings), encoding="utf-8")
    return str(p)


def fnd(anchor, **kw):
    d = {"file": "src/a.py", "line": 10, "class": "correctness", "severity": "warn", "source": "finder",
         "summary": "s " + anchor, "anchor": anchor}
    d.update(kw)
    return d


def add(hex_run, repo, tmp_path, findings, call=1, rnd=1, key="k", extra=(), name="f.json"):
    return rv(hex_run, repo, "add", "--ledger", key, "--call", call, "--round", rnd,
              "--findings", write_findings(tmp_path, findings, name), *extra)


def ledger_findings(hex_run, repo, key="k"):
    _, data = rv(hex_run, repo, "ledger", "--ledger", key)
    return {f["fingerprint"]: f for f in data["findings"]}


def status(repo):
    return repo.git("status", "--porcelain")


# --- pure helpers ------------------------------------------------------------------


# --- anchor ------------------------------------------------------------------------

@pytest.fixture
def chain(repo):
    """main: m0 (README). feature: a (adds a.txt), b (adds b.txt)."""
    m0 = repo.sha()
    repo.git("checkout", "-q", "-b", "feature")
    a = make(repo, {"a.txt": "1\n2\n"}, "a")
    b = make(repo, {"b.txt": "x\n"}, "b")
    return {"m0": m0, "a": a, "b": b}


def test_anchor_default_is_branch_over_merge_base_with_main(hex_run, repo, chain):
    code, d = rv(hex_run, repo, "anchor")
    assert code == 0 and d["ok"] and d["command"] == "review anchor"
    assert d["kind"] == "branch" and d["base_sha"] == chain["m0"] and d["head_sha"] == chain["b"]
    assert d["merge_base"] == chain["m0"] and d["fallback_reason"] is None
    assert (d["files"], d["insertions"], d["deletions"], d["lines"], d["empty"]) == (2, 3, 0, 3, False)
    assert d["worktree"] is False and d["range"] == chain["m0"] + ".." + chain["b"]


def test_anchor_text_output_and_read_only(hex_run, repo, chain):
    before = status(repo)
    code, out, _ = raw(hex_run, repo, "anchor")
    assert code == 0
    assert out.splitlines()[0] == "range %s..%s (branch) · 2 files, +3 -0" % (chain["m0"][:12], chain["b"][:12])
    assert status(repo) == before


def test_anchor_explicit_base_is_branch_over_merge_base(hex_run, repo, chain):
    code, d = rv(hex_run, repo, "anchor", "--base", "main")
    assert d["kind"] == "branch" and d["base_sha"] == chain["m0"]
    # a base that is not an ancestor still resolves through merge-base(base, head)
    repo.git("checkout", "-q", "main")
    side = make(repo, {"side.txt": "s\n"}, "side")
    repo.git("checkout", "-q", "feature")
    code, d = rv(hex_run, repo, "anchor", "--base", side)
    assert d["kind"] == "branch" and d["base_sha"] == chain["m0"]


def test_anchor_valid_is_kind_anchor(hex_run, repo, chain):
    code, d = rv(hex_run, repo, "anchor", "--anchor", chain["a"])
    assert d["kind"] == "anchor" and d["base_sha"] == chain["a"] and d["head_sha"] == chain["b"]
    assert d["fallback_reason"] is None and d["files"] == 1


def test_anchor_degenerate_equals_merge_base_is_still_anchor(hex_run, repo, chain):
    code, d = rv(hex_run, repo, "anchor", "--anchor", chain["m0"])
    assert d["kind"] == "anchor" and d["base_sha"] == chain["m0"] and d["fallback_reason"] is None


def test_anchor_behind_fallback_falls_back_to_branch(hex_run, repo):
    repo.git("checkout", "-q", "-b", "old")
    old = make(repo, {"o.txt": "o\n"}, "old")
    repo.git("checkout", "-q", "main")
    repo.git("merge", "-q", "--ff-only", "old")
    repo.git("checkout", "-q", "-b", "feature")
    head = make(repo, {"f.txt": "f\n"}, "f")
    # old is an ancestor of head and of main, and is not the merge-base (main == its own merge-base)
    repo.git("checkout", "-q", "main")
    make(repo, {"m.txt": "m\n"}, "main moves")
    repo.git("checkout", "-q", "feature")
    repo.git("rebase", "-q", "main")
    head = repo.sha()
    code, d = rv(hex_run, repo, "anchor", "--anchor", old)
    assert code == 0 and d["kind"] == "branch"
    assert d["fallback_reason"] == "anchor %s is already behind main" % old[:12]
    assert d["base_sha"] == repo.git("rev-parse", "main") and d["head_sha"] == head


def test_anchor_not_reachable_from_head(hex_run, repo, chain):
    repo.git("checkout", "-q", "main")
    other = make(repo, {"other.txt": "o\n"}, "other")
    repo.git("checkout", "-q", "feature")
    code, d = rv(hex_run, repo, "anchor", "--anchor", other)
    assert code == 0 and d["kind"] == "branch"
    assert d["fallback_reason"] == "anchor %s is not reachable from head" % other[:12]


def test_anchor_unresolvable_never_halts(hex_run, repo, chain):
    ghost = "deadbeef" * 5
    code, d = rv(hex_run, repo, "anchor", "--anchor", ghost)
    assert code == 0 and d["kind"] == "branch" and d["base_sha"] == chain["m0"]
    assert d["fallback_reason"] == "anchor %s does not resolve" % ghost[:12]
    code, d = rv(hex_run, repo, "anchor", "--anchor=-bad..ref")
    assert code == 0 and d["kind"] == "branch" and d["fallback_reason"].endswith("does not resolve")


def test_anchor_fallback_and_head_options(hex_run, repo, chain):
    code, d = rv(hex_run, repo, "anchor", "--fallback", chain["a"], "--head", chain["b"])
    assert d["kind"] == "branch" and d["base_sha"] == chain["a"] and d["head_sha"] == chain["b"]
    code, d = rv(hex_run, repo, "anchor", "--head", chain["a"])
    assert d["head_sha"] == chain["a"] and d["files"] == 1


def test_anchor_worktree_range_counts_uncommitted_changes(hex_run, repo, chain):
    repo.write("a.txt", "1\n2\n3\n")
    before = status(repo)
    code, d = rv(hex_run, repo, "anchor", "--worktree")
    assert d["worktree"] is True and d["head_sha"] is None
    assert d["range"] == chain["m0"] + "..WORKTREE" and d["insertions"] == 4 and d["files"] == 2
    assert status(repo) == before


def test_anchor_empty_range(hex_run, repo):
    code, d = rv(hex_run, repo, "anchor")
    assert d["empty"] is True and d["files"] == 0 and d["lines"] == 0


def test_anchor_fix_round(hex_run, repo, chain):
    code, d = rv(hex_run, repo, "anchor", "--fix-round", "--base", chain["a"])
    assert d["kind"] == "fix-round" and d["base_sha"] == chain["a"] and d["head_sha"] == chain["b"]
    assert d["files"] == 1 and d["lines"] == 1
    code, d = rv(hex_run, repo, "anchor", "--fix-round", "--base", chain["b"], "--head", chain["a"])
    assert code == 1 and d["ok"] is False and d["error"] and d["fix"]
    code, d = rv(hex_run, repo, "anchor", "--fix-round")
    assert code == 1 and d["ok"] is False


def test_anchor_fix_round_full_reread_when_delta_exceeds_round_one(hex_run, repo, tmp_path):
    base, r1 = feature(repo, {"x.txt": "0\n"}, {"x.txt": "0\n1\n2\n"})  # round 1: +2 lines
    assert add(hex_run, repo, tmp_path, [fnd("a")], extra=("--base", base, "--head", r1))[0] == 0
    r2 = make(repo, {"x.txt": "0\n1\n2\n3\n4\n5\n6\n7\n"}, "fix")  # delta: +5 lines
    code, d = rv(hex_run, repo, "anchor", "--fix-round", "--base", r1, "--ledger", "k", "--call", 1)
    assert d["kind"] == "full-reread" and d["base_sha"] == base and d["head_sha"] == r2
    assert d["reason"] == "delta 5 lines exceeds round 1's 2"
    r3 = make(repo, {"x.txt": "0\n1\n2\n3\n4\n5\n6\n7\n8\n"}, "fix 2")  # delta: +1 line
    code, d = rv(hex_run, repo, "anchor", "--fix-round", "--base", r2, "--ledger", "k", "--call", 1)
    assert d["kind"] == "fix-round" and d["base_sha"] == r2 and d["head_sha"] == r3


def test_anchor_fix_round_without_recorded_round_one(hex_run, repo, chain):
    code, d = rv(hex_run, repo, "anchor", "--fix-round", "--base", chain["a"], "--ledger", "nope", "--call", 1)
    assert d["kind"] == "fix-round" and d["reason"] == "no round 1 recorded"


@pytest.mark.parametrize("verb,args", [("anchor", ["--base"]), ("anchor", ["--head"]), ("anchor", ["--fallback"]),
                                       ("partition", ["--base"]), ("gates", ["--base"])])
@pytest.mark.parametrize("ref", ["-x", "--output=/tmp/hex-review-pwned", "a..b", "main..feature", "a b"])
def test_bad_refs_are_refused_before_git_sees_them(hex_run, repo, chain, verb, args, ref):
    extra = [] if verb == "anchor" else ["--base", "main"] if args != ["--base"] else []
    code, d = rv(hex_run, repo, verb, *(extra + [args[0] + "=" + ref]))
    assert code == 1 and d["ok"] is False and "is not a valid revision" in d["error"]
    assert not Path("/tmp/hex-review-pwned").exists()


def test_unknown_ref_is_not_a_valid_revision(hex_run, repo, chain):
    code, d = rv(hex_run, repo, "anchor", "--base", "nosuchbranch")
    assert code == 1 and d["error"] == "nosuchbranch is not a valid revision"
    code, out, err = raw(hex_run, repo, "anchor", "--base", "nosuchbranch")
    assert out.splitlines()[0] == "Error: nosuchbranch is not a valid revision"


# --- partition ---------------------------------------------------------------------

@pytest.fixture
def parted(repo):
    return feature(repo, {"src/a.py": "a\n", "docs/d.md": "d\n"},
                   {"src/a.py": "a\nb\n", "src/b.py": "b\n", "docs/d.md": "d\ne\n", "tests/test_a.py": "t\n",
                    "misc.txt": "m\n"})


def run_dir(repo, base, head):
    common = Path(repo.git("rev-parse", "--path-format=absolute", "--git-common-dir"))
    return common / "hex" / "review" / "runs" / ("%s-%s" % (base[:12], head[:12]))


def test_partition_writes_full_and_seat_inputs(hex_run, repo, parted):
    base, head = parted
    before = status(repo)
    code, d = rv(hex_run, repo, "partition", "--base", base, "--head", head,
                 "--seat", "code=src/**,tests/**", "--seat", "docs=docs/*.md", "--seat", "all")
    assert code == 0 and d["command"] == "review partition"
    rd = run_dir(repo, base, head)
    assert Path(d["run_dir"]) == rd
    assert (rd / "full" / "files.txt").read_text().split() == ["docs/d.md", "misc.txt", "src/a.py", "src/b.py",
                                                               "tests/test_a.py"]
    assert (rd / "code" / "files.txt").read_text().split() == ["src/a.py", "src/b.py", "tests/test_a.py"]
    assert (rd / "docs" / "files.txt").read_text().split() == ["docs/d.md"]
    assert (rd / "all" / "files.txt").read_text() == (rd / "full" / "files.txt").read_text()
    assert (rd / "all" / "diff.patch").read_text() == (rd / "full" / "diff.patch").read_text()
    code_patch = (rd / "code" / "diff.patch").read_text()
    assert "src/b.py" in code_patch and "docs/d.md" not in code_patch and "misc.txt" not in code_patch
    assert d["full"]["file_count"] == 5 and d["full"]["lines"] == 5
    seats = {s["name"]: s for s in d["seats"]}
    assert seats["code"]["file_count"] == 3 and seats["docs"]["file_count"] == 1 and seats["all"]["file_count"] == 5
    assert d["empty"] == [] and "unassigned" not in d
    assert status(repo) == before  # nothing in the work tree


def test_partition_empty_seat_unassigned_and_replace_whole(hex_run, repo, parted):
    base, head = parted
    code, d = rv(hex_run, repo, "partition", "--base", base, "--head", head, "--seat", "go=**/*.go",
                 "--seat", "docs=docs/**")
    rd = run_dir(repo, base, head)
    assert d["empty"] == ["go"] and (rd / "go" / "files.txt").read_text() == ""
    assert (rd / "go" / "diff.patch").exists()
    assert d["unassigned"] == ["misc.txt", "src/a.py", "src/b.py", "tests/test_a.py"]
    (rd / "stale.txt").write_text("x")
    rv(hex_run, repo, "partition", "--base", base, "--head", head, "--seat", "docs=docs/**")
    assert not (rd / "stale.txt").exists() and not (rd / "go").exists()


def test_partition_seat_names_and_duplicates_are_validated(hex_run, repo, parted):
    base, head = parted
    for seat in ("Bad Name=x", "../x", "-x", "UPPER", "full", ""):
        code, d = rv(hex_run, repo, "partition", "--base", base, "--head", head, "--seat=" + seat)
        assert code == 1 and d["ok"] is False, seat
    code, d = rv(hex_run, repo, "partition", "--base", base, "--head", head, "--seat", "a", "--seat", "a")
    assert code == 1 and d["ok"] is False


def test_partition_worktree_head(hex_run, repo, parted):
    base, _ = parted
    repo.write("src/a.py", "a\nb\nc\n")
    before = status(repo)
    code, d = rv(hex_run, repo, "partition", "--base", base, "--worktree", "--seat", "code=src/**")
    rd = Path(d["run_dir"])
    assert re.fullmatch(base[:12] + "-worktree-[0-9a-f]{8}", rd.name) and "c" in (rd / "code" / "diff.patch").read_text()
    assert status(repo) == before


def test_partition_run_dir_lives_in_git_common_dir_even_from_a_linked_worktree(hex_run, repo, parted, tmp_path):
    base, head = parted
    wt = tmp_path / "wt"
    repo.git("worktree", "add", "-q", "--detach", str(wt), head)
    code, data, _, _ = hex_run("--root", wt, "review", "partition", "--base", base, "--json", cwd=wt)
    common = Path(repo.git("rev-parse", "--path-format=absolute", "--git-common-dir"))
    assert Path(data["run_dir"]).parent == common / "hex" / "review" / "runs"
    assert not (wt / "hex").exists()


# --- gates: secret -------------------------------------------------------------------

def secret_repo(repo, body):
    return feature(repo, {"src/conf.py": "def load():\n    pass\n"}, {"src/conf.py": body})


def test_gate_secret_shape_blocks_and_redacts_everywhere(hex_run, repo):
    base, head = secret_repo(repo, "def load():\n    key = '%s'\n    return key\n" % AWS_KEY)
    code, d = gates(hex_run, repo, base, head)
    assert code == 1 and d["ok"] is False and d["command"] == "review gates"
    (f,) = d["findings"]
    assert (f["id"], f["gate"], f["class"], f["severity"], f["file"], f["line"]) == (
        "G1", "secret", "secret", "block", "src/conf.py", 2)
    assert re.fullmatch(r"[0-9a-f]{16}", f["fingerprint"])
    assert "AKIA…" in f["evidence"] or "AKIA…" in f["summary"]
    on_disk = (run_dir(repo, base, head) / "gates.json").read_text()
    assert json.loads(on_disk) == d and d["counts"]["secret"] == 1
    code, out, err = raw(hex_run, repo, "gates", "--base", base, "--head", head)
    assert code == 1
    for blob in (json.dumps(d), on_disk, out, err):
        assert AWS_KEY not in blob and AWS_KEY[4:] not in blob
    assert re.search(r"^\[block\] src/conf\.py:2 secret — ", out, re.M)


def test_gate_secret_assignment_is_flagged_and_redacted(hex_run, repo):
    base, head = secret_repo(repo, "def load():\n    db_password = \"%s\"\n" % SECRET_VALUE)
    code, d = gates(hex_run, repo, base, head)
    assert [f["gate"] for f in d["findings"]] == ["secret"] and d["findings"][0]["severity"] == "block"
    assert SECRET_VALUE not in json.dumps(d) and SECRET_VALUE[:4] + "…" in d["findings"][0]["evidence"]
    assert d["findings"][0]["symbol"] == "load"


def test_gate_secret_pem_header_and_body_are_redacted(hex_run, repo):
    body = "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEAyU9Zq8Lw3Rt6Yp1Vn5Kd2Hs\n-----END RSA PRIVATE KEY-----\n"
    base, head = secret_repo(repo, "KEY = '''\n" + body + "'''\n")
    code, d = gates(hex_run, repo, base, head)
    assert code == 1 and d["findings"][0]["gate"] == "secret"
    assert "MIIEowIBAAKCAQEAyU9" not in json.dumps(d)


@pytest.mark.parametrize("line", [
    'api_key = "changeme-changeme-1234"',
    'token = "<paste-your-token-here-1>"',
    'password = "${DB_PASSWORD_FROM_VAULT1}"',
    'secret = "{{ vault_secret_value_12 }}"',
    'password = "dummyDummy1234567890ab"',
    'api_key = "this-is-an-example-key-12345"',
    'api_key = "xxxxxxxxxxxxxxxxxxxxxxx1"',
    'token = "placeholder-token-value-1"',
    'token = os.environ["SERVICE_TOKEN_NAME_X1"]',
    'password = os.getenv("DATABASE_PASSWORD_VAR1")',
    'token = process.env.SERVICE_TOKEN_NAME_X1',
    'password = "short1"',
    'password = "has some spaces and 123456 digits"',
    'token = "onlyletterswithnodigitsatall"',
    'description = "A very long string value with 1234567890 digits"',
])
def test_gate_secret_stays_quiet_on_look_alikes(hex_run, repo, line):
    base, head = secret_repo(repo, "def load():\n    " + line + "\n")
    code, d = gates(hex_run, repo, base, head)
    assert code == 0 and d["findings"] == [], line


def test_gate_secret_only_on_added_lines(hex_run, repo):
    base, head = feature(repo, {"src/conf.py": "key = '%s'\nz = 1\n" % AWS_KEY}, {"src/conf.py": "z = 1\n"})
    code, d = gates(hex_run, repo, base, head)
    assert d["findings"] == []


# --- gates: test-weakened ----------------------------------------------------------

BASE_TESTS = """import unittest
from pkg import mod


class T(unittest.TestCase):
    def test_a(self):
        self.assertEqual(mod.f(1), 2)
        self.assertEqual(mod.f(2), 3)

    def test_b(self):
        self.assertIs(mod.f(0), None)
"""
TF = "tests/test_mod.py"


_n = [0]


def tw(hex_run, repo, head_text, base_text=BASE_TESTS, path=TF):
    """Commit base_text on a fresh branch off main, then head_text on top; -> the gates result."""
    _n[0] += 1
    repo.git("checkout", "-q", "-B", "tw%d" % _n[0], "main")
    base = make(repo, {path: base_text}, "base")
    head = make(repo, {path: head_text}, "head")
    return gates(hex_run, repo, base, head)[1]


def test_gate_test_file_deleted(hex_run, repo):
    base, head = feature(repo, {TF: BASE_TESTS}, {TF: None})
    code, d = gates(hex_run, repo, base, head)
    (f,) = d["findings"]
    assert (f["gate"], f["class"], f["severity"], f["file"], f["line"]) == ("test-weakened", "test", "warn", TF, 0)


def test_gate_test_file_rename_is_not_deletion(hex_run, repo):
    base, head = feature(repo, {TF: BASE_TESTS}, {"tests/test_renamed.py": BASE_TESTS, TF: None})
    code, d = gates(hex_run, repo, base, head)
    assert d["findings"] == []


def test_gate_test_function_removed(hex_run, repo):
    d = tw(hex_run, repo, BASE_TESTS.split("    def test_b")[0])
    assert [f["gate"] for f in d["findings"]] == ["test-weakened"] and d["findings"][0]["file"] == TF
    assert "test_b" in d["findings"][0]["summary"]


def test_gate_removed_test_replaced_in_same_file_is_quiet(hex_run, repo):
    d = tw(hex_run, repo, BASE_TESTS.replace("test_b", "test_b_renamed"))
    assert d["findings"] == []


def test_gate_fewer_assertions(hex_run, repo):
    d = tw(hex_run, repo, BASE_TESTS.replace("        self.assertEqual(mod.f(2), 3)\n", ""))
    assert [f["gate"] for f in d["findings"]] == ["test-weakened"] and "test_a" in d["findings"][0]["summary"]


def test_gate_exact_assertion_replaced_by_looser(hex_run, repo):
    d = tw(hex_run, repo, BASE_TESTS.replace("self.assertEqual(mod.f(2), 3)", "self.assertGreater(mod.f(2), 0)"))
    assert [f["gate"] for f in d["findings"]] == ["test-weakened"]
    # bare assert statements: == becomes a truthiness check
    assert tw(hex_run, repo, "def test_x():\n    assert f(1)\n", "def test_x():\n    assert f(1) == 2\n")["findings"]


def test_gate_exact_to_exact_and_added_assertions_are_quiet(hex_run, repo):
    d = tw(hex_run, repo, BASE_TESTS.replace("assertEqual(mod.f(2), 3)", "assertEqual(mod.f(2), 4)")
           + "        self.assertEqual(1, 1)\n")
    assert d["findings"] == []


def test_gate_skip_and_xfail_markers(hex_run, repo):
    d = tw(hex_run, repo, BASE_TESTS.replace("    def test_b", "    @unittest.skip('later')\n    def test_b"))
    assert [f["gate"] for f in d["findings"]] == ["test-weakened"]
    head = "import pytest\n" + BASE_TESTS.replace("    def test_b", "    @pytest.mark.xfail\n    def test_b")
    assert tw(hex_run, repo, head)["findings"]
    head = BASE_TESTS.replace("        self.assertIs(mod.f(0), None)", "        self.skipTest('no')\n        self.assertIs(mod.f(0), None)")
    assert tw(hex_run, repo, head)["findings"]


def test_gate_skip_already_in_base_is_quiet(hex_run, repo):
    text = BASE_TESTS.replace("    def test_b", "    @unittest.skip('later')\n    def test_b")
    assert tw(hex_run, repo, text + "\n# touched\n", text)["findings"] == []


def test_gate_mock_of_the_module_under_test(hex_run, repo):
    head = "from unittest import mock\n" + BASE_TESTS.replace(
        "    def test_a(self):", "    @mock.patch('pkg.mod.f')\n    def test_a(self, m):")
    assert [f["gate"] for f in tw(hex_run, repo, head)["findings"]] == ["test-weakened"]
    head2 = "from unittest import mock\n" + BASE_TESTS.replace(
        "        self.assertEqual(mod.f(1), 2)", "        with mock.patch.object(mod, 'f') as m:\n            self.assertEqual(mod.f(1), 2)")
    assert tw(hex_run, repo, head2)["findings"]


def test_gate_mock_of_something_else_is_quiet(hex_run, repo):
    head = "from unittest import mock\n" + BASE_TESTS.replace(
        "    def test_a(self):", "    @mock.patch('os.path.exists')\n    def test_a(self, m):")
    assert tw(hex_run, repo, head)["findings"] == []


def test_gate_python_syntax_error_falls_back_to_line_rules(hex_run, repo):
    base = "def test_a():\n    assert 1 == 1\n    assert 2 == 2\n"
    head = "def test_a(:\n    assert 1 == 1\n"
    d = tw(hex_run, repo, head, base, "tests/test_syntax.py")
    assert [f["gate"] for f in d["findings"]] == ["test-weakened"]


def test_gate_other_languages_by_lines(hex_run, repo):
    js = "describe('x', () => {\n  it('a', () => {\n    expect(f(1)).toBe(2);\n    expect(f(2)).toBe(3);\n  });\n});\n"
    d = tw(hex_run, repo, js.replace("    expect(f(2)).toBe(3);\n", ""), js, "web/x.test.ts")
    assert [f["gate"] for f in d["findings"]] == ["test-weakened"]
    d = tw(hex_run, repo, js.replace("it('a'", "it.skip('a'"), js, "web/y.spec.js")
    assert [f["gate"] for f in d["findings"]] == ["test-weakened"]
    d = tw(hex_run, repo, js.replace("toBe(3)", "toBe(4)"), js, "web/z.test.js")
    assert d["findings"] == []


def test_gate_test_rules_ignore_non_test_files(hex_run, repo):
    d = tw(hex_run, repo, "x = 1\n", "def test_a():\n    assert 1 == 1\n", "src/helpers.py")
    assert d["findings"] == []


# --- gates: dependency -------------------------------------------------------------

def dep(hex_run, repo, path, base_text, head_text):
    return tw(hex_run, repo, head_text, base_text, path)


def test_gate_dependency_loosened_requirements(hex_run, repo):
    d = dep(hex_run, repo, "requirements.txt", "requests==2.31.0\nflask==3.0.0\n", "requests>=2.0\nflask==3.0.0\n")
    (f,) = d["findings"]
    assert (f["gate"], f["class"], f["severity"], f["file"], f["line"]) == (
        "dependency-loosened", "dependency", "warn", "requirements.txt", 1)
    assert "requests" in f["summary"]


def test_gate_dependency_loosened_other_manifests(hex_run, repo):
    assert dep(hex_run, repo, "package.json", '{\n  "dependencies": {\n    "left": "1.2.3"\n  }\n}\n',
               '{\n  "dependencies": {\n    "left": "^1.2.3"\n  }\n}\n')["findings"]
    assert dep(hex_run, repo, "Cargo.toml", '[dependencies]\nserde = "=1.0.100"\n',
               '[dependencies]\nserde = "1"\n')["findings"]
    assert dep(hex_run, repo, "pyproject.toml", '[project]\ndependencies = [\n  "attrs==23.1.0",\n]\n',
               '[project]\ndependencies = [\n  "attrs>=23",\n]\n')["findings"]


@pytest.mark.parametrize("path,base,head", [
    ("requirements.txt", "a==1.0\n", "a==1.0\nnewdep\nnewdep2>=1\n"),                       # added, unpinned
    ("requirements.txt", "a==1.0\n", "a==2.0\n"),                                           # exact -> exact
    ("requirements.txt", "a==1.0\n", "a @ git+https://example.org/a.git@" + SHA40 + "\n"),  # url at a commit id
    ("requirements.txt", "a>=1.0\n", "a>=0.5\n"),                                           # never exact
    ("requirements.txt", "a==1.0\nb==2.0\n", "a==1.0\n"),                                   # removed
    ("constraints-dev.txt", "a==1.0\n", "a==1.1\n"),
    ("package.json", '{"dependencies": {"x": "1.0.0"}}\n', '{"dependencies": {"x": "2.0.0", "y": "^1"}}\n'),
    ("Cargo.toml", '[dependencies]\nx = "=1.0.0"\n', '[dependencies]\nx = "=1.0.1"\ny = "1"\n'),
])
def test_gate_dependency_quiet_cases(hex_run, repo, path, base, head):
    assert dep(hex_run, repo, path, base, head)["findings"] == []


# --- gates: agent-config -------------------------------------------------------------

@pytest.mark.parametrize("path", [".claude/settings.json", "CLAUDE.md", "pkg/sub/AGENTS.md", "GEMINI.md",
                                  ".cursor/rules/x.mdc", ".cursorrules", ".gemini/settings.json",
                                  ".codex/config.toml", ".github/copilot-instructions.md", "grimoire.toml",
                                  ".mcp.json", "mcp.json", "tools/hooks.json", "p/.claude-plugin/plugin.json"])
def test_gate_agent_config_paths_fire_once_per_file(hex_run, repo, path):
    base, head = feature(repo, {"seed.txt": "s\n"}, {path: "one\ntwo\n"})
    code, d = gates(hex_run, repo, base, head)
    (f,) = d["findings"]
    assert (f["gate"], f["class"], f["severity"], f["file"]) == ("agent-config", "config", "warn", path)
    assert code == 0


@pytest.mark.parametrize("path", ["docs/readme.md", "notes/claude_notes.md", "src/agents.py", "claude.md.txt",
                                  "github/copilot.md"])
def test_gate_agent_config_quiet(hex_run, repo, path):
    base, head = feature(repo, {"seed.txt": "s\n"}, {path: "x\n"})
    assert gates(hex_run, repo, base, head)[1]["findings"] == []


def test_gate_agent_config_modified_deleted_and_renamed(hex_run, repo):
    base, head = feature(repo, {"CLAUDE.md": "a\nb\nc\nd\ne\n", "AGENTS.md": "x\n", "mcp.json": "{}\n"},
                         {"CLAUDE.md": "a\nb\nc\nd\ne\nf\n", "AGENTS.md": None, "docs/mcp.json": "{}\n",
                          "mcp.json": None})
    code, d = gates(hex_run, repo, base, head)
    assert sorted(f["file"] for f in d["findings"]) == ["AGENTS.md", "CLAUDE.md", "docs/mcp.json"]
    assert [f for f in d["findings"] if f["file"] == "AGENTS.md"][0]["line"] == 0


def test_gate_result_shape_ids_counts_and_evidence_bounds(hex_run, repo):
    long_line = "y = '" + "z" * 400 + "'"
    body = "\n".join("l%d = %d" % (i, i) for i in range(100))
    base, head = feature(repo, {"src/m.py": body + "\n"},
                         {"src/m.py": body + "\n" + long_line + "\n" + "k = '%s'\n" % AWS_KEY,
                          "CLAUDE.md": "x\n"})
    code, d = gates(hex_run, repo, base, head)
    assert [f["id"] for f in d["findings"]] == ["G%d" % i for i in range(1, len(d["findings"]) + 1)]
    assert d["counts"]["secret"] == 1 and d["counts"]["agent-config"] == 1
    for f in d["findings"]:
        lines = f["evidence"].splitlines()
        assert len(lines) <= 60 and all(len(x) <= 200 for x in lines)
    assert "block" in {f["severity"] for f in d["findings"]}


def test_gates_are_read_only_and_text_ends_with_a_count(hex_run, repo):
    base, head = feature(repo, {"seed.txt": "s\n"}, {"CLAUDE.md": "x\n"})
    before = status(repo)
    code, out, _ = raw(hex_run, repo, "gates", "--base", base, "--head", head)
    assert code == 0 and status(repo) == before
    lines = out.strip().splitlines()
    assert re.fullmatch(r"\[warn\] CLAUDE\.md:1 agent-config — .+", lines[0]) and "1" in lines[-1]


def test_gates_worktree_head(hex_run, repo):
    base, head = feature(repo, {"seed.txt": "s\n"}, {"seed.txt": "s2\n"})
    repo.write("CLAUDE.md", "x\n")
    repo.git("add", "CLAUDE.md")
    repo.write("seed.txt", "s3\nk = '%s'\n" % AWS_KEY)
    code, d = rv(hex_run, repo, "gates", "--base", base, "--worktree")
    assert code == 1 and sorted(f["gate"] for f in d["findings"]) == ["agent-config", "secret"]
    assert re.fullmatch(base[:12] + "-worktree-[0-9a-f]{8}", Path(d["run_dir"]).name)


@pytest.mark.skipif(os.name == "nt", reason="Windows file names cannot hold the characters under test")
def test_gate_findings_with_odd_paths_are_still_reported_without_the_odd_characters(hex_run, repo):
    base, head = feature(repo, {"seed.txt": "s\n"}, {'sub/a"b/CLAUDE.md': "x\n"})
    code, d = gates(hex_run, repo, base, head)
    (f,) = d["findings"]
    assert '"' not in f["file"] and f["file"].endswith("CLAUDE.md")


# --- fingerprint through the gates and the finding identity --------------------------

def test_gate_fingerprint_survives_a_line_shift(hex_run, repo):
    base, h1 = secret_repo(repo, "def load():\n    db_password = \"%s\"\n" % SECRET_VALUE)
    h2 = make(repo, {"src/conf.py": "# a\n# b\n# c\ndef load():\n    db_password = \"%s\"\n" % SECRET_VALUE}, "shift")
    one = gates(hex_run, repo, base, h1)[1]["findings"][0]
    two = gates(hex_run, repo, base, h2)[1]["findings"][0]
    assert one["line"] == 2 and two["line"] == 5 and one["fingerprint"] == two["fingerprint"]


def test_add_fingerprint_survives_a_line_shift_and_differs_by_class_or_anchor(hex_run, repo, tmp_path):
    repo.commit({"src/a.py": "def f():\n    return compute(1)\n"}, "a")
    a = add(hex_run, repo, tmp_path, [{"file": "src/a.py", "line": 2, "class": "correctness", "summary": "s",
                                       "severity": "warn", "source": "finder"}])[1]
    repo.commit({"src/a.py": "# x\n# y\n# z\ndef f():\n    return compute(1)\n"}, "shift")
    b = add(hex_run, repo, tmp_path, [{"file": "src/a.py", "line": 5, "class": "correctness", "summary": "s",
                                       "severity": "warn", "source": "finder"}], key="k2")[1]
    assert a["added"] == b["added"] and len(a["added"]) == 1
    c = add(hex_run, repo, tmp_path, [{"file": "src/a.py", "line": 5, "class": "quality", "summary": "s",
                                       "severity": "warn", "source": "finder"}], key="k3")[1]
    d = add(hex_run, repo, tmp_path, [{"file": "src/a.py", "line": 4, "class": "correctness", "summary": "s",
                                       "severity": "warn", "source": "finder"}], key="k4")[1]
    assert c["added"] != a["added"] and d["added"] != a["added"]


def test_symbol_and_anchor_are_resolved_from_head(hex_run, repo, tmp_path):
    repo.commit({"src/a.py": "class K:\n    def meth(self):\n        x = 1\n        return x\n",
                 "web/b.js": "function hello() {\n  const z = 1;\n  return z;\n}\n"}, "a")
    code, d = add(hex_run, repo, tmp_path, [
        {"file": "src/a.py", "line": 3, "summary": "s", "source": "finder", "severity": "warn"},
        {"file": "web/b.js", "line": 3, "summary": "s", "source": "finder", "severity": "warn"},
        {"file": "src/a.py", "line": 4, "summary": "s", "source": "finder", "severity": "warn", "symbol": "given",
         "anchor": "return  X"}])
    recs = list(ledger_findings(hex_run, repo).values())
    by_file = {(r["file"], r["line"]): r for r in recs}
    assert by_file[("src/a.py", 3)]["symbol"] == "meth" and by_file[("src/a.py", 3)]["anchor"] == "x = 1"
    assert by_file[("web/b.js", 3)]["symbol"] == "hello" and by_file[("web/b.js", 3)]["anchor"] == "return z;"
    assert by_file[("src/a.py", 4)]["symbol"] == "given" and by_file[("src/a.py", 4)]["anchor"] == "return  X"


# --- dedup -------------------------------------------------------------------------

def dedup(hex_run, repo, tmp_path, findings):
    return rv(hex_run, repo, "dedup", "--findings", write_findings(tmp_path, findings))


def test_dedup_merges_within_three_lines_keeping_max_severity_lowest_line_first_summary(hex_run, repo, tmp_path):
    a = fnd("one", line=10, severity="warn", source="finder", summary="first", symbol="f")
    b = fnd("two", line=13, severity="high", source="seat:security", summary="second", symbol="f")
    c = fnd("three", line=9, severity=None, source="adversary", summary="third", symbol="f")
    code, d = dedup(hex_run, repo, tmp_path, [a, b, c])
    assert code == 0 and d["command"] == "review dedup"
    (m,) = d["findings"]
    assert (m["severity"], m["line"], m["summary"]) == ("high", 9, "first")
    assert m["sources"] == ["finder", "seat:security", "adversary"] and d["merged"] == 2
    assert re.fullmatch(r"[0-9a-f]{16}", m["fingerprint"])


def test_dedup_four_lines_apart_or_other_class_or_symbol_stay_separate(hex_run, repo, tmp_path):
    a = fnd("one", line=10, symbol="f")
    code, d = dedup(hex_run, repo, tmp_path, [a, fnd("two", line=14, symbol="f")])
    assert len(d["findings"]) == 2 and d["merged"] == 0
    code, d = dedup(hex_run, repo, tmp_path, [a, fnd("two", line=11, symbol="f", **{"class": "docs"})])
    assert len(d["findings"]) == 2
    code, d = dedup(hex_run, repo, tmp_path, [a, fnd("two", line=11, symbol="g")])
    assert len(d["findings"]) == 2
    code, d = dedup(hex_run, repo, tmp_path, [a, fnd("two", line=11, symbol="f", file="src/b.py")])
    assert len(d["findings"]) == 2


def test_dedup_equal_fingerprint_merges_at_any_distance_and_writes_nothing(hex_run, repo, tmp_path):
    before = status(repo)
    code, d = dedup(hex_run, repo, tmp_path, [fnd("same", line=2), fnd("same", line=90, source="adversary")])
    assert len(d["findings"]) == 1 and d["findings"][0]["line"] == 2 and d["merged"] == 1
    assert status(repo) == before
    common = Path(repo.git("rev-parse", "--path-format=absolute", "--git-common-dir"))
    assert not (common / "hex" / "review").exists()


def test_findings_are_validated_and_rejected_ones_listed(hex_run, repo, tmp_path):
    good = fnd("good")
    bad = [{"summary": "no file"}, fnd("a", file="/etc/passwd"), fnd("b", file="a/../../x"), fnd("c", file='a"b.py'),
           fnd("d", file="a\\b.py"), fnd("e", file="a\x07b.py"), fnd("f", line=-1), fnd("g", summary=""),
           fnd("h", line="ten"), "nope", fnd("i", severity="catastrophic")]
    code, d = dedup(hex_run, repo, tmp_path, [good] + bad)
    assert code == 0 and len(d["findings"]) == 1
    assert [r["index"] for r in d["rejected"]] == list(range(1, len(bad) + 1))
    assert all(r["error"] for r in d["rejected"])
    code, d = add(hex_run, repo, tmp_path, [good] + bad)
    assert len(d["added"]) == 1 and len(d["rejected"]) == len(bad)
    assert len(ledger_findings(hex_run, repo)) == 1  # never stored


def test_finding_normalisation_defaults_class_severity_and_doc_grades(hex_run, repo, tmp_path):
    findings = [fnd("a", **{"class": "weird"}), fnd("b", severity="critical"), fnd("c", severity="medium"),
                fnd("d", severity="accuracy"), fnd("e", severity=None), fnd("f", line=None)]
    for i, f in enumerate(findings):
        f["line"] = 10 + 10 * i
    findings[5].pop("line")
    code, d = add(hex_run, repo, tmp_path, findings)
    recs = list(ledger_findings(hex_run, repo).values())
    got = {r["anchor"]: r for r in recs}
    assert got["a"]["class"] == "other"
    assert (got["b"]["severity"], got["c"]["severity"], got["d"]["severity"], got["e"]["severity"]) == (
        "high", "warn", "block", None)
    assert got["f"]["line"] == 0 and got["f"]["actionable"] is True


def test_unreadable_findings_file_is_a_refusal(hex_run, repo, tmp_path):
    p = tmp_path / "bad.json"
    p.write_text("{not json", encoding="utf-8")
    code, d = rv(hex_run, repo, "dedup", "--findings", str(p))
    assert code == 1 and d["ok"] is False and d["error"] and d["fix"]
    p.write_text('{"a": 1}', encoding="utf-8")
    assert rv(hex_run, repo, "dedup", "--findings", str(p))[0] == 1
    assert rv(hex_run, repo, "dedup", "--findings", str(tmp_path / "missing.json"))[0] == 1


# --- ledger ------------------------------------------------------------------------

def test_ledger_new_finding_is_open_and_stored_as_given(hex_run, repo, tmp_path):
    summary = 'has "quotes" and \x07 a bell'
    code, d = add(hex_run, repo, tmp_path, [fnd("a", summary=summary)])
    assert code == 0 and d["command"] == "review add" and len(d["added"]) == 1
    common = Path(repo.git("rev-parse", "--path-format=absolute", "--git-common-dir"))
    assert Path(d["ledger"]) == common / "hex" / "review" / "ledger" / "k.json"
    (rec,) = ledger_findings(hex_run, repo).values()
    assert rec["status"] == "open" and rec["first_round"] == [1, 1] and rec["last_round"] == [1, 1]
    assert rec["summary"] == summary
    assert not (repo.path / "hex").exists() and status(repo) == ""


def test_ledger_key_default_branch_slash_encoding_and_detached(hex_run, repo, tmp_path):
    repo.git("checkout", "-q", "-b", "feat/x")
    code, d = rv(hex_run, repo, "add", "--call", 1, "--round", 1, "--findings", write_findings(tmp_path, [fnd("a")]))
    assert code == 0 and Path(d["ledger"]).as_posix().endswith("/ledger/feat%2Fx.json")
    repo.git("checkout", "-q", "--detach")
    code, d = rv(hex_run, repo, "add", "--call", 1, "--round", 1, "--findings", write_findings(tmp_path, [fnd("a")]))
    assert code == 1 and d["ok"] is False
    for bad in ("a\nb", "k" * 101, "../x", "a/../b", ""):
        code, d = rv(hex_run, repo, "ledger", "--ledger", bad)
        assert code == 1 and d["ok"] is False, bad


def test_ledger_persistent_when_it_surfaces_again(hex_run, repo, tmp_path):
    f = fnd("a")
    assert add(hex_run, repo, tmp_path, [f])[1]["added"]
    code, d = add(hex_run, repo, tmp_path, [f], rnd=2)
    (fp,) = d["persistent"]
    assert d["added"] == [] and fp in d["merged"]
    rec = ledger_findings(hex_run, repo)[fp]
    assert rec["status"] == "open" and rec["persistent"] is True and rec["last_round"] == [1, 2]
    assert rec["first_round"] == [1, 1]


def test_ledger_same_round_repeat_is_not_persistent(hex_run, repo, tmp_path):
    f = fnd("a")
    add(hex_run, repo, tmp_path, [f])
    code, d = add(hex_run, repo, tmp_path, [f])
    assert d["persistent"] == [] and len(d["merged"]) == 1 and d["added"] == []


def test_ledger_silence_at_round_two_means_fixed(hex_run, repo, tmp_path):
    a, b = fnd("a"), fnd("b", line=50)
    add(hex_run, repo, tmp_path, [a, b])
    add(hex_run, repo, tmp_path, [b], rnd=2)
    code, d = verdict(hex_run, repo, rnd=2)
    (fixed,) = d["fixed"]
    recs = ledger_findings(hex_run, repo)
    assert recs[fixed]["status"] == "fixed" and recs[fixed]["anchor"] == "a" and recs[fixed]["last_round"] == [1, 2]
    assert [r["status"] for r in recs.values() if r["anchor"] == "b"] == ["open"]


def test_ledger_silence_leaves_other_calls_and_round_one_alone(hex_run, repo, tmp_path):
    add(hex_run, repo, tmp_path, [fnd("a")], call=1, rnd=1)
    add(hex_run, repo, tmp_path, [fnd("z", line=70)], call=2, rnd=1)
    code, d = add(hex_run, repo, tmp_path, [], call=2, rnd=1, name="e.json")
    assert verdict(hex_run, repo, call=2, rnd=1)[1]["fixed"] == []
    add(hex_run, repo, tmp_path, [], call=2, rnd=2, name="e2.json")
    verdict(hex_run, repo, call=2, rnd=2)
    recs = ledger_findings(hex_run, repo)
    assert {r["anchor"]: r["status"] for r in recs.values()} == {"a": "open", "z": "fixed"}


def test_ledger_oscillating_when_a_fixed_fingerprint_returns(hex_run, repo, tmp_path):
    f = fnd("a")
    add(hex_run, repo, tmp_path, [f])
    add(hex_run, repo, tmp_path, [], rnd=2, name="e.json")
    verdict(hex_run, repo, rnd=2)
    code, d = add(hex_run, repo, tmp_path, [f], rnd=3)
    (fp,) = d["oscillating"]
    rec = ledger_findings(hex_run, repo)[fp]
    assert rec["status"] == "oscillating" and rec["reopened"] == 1 and rec["last_round"] == [1, 3]


def test_ledger_deferred_stays_deferred_when_seen_again(hex_run, repo, tmp_path):
    f = fnd("a")
    (fp,) = add(hex_run, repo, tmp_path, [f])[1]["added"]
    code, d = rv(hex_run, repo, "ledger", "--ledger", "k", "--defer", fp)
    assert code == 0 and d["command"] == "review ledger"
    code, d = add(hex_run, repo, tmp_path, [f], rnd=2)
    assert d["persistent"] == [] and d["oscillating"] == []
    assert ledger_findings(hex_run, repo)[fp]["status"] == "deferred"
    add(hex_run, repo, tmp_path, [], rnd=3, name="e.json")
    verdict(hex_run, repo, rnd=3)
    assert ledger_findings(hex_run, repo)[fp]["status"] == "deferred"  # silence never fixes a deferral


def test_ledger_call_and_round_cap(hex_run, repo, tmp_path):
    for call, rnd in ((4, 1), (1, 4), (0, 1), (1, 0)):
        code, d = add(hex_run, repo, tmp_path, [fnd("a")], call=call, rnd=rnd)
        assert code == 1 and d["ok"] is False
        assert d["error"] == "call %d round %d is over the cap" % (call, rnd)
        assert d["fix"] == "stop and escalate the outstanding findings to the user"
    assert add(hex_run, repo, tmp_path, [fnd("a")], call=3, rnd=3)[0] == 0
    code, out, _ = raw(hex_run, repo, "add", "--ledger", "k", "--call", 1, "--round", 4, "--findings",
                       write_findings(tmp_path, []))
    assert out.splitlines()[0] == "Error: call 1 round 4 is over the cap"


def test_ledger_records_round_range_for_add_with_base_and_head(hex_run, repo, tmp_path):
    base, head = feature(repo, {"x.txt": "0\n"}, {"x.txt": "0\n1\n2\n"})
    add(hex_run, repo, tmp_path, [fnd("a")], extra=("--base", base, "--head", head))
    _, d = rv(hex_run, repo, "ledger", "--ledger", "k")
    assert d["rounds"] == [{"call": 1, "round": 1, "base_sha": base, "head_sha": head, "lines": 2}]


def test_gate_findings_never_drop_and_stay_floored(hex_run, repo, tmp_path):
    g = fnd("dep", **{"class": "dependency", "source": "gate", "severity": "warn", "summary": "loosened"})
    s = fnd("sec", **{"class": "secret", "source": "gate", "severity": "block", "summary": "a secret"})
    code, d = add(hex_run, repo, tmp_path, [g, s])
    gfp, sfp = sorted(d["added"], key=lambda x: ledger_findings(hex_run, repo)[x]["class"])
    code, d = rv(hex_run, repo, "ledger", "--ledger", "k", "--drop", gfp)
    assert code == 1 and d["ok"] is False and gfp in d["error"]
    assert ledger_findings(hex_run, repo)[gfp]["status"] == "open"
    rv(hex_run, repo, "ledger", "--ledger", "k", "--grade", gfp + "=suggest", "--grade", sfp + "=high")
    recs = ledger_findings(hex_run, repo)
    assert recs[gfp]["severity"] == "warn" and recs[sfp]["severity"] == "block"
    rv(hex_run, repo, "ledger", "--ledger", "k", "--grade", gfp + "=high")
    assert ledger_findings(hex_run, repo)[gfp]["severity"] == "high"
    # an ungraded gate finding is lifted to its entry severity
    code, d = add(hex_run, repo, tmp_path, [fnd("t", **{"class": "test", "source": "gate", "severity": None})],
                  key="k2")
    assert list(ledger_findings(hex_run, repo, "k2").values())[0]["severity"] == "warn"


def test_ledger_grade_defer_drop_and_unknown_fingerprint(hex_run, repo, tmp_path):
    fa, fb = add(hex_run, repo, tmp_path, [fnd("a"), fnd("b", line=40)])[1]["added"]
    code, d = rv(hex_run, repo, "ledger", "--ledger", "k", "--grade", fa + "=high", "--drop", fb)
    assert code == 0
    recs = ledger_findings(hex_run, repo)
    assert recs[fa]["severity"] == "high" and recs[fb]["status"] == "dropped"
    # a re-add of a graded finding does not overwrite the hex seat's grade
    add(hex_run, repo, tmp_path, [fnd("a", severity="suggest")], rnd=2, name="r2.json")
    assert ledger_findings(hex_run, repo)[fa]["severity"] == "high"
    code, d = rv(hex_run, repo, "ledger", "--ledger", "k", "--defer", "0123456789abcdef")
    assert code == 1 and "0123456789abcdef" in d["error"]
    code, d = rv(hex_run, repo, "ledger", "--ledger", "k", "--grade", fa + "=bogus")
    assert code == 1
    assert ledger_findings(hex_run, repo)[fa]["severity"] == "high"  # a refused call changed nothing


def test_ledger_reset_removes_the_file(hex_run, repo, tmp_path):
    d = add(hex_run, repo, tmp_path, [fnd("a")])[1]
    assert Path(d["ledger"]).exists()
    code, d2 = rv(hex_run, repo, "ledger", "--ledger", "k", "--reset")
    assert code == 0 and not Path(d["ledger"]).exists()
    assert rv(hex_run, repo, "ledger", "--ledger", "k")[1]["findings"] == []


def test_corrupt_ledger_is_refused_not_overwritten(hex_run, repo, tmp_path):
    d = add(hex_run, repo, tmp_path, [fnd("a")])[1]
    Path(d["ledger"]).write_text("{oops", encoding="utf-8")
    code, d2 = add(hex_run, repo, tmp_path, [fnd("b")])
    assert code == 1 and d2["ok"] is False and Path(d["ledger"]).read_text() == "{oops"


# --- verdict -----------------------------------------------------------------------

def seed(hex_run, repo, tmp_path, findings, **kw):
    add(hex_run, repo, tmp_path, findings, **kw)


def verdict(hex_run, repo, *args, key="k", call=1, rnd=1):
    return rv(hex_run, repo, "verdict", "--ledger", key, "--call", call, "--round", rnd, *args)


def test_verdict_block_requests_changes(hex_run, repo, tmp_path):
    seed(hex_run, repo, tmp_path, [fnd("a", severity="block"), fnd("b", severity="warn", line=50)])
    code, d = verdict(hex_run, repo)
    assert code == 0 and d["verdict"] == "Request Changes" and d["command"] == "review verdict"
    assert d["counts"]["block"] == 1 and d["counts"]["warn"] == 1 and d["reasons"]


def test_verdict_high_warn_and_ungraded_need_work_ungraded_counted_at_warn(hex_run, repo, tmp_path):
    for sev in ("high", "warn"):
        seed(hex_run, repo, tmp_path, [fnd("a", severity=sev)], key="k" + sev)
        assert verdict(hex_run, repo, key="k" + sev)[1]["verdict"] == "Needs Work"
    seed(hex_run, repo, tmp_path, [fnd("a", severity=None)], key="kung")
    code, d = verdict(hex_run, repo, key="kung")
    assert d["verdict"] == "Needs Work" and d["counts"]["ungraded"] == 1 and d["counts"]["warn"] == 0
    assert any("ungraded" in r for r in d["reasons"])


def test_verdict_approve_and_what_never_gates(hex_run, repo, tmp_path):
    code, d = verdict(hex_run, repo, key="empty")
    assert d["verdict"] == "Approve" and d["counts"]["block"] == 0
    seed(hex_run, repo, tmp_path, [fnd("s", severity="suggest"), fnd("n", severity="block", actionable=False, line=60)])
    code, d = verdict(hex_run, repo)
    assert d["verdict"] == "Approve" and d["counts"]["suggest"] == 1


def test_verdict_deferred_and_dropped_never_gate(hex_run, repo, tmp_path):
    fa, fb = add(hex_run, repo, tmp_path, [fnd("a", severity="block"), fnd("b", severity="high", line=40)])[1]["added"]
    rv(hex_run, repo, "ledger", "--ledger", "k", "--defer", fa, "--drop", fb)
    code, d = verdict(hex_run, repo)
    assert d["verdict"] == "Approve" and d["counts"]["deferred"] == 1 and d["counts"]["dropped"] == 1


def test_verdict_fixed_findings_and_other_calls_do_not_gate(hex_run, repo, tmp_path):
    seed(hex_run, repo, tmp_path, [fnd("a", severity="block")], call=1)
    seed(hex_run, repo, tmp_path, [fnd("b", severity="warn", line=40)], call=2)
    assert verdict(hex_run, repo, call=1)[1]["verdict"] == "Request Changes"
    assert verdict(hex_run, repo, call=2)[1]["verdict"] == "Needs Work"
    seed(hex_run, repo, tmp_path, [], call=1, rnd=2, name="e.json")  # silence fixes call 1's finding at verdict
    assert verdict(hex_run, repo, call=1, rnd=2)[1]["verdict"] == "Approve"


def test_verdict_oscillating_gates_and_is_counted(hex_run, repo, tmp_path):
    f = fnd("a", severity="warn")
    seed(hex_run, repo, tmp_path, [f])
    seed(hex_run, repo, tmp_path, [], rnd=2, name="e.json")
    verdict(hex_run, repo, rnd=2)
    seed(hex_run, repo, tmp_path, [f], rnd=3)
    code, d = verdict(hex_run, repo, rnd=3)
    assert d["verdict"] == "Needs Work" and d["counts"]["oscillating"] == 1
    assert any(line.startswith("Oscillating: ") and "src/a.py:10" in line for line in d["report"])


@pytest.mark.parametrize("args", [["--gate", "red"], ["--convergence", "unconverged"], ["--sources-completed", "0"]])
def test_verdict_never_approves_on_red_unconverged_or_no_sources(hex_run, repo, args):
    code, d = verdict(hex_run, repo, *args, key="clean")
    assert d["verdict"] == "Needs Work" and d["reasons"]


def test_verdict_block_beats_red_gate_and_green_gate_still_obeys_findings(hex_run, repo, tmp_path):
    seed(hex_run, repo, tmp_path, [fnd("a", severity="block")])
    assert verdict(hex_run, repo, "--gate", "red")[1]["verdict"] == "Request Changes"
    assert verdict(hex_run, repo, "--gate", "green")[1]["verdict"] == "Request Changes"
    assert verdict(hex_run, repo, "--gate", "none", "--convergence", "converged")[1]["verdict"] == "Request Changes"


def test_verdict_counts_by_source_and_adversary_finder_lines(hex_run, repo, tmp_path):
    seed(hex_run, repo, tmp_path, [fnd("a", source="finder"), fnd("b", source="adversary", line=40)])
    code, d = verdict(hex_run, repo, "--adversary", "codex=ran", "--adversary", 'gem=skipped:no "key"\x07',
                      "--finder", "fin=skipped:quota")
    assert d["counts"]["by_source"] == {"finder": 1, "adversary": 1}
    assert d["adversary"] == {"configured": 2, "ran": 1, "skipped": [{"name": "gem", "reason": 'no "key"\x07'}]}
    assert d["finder"]["configured"] == 1 and d["finder"]["ran"] == 0
    report = d["report"]
    assert report[0].startswith("Verdict: Needs Work (")
    assert report[1] == "Findings: block 0 · high 0 · warn 2 · suggest 0 · ungraded 0 · deferred 0"
    assert report[2] == "Gate: none · Convergence: none · Sources completed: 1"
    assert report[3] == 'Finder: fin skipped: "quota"'
    assert report[4] == "Adversary: 1 of 2 ran; gem skipped: \"no 'key'\""
    assert verdict(hex_run, repo, key="clean")[1]["finder"] is None
    assert verdict(hex_run, repo, key="clean")[1]["report"][3] == "Finder: none"


def test_verdict_severity_tags_only_at_high_tiers(hex_run, repo, tmp_path):
    seed(hex_run, repo, tmp_path, [fnd("a", severity="warn", summary="hello", source="seat:docs")])
    for tier, tagged in (("low", False), ("medium", False), ("high", True), ("xhigh", True), ("max", True)):
        code, d = verdict(hex_run, repo, "--tier", tier)
        line = [x for x in d["report"] if x.startswith("- ")][0]
        assert line == ('- [warn] src/a.py:10 — "hello" (seat:docs)' if tagged else '- src/a.py:10 — "hello" (seat:docs)')
    code, d = verdict(hex_run, repo)
    assert [x for x in d["report"] if x.startswith("- ")][0].startswith('- src/a.py')


def test_report_lines_bound_untrusted_text(hex_run, repo, tmp_path):
    nasty = 'p"q\x07' + "x" * 297
    seed(hex_run, repo, tmp_path, [fnd("a", severity="warn", summary=nasty)])
    code, d = verdict(hex_run, repo, "--tier", "high")
    (line,) = [x for x in d["report"] if x.startswith("- ")]
    m = re.fullmatch(r'- \[warn\] src/a\.py:10 — "(.*)" \(finder\)', line)
    assert m
    inner = m.group(1)
    assert inner == "p'q" + "x" * 117 + "…" and len(inner) == 121
    assert '"' not in inner and not re.search(r"[\x00-\x1f\x7f]", line)
    code, out, _ = raw(hex_run, repo, "verdict", "--ledger", "k", "--call", 1, "--round", 1, "--tier", "high")
    assert out.splitlines() == d["report"]
    # the ledger keeps what was given
    assert list(ledger_findings(hex_run, repo).values())[0]["summary"] == nasty


def test_report_paths_are_never_cut_and_findings_sort_by_severity(hex_run, repo, tmp_path):
    long_path = "src/" + "d" * 150 + "/f.py"
    seed(hex_run, repo, tmp_path, [fnd("a", severity="suggest", line=1), fnd("b", severity="block", file=long_path),
                                   fnd("c", severity="high", line=30)])
    code, d = verdict(hex_run, repo, "--tier", "max")
    lines = [x for x in d["report"] if x.startswith("- ")]
    assert [x.split("]")[0] for x in lines] == ["- [block", "- [high", "- [suggest"]
    assert (long_path + ":10") in lines[0]


# --- cli ---------------------------------------------------------------------------

def test_every_verb_prints_exactly_one_json_object(hex_run, repo, tmp_path):
    base, head = feature(repo, {"seed.txt": "s\n"}, {"seed.txt": "s2\n"})
    f = write_findings(tmp_path, [fnd("a")])
    calls = [("anchor", []), ("partition", ["--base", base, "--head", head, "--seat", "x"]),
             ("gates", ["--base", base, "--head", head]), ("dedup", ["--findings", f]),
             ("add", ["--ledger", "k", "--call", 1, "--round", 1, "--findings", f]),
             ("ledger", ["--ledger", "k"]), ("verdict", ["--ledger", "k", "--call", 1, "--round", 1])]
    for verb, args in calls:
        code, d = rv(hex_run, repo, verb, *args)
        assert d["ok"] is True and d["command"] == "review " + verb, verb
    code, d = rv(hex_run, repo, "anchor", "--base=-nope")
    assert d["ok"] is False and d["command"] == "review anchor"


def test_usage_errors_exit_two(hex_run, repo):
    assert raw(hex_run, repo, "anchor", "--head", "main", "--worktree")[0] == 2
    assert raw(hex_run, repo, "partition")[0] == 2
    assert raw(hex_run, repo, "verdict", "--ledger", "k", "--call", 1, "--round", 1, "--tier", "huge")[0] == 2
    assert raw(hex_run, repo, "verdict", "--ledger", "k", "--call", 1, "--round", 1, "--adversary", "bad")[0] == 2
    assert raw(hex_run, repo, "bogus")[0] == 2


def test_nothing_is_written_into_the_work_tree_or_skill_dir(hex_run, repo, tmp_path):
    base, head = feature(repo, {"seed.txt": "s\n"}, {"seed.txt": "s2\n", "CLAUDE.md": "x\n"})
    f = write_findings(tmp_path, [fnd("a")])
    rv(hex_run, repo, "anchor")
    rv(hex_run, repo, "partition", "--base", base, "--head", head, "--seat", "x=*.md")
    rv(hex_run, repo, "gates", "--base", base, "--head", head)
    rv(hex_run, repo, "add", "--ledger", "k", "--call", 1, "--round", 1, "--findings", f)
    rv(hex_run, repo, "verdict", "--ledger", "k", "--call", 1, "--round", 1)
    assert status(repo) == ""
    assert sorted(p.name for p in repo.path.iterdir()) == [".git", "CLAUDE.md", "README.md", "seed.txt"]


# --- review round 2 fixes --------------------------------------------------------------

TOKEN = "ghp_" + ("Zq8Lw3Rt6Yp1Vn5Kd2HsMb4Nc7Xe9Fa0Gj1TuVw")[:36]


def test_gate_evidence_redacts_before_the_200_character_cut(hex_run, repo):
    pad = "p" * 190
    base, head = secret_repo(repo, "def load():\n    pass\n# %s %s\n" % (pad, AWS_KEY))
    code, d = gates(hex_run, repo, base, head)
    (f,) = d["findings"]
    assert AWS_KEY[4:9] not in json.dumps(d) and "AKIA…" in f["evidence"]


def test_gate_dependency_anchor_and_summary_are_redacted(hex_run, repo):
    base, head = feature(repo, {"requirements.txt": "pkg==1.0\n"},
                         {"requirements.txt": "pkg @ git+https://%s@host.example/r.git\n" % TOKEN})
    code, d = gates(hex_run, repo, base, head)
    assert sorted(f["gate"] for f in d["findings"]) == ["dependency-loosened", "secret"]
    on_disk = (run_dir(repo, base, head) / "gates.json").read_text()
    for blob in (json.dumps(d), on_disk, raw(hex_run, repo, "gates", "--base", base, "--head", head)[1]):
        assert TOKEN[4:14] not in blob


def test_seat_text_is_redacted_at_ingest_in_add_dedup_and_every_render(hex_run, repo, tmp_path):
    f = fnd("tok = '%s'" % AWS_KEY, summary="leaks %s" % TOKEN, remediation="rotate %s" % AWS_KEY,
            evidence="seen %s" % TOKEN)
    code, d = dedup(hex_run, repo, tmp_path, [f])
    assert TOKEN[4:14] not in json.dumps(d) and AWS_KEY[4:9] not in json.dumps(d)
    add(hex_run, repo, tmp_path, [f])
    blobs = [json.dumps(rv(hex_run, repo, "ledger", "--ledger", "k")[1]), json.dumps(verdict(hex_run, repo)[1]),
             raw(hex_run, repo, "ledger", "--ledger", "k")[1],
             raw(hex_run, repo, "verdict", "--ledger", "k", "--call", 1, "--round", 1)[1],
             Path(rv(hex_run, repo, "ledger", "--ledger", "k")[1]["ledger"]).read_text()]
    for blob in blobs:
        assert TOKEN[4:14] not in blob and AWS_KEY[4:9] not in blob


def test_worktree_reads_only_tracked_or_diff_files(hex_run, repo, tmp_path):
    repo.commit({".gitignore": "hidden.txt\n", "tracked.txt": "t1\nt2\n"}, "add")
    base = repo.sha()
    repo.write("hidden.txt", "h1\nhidden-secret-line\n")
    repo.write("fresh.txt", "f1\nfresh-line\n")
    findings = [fnd("", file="hidden.txt", line=2, summary="h"), fnd("", file=".git/config", line=1, summary="g"),
                fnd("", file="tracked.txt", line=2, summary="t"), fnd("", file="fresh.txt", line=2, summary="f")]
    for f in findings:
        f.pop("anchor")
    code, d = add(hex_run, repo, tmp_path, findings, extra=("--worktree", "--base", base))
    got = {r["file"]: r["anchor"] for r in ledger_findings(hex_run, repo).values()}
    assert got == {"hidden.txt": "", ".git/config": "", "tracked.txt": "t2", "fresh.txt": "fresh-line"}
    code, d = dedup(hex_run, repo, tmp_path, findings[:2])
    assert [f["anchor"] for f in d["findings"]] == ["", ""]


def test_worktree_diff_includes_untracked_not_ignored_files(hex_run, repo):
    base = repo.commit({".gitignore": "ign.txt\n", "a.txt": "a\n"}, "base")
    repo.write("new.txt", "n1\nn2\nk = '%s'\n" % AWS_KEY)
    repo.write("ign.txt", "i\n")
    index = (Path(repo.git("rev-parse", "--absolute-git-dir")) / "index").read_bytes()
    before = status(repo)
    code, d = rv(hex_run, repo, "anchor", "--worktree", "--base", base)
    assert (d["files"], d["insertions"]) == (1, 3) and d["paths"] == ["new.txt"]
    code, p = rv(hex_run, repo, "partition", "--base", base, "--worktree")
    assert Path(p["full"]["files"]).read_text() == "new.txt\n" and "+n2" in Path(p["full"]["diff"]).read_text()
    code, g = rv(hex_run, repo, "gates", "--base", base, "--worktree")
    assert code == 1 and [f["gate"] for f in g["findings"]] == ["secret"] and g["findings"][0]["file"] == "new.txt"
    assert status(repo) == before
    assert (Path(repo.git("rev-parse", "--absolute-git-dir")) / "index").read_bytes() == index


def test_partition_keeps_gates_json_and_gates_keeps_partition_output(hex_run, repo, parted):
    base, head = parted
    code, g = rv(hex_run, repo, "gates", "--base", base, "--head", head)
    gj = Path(g["run_dir"]) / "gates.json"
    before = gj.read_text()
    code, p = rv(hex_run, repo, "partition", "--base", base, "--head", head, "--seat", "x")
    assert p["run_dir"] == g["run_dir"] and gj.read_text() == before
    code, g2 = rv(hex_run, repo, "gates", "--base", base, "--head", head)
    assert (Path(p["full"]["diff"])).is_file() and (Path(p["run_dir"]) / "x" / "files.txt").is_file()
    assert sorted(x.name for x in Path(p["run_dir"]).parent.iterdir()) == [Path(p["run_dir"]).name]
    code, p = rv(hex_run, repo, "partition", "--base", base, "--head", head)
    assert not (Path(p["run_dir"]) / "x").exists() and gj.is_file()  # replaced whole, gates.json carried over


def test_worktree_run_dirs_differ_per_work_tree(hex_run, repo, tmp_path):
    base = repo.sha()
    wt = tmp_path / "wt"
    repo.git("worktree", "add", "-q", "--detach", str(wt), base)
    wt.joinpath("n.txt").write_text("1\n")
    repo.write("m.txt", "2\n")
    _, a, _, _ = hex_run("--root", repo.path, "review", "partition", "--base", base, "--worktree", "--json",
                         cwd=repo.path)
    _, b, _, _ = hex_run("--root", wt, "review", "partition", "--base", base, "--worktree", "--json", cwd=wt)
    assert a["run_dir"] != b["run_dir"]
    assert Path(a["full"]["files"]).read_text() == "m.txt\n" and Path(b["full"]["files"]).read_text() == "n.txt\n"


@pytest.mark.skipif(os.name == "nt", reason="Windows file names cannot hold the characters under test")
def test_odd_paths_are_replaced_in_files_txt_text_output_and_paths(hex_run, repo):
    names = ['a"b.txt', "a\\b.txt", "a\nb.txt", "a\x07b.txt", "ok.txt"]
    base = repo.sha()
    repo.git("checkout", "-q", "-b", "feature")
    make(repo, {n: "x\n" for n in names})
    code, d = rv(hex_run, repo, "anchor")
    assert d["paths"] == ["a?b.txt", "ok.txt"]
    code, p = rv(hex_run, repo, "partition", "--base", base, "--seat", "s=ok.*")
    assert Path(p["full"]["files"]).read_text() == "a?b.txt\nok.txt\n"
    assert p["unassigned"] == ["a?b.txt"]
    code, out, err = raw(hex_run, repo, "partition", "--base", base, "--seat", "s=ok.*")
    assert code == 0 and "unassigned: a?b.txt" in out
    code, d = rv(hex_run, repo, "gates", "--base", base)
    assert code == 0 and all("\n" not in f["file"] for f in d["findings"])


def test_non_utf8_path_and_surrogate_findings_never_crash_text_output(hex_run, repo, tmp_path):
    base = repo.sha()
    repo.git("checkout", "-q", "-b", "feature")
    # A Windows file name is UTF-16 and cannot hold the byte 0xff.
    make(repo, {"ok.txt" if os.name == "nt" else os.fsdecode(b"bad\xff.txt"): "x\n"})
    code, out, err = raw(hex_run, repo, "partition", "--base", base)
    assert code == 0 and "Traceback" not in err
    f = write_findings(tmp_path, [fnd("a", file="a\ud800.py")])
    code, out, err = raw(hex_run, repo, "dedup", "--findings", f)
    assert code == 0 and "Traceback" not in err and "1 rejected" in out
    f = write_findings(tmp_path, [fnd("a", summary="sum\ud800mary")], "s.json")
    code, out, err = raw(hex_run, repo, "dedup", "--findings", f)
    assert code == 0 and "Traceback" not in err


def test_add_never_closes_a_round_and_verdict_does_idempotently(hex_run, repo, tmp_path):
    a, b = fnd("a"), fnd("b", line=50)
    add(hex_run, repo, tmp_path, [a, b])
    code, d = add(hex_run, repo, tmp_path, [b], rnd=2)
    assert "fixed" not in d and {r["status"] for r in ledger_findings(hex_run, repo).values()} == {"open"}
    code, d = verdict(hex_run, repo, rnd=2)
    assert len(d["fixed"]) == 1 and d["verdict"] == "Needs Work"
    snap = Path(rv(hex_run, repo, "ledger", "--ledger", "k")[1]["ledger"]).read_text()
    code, d2 = verdict(hex_run, repo, rnd=2)
    assert d2["fixed"] == [] and d2["verdict"] == "Needs Work"
    assert Path(rv(hex_run, repo, "ledger", "--ledger", "k")[1]["ledger"]).read_text() == snap
    assert {r["anchor"]: r["status"] for r in ledger_findings(hex_run, repo).values()} == {"a": "fixed", "b": "open"}


def test_verdict_round_one_closes_nothing(hex_run, repo, tmp_path):
    add(hex_run, repo, tmp_path, [fnd("a")])
    assert verdict(hex_run, repo, rnd=1)[1]["fixed"] == []
    assert [r["status"] for r in ledger_findings(hex_run, repo).values()] == ["open"]


def test_gate_finding_is_fixed_only_by_a_gate_batch_that_omits_it(hex_run, repo, tmp_path):
    g = fnd("dep", **{"class": "dependency", "source": "gate", "severity": "warn", "summary": "loosened"})
    s = fnd("s")
    add(hex_run, repo, tmp_path, [g, s])
    add(hex_run, repo, tmp_path, [], rnd=2, name="e.json")  # no gate batch recorded
    verdict(hex_run, repo, rnd=2)
    st = {r["anchor"]: r["status"] for r in ledger_findings(hex_run, repo).values()}
    assert st == {"dep": "open", "s": "fixed"}
    add(hex_run, repo, tmp_path, {"ok": True, "findings": []}, rnd=2, name="g.json")  # gates.json object, empty
    code, d = verdict(hex_run, repo, rnd=2)
    assert len(d["fixed"]) == 1
    assert {r["anchor"]: r["status"] for r in ledger_findings(hex_run, repo).values()} == {"dep": "fixed",
                                                                                            "s": "fixed"}


def test_gate_finding_reported_again_stays_open_after_a_gate_batch(hex_run, repo, tmp_path):
    g = fnd("dep", **{"class": "dependency", "source": "gate", "severity": "warn", "summary": "loosened"})
    add(hex_run, repo, tmp_path, [g])
    add(hex_run, repo, tmp_path, {"findings": [g]}, rnd=2, name="g.json")
    assert verdict(hex_run, repo, rnd=2)[1]["fixed"] == []
    assert [r["status"] for r in ledger_findings(hex_run, repo).values()] == ["open"]


def test_gate_finding_is_always_actionable_and_actionable_updates_on_merge(hex_run, repo, tmp_path):
    g = fnd("dep", **{"class": "dependency", "source": "gate", "severity": "warn", "summary": "l", "actionable": False})
    add(hex_run, repo, tmp_path, [g, fnd("n", line=40)])
    recs = {r["anchor"]: r for r in ledger_findings(hex_run, repo).values()}
    assert recs["dep"]["actionable"] is True and recs["n"]["actionable"] is True
    add(hex_run, repo, tmp_path, [dict(g, actionable=False), fnd("n", line=40, actionable=False)], rnd=2,
        name="r2.json")
    recs = {r["anchor"]: r for r in ledger_findings(hex_run, repo).values()}
    assert recs["dep"]["actionable"] is True and recs["n"]["actionable"] is False
    add(hex_run, repo, tmp_path, [fnd("n", line=40)], rnd=3, name="r3.json")
    assert {r["anchor"]: r for r in ledger_findings(hex_run, repo).values()}["n"]["actionable"] is True


def test_empty_anchor_fingerprint_includes_the_summary_and_line_zero_never_merges_by_proximity(hex_run, repo,
                                                                                               tmp_path):
    a = fnd("", line=0, summary="first problem", symbol="f")
    b = fnd("", line=0, summary="second problem", symbol="f")
    for f in (a, b):
        f.pop("anchor")
    code, d = dedup(hex_run, repo, tmp_path, [a, b])
    assert len(d["findings"]) == 2 and d["findings"][0]["fingerprint"] != d["findings"][1]["fingerprint"]
    code, d = dedup(hex_run, repo, tmp_path, [a, dict(a, summary="  FIRST   problem ")])
    assert len(d["findings"]) == 1
    code, d = dedup(hex_run, repo, tmp_path, [fnd("x", line=0, symbol="f"), fnd("y", line=2, symbol="f")])
    assert len(d["findings"]) == 2


def test_dedup_proximity_compares_to_the_groups_first_line(hex_run, repo, tmp_path):
    fs = [fnd("a", line=10, symbol="f"), fnd("b", line=13, symbol="f"), fnd("c", line=16, symbol="f")]
    code, d = dedup(hex_run, repo, tmp_path, fs)
    assert [f["line"] for f in d["findings"]] == [10, 16] and d["merged"] == 1


def test_add_accepts_the_gates_json_object(hex_run, repo, tmp_path):
    base, head = secret_repo(repo, "def load():\n    key = '%s'\n" % AWS_KEY)
    code, g = gates(hex_run, repo, base, head)
    gj = Path(g["run_dir"]) / "gates.json"
    code, d = rv(hex_run, repo, "add", "--ledger", "k", "--call", 1, "--round", 1, "--findings", str(gj))
    assert code == 0 and len(d["added"]) == 1 and d["rejected"] == []
    bad = tmp_path / "b.json"
    bad.write_text('{"findings": "x"}')
    assert rv(hex_run, repo, "add", "--ledger", "k", "--call", 1, "--round", 1, "--findings", str(bad))[0] == 1


def test_default_ledger_key_works_for_any_valid_branch_name(hex_run, repo, tmp_path):
    repo.git("checkout", "-q", "-b", "fix/x+y#1")
    code, d = rv(hex_run, repo, "add", "--call", 1, "--round", 1, "--findings", write_findings(tmp_path, [fnd("a")]))
    assert code == 0 and Path(d["ledger"]).name == "fix%2Fx%2By%231.json" and Path(d["ledger"]).is_file()
    assert len(rv(hex_run, repo, "ledger")[1]["findings"]) == 1
    add(hex_run, repo, tmp_path, [fnd("b")], key="a/b")
    add(hex_run, repo, tmp_path, [fnd("c")], key="a%2Fb")
    assert [f["anchor"] for f in rv(hex_run, repo, "ledger", "--ledger", "a/b")[1]["findings"]] == ["b"]
    assert [f["anchor"] for f in rv(hex_run, repo, "ledger", "--ledger", "a%2Fb")[1]["findings"]] == ["c"]
    assert add(hex_run, repo, tmp_path, [fnd("d")], key="w x;y")[0] == 0


def test_verdict_accepts_skill_names_with_colons_and_lists_skipped_by_flag(hex_run, repo):
    code, d = verdict(hex_run, repo, "--adversary", "codex:adversarial-review=ran", "--adversary",
                      "my:skill=skipped:no=key: here", "--adversary", "skipped-helper=ran", "--finder",
                      "a:b=skipped:why", key="clean")
    assert code == 0 and d["adversary"] == {"configured": 3, "ran": 2,
                                           "skipped": [{"name": "my:skill", "reason": "no=key: here"}]}
    assert d["report"][4] == "Adversary: 2 of 3 ran; my:skill skipped: \"no=key: here\""
    assert d["report"][3] == 'Finder: a:b skipped: "why"'
    assert "skipped-helper" not in d["report"][4].split(";", 1)[1]


def test_partition_double_star_in_the_middle_matches_zero_directories(hex_run, repo):
    base, head = feature(repo, {"seed.txt": "s\n"}, {"src/x.py": "1\n", "src/a/x.py": "2\n", "a/b/c.py": "3\n",
                                                     "src/y.py": "4\n"})
    code, d = rv(hex_run, repo, "partition", "--base", base, "--head", head, "--seat", "s=src/**/x.py",
                 "--seat", "t=a/**/b/**/c.py")
    assert Path(d["seats"][0]["files"]).read_text() == "src/a/x.py\nsrc/x.py\n"
    assert Path(d["seats"][1]["files"]).read_text() == "a/b/c.py\n"


def test_anchor_lists_changed_paths_sorted(hex_run, repo, chain):
    code, d = rv(hex_run, repo, "anchor")
    assert d["paths"] == ["a.txt", "b.txt"]
    code, d = rv(hex_run, repo, "anchor", "--head", chain["m0"])
    assert d["paths"] == []


# --- gates racing partition: both writes are per-file atomic inside a directory that is never replaced ----------

class Tracer:
    """Counts the file-system steps of a verb and runs `inner` just before step `at`, deterministically."""
    STEPS = [(os, "rename"), (os, "replace"), (os, "makedirs"), (os, "mkdir"), (os, "remove"), (os, "unlink"),
             (shutil, "rmtree"), (shutil, "copy2")]

    def __init__(self, monkeypatch):
        self.armed, self.n, self.at, self.inner, self.fired = False, 0, None, None, False
        for mod, name in self.STEPS:
            def wrap(*a, _real=getattr(mod, name), **k):
                if self.armed:
                    i, self.n = self.n, self.n + 1
                    if i == self.at:
                        self.armed, self.fired = False, True
                        try:
                            self.inner()
                        finally:
                            self.armed = True
                return _real(*a, **k)
            monkeypatch.setattr(mod, name, wrap)

    def run(self, outer, at=None, inner=None):
        self.n, self.at, self.inner, self.fired, self.armed = 0, at, inner, False, True
        try:
            return outer()
        finally:
            self.armed = False


def _ns(**kw):
    kw.setdefault("worktree", False)
    return argparse.Namespace(**kw)


def test_partition_removes_stale_run_files_but_keeps_gates_json_and_dotfiles(hex_run, repo, parted):
    base, head = parted
    code, g = rv(hex_run, repo, "gates", "--base", base, "--head", head)
    rd = Path(g["run_dir"])
    (rd / "stale.txt").write_text("x")
    (rd / "old-seat").mkdir()
    (rd / ".gates.json.tmp").write_text("in flight")
    rv(hex_run, repo, "partition", "--base", base, "--head", head, "--seat", "docs=docs/**")
    assert sorted(p.name for p in rd.iterdir()) == [".gates.json.tmp", "docs", "full", "gates.json"]


# --- untracked files in a --worktree range are capped and every skip is listed ---------------------------------


# --- verdict --plan: the plan State is written by code -----------------------------

PLAN_TEXT = """# Plan: x

## Status

- State:   {state}      <!-- c -->
- Tier:    high
- Next:    /hex-execute .agents/plans/x.md

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| P1 | C-001 | `a.py` | 1 | — | | {p1} |
| P2 | C-002 | `b.py` | 2 | P1 | | pending |

**Critical path:** P1 → P2
"""
PLAN_REL = ".agents/plans/x.md"


def with_plan(repo, state="executing", p1="merged", table=None):
    text = PLAN_TEXT.format(state=state, p1=p1)
    if table:
        text = text.replace("| Pipeline |", "| Pipeline | Repo |", 1)
    repo.commit({PLAN_REL: text}, "docs: plan")
    repo.git("switch", "-q", "-c", "feat")
    return repo.path / PLAN_REL


def plan_fields(p):
    out = {}
    for ln in p.read_text(encoding="utf-8").splitlines()[:12]:
        if ln.startswith("- ") and ":" in ln:
            k, _, v = ln[2:].partition(":")
            out[k] = v.split("<!--")[0].strip()
    return out


def pverdict(hex_run, repo, *args, **kw):
    return verdict(hex_run, repo, "--plan", PLAN_REL, *args, **kw)


def test_verdict_plan_approve_writes_done_next_none_and_reviewed(hex_run, repo, tmp_path):
    p = with_plan(repo)
    head = repo.sha()
    code, d = pverdict(hex_run, repo, "--gate", "green", "--convergence", "converged")
    assert code == 0 and d["verdict"] == "Approve"
    assert d["plan"]["from"] == "executing" and d["plan"]["to"] == "done"
    assert plan_fields(p) == {"State": "done", "Tier": "high", "Next": "none", "Reviewed": head}
    assert any(line.startswith("Plan: %s executing -> done" % PLAN_REL) for line in d["report"])
    assert repo.git("log", "--format=%s", "-1") == "docs: plan"


def test_verdict_plan_needs_work_writes_executing_and_next_and_reviewed_on_round_one(hex_run, repo, tmp_path):
    p = with_plan(repo, state="review")
    seed(hex_run, repo, tmp_path, [fnd("a", severity="warn")])
    code, d = pverdict(hex_run, repo)
    assert d["verdict"] == "Needs Work" and d["plan"]["to"] == "executing"
    f = plan_fields(p)
    assert f["State"] == "executing" and f["Next"] == "/hex-execute " + PLAN_REL and f["Reviewed"] == repo.sha()


def test_verdict_plan_a_fix_round_writes_state_too_and_reviewed_only_on_approve(hex_run, repo, tmp_path):
    p = with_plan(repo)
    seed(hex_run, repo, tmp_path, [fnd("a", severity="warn")])
    pverdict(hex_run, repo)  # round 1: Needs Work, plan back at executing
    assert plan_fields(p)["State"] == "executing"
    seed(hex_run, repo, tmp_path, [fnd("a", severity="warn")], rnd=2, name="r2.json")
    code, d = pverdict(hex_run, repo, rnd=2)  # round 2 still Needs Work: no Reviewed written by it
    assert d["verdict"] == "Needs Work" and d["plan"]["to"] == "executing"
    seed(hex_run, repo, tmp_path, [], rnd=3, name="r3.json")
    code, d = pverdict(hex_run, repo, "--gate", "green", "--convergence", "converged", rnd=3)
    assert d["verdict"] == "Approve" and d["plan"]["from"] == "executing" and d["plan"]["to"] == "done"
    f = plan_fields(p)
    assert f["State"] == "done" and f["Reviewed"] == repo.sha()


def test_verdict_plan_red_gate_and_unconverged_do_not_reach_done(hex_run, repo):
    p = with_plan(repo)
    assert pverdict(hex_run, repo, "--gate", "red")[1]["plan"]["to"] == "executing"
    assert plan_fields(p)["State"] == "executing"


def test_verdict_plan_federated_approve_is_landing_with_the_landing_next(hex_run, repo):
    p = with_plan(repo, table=True)
    code, d = pverdict(hex_run, repo)
    assert d["plan"]["to"] == "landing" and plan_fields(p)["Next"] == "/hex-execute " + PLAN_REL


def test_verdict_plan_a_stranded_set_keeps_review(hex_run, repo):
    p = with_plan(repo, p1="failed")
    code, d = pverdict(hex_run, repo)
    assert d["verdict"] == "Approve" and d["plan"]["to"] == "review" and "stranded" in d["plan"]["note"]
    assert plan_fields(p)["State"] == "review" and "P2" in d["plan"]["note"]


@pytest.mark.parametrize("st", ["plan-approved", "done"])
def test_verdict_plan_in_another_state_writes_nothing(hex_run, repo, st):
    p = with_plan(repo, state=st)
    before = p.read_text(encoding="utf-8")
    code, d = pverdict(hex_run, repo)
    assert code == 0 and d["plan"]["wrote"] == [] and d["plan"]["note"] and p.read_text(encoding="utf-8") == before


def test_verdict_without_plan_touches_no_plan(hex_run, repo):
    p = with_plan(repo)
    before = p.read_text(encoding="utf-8")
    code, d = verdict(hex_run, repo)
    assert "plan" not in d and p.read_text(encoding="utf-8") == before


def test_verdict_plan_missing_file_is_noted_not_fatal(hex_run, repo):
    code, d = verdict(hex_run, repo, "--plan", "nope.md")
    assert code == 0 and d["verdict"] == "Approve" and "not found" in d["plan"]["note"]
