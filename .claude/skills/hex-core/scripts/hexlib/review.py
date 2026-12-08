"""review: the review range, seat inputs, deterministic gates, finding identity and the verdict (adr_0028).

/hex-review calls these verbs instead of carrying the mechanism in prose. Stdlib only, Python 3.9+.
Every verb reads git and writes only under <git common dir>/hex/review/ (`rev-parse
--path-format=absolute --git-common-dir`, one per repository across its worktrees): never into
the skill directory and never into the work tree. Writes are atomic (temp file in the same
directory, os.replace; a write retries once when the directory vanished under it), JSON with indent 2 and a
trailing newline.

Trust. Finding text (summary, remediation, anchor, evidence) comes from seats, the finder, the
adversary or a pull request, so it is untrusted data. It is stored as given (after the checks
below) and echoed only as protocol.md § Untrusted-text echoes binds: every `"` becomes `'`,
control characters are stripped, quoted, and cut with `…` past 120 characters. A path is never
cut or rewritten; a finding whose `file` is absolute, holds a `..` component, a `"`, a backslash
or a control character or a lone surrogate is rejected (listed under "rejected", never stored). Credentials
never reach the ledger: `add` and `dedup` redact every known credential shape (the gate's shapes: see `secret`) in
summary, remediation, anchor and evidence at ingest, so the ledger and every render hold the redacted text.
A path listed by the spine itself (files.txt, text output, gate findings, `anchor` "paths") shows each `"`,
backslash, control character, lone surrogate and `..` replaced by `?`.

Refs. Every ref or SHA argument must match ^[A-Za-z0-9][A-Za-z0-9._/@^~+-]{0,254}$ and hold no
`..`, else exit 1 `Error: <ref> is not a valid revision`. It is resolved with
`git rev-parse --verify --quiet --end-of-options <ref>^{commit}`; every git call that takes a
user-supplied ref or path passes it after `--end-of-options` (revisions) or `--` (paths).

Ranges. A range is (base_sha, head_sha) or (base_sha, worktree). With --worktree the head is the
work tree including staged and unstaged changes (`git diff <base>`) and its untracked, not-ignored files
(`git ls-files -o --exclude-standard`) as added files (`git diff --no-index -- /dev/null <file>` per file; the
index is never written; the caps below apply). File text is read from disk, only for a path git tracks or an untracked, not-ignored
path (so one in the diff), never under `.git/`, never an ignored file: a finding naming another file gets no
symbol or anchor text from disk (nor from a skipped file). Otherwise `git diff <base> <head>` and `git show <head>:<path>`. Diffs use
`--no-color --no-ext-diff --no-textconv -M` and `-U3`.

Untracked files (--worktree). Each is checked with lstat before git reads it, in `git ls-files` (sorted)
order. A file that is not a regular file (a FIFO, device node, socket), a symlink whose target leaves the
work tree, or an unreadable file is skipped; a regular file over UNTRACKED_FILE_MAX bytes (1 MiB: far above
a source file, far below an artefact) is skipped; and a file that would take the bytes taken so far past
UNTRACKED_TOTAL_MAX (8 MiB) is skipped. Nothing is truncated: a file is in the range whole or not at all.
A skipped file is not in the range: not in "files", "paths", counts, the diffs, the gates, and no finding
gets text from it. It is listed instead as {"path", "reason"} under "skipped" in the JSON result of
anchor, partition and gates (and in gates.json), the key present only when something was skipped, and as a
line `# not shown: <path> (<reason>)` after the paths in full/files.txt and in every seat's files.txt whose
globs match the path (a seat without globs lists all). Reasons: "over per-file cap", "over total cap",
"not a regular file", "symlink outside work tree", "unreadable". A seat must treat a listed path as
not reviewed.

Commands (`--json` prints exactly one object with "ok" and "command": "review <verb>"; exit 0 ok,
1 a refusal or a Block-severity gate finding, 2 usage):

review anchor [--base REF] [--anchor SHA] [--fallback REF] [--head REF] [--worktree]
              [--fix-round] [--ledger KEY --call N]
    Resolves the range of one review round. --head defaults to HEAD, --fallback to `main`.
    --fix-round   requires --base (the SHA the previous round reviewed); it must be an ancestor
                  of head, else exit 1. kind "fix-round", range base..head. With --ledger and
                  --call: when the delta's changed lines (insertions + deletions) exceed those
                  recorded for round 1 of that call, the range becomes round 1's base..the current head,
                  kind "full-reread", reason "delta <n> lines exceeds round 1's <m>" (adr_0028
                  item 7). No round 1 recorded -> the delta stands, reason "no round 1 recorded".
    --base        without --fix-round: an explicit baseline. kind "branch", range
                  merge-base(base, head)..head.
    --anchor      (the plan's `Reviewed:` SHA, loop.md § Anchor validation): valid when
                  `merge-base --is-ancestor anchor head` passes and `merge-base --is-ancestor
                  anchor <fallback>` fails, or when anchor equals merge-base(fallback, head)
                  (valid and degenerate). Valid -> kind "anchor", range anchor..head. Invalid or
                  unresolvable -> kind "branch" over merge-base(fallback, head)..head with
                  fallback_reason "anchor <sha12> is not reachable from head" | "anchor <sha12>
                  is already behind <fallback>" | "anchor <sha12> does not resolve". Never a halt.
    neither       kind "branch", range merge-base(fallback, head)..head.
    Result: {"ok", "command", "kind", "base_sha", "head_sha" (null with --worktree),
             "worktree": bool, "merge_base", "fallback_reason" (null when none),
             "files": int, "insertions": int, "deletions": int, "lines": int, "empty": bool,
             "range": "<base_sha>..<head_sha|WORKTREE>", "reason": the --ledger note or null,
             "paths": the sorted changed repo-relative paths of the range, listed with `?` as above}.
    --ledger and --call go together (one without the other exits 1).
    Text: `range <base12>..<head12> (<kind>) · <files> files, +<ins> -<del>` plus a
    `fallback: <reason>` line when one applies. Writes nothing.

review partition --base SHA [--head SHA | --worktree] [--seat NAME[=GLOB[,GLOB...]]]...
    Writes the seats' inputs so seats stay read-only and get their input by path. NAME matches
    ^[a-z0-9][a-z0-9-]{0,40}$. A seat without globs takes the whole diff; with globs, the files
    whose repo-relative path matches any glob (fnmatch, `**` matching across `/`; a leading `**/` also
    matches a top-level file and a middle `/**/` matches zero directories, so `src/**/x.py` matches
    `src/x.py`; a seat's "lines" are its insertions + deletions, as in anchor). The run
    directory is <git common dir>/hex/review/runs/<base12>-<head12>/, or with --worktree
    <base12>-worktree-<h8>/ where h8 is 8 hex digits of a hash of the work tree's top-level path (two
    work trees never share one). `gates` writes gates.json into the same directory name for that
    range. The directory is created if missing and never replaced or renamed: every file in it is written
    by temp file and rename inside it, so a reader never sees a half-written file, and `gates` and
    `partition` may run in any order or at the same time and each leaves its output. `partition` writes
    its files, then removes every other entry (a seat of an earlier call, a stray file) except gates.json
    and names starting with `.` (a write in flight); it never touches gates.json. A seat's diff.patch and
    files.txt are two renames, so a reader racing a re-partition of a changed work tree may see one
    new and one old. It always holds full/diff.patch and full/files.txt, plus for each seat
    <NAME>/diff.patch and <NAME>/files.txt (one path per line, sorted, `?` for an odd character). A seat
    whose globs match no changed file is still written (empty files) and listed in "empty".
    Result: {"ok", "command", "run_dir", "full": {"diff", "files", "file_count", "lines"},
             "seats": [{"name", "diff", "files", "file_count", "lines"}], "empty": [names],
             "unassigned": [changed paths no globbed seat matched, only when every seat has globs],
             "skipped": [{"path", "reason"}], only when untracked files were skipped}.

review gates --base SHA [--head SHA | --worktree] [--json]
    The deterministic gates of adr_0028 item 5; no model. Each finding:
        {"id": "G<n>", "gate": "secret"|"test-weakened"|"dependency-loosened"|"agent-config",
         "class": "secret"|"test"|"dependency"|"config", "severity": "block" for secret, else
         "warn" (the fixed entry severity), "file", "line" (head line, 0 for a deleted file),
         "summary" (spine-authored, one sentence), "evidence" (the diff hunk, at most 60 lines,
         each line redacted first and then cut at 200 characters, so a secret never straddles
         the cut), "fingerprint", and for `add` "source": "gate", "symbol",
         "anchor" (the redacted line text)}. Summary, anchor and evidence of every gate (the
         dependency gate's included) pass through the redaction below.
    secret       an added line holding a known credential shape (AWS access key id, GitHub,
                 GitLab, Slack, Google API, Stripe live and `sk-` style API keys, a PEM private
                 key header), or a quoted literal of at least 16 characters with no whitespace,
                 holding letters and digits, assigned (`=`, `:`, `=>`) to a name matching
                 secret|token|passw(or)?d|api[_-]?key|private[_-]?key|credential, unless it looks
                 like a placeholder (example, changeme, placeholder, dummy, xxx, `<`, `${`, `{{`)
                 or a read from the environment. The literal is redacted in summary and evidence
                 to its first 4 characters and `…`: a gate never repeats a secret.
    test-weakened  in a test file (a path under tests/, test/, __tests__/ or spec/, or named
                 test_*.py, *_test.py, *_test.go, *.test.{js,jsx,ts,tsx}, *.spec.{js,jsx,ts,tsx},
                 *Test.java, *_spec.rb):
                 - the file is deleted (a rename is not a deletion);
                 - Python, compared by `ast` between base and head (parse failure falls back to
                   the line rules): a test function removed while the file's count of test
                   functions drops; in a test function present on both sides, fewer assertions
                   on head, or an exact assertion (assertEqual, assertIs, assertIsNone,
                   assertFalse, assertTrue, assertRaises, `assert a == b`) replaced by a looser
                   one (assertGreater*, assertLess*, assertIn, assertIsNotNone, assertNotEqual,
                   a bare truthiness assert; other assert*Equal forms count as exact); an added skip or expected-failure marker
                   (unittest.skip*, pytest.mark.skip*/xfail, expectedFailure, self.skipTest);
                   a mock newly applied in a test function (mock.patch, mock.patch.object,
                   patch decorators or context managers; only in a function present on both sides) whose target is a symbol of the module
                   the file tests: the module whose file stem equals the test file's stem
                   without its test_/_test affix, reached through the file's imports or named
                   in the patch string;
                 - other languages, by lines (per file): more removed than added assertion
                   lines (assert, expect(, XCTAssert, t.Error, t.Fatal, require., should), or an
                   added skip marker (.skip(, xit(, xdescribe(, @Disabled, @Ignore, #[ignore],
                   t.Skip().
    dependency-loosened  in requirements*.txt, constraints*.txt, pyproject.toml, Pipfile,
                 package.json and Cargo.toml: an entry whose base version is an exact pin
                 (`==X`, a bare `"X.Y.Z"` in package.json, `"=X"` in Cargo.toml) and whose head
                 entry for the same package is not exact. A newly added entry, an exact pin
                 moved to another exact version, and a URL pinned to a full commit id are not
                 findings.
    agent-config any added, modified, deleted or renamed path matching AGENT_CONFIG (`.claude/`,
                 `CLAUDE.md`, `AGENTS.md`, `GEMINI.md` in any directory, `.cursor/`,
                 `.cursorrules`, `.gemini/`, `.codex/`, `.github/copilot-instructions.md`,
                 `grimoire.toml`, `.mcp.json`, `mcp.json`, hook manifests `hooks.json` and
                 `.claude-plugin/`). One finding per file.
    Result: {"ok", "command", "findings": [...], "counts": {gate: n}, "run_dir", "skipped" only when
    untracked files were skipped} and the same
    object written to <run_dir>/gates.json (the run directory `partition` uses for that range). Exit 1 when any finding is a Block, else 0.
    Text: one line per finding, `[<severity>] <file>:<line> <gate> — <summary>`, then a count.

The finding record (input of `add` and `dedup`: a JSON array, or the gates.json object
`{"findings": [...]}`, in a file or `-` for stdin; the object counts as a gate batch for `add`'s round, below):
    {"file" (required), "line" (int >= 0, default 0), "class" (one of CLASSES, unknown -> "other"),
     "severity" (block|high|warn|suggest, or null for ungraded; doc-reviewer grades map
     critical -> high, medium -> warn, accuracy -> block), "source" (finder|adversary|gate|
     seat:<name>|hex-seat, default hex-seat), "summary" (required), "remediation", "anchor" (quoted code the
     finding points at), "symbol", "actionable" (bool, default true; always true for a gate finding), "evidence"}
    CLASSES = correctness, security, concurrency, performance, test, spec, docs, quality,
              dependency, config, secret, other.
    Line numbers are resolved against the reviewed head: when "symbol" is absent the spine
    finds the innermost enclosing def/class (Python, by ast) or the nearest preceding
    definition line (other files, by a regex over common declaration keywords) at that line of
    the head text. "anchor" absent -> the head line's text. `add` and `dedup` read that text at
    --head (default HEAD) or --worktree; a file absent there keeps symbol and anchor empty.

Fingerprint: sha256 over file, symbol ("" when none), class and the normalised anchor (whitespace
    collapsed, stripped, lowercased) joined by NUL, first 16 hex digits; when the anchor is empty the
    normalised summary is joined too. It survives a line shift
    because no line number enters it.

review add --ledger KEY --call N --round R --findings PATH|- [--base SHA] [--head SHA | --worktree]
    KEY is 1-100 characters with no control character and no `..` path component (default: the
    current branch, so any valid branch name works; detached -> exit 1); the ledger is
    <git common dir>/hex/review/ledger/<KEY percent-encoded>.json (`/` is %2F, `%` is %25). N in 1..3 and R in
    1..3 (round 1 plus at most 2 fix rounds, loop.md), else exit 1 `Error: call N round R is over
    the cap` with fix `stop and escalate the outstanding findings to the user`.
    dedup first (below), then merge into the ledger:
      new fingerprint                    -> status "open", first_round = last_round = (N, R)
      known, open, an earlier round      -> stays open, "persistent" (it surfaced again)
      known, "fixed"                     -> status "oscillating", reopened += 1 (loop.md halts
                                            on it: auto-defer and report)
      known, "deferred"                  -> stays deferred, seen again
    `add` only records: it never fixes a finding (the round closes in `review verdict`). A known
    finding's "actionable" takes the value of the batch (true for a gate finding). A batch that is a
    gates.json object, or holds a gate finding, records round (N, R) as a gate round in the ledger.
    With --base and --head, the round's range and changed lines are recorded for (N, R); round
    1's figure is what `anchor --fix-round --ledger --call` compares against.
    A gate finding never drops: its status cannot become "dropped" and its severity never goes
    below its entry severity.
    Result: {"ok", "command", "ledger", "added": [fp], "merged": [fp], "persistent": [fp],
             "oscillating": [fp], "rejected": [{"index", "error"}]}.

review dedup --findings PATH|- [--head SHA | --worktree]
    Writes nothing. Two findings are one when their fingerprints are equal, or when file,
    symbol and class are equal and both lines are above 0 and at most 3 apart from the first
    line of the group (not transitive; line 0 never merges by proximity). The merged finding keeps
    the highest severity (block > high > warn > suggest > null; severity.md max-wins), the
    lowest line above 0 (0 when none), the first summary, and every source in "sources".
    Result: {"ok", "command", "findings": [merged records with "fingerprint" and "sources"],
             "merged": int, "rejected": [...]}.

review ledger [--ledger KEY] [--grade FP=SEVERITY]... [--defer FP]... [--drop FP]... [--reset]
    Shows and edits the ledger. --grade sets a severity (the hex seat's grade, adr_0028 item 4),
    floored at a gate finding's entry severity. --defer sets "deferred". --drop sets "dropped"
    (a stated-convention or trivia finding) and refuses a gate finding with exit 1. --reset
    removes the ledger file. An unknown FP -> exit 1 naming it.
    Result: {"ok", "command", "ledger", "findings": [records with status], "rounds": [...]}.

review verdict --ledger KEY --call N --round R [--tier T] [--gate green|red|none]
               [--convergence converged|unconverged|none] [--sources-completed K]
               [--adversary NAME=ran|NAME=skipped:<reason>]... [--finder NAME=ran|NAME=skipped:<reason>]
               [--plan PLAN]
    Counts from code, never from prose. It first closes the round and writes the ledger for that
    (only when something changed; running it again changes nothing): for R >= 2, every finding of
    call N still "open" from an earlier round and not reported in round R becomes "fixed" at (N, R)
    (a fix round re-reads the delta and the files of the previous round's findings, so silence
    there means fixed), except a gate finding, which becomes fixed only when round R recorded a gate
    batch (see `add`) that did not report it. Gating findings are call N's findings with status
    open or oscillating and actionable true; "deferred" and "dropped" never gate.
      Request Changes  any gating finding at block.
      Needs Work       otherwise any gating finding at high, warn or ungraded (an ungraded one
                       counts as warn and is named in "ungraded"); --gate red; --convergence
                       unconverged; or --sources-completed 0 (no review completed: an empty
                       finding list is never a clean pass).
      Approve          otherwise.
    suggest findings are reported and never gate; findings with actionable false are not counted.
    --sources-completed defaults to 1. A finding belongs to the call of its last round.
    NAME is a skill or agent name (letters, digits, `.`, `_`, `:`, `-`, for example
    `codex:adversarial-review`); the spec splits on the first `=`, and on `skipped:` only after it.
    --plan PLAN writes the plan's State from the verdict, on every round (a fix round included), through
    `plan transition` (hexlib.plan.review_write): from executing (moved to review first) or review only.
      Approve          `done` (`landing` with a Repo column) with `Next: none` (landing: `/hex-execute PLAN`)
                       and `Reviewed: <head of the round>`; a non-empty stranded set (`next`'s
                       "stranded") keeps State review and says so.
      Needs Work /     `executing` with `Next: /hex-execute PLAN`; `Reviewed: <head>` on round 1 only.
      Request Changes
    The head is the round's recorded head, else HEAD. The plan file is written, never committed. A
    missing file or another State writes nothing and says so in "plan"."note"; the verdict stands.
    Result: {"ok", "command", "verdict", "reasons": [str], "fixed": [fp closed by this call], "counts": {"block", "high", "warn",
             "suggest", "ungraded", "deferred", "dropped", "oscillating", "by_source": {...}},
             "adversary": {"configured": n, "ran": n, "skipped": [{"name", "reason"}]},
             "finder": {...} or null, "plan": {"plan", "from", "to", "wrote": [...], "note"} (only with --plan),
             "report": [lines]}.
    The report block (also the text output), one finding line each, severity tag only at tiers
    high, xhigh and max:
        Verdict: <verdict> (<reasons joined by "; ">)
        Findings: block <n> · high <n> · warn <n> · suggest <n> · ungraded <n> · deferred <n>
        Gate: <green|red|none> · Convergence: <...> · Sources completed: <k>
        Finder: <name> ran | <name> skipped: "<reason>" | none
        Adversary: <ran> of <configured> ran[; <name> skipped: "<reason>"]...
        Oscillating: <fp> <file>:<line> ...        (only when any)
        - [<severity>] <file>:<line> — "<summary>" (<sources>)
        Plan: <path> <from> -> <to> (<what was written>)      (only with --plan)

selftest() covers the fingerprint's line-shift survival, the echo bound and the ref check.
"""

import argparse
import ast
import fnmatch
import functools
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import urllib.parse

from hexlib import brief, goal, state, worktree
from hexlib import plan as plan_mod

_Refuse = goal._Refuse
_atomic = goal._atomic


def _bound(text):
    """protocol.md § Untrusted-text echoes (state._bounded); a lone surrogate becomes `?`, so a print never raises."""
    return state._bounded(text).encode("utf-8", "replace").decode("utf-8")


VERBS = ("anchor", "partition", "gates", "dedup", "add", "ledger", "verdict")
CLASSES = ("correctness", "security", "concurrency", "performance", "test", "spec", "docs", "quality",
           "dependency", "config", "secret", "other")
SEVERITIES = ("block", "high", "warn", "suggest")
RANK = {None: 0, "suggest": 1, "warn": 2, "high": 3, "block": 4}
GRADE_MAP = {"critical": "high", "medium": "warn", "accuracy": "block"}
TIERS = ("low", "medium", "high", "xhigh", "max")
TAG_TIERS = ("high", "xhigh", "max")
GATE_CLASS = {"secret": "secret", "test-weakened": "test", "dependency-loosened": "dependency",
              "agent-config": "config"}
REF_RE = re.compile(r"[A-Za-z0-9][A-Za-z0-9._/@^~+-]{0,254}\Z")
KEY_MAX = 100  # characters of a ledger key (its percent-encoded file name is also capped, at 240)
SEAT_RE = re.compile(r"[a-z0-9][a-z0-9-]{0,40}\Z")
NAME_RE = re.compile(r"[A-Za-z0-9][A-Za-z0-9._:-]{0,60}\Z")
SOURCE_RE = re.compile(r"(?:finder|adversary|gate|hex-seat|seat:[a-z0-9][a-z0-9-]{0,40})\Z")
FP_RE = re.compile(r"[0-9a-f]{16}\Z")
SHA_RE = re.compile(r"[0-9a-f]{40,64}\Z")
CTRL_RE = re.compile(r"[\x00-\x1f\x7f]")
ODD_PATH_RE = re.compile(r'["\\\x00-\x1f\x7f\ud800-\udfff]')
CAP = 3
HUNK_RE = re.compile(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@")
UNTRACKED_FILE_MAX = 1 << 20  # bytes of one untracked file in a --worktree range
UNTRACKED_TOTAL_MAX = 8 << 20  # bytes of all untracked files in it together
AGENT_CONFIG = re.compile(
    r"(?:^|/)(?:\.claude/|CLAUDE\.md\Z|AGENTS\.md\Z|GEMINI\.md\Z|\.cursor/|\.cursorrules\Z|\.gemini/|\.codex/|"
    r"grimoire\.toml\Z|\.mcp\.json\Z|mcp\.json\Z|hooks\.json\Z|\.claude-plugin/)"
    r"|^\.github/copilot-instructions\.md\Z")


def _refusing(verb):
    """A refused move or a failed write becomes the (Error/Fix result, exit 1) every verb returns."""
    def deco(fn):
        @functools.wraps(fn)
        def wrapper(*a, **k):
            try:
                return fn(*a, **k)
            except _Refuse as e:
                what, fix = e.what, e.fix
            except OSError as e:
                what, fix = "cannot write: %s" % e, "check the permissions of the git directory"
            return {"ok": False, "command": "review " + verb, "error": what, "fix": fix}, 1
        return wrapper
    return deco


# --- identity -------------------------------------------------------------------------

def _norm_anchor(anchor):
    return " ".join(str(anchor).split()).lower()


def fingerprint(file, symbol, cls, anchor, summary=""):
    """sha256 over file, symbol, class and the normalised anchor (NUL-joined), 16 hex digits. No line number.
    An empty anchor adds the normalised summary, so two anchorless findings of one symbol stay apart."""
    parts = [file, symbol or "", cls, _norm_anchor(anchor or "")]
    if not parts[3]:
        parts.append(_norm_anchor(summary or ""))
    raw = "\0".join(parts)
    return hashlib.sha256(raw.encode("utf-8", "replace")).hexdigest()[:16]


def ref_ok(ref):
    return isinstance(ref, str) and bool(REF_RE.match(ref)) and ".." not in ref


def _path_ok(p):
    """A repo-relative path a finding may carry: no absolute form, no `..`, no `"`, backslash or control."""
    return (isinstance(p, str) and bool(p) and not p.startswith("/") and not re.match(r"[A-Za-z]:", p)
            and ".." not in p.split("/") and not ODD_PATH_RE.search(p))


def _shown(p):
    """A changed path as listed (files.txt, text output, anchor paths, gate findings): a path _path_ok refuses has each
    `"`, backslash, control character, lone surrogate and `..` replaced by `?`, and a leading `/` too."""
    if _path_ok(p):
        return p
    out = re.sub(r"\.\.|" + ODD_PATH_RE.pattern, "?", p)
    return "?" + out[1:] if out.startswith("/") else out


def _clip(text, n=60):
    t = CTRL_RE.sub(" ", str(text)).replace('"', "'").strip()
    return t[:n] + "…" if len(t) > n else t


# --- git ------------------------------------------------------------------------------

def _git(top, *args):
    """(returncode, text) from git; undecodable bytes are replaced, never raised."""
    full = ("--no-optional-locks", "-c", "core.quotepath=off") + args
    try:
        r = state.git(top, *full)
        return r.returncode, r.stdout
    except UnicodeDecodeError:
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_") or k in ("GIT_CONFIG_GLOBAL",
                                                                                         "GIT_CONFIG_NOSYSTEM")}
        env["LC_ALL"] = "C"
        p = subprocess.run(["git", "-C", str(top)] + list(full), capture_output=True, env=env, timeout=60)
        return p.returncode, p.stdout.decode("utf-8", "replace")


def _top(root):
    top = state.toplevel(root)
    if top is None:
        raise _Refuse("%s is not inside a git work tree" % _bound(str(root)), "run it from a repository")
    return top


def _bad_rev(ref):
    shown = ref if ref_ok(ref) else _bound(ref)
    return _Refuse("%s is not a valid revision" % shown, "pass a branch, tag or commit id of this repository")


def _resolve(top, ref):
    if not ref_ok(ref):
        raise _bad_rev(ref)
    code, out = _git(top, "rev-parse", "--verify", "--quiet", "--end-of-options", ref + "^{commit}")
    sha = out.strip()
    if code != 0 or not SHA_RE.match(sha):
        raise _bad_rev(ref)
    return sha


def _is_ancestor(top, a, b):
    return _git(top, "merge-base", "--is-ancestor", "--end-of-options", a, b)[0] == 0


def _merge_base(top, a, b):
    code, out = _git(top, "merge-base", "--end-of-options", a, b)
    if code != 0 or not SHA_RE.match(out.strip()):
        raise _Refuse("%s and %s share no history" % (a[:12], b[:12]), "pick a base on this branch's history")
    return out.strip()


def _common(top):
    code, out = _git(top, "rev-parse", "--path-format=absolute", "--git-common-dir")
    if code != 0 or not out.strip():
        raise _Refuse("cannot find the git common directory", "use git 2.31 or newer")
    return out.strip()


def _review_dir(top):
    return os.path.join(_common(top), "hex", "review")


def _put(path, data):
    """Write one file by temp file and rename; a directory that vanished under the write is made again, once."""
    for attempt in (0, 1):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        try:
            return _atomic(path, data)
        except FileNotFoundError:
            if attempt:
                raise


def _write_json(path, obj):
    _put(path, (json.dumps(obj, indent=2) + "\n").encode("utf-8"))


def _heads(top, args):
    """-> (head_sha or None for the work tree, the commit the work tree stands on)."""
    if getattr(args, "worktree", False):
        return None, _resolve(top, "HEAD")
    sha = _resolve(top, args.head or "HEAD")
    return sha, sha


# --- the diff -------------------------------------------------------------------------

def _use_path(path):
    """A path read from a diff is repo-relative; an absolute or `..` path is never used."""
    return isinstance(path, str) and bool(path) and not path.startswith("/") and ".." not in path.split("/") \
        and "\0" not in path


def _show(top, sha, path):
    if not _use_path(path):
        return None
    code, out = _git(top, "show", "--end-of-options", "%s:%s" % (sha, path))
    return out if code == 0 else None


def _ls_files(top, *flags):
    """Repo-relative paths from `git ls-files -z`; never a directory entry (a nested repository)."""
    code, out = _git(top, "ls-files", "-z", *flags)
    return [p for p in out.split("\0") if p and not p.endswith("/")] if code == 0 else []


def _worktree_paths(top):
    """The paths a --worktree range may read from disk: tracked by git, or untracked and not ignored (so in the diff)."""
    return set(_ls_files(top)) | set(_ls_files(top, "-o", "--exclude-standard"))


def _disk(top, path):
    if not _use_path(path) or ".git" in path.split("/"):
        return None
    full = os.path.join(str(top), path)
    real, root = os.path.realpath(full), os.path.realpath(str(top))
    if os.path.islink(full) or not os.path.isfile(full) or not real.startswith(root + os.sep):
        return None
    try:
        with open(full, "rb") as f:
            return f.read().decode("utf-8", "replace")
    except OSError:
        return None


class Range(object):
    """One reviewed range: base sha and head sha (None = the work tree)."""

    def __init__(self, top, base, head):
        self.top, self.base, self.head = top, base, head
        self._files = None
        self.patch = ""
        self._cache = {}
        self._wt = None
        self.skipped = []  # [(raw path, reason)] untracked files left out of a --worktree range, once planned
        self._take = None  # the untracked files kept, in order

    def head_text(self, path):
        key = ("h", path)
        if key not in self._cache:
            if self.head is None:
                if self._wt is None:
                    self._wt = _worktree_paths(self.top)
                self.plan_untracked()
                skip = path in set(p for p, _ in self.skipped)
                self._cache[key] = _disk(self.top, path) if path in self._wt and not skip else None
            else:
                self._cache[key] = _show(self.top, self.head, path)
        return self._cache[key]

    def base_text(self, path):
        key = ("b", path)
        if key not in self._cache:
            self._cache[key] = _show(self.top, self.base, path)
        return self._cache[key]

    def plan_untracked(self):
        """Decide, by lstat alone, which untracked files a --worktree range takes: -> the kept paths; the rest are
        in self.skipped. Never reads a file, so it needs no base."""
        if self._take is None:
            self._take, self.skipped, total = [], [], 0
            for path in _ls_files(self.top, "-o", "--exclude-standard") if self.head is None else []:
                why, size = _untracked_check(self.top, path)
                if why is None and total + size > UNTRACKED_TOTAL_MAX:
                    why = "over total cap"
                if why:
                    self.skipped.append((path, why))
                else:
                    total += size
                    self._take.append(path)
        return self._take

    @property
    def name(self):
        if self.head:
            return "%s-%s" % (self.base[:12], self.head[:12])
        where = hashlib.sha256(os.path.realpath(str(self.top)).encode("utf-8", "surrogateescape")).hexdigest()[:8]
        return "%s-worktree-%s" % (self.base[:12], where)

    def files(self):
        if self._files is None:
            self._files = _load_diff(self)
        return self._files

    def stats(self):
        fs = self.files()
        ins, dele = sum(f["ins"] for f in fs), sum(f["del"] for f in fs)
        return {"files": len(fs), "insertions": ins, "deletions": dele, "lines": ins + dele, "empty": not fs}


def _diff_args(base, head, *flags):
    return ("diff",) + tuple(flags) + ("--end-of-options", base) + ((head,) if head else ()) + ("--",)


def _parse_chunk(chunk):
    """-> (hunks, binary). A hunk: {"raw": [header, body...], "old_start", "new_start", "lines": [(kind, text,
    old_no, new_no)]} where a removed line's new_no is the position it was removed at."""
    hunks, cur, binary = [], None, False
    old_no = new_no = 0
    for raw in chunk.split("\n"):
        m = HUNK_RE.match(raw)
        if m:
            cur = {"raw": [raw], "old_start": int(m.group(1)), "new_start": int(m.group(3)), "lines": []}
            hunks.append(cur)
            old_no, new_no = cur["old_start"], cur["new_start"]
            continue
        if cur is None:
            binary = binary or raw.startswith("Binary files ") or raw.startswith("GIT binary patch")
            continue
        kind = raw[:1]
        if kind not in (" ", "+", "-", "\\"):
            continue
        cur["raw"].append(raw)
        text = raw[1:]
        if kind == "+":
            cur["lines"].append(("+", text, 0, new_no))
            new_no += 1
        elif kind == "-":
            cur["lines"].append(("-", text, old_no, new_no))
            old_no += 1
        elif kind == " ":
            cur["lines"].append((" ", text, old_no, new_no))
            old_no += 1
            new_no += 1
        else:
            cur["lines"].append(("\\", text, 0, 0))
    return hunks, binary


def _untracked_check(top, path):
    """-> (reason to skip the untracked file or None, its size): decided by lstat, before anything reads it."""
    full = os.path.join(str(top), path)
    try:
        st = os.lstat(full)
    except OSError:
        return "unreadable", 0
    if stat.S_ISLNK(st.st_mode):  # git diffs the link text, not the target; one pointing out of the tree stays out
        root, real = os.path.realpath(str(top)), os.path.realpath(full)
        return (None, st.st_size) if real == root or real.startswith(root + os.sep) else \
            ("symlink outside work tree", 0)
    if not stat.S_ISREG(st.st_mode):
        return "not a regular file", 0
    return ("over per-file cap" if st.st_size > UNTRACKED_FILE_MAX else None), st.st_size


def _skipped(rng):
    """The skipped untracked files as listed in a result: [{"path", "reason"}]."""
    rng.files()
    return [{"path": _shown(p), "reason": r} for p, r in rng.skipped]


def _load_diff(rng):
    top = rng.top
    code, ns = _git(top, *_diff_args(rng.base, rng.head, "--name-status", "-z", "-M", "--no-ext-diff"))
    if code != 0:
        raise _Refuse("git diff failed for %s" % rng.name, "check that both revisions exist")
    code, patch = _git(top, *_diff_args(rng.base, rng.head, "--no-color", "--no-ext-diff", "--no-textconv", "-M",
                                        "-U3"))
    if code != 0:
        raise _Refuse("git diff failed for %s" % rng.name, "check that both revisions exist")
    rng.patch = patch
    chunks = [c for c in re.split(r"(?m)^(?=diff --git )", patch) if c]
    toks = ns.split("\0")
    entries, i = [], 0
    while i < len(toks) and toks[i]:
        st = toks[i]
        if st[0] in "RC":
            entries.append((st[0], toks[i + 1], toks[i + 2]))
            i += 3
        else:
            entries.append((st[0], toks[i + 1], toks[i + 1]))
            i += 2
    files, ci = [], 0
    for st, old, new in entries:
        n = 2 if st == "T" else 1
        mine, ci = chunks[ci:ci + n], ci + n
        hunks, binary = [], False
        for c in mine:
            h, b = _parse_chunk(c)
            hunks += h
            binary = binary or b
        ins = sum(1 for h in hunks for ln in h["lines"] if ln[0] == "+")
        dele = sum(1 for h in hunks for ln in h["lines"] if ln[0] == "-")
        text = "".join(c if c.endswith("\n") else c + "\n" for c in mine)
        files.append({"status": st, "old": old, "new": new, "path": old if st == "D" else new, "hunks": hunks,
                      "binary": binary, "ins": ins, "del": dele, "chunk": text})
    if rng.head is None:  # the work tree also holds untracked, not-ignored files: added files, the index untouched
        for path in rng.plan_untracked():
            code, out = _git(top, "diff", "--no-index", "--no-color", "--no-ext-diff", "--no-textconv", "-U3", "--",
                             "/dev/null", path)
            if code not in (0, 1):
                rng.skipped.append((path, "unreadable"))
            if code not in (0, 1) or not out:
                continue
            text = out if out.endswith("\n") else out + "\n"
            hunks, binary = _parse_chunk(text)
            files.append({"status": "A", "old": path, "new": path, "path": path, "hunks": hunks, "binary": binary,
                          "ins": sum(1 for h in hunks for ln in h["lines"] if ln[0] == "+"), "del": 0, "chunk": text})
            rng.patch += text if rng.patch.endswith("\n") or not rng.patch else "\n" + text
    return files


def _make_range(top, args, base_ref):
    head, _ = _heads(top, args)
    return Range(top, _resolve(top, base_ref), head)


# --- secrets: detection and redaction (shared by the gate and every evidence render) ------

SHAPES = (
    ("aws-access-key", re.compile(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b")),
    ("github-token", re.compile(r"\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{22,})")),
    ("gitlab-token", re.compile(r"\bglpat-[A-Za-z0-9_-]{20,}")),
    ("slack-token", re.compile(r"\bxox[abposr]-[A-Za-z0-9-]{10,}")),
    ("google-api-key", re.compile(r"\bAIza[0-9A-Za-z_-]{35}")),
    ("stripe-key", re.compile(r"\b[sr]k_live_[0-9A-Za-z]{16,}")),
    ("api-key", re.compile(r"\bsk-[A-Za-z0-9_-]{20,}")),
)
PEM_BEGIN = re.compile(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----")
PEM_END = re.compile(r"-----END [A-Z0-9 ]*PRIVATE KEY-----")
ASSIGN_RE = re.compile(
    r"""(?i)(?:secret|token|passw(?:or)?d|api[_-]?key|private[_-]?key|credential)[\w.\-]*["']?"""
    r"""(?:\s*:\s*[\w\[\], .]+?)?\s*(?:=>|=|:)\s*(?P<q>["'])(?P<val>[^"'\s]{16,})(?P=q)""")
PLACEHOLDERS = ("example", "changeme", "placeholder", "dummy", "xxx", "<", "${", "{{")
ENV_READ = re.compile(r"os\.environ|getenv|Getenv|process\.env|\bENV\[|env::var|environ\.get|import\.meta\.env")
ENV_NAME = re.compile(r"[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+\Z")
WORDY = re.compile(r"[A-Za-z]+(?:[_.-][A-Za-z]+)+\Z")
DOTTED_ID = re.compile(r"[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)+\Z")


def _assign_literal(line):
    """The span (start, end) of a quoted secret literal assigned to a secret-looking name, or None."""
    for m in ASSIGN_RE.finditer(line[:4000]):
        val = m.group("val")
        low = val.lower()
        if not (re.search(r"[A-Za-z]", val) and re.search(r"[0-9]", val)):
            continue
        if any(p in low for p in PLACEHOLDERS) or "://" in val or val.startswith(("/", "./", "~")):
            continue
        if ENV_NAME.match(val) or WORDY.match(val) or (DOTTED_ID.match(val) and not val.startswith("eyJ")):
            continue
        if ENV_READ.search(line):
            continue
        return m.start("val"), m.end("val")
    return None


def _secrets(line):
    """-> [(kind, start, end)] of every secret literal on one line."""
    found = []
    for kind, rx in SHAPES:
        for m in rx.finditer(line):
            found.append((kind, m.start(), m.end()))
    span = _assign_literal(line)
    if span and not any(s <= span[0] < e for _, s, e in found):
        found.append(("secret-assignment", span[0], span[1]))
    m = PEM_BEGIN.search(line)
    if m:
        found.append(("private-key", m.start(), m.start()))  # the header itself is not secret
    return sorted(found, key=lambda t: t[1])


def _redact(line):
    out = line
    for kind, s, e in reversed(_secrets(line)):
        if e > s:
            out = out[:s] + out[s:e][:4] + "…" + out[e:]
    return out


def _redact_block(lines, diff=True):
    """Redact every line of a hunk (diff) or of plain text; the body of a private key is dropped whole."""
    out, in_pem = [], False
    for ln in lines:
        body = ln[1:] if diff and ln[:1] in (" ", "+", "-") else ln
        if in_pem and not PEM_END.search(body):
            out.append((ln[:1] if diff else "") + "<key material redacted>")
            continue
        if PEM_BEGIN.search(body) and not PEM_END.search(body):
            in_pem = True
        elif PEM_END.search(body):
            in_pem = False
        out.append(_redact(ln))
    return out


def _redact_text(text):
    """Seat, finder and adversary text: every known credential shape redacted, line by line."""
    return "\n".join(_redact_block(text.split("\n"), diff=False))


# --- symbols and findings -----------------------------------------------------------------

DECL_RE = re.compile(r"^\s*(?:(?:export|public|private|protected|static|async|pub|final|abstract|default)\s+)*"
                     r"(?:def|class|function|func|fn|interface|struct|enum|trait|impl|type|module)\s+"
                     r"([A-Za-z_$][\w$]*)")


def _symbol(path, text, line):
    """Innermost enclosing def/class (Python, by ast) or nearest preceding declaration line (others)."""
    if not text or line < 1:
        return ""
    if path.endswith(".py"):
        try:
            tree = ast.parse(text)
        except (SyntaxError, ValueError, RecursionError):
            tree = None
        if tree is not None:
            best = None
            for n in ast.walk(tree):
                if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                    end = getattr(n, "end_lineno", None) or n.lineno
                    if n.lineno <= line <= end and (best is None or n.lineno >= best.lineno):
                        best = n
            return best.name if best is not None else ""
    lines = text.splitlines()
    for i in range(min(line, len(lines)) - 1, -1, -1):
        m = DECL_RE.match(lines[i])
        if m:
            return m.group(1)
    return ""


def _norm_finding(rec, text_of):
    """-> (record, None) or (None, error). text_of(path) returns the head text or None."""
    if not isinstance(rec, dict):
        return None, "a finding is a JSON object"
    f = rec.get("file")
    if not _path_ok(f):
        return None, "file must be a repo-relative path without `..`, quotes, backslashes or control characters"
    line = rec.get("line", 0)
    if line is None:
        line = 0
    if isinstance(line, bool) or not isinstance(line, int) or line < 0:
        return None, "line must be an integer >= 0"
    cls = rec.get("class")
    cls = cls if cls in CLASSES else "other"
    sev = rec.get("severity")
    if sev is not None:
        sev = GRADE_MAP.get(sev, sev) if isinstance(sev, str) else sev
        if sev not in SEVERITIES:
            return None, "severity must be block, high, warn, suggest or null"
    source = rec.get("source", "hex-seat")
    if not isinstance(source, str) or not SOURCE_RE.match(source):
        return None, "source must be finder, adversary, gate, hex-seat or seat:<name>"
    summary = rec.get("summary")
    if not isinstance(summary, str) or not summary.strip():
        return None, "summary is required"
    out = {"file": f, "line": line, "class": cls, "severity": sev, "source": source,
           "summary": _redact_text(summary)}
    for k in ("remediation", "anchor", "symbol", "evidence"):
        v = rec.get(k)
        if v is not None and not isinstance(v, str):
            return None, "%s must be a string" % k
        out[k] = _redact_text(v or "") if k != "symbol" else (v or "")
    act = rec.get("actionable", True)
    if not isinstance(act, bool):
        return None, "actionable must be true or false"
    out["actionable"] = act
    if (not out["symbol"] or not out["anchor"]) and line > 0:
        text = text_of(f)
        if text:
            if not out["symbol"]:
                out["symbol"] = _symbol(f, text, line)
            if not out["anchor"]:
                ls = text.splitlines()
                out["anchor"] = _redact(ls[line - 1].strip()) if line <= len(ls) else ""
    out["fingerprint"] = fingerprint(f, out["symbol"], cls, out["anchor"], out["summary"])
    out["sources"] = [source]
    return _floor(out), None


def _floor(rec):
    """A gate finding never goes below its entry severity and is always actionable."""
    if "gate" in rec["sources"]:
        rec["actionable"] = True
        low = "block" if rec["class"] == "secret" else "warn"
        if RANK[rec["severity"]] < RANK[low]:
            rec["severity"] = low
    return rec


def _same_place(a, b):
    """Same file, symbol and class, both lines known (> 0), at most 3 lines apart."""
    return ((a["file"], a["symbol"], a["class"]) == (b["file"], b["symbol"], b["class"])
            and a["line"] > 0 and b["line"] > 0 and abs(a["line"] - b["line"]) <= 3)


def _dedup(recs):
    """Merge equal fingerprints, and same file+symbol+class within 3 lines of the group's FIRST line (not
    transitive; line 0 never merges by proximity). -> merged records in input order."""
    groups = []
    for r in recs:
        for g in groups:
            if any(m["fingerprint"] == r["fingerprint"] for m in g) or _same_place(r, g[0]):
                g.append(r)
                break
        else:
            groups.append([r])
    out = []
    for members in groups:
        m = dict(members[0])
        m["sources"] = list(members[0]["sources"])
        for o in members[1:]:
            if RANK[o["severity"]] > RANK[m["severity"]]:
                m["severity"] = o["severity"]
            lines = [x for x in (m["line"], o["line"]) if x > 0]
            m["line"] = min(lines) if lines else 0
            m["actionable"] = m["actionable"] or o["actionable"]
            for s in o["sources"]:
                if s not in m["sources"]:
                    m["sources"].append(s)
            for k in ("remediation", "anchor", "symbol", "evidence"):
                m[k] = m[k] or o[k]
        out.append(_floor(m))
    return out


def _read_findings(path):
    try:
        if path == "-":
            data = sys.stdin.read()
        else:
            with open(path, encoding="utf-8") as f:
                data = f.read()
        recs = json.loads(data)
    except (OSError, ValueError) as e:
        raise _Refuse("cannot read findings from %s: %s" % (_clip(path, 80), _clip(e, 80)),
                      "pass a JSON array in a file, or - for stdin")
    batch = isinstance(recs, dict)  # a gates.json object is a gate batch even when it holds no finding
    if batch:
        recs = recs.get("findings")
    if not isinstance(recs, list):
        raise _Refuse("the findings input is not a JSON array or a gates.json object",
                      "pass a JSON array of finding objects, or the gates.json object")
    return recs, batch or any(isinstance(r, dict) and r.get("source") == "gate" for r in recs)


def _normalise_all(recs, text_of):
    good, rejected = [], []
    for i, r in enumerate(recs):
        rec, err = _norm_finding(r, text_of)
        if rec is None:
            rejected.append({"index": i, "error": err})
        else:
            good.append(rec)
    return good, rejected


def _text_of(top, args):
    """Head text lookup for symbol/anchor resolution; absent when the head does not resolve."""
    try:
        head, _ = _heads(top, args)
    except _Refuse:
        if getattr(args, "head", None):
            raise
        return lambda p: None
    rng = Range(top, "", head)
    return rng.head_text


# --- the ledger ---------------------------------------------------------------------------

def _key(top, arg):
    key = arg
    if key is None:
        key = state.current_branch(top)
        if key is None:
            raise _Refuse("HEAD is detached, so there is no default ledger key", "pass --ledger KEY")
    try:
        key.encode("utf-8")
        ok = (0 < len(key) <= KEY_MAX and not CTRL_RE.search(key) and ".." not in key.split("/")
              and len(urllib.parse.quote(key, safe="")) <= 240)
    except UnicodeEncodeError:
        ok = False
    if not ok:
        raise _Refuse("%s is not a valid ledger key" % _bound(key),
                      "use 1-100 characters, no control character and no `..` path component")
    return key


def _ledger_path(top, key):
    """The key is percent-encoded into the file name, so every valid branch name is a valid key."""
    return os.path.join(_review_dir(top), "ledger", urllib.parse.quote(key, safe="") + ".json")


def _read_ledger(top, key):
    path = _ledger_path(top, key)
    if not os.path.exists(path):
        return path, {"v": 1, "key": key, "findings": {}, "rounds": []}
    try:
        with open(path, encoding="utf-8") as f:
            led = json.load(f)
        ok = (isinstance(led, dict) and led.get("v") == 1 and isinstance(led.get("findings"), dict)
              and isinstance(led.get("rounds"), list))
    except (OSError, ValueError):
        ok = False
    if not ok:
        raise _Refuse("%s is unreadable or not a v1 review ledger" % path, "remove it with review ledger --reset")
    return path, led


def _cap(call, rnd):
    if not (1 <= call <= CAP and 1 <= rnd <= CAP):
        raise _Refuse("call %d round %d is over the cap" % (call, rnd),
                      "stop and escalate the outstanding findings to the user")


def _apply(led, batch, call, rnd):
    """Record one round's batch: new, persistent, oscillating or deferred-seen-again. Never closes a finding."""
    pos = [call, rnd]
    added, merged, persistent, oscillating = [], [], [], []
    for rec in batch:
        fp = rec["fingerprint"]
        cur = led["findings"].get(fp)
        if cur is None:
            new = dict(rec)
            new.update(status="open", first_round=list(pos), last_round=list(pos), persistent=False, reopened=0,
                       seen=1, graded=False)
            led["findings"][fp] = _floor(new)
            added.append(fp)
            continue
        merged.append(fp)
        cur["seen"] = cur.get("seen", 1) + 1
        if cur["status"] == "open" and cur["last_round"] != pos:
            cur["persistent"] = True
            persistent.append(fp)
        elif cur["status"] == "fixed":
            cur["status"] = "oscillating"
            cur["reopened"] = cur.get("reopened", 0) + 1
            oscillating.append(fp)
        elif cur["status"] == "oscillating":
            oscillating.append(fp)
        cur["last_round"] = list(pos)
        cur["line"] = rec["line"]
        cur["actionable"] = rec["actionable"]
        for s in rec["sources"]:
            if s not in cur["sources"]:
                cur["sources"].append(s)
        if not cur.get("graded") and RANK[rec["severity"]] > RANK[cur["severity"]]:
            cur["severity"] = rec["severity"]
        _floor(cur)
    return added, merged, persistent, oscillating


def _close_round(led, call, rnd):
    """Fixed-by-silence, at the verdict: a finding of `call` open from an earlier round and not reported in round
    `rnd` is fixed; a gate finding only when round `rnd` recorded a gate batch that did not report it. Idempotent."""
    fixed = []
    if rnd < 2:
        return fixed
    gate_round = [call, rnd] in led.get("gate_rounds", [])
    for fp, cur in led["findings"].items():
        if cur["status"] != "open" or cur["last_round"][0] != call or cur["last_round"][1] >= rnd:
            continue
        if "gate" in cur["sources"] and not gate_round:
            continue
        cur["status"] = "fixed"
        cur["last_round"] = [call, rnd]
        fixed.append(fp)
    return fixed


# --- anchor -------------------------------------------------------------------------------

def _short(text):
    return re.sub(r"[^A-Za-z0-9._/@^~+-]", "?", str(text))[:12]


@_refusing("anchor")
def cmd_anchor(root, args):
    top = _top(root)
    head_sha, head_commit = _heads(top, args)
    fallback_ref = args.fallback or "main"
    reason = None
    kind_reason = None
    if args.fix_round:
        if not args.base:
            raise _Refuse("--fix-round needs --base, the sha the previous round reviewed",
                          "pass --base <the previous round's head sha>")
        base = _resolve(top, args.base)
        if not _is_ancestor(top, base, head_commit):
            raise _Refuse("%s is not an ancestor of head" % base[:12],
                          "pass the sha the previous round reviewed, or run a fresh review")
        kind, merge_base = "fix-round", base
        rng = Range(top, base, head_sha)
        if bool(args.ledger) != bool(args.call):
            raise _Refuse("--ledger and --call go together", "pass both, or neither")
        if args.ledger:
            _, led = _read_ledger(top, _key(top, args.ledger))
            one = [r for r in led["rounds"] if r.get("call") == args.call and r.get("round") == 1]
            if not one:
                kind_reason = "no round 1 recorded"
            else:
                delta, first = rng.stats()["lines"], one[-1]
                if delta > first["lines"]:
                    base = first["base_sha"]
                    kind = "full-reread"
                    kind_reason = "delta %d lines exceeds round 1's %d" % (delta, first["lines"])
                    rng = Range(top, base, head_sha)
    elif args.base:
        base_in = _resolve(top, args.base)
        merge_base = _merge_base(top, base_in, head_commit)
        kind, base = "branch", merge_base
        rng = Range(top, base, head_sha)
    else:
        fb = _resolve(top, fallback_ref)
        merge_base = _merge_base(top, fb, head_commit)
        kind, base = "branch", merge_base
        if args.anchor:
            try:
                a = _resolve(top, args.anchor)
            except _Refuse:
                a = None
            if a is None:
                reason = "anchor %s does not resolve" % _short(args.anchor)
            elif not _is_ancestor(top, a, head_commit):
                reason = "anchor %s is not reachable from head" % a[:12]
            elif _is_ancestor(top, a, fb) and a != merge_base:
                reason = "anchor %s is already behind %s" % (a[:12], fallback_ref)
            else:
                kind, base = "anchor", a
        rng = Range(top, base, head_sha)
    st = rng.stats()
    res = {"ok": True, "command": "review anchor", "kind": kind, "base_sha": rng.base, "head_sha": head_sha,
           "worktree": head_sha is None, "merge_base": merge_base, "fallback_reason": reason,
           "reason": kind_reason}
    res.update(st)
    res["paths"] = _paths(rng.files())
    res["range"] = "%s..%s" % (rng.base, head_sha or "WORKTREE")
    if rng.skipped:
        res["skipped"] = _skipped(rng)
    return res, 0


def _anchor_lines(res):
    if not res["ok"]:
        return ["Error: " + res["error"], "Fix: " + res["fix"]]
    out = ["range %s..%s (%s) · %d files, +%d -%d" % (res["base_sha"][:12], (res["head_sha"] or "WORKTREE")[:12],
                                                     res["kind"], res["files"], res["insertions"], res["deletions"])]
    if res["fallback_reason"]:
        out.append("fallback: " + res["fallback_reason"])
    if res["reason"]:
        out.append("reason: " + res["reason"])
    return out


# --- partition ----------------------------------------------------------------------------

def _glob_forms(g):
    """A glob and every form with a `/**/` collapsed to `/` (so `src/**/x.py` also matches `src/x.py`)."""
    forms, todo = set(), [g]
    while todo:
        cur = todo.pop()
        if cur in forms:
            continue
        forms.add(cur)
        if cur.startswith("**/"):
            todo.append(cur[3:])
        i = cur.find("/**/")
        while i != -1:
            todo.append(cur[:i] + cur[i + 3:])
            i = cur.find("/**/", i + 1)
    return forms


def _glob_hit(path, globs):
    return any(fnmatch.fnmatchcase(path, f) for g in globs for f in _glob_forms(g))


def _run_dir(top, rng):
    return os.path.join(_review_dir(top), "runs", rng.name)


def _paths(files):
    """Sorted, listed paths of a file set (`_shown`: an odd path is listed with `?`)."""
    return sorted(set(_shown(f["path"]) for f in files))


@_refusing("partition")
def cmd_partition(root, args):
    top = _top(root)
    seats, seen = [], set()
    for spec in args.seat:
        name, _, g = spec.partition("=")
        if not SEAT_RE.match(name) or name == "full":
            raise _Refuse("%s is not a valid seat name" % _bound(name),
                          "use 1-41 characters of a-z 0-9 - starting with a letter or digit; `full` is reserved")
        if name in seen:
            raise _Refuse("seat %s is given twice" % name, "name each seat once")
        seen.add(name)
        seats.append((name, [x for x in g.split(",") if x]))
    rng = _make_range(top, args, args.base)
    files = rng.files()
    skipped = rng.skipped
    rd = _run_dir(top, rng)
    os.makedirs(rd, exist_ok=True)

    def emit(name, subset, patch, globs=()):
        paths = _paths(subset)
        notes = ["# not shown: %s (%s)\n" % (_shown(p), why) for p, why in sorted(skipped, key=lambda x: _shown(x[0]))
                 if not globs or _glob_hit(p, globs)]
        d = os.path.join(rd, name)
        _put(os.path.join(d, "diff.patch"), patch.encode("utf-8", "replace"))
        _put(os.path.join(d, "files.txt"), ("".join(p + "\n" for p in paths) + "".join(notes)).encode("utf-8", "replace"))
        return {"name": name, "diff": os.path.join(d, "diff.patch"), "files": os.path.join(d, "files.txt"),
                "file_count": len(paths), "lines": sum(f["ins"] + f["del"] for f in subset)}

    full = emit("full", files, rng.patch)
    full.pop("name")
    out_seats, empty, claimed = [], [], set()
    for name, globs in seats:
        sub = files if not globs else [f for f in files if _glob_hit(f["new"], globs)
                                       or _glob_hit(f["old"], globs)]
        claimed.update(f["path"] for f in sub)
        out_seats.append(emit(name, sub, "".join(f["chunk"] for f in sub), globs))
        if not sub:
            empty.append(name)
    keep = set(["full", "gates.json"] + [n for n, _ in seats])
    for entry in os.listdir(rd):  # earlier seats and strays go; gates.json and writes in flight (dotfiles) stay
        if entry in keep or entry.startswith("."):
            continue
        path = os.path.join(rd, entry)
        if os.path.isdir(path) and not os.path.islink(path):
            shutil.rmtree(path, ignore_errors=True)
        else:
            try:
                os.unlink(path)
            except FileNotFoundError:
                pass
    res = {"ok": True, "command": "review partition", "run_dir": rd, "full": full, "seats": out_seats,
           "empty": empty}
    if seats and all(g for _, g in seats):
        res["unassigned"] = _paths([f for f in files if f["path"] not in claimed])
    if skipped:
        res["skipped"] = _skipped(rng)
    return res, 0


def _partition_lines(res):
    if not res["ok"]:
        return ["Error: " + res["error"], "Fix: " + res["fix"]]
    out = ["run dir: " + res["run_dir"], "full: %d files, %d lines" % (res["full"]["file_count"], res["full"]["lines"])]
    out += ["%s: %d files, %d lines" % (s["name"], s["file_count"], s["lines"]) for s in res["seats"]]
    if res["empty"]:
        out.append("empty: " + ", ".join(res["empty"]))
    if res.get("unassigned"):
        out.append("unassigned: " + ", ".join(res["unassigned"]))
    return out


# --- gates --------------------------------------------------------------------------------

TEST_DIRS = ("tests", "test", "__tests__", "spec")
TEST_NAME = re.compile(r"(?:test_.*\.py|.*_test\.py|.*_test\.go|.*\.test\.(?:js|jsx|ts|tsx)|"
                       r".*\.spec\.(?:js|jsx|ts|tsx)|.*Test\.java|.*_spec\.rb)\Z")
ASSERT_LINE = re.compile(r"\bassert\b|\bexpect\(|\bXCTAssert|\bt\.(?:Error|Fatal)|\brequire\.|\bshould\b")
SKIP_LINE = re.compile(r"\.skip\(|\bxit\(|\bxdescribe\(|@Disabled|@Ignore|#\[ignore\]|\bt\.Skip\(")
EXACT_CALLS = ("assertIs", "assertIsNone", "assertFalse", "assertTrue", "assertRaises", "assertRaisesRegex")
LOOSE_CALLS = ("assertIn", "assertIsNotNone", "assertNotEqual")
MARKERS = ("skip", "skipIf", "skipUnless", "skipTest", "skipif", "xfail", "expectedFailure")
DEP_FILE = re.compile(r"(?:requirements.*\.txt|constraints.*\.txt|pyproject\.toml|Pipfile|package\.json|"
                      r"Cargo\.toml)\Z")


def _is_test_path(path):
    parts = path.split("/")
    return any(d in TEST_DIRS for d in parts[:-1]) or bool(TEST_NAME.match(parts[-1]))


def _hunk_text(f, line, removed=None):
    """(raw lines of the hunk holding head `line`, index of that line within them)."""
    for h in f["hunks"]:
        for i, ln in enumerate(h["lines"]):
            if removed is not None and ln[0] == "-" and removed in ln[1]:
                return h["raw"], i + 1
            if removed is None and ln[0] in "+ " and ln[3] == line:
                return h["raw"], i + 1
    if f["hunks"]:
        return f["hunks"][0]["raw"], 0
    return ["%s %s" % (f["status"], f["path"])], 0


def _evidence(raw, center):
    lines = list(raw)
    if len(lines) > 60:
        start = max(0, min(center - 30, len(lines) - 60))
        lines = lines[start:start + 60]
    return "\n".join(x[:200] for x in _redact_block(lines))  # redact whole lines first: a cut never splits a secret


def _gate_secret(rng, f):
    out = []
    for h in f["hunks"]:
        for i, ln in enumerate(h["lines"]):
            if ln[0] != "+":
                continue
            sec = _secrets(ln[1])
            if not sec:
                continue
            kind = sec[0][0]
            text = rng.head_text(f["path"])
            out.append({"line": ln[3], "anchor": _redact(ln[1].strip()), "evidence": _evidence(h["raw"], i + 1),
                        "summary": "A %s sits on an added line; remove it and rotate the credential." % kind,
                        "symbol": _symbol(f["path"], text, ln[3])})
    return out


def _dotted(n):
    if isinstance(n, ast.Name):
        return n.id
    if isinstance(n, ast.Attribute):
        d = _dotted(n.value)
        return (d + "." if d else "") + n.attr
    if isinstance(n, ast.Call):
        return _dotted(n.func)
    return ""


def _py_index(tree):
    out = {}

    def visit(node, prefix):
        for child in ast.iter_child_nodes(node):
            if isinstance(child, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                q = prefix + child.name
                out[q] = child
                visit(child, q + ".")
            else:
                visit(child, prefix)
    visit(tree, "")
    return out


def _assertions(fn):
    """-> (total, exact, loose) assertion counts of one function."""
    total = exact = loose = 0
    for n in ast.walk(fn):
        if isinstance(n, ast.Assert):
            total += 1
            t = n.test
            if isinstance(t, ast.Compare) and isinstance(t.ops[0], (ast.Eq, ast.Is)):
                exact += 1
            else:
                loose += 1
        elif isinstance(n, ast.Call):
            name = n.func.attr if isinstance(n.func, ast.Attribute) else getattr(n.func, "id", "")
            if name.startswith("assert") or (name == "raises" and _dotted(n.func).endswith("pytest.raises")):
                total += 1
                if name in EXACT_CALLS or name == "raises" or (name.endswith("Equal") and not name.endswith("NotEqual")):
                    exact += 1
                elif name in LOOSE_CALLS or name.startswith(("assertGreater", "assertLess")):
                    loose += 1
    return total, exact, loose


def _markers(node):
    n = 0
    for d in getattr(node, "decorator_list", []):
        if _dotted(d).split(".")[-1] in MARKERS:
            n += 1
    if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
        for c in ast.walk(node):
            if isinstance(c, ast.Call) and _dotted(c.func).split(".")[-1] in MARKERS:
                n += 1
    return n


def _imports(tree):
    """local name -> dotted origin."""
    out = {}
    for n in ast.walk(tree):
        if isinstance(n, ast.ImportFrom):
            for a in n.names:
                out[a.asname or a.name] = (n.module or "") + "." + a.name
        elif isinstance(n, ast.Import):
            for a in n.names:
                out[a.asname or a.name.split(".")[0]] = a.name
    return out


def _is_patch(func):
    d = _dotted(func)
    last = d.split(".")
    return last[-1] == "patch" or last[-2:] == ["patch", "object"]


def _mocks(node, stem, imports):
    """Count of patches applied in `node` (decorators, and body for functions) aimed at module `stem`."""
    calls = [d for d in getattr(node, "decorator_list", []) if isinstance(d, ast.Call)]
    if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
        calls += [c for c in ast.walk(node) if isinstance(c, ast.Call)]
    n = 0
    for c in calls:
        if not _is_patch(c.func) or not c.args:
            continue
        a0 = c.args[0]
        if isinstance(a0, ast.Constant) and isinstance(a0.value, str):
            if stem in a0.value.split("."):
                n += 1
        elif _dotted(c.func).endswith("patch.object"):
            first = _dotted(a0).split(".")[0]
            origin = imports.get(first, first)
            if stem in origin.split("."):
                n += 1
    return n


def _py_test_findings(rng, f):
    """AST rules for one Python test file; None when either side does not parse."""
    head = rng.head_text(f["path"])
    base = rng.base_text(f["old"]) if f["status"] != "A" else ""
    try:
        ht = ast.parse(head or "")
        bt = ast.parse(base or "")
    except (SyntaxError, ValueError, RecursionError):
        return None
    hi, bi = _py_index(ht), _py_index(bt)
    stem = os.path.basename(f["path"])[:-3]
    stem = re.sub(r"^test_|_test$", "", stem)
    imports = _imports(ht)
    out = []

    def tests(idx):
        return [q for q, n in idx.items() if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef))
                and n.name.startswith("test")]
    bt_names, ht_names = tests(bi), tests(hi)
    if len(ht_names) < len(bt_names):
        for q in bt_names:
            if q not in hi:
                raw, c = _hunk_text(f, 0, removed="def " + q.split(".")[-1])
                ln = next((x[3] for h in f["hunks"] for x in h["lines"]
                           if x[0] == "-" and ("def " + q.split(".")[-1]) in x[1]), 1)
                out.append({"line": max(ln, 1), "anchor": "removed " + q, "symbol": q.split(".")[-1],
                            "evidence": _evidence(raw, c),
                            "summary": "Test %s was removed and the file now has fewer tests (%d to %d)."
                                       % (q, len(bt_names), len(ht_names))})
    for q in ht_names:
        if q not in bi:
            continue
        a, b = _assertions(bi[q]), _assertions(hi[q])
        what = None
        if b[0] < a[0]:
            what = "%s has fewer assertions than before (%d to %d)." % (q, a[0], b[0])
        elif b[1] < a[1] and b[2] > a[2]:
            what = "%s replaced an exact assertion with a looser one." % q
        if what:
            ln = hi[q].lineno
            raw, c = _hunk_text(f, ln)
            out.append({"line": ln, "anchor": "assertions in " + q, "symbol": q.split(".")[-1], "summary": what,
                        "evidence": _evidence(raw, c)})
    for q, node in hi.items():
        if _markers(node) > (_markers(bi[q]) if q in bi else 0):
            raw, c = _hunk_text(f, node.lineno)
            out.append({"line": node.lineno, "anchor": "skip marker on " + q, "symbol": node.name,
                        "evidence": _evidence(raw, c),
                        "summary": "A skip or expected-failure marker was added to %s." % q})
        elif q in bi and isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name.startswith("test") \
                and _mocks(node, stem, imports) > _mocks(bi[q], stem, _imports(bt)):
            raw, c = _hunk_text(f, node.lineno)
            out.append({"line": node.lineno, "anchor": "mock in " + q, "symbol": node.name,
                        "evidence": _evidence(raw, c),
                        "summary": "%s now mocks a symbol of %s, the module this file tests." % (q, stem)})
    return out


def _line_test_findings(f):
    removed = added = 0
    first = None
    out = []
    for h in f["hunks"]:
        for i, ln in enumerate(h["lines"]):
            if ln[0] == "-" and ASSERT_LINE.search(ln[1]):
                removed += 1
                first = first or (h, i, ln)
            elif ln[0] == "+" and ASSERT_LINE.search(ln[1]):
                added += 1
            if ln[0] == "+" and SKIP_LINE.search(ln[1]):
                out.append({"line": ln[3], "anchor": _redact(ln[1].strip()), "evidence": _evidence(h["raw"], i + 1),
                            "symbol": "", "summary": "A skip marker was added to a test."})
    if removed > added and first:
        h, i, ln = first
        out.append({"line": max(ln[3], 1), "anchor": "assertions removed", "symbol": "",
                    "evidence": _evidence(h["raw"], i + 1),
                    "summary": "The file has fewer assertion lines than before (%d removed, %d added)."
                               % (removed, added)})
    return out


def _gate_test(rng, f):
    if not _is_test_path(f["path"]):
        return []
    if f["status"] == "D":
        return [{"line": 0, "anchor": "file deleted", "symbol": "", "evidence": "D " + f["path"],
                 "summary": "The test file was deleted."}]
    if f["binary"] or not f["hunks"]:
        return []
    if f["path"].endswith(".py"):
        res = _py_test_findings(rng, f)
        if res is not None:
            return res
    return _line_test_findings(f)


# dependency gate

PEP_STR = re.compile(r"""["']([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*((?:===|==|~=|>=|<=|>|<|!=|@)[^"']*)["']""")
EXACT_PIN = re.compile(r"===?\s*[A-Za-z0-9][A-Za-z0-9.!+_-]*\Z")
SEMVER = re.compile(r"=?\s*v?\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.+-]+)?\Z")
FULL_SHA = re.compile(r"[0-9a-f]{40,64}(?:[#&\s]|\Z)")


def _pkg(name):
    return re.sub(r"[-_.]+", "-", name.lower())


def _exact_pep(spec):
    spec = spec.split(";")[0].strip().rstrip("\\").strip()
    if spec.startswith("@"):
        url = spec[1:].strip()
        return bool(re.search(r"@" + FULL_SHA.pattern, url)) if "git+" in url else True
    return bool(EXACT_PIN.match(spec)) and "*" not in spec


def _deps_requirements(text):
    out = {}
    for i, raw in enumerate(text.splitlines(), 1):
        line = re.split(r"\s#", raw)[0].strip()
        if not line or line.startswith(("#", "-")):
            continue
        m = re.match(r"([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*(.*)", line)
        if m:
            out.setdefault(_pkg(m.group(1)), []).append((_exact_pep(m.group(2)) if m.group(2) else False,
                                                        m.group(2).strip(), i))
    return out


def _deps_pyproject(text):
    out, section = {}, ""
    for i, raw in enumerate(text.splitlines(), 1):
        s = raw.strip()
        if s.startswith("["):
            section = s
            continue
        if re.match(r"\[tool\.poetry\.(?:group\.[\w-]+\.)?(?:dev-)?dependencies\]\Z", section):
            m = re.match(r"([A-Za-z0-9._-]+)\s*=\s*(?:\"([^\"]*)\"|\{.*version\s*=\s*\"([^\"]*)\")", s)
            if m and m.group(1).lower() != "python":
                spec = m.group(2) if m.group(2) is not None else m.group(3)
                out.setdefault(_pkg(m.group(1)), []).append(
                    (spec.startswith("==") or bool(re.match(r"\d+(?:\.\d+)*\Z", spec)), spec, i))
            continue
        for m in PEP_STR.finditer(raw):
            out.setdefault(_pkg(m.group(1)), []).append((_exact_pep(m.group(2)), m.group(2).strip(), i))
    return out


def _deps_package_json(text):
    try:
        data = json.loads(text)
    except ValueError:
        return {}
    out = {}
    lines = text.splitlines()
    if not isinstance(data, dict):
        return out
    for sec in ("dependencies", "devDependencies", "peerDependencies", "optionalDependencies"):
        for name, spec in (data.get(sec) or {}).items() if isinstance(data.get(sec), dict) else []:
            if not isinstance(spec, str):
                continue
            exact = bool(SEMVER.match(spec.strip())) or bool(re.search(r"#" + FULL_SHA.pattern, spec))
            ln = next((i for i, x in enumerate(lines, 1) if '"%s"' % name in x), 0)
            out.setdefault((sec, name), []).append((exact, spec, ln))
    return out


def _deps_cargo(text):
    out, section, table, cur = {}, "", None, {}
    deps = {}

    def commit(name, d):
        if "version" in d:
            exact = d["version"].startswith("=") and "," not in d["version"]
            deps.setdefault(name, []).append((exact, d["version"], d["line"]))
        elif "git" in d:
            exact = bool(re.fullmatch(r"[0-9a-f]{40,64}", d.get("rev", "")))
            deps.setdefault(name, []).append((exact, "git " + (d.get("rev") or d.get("branch") or ""), d["line"]))

    for i, raw in enumerate(text.splitlines(), 1):
        s = raw.split(" #")[0].strip()
        m = re.match(r"\[(.+)\]\Z", s)
        if m:
            if table:
                commit(table, cur)
            section, table, cur = m.group(1), None, {}
            t = re.match(r"(?:.*\.)?(?:dev-|build-)?dependencies\.([A-Za-z0-9_-]+)\Z", section)
            if t:
                table, cur = t.group(1), {"line": i}
            continue
        if table:
            kv = re.match(r"(version|rev|git|branch)\s*=\s*\"([^\"]*)\"", s)
            if kv:
                cur[kv.group(1)] = kv.group(2)
            continue
        if re.search(r"(?:^|\.)(?:dev-|build-)?dependencies\Z", section):
            kv = re.match(r"([A-Za-z0-9_-]+)\s*=\s*(.*)", s)
            if not kv:
                continue
            body, d = kv.group(2), {"line": i}
            if body.startswith('"'):
                d["version"] = body.strip('"')
            else:
                for key in ("version", "rev", "git", "branch"):
                    mm = re.search(r"\b%s\s*=\s*\"([^\"]*)\"" % key, body)
                    if mm:
                        d[key] = mm.group(1)
            commit(kv.group(1), d)
    if table:
        commit(table, cur)
    return deps


def _deps(path, text):
    base = os.path.basename(path)
    if base == "package.json":
        return _deps_package_json(text)
    if base == "Cargo.toml":
        return _deps_cargo(text)
    if base == "pyproject.toml" or base == "Pipfile":
        return _deps_pyproject(text)
    return _deps_requirements(text)


def _gate_dependency(rng, f):
    if not DEP_FILE.match(os.path.basename(f["path"])) or f["status"] == "D" or f["binary"]:
        return []
    head = rng.head_text(f["path"])
    base = rng.base_text(f["old"]) if f["status"] != "A" else None
    if not head or not base:
        return []
    be, he = _deps(f["path"], base), _deps(f["path"], head)
    hl = head.splitlines()
    out = []
    for name, entries in be.items():
        for idx, (exact, spec, _) in enumerate(entries):
            if not exact or name not in he or idx >= len(he[name]):
                continue
            hexact, hspec, hline = he[name][idx]
            if hexact:
                continue
            label = name[1] if isinstance(name, tuple) else name
            h_raw, c = _hunk_text(f, hline)
            out.append({"line": hline, "anchor": _redact(hl[hline - 1].strip() if 0 < hline <= len(hl) else label),
                        "symbol": "", "evidence": _evidence(h_raw, c),
                        "summary": "%s was an exact pin (%s) and is now %s." % (
                            _clip(_redact(label), 60), _clip(_redact(spec or "exact"), 40),
                            _clip(_redact(hspec or "unpinned"), 40))})
    return out


def _gate_agent_config(rng, f):
    if not (AGENT_CONFIG.search(f["new"]) or AGENT_CONFIG.search(f["old"])):
        return []
    word = {"A": "added", "M": "modified", "D": "deleted", "R": "renamed", "T": "modified"}.get(f["status"], "changed")
    first = next((ln[3] for h in f["hunks"] for ln in h["lines"] if ln[0] == "+"), 1)
    raw, c = _hunk_text(f, first)
    return [{"line": 0 if f["status"] == "D" else first, "anchor": "%s %s" % (word, f["path"]), "symbol": "",
             "evidence": _evidence(raw, c),
             "summary": "Agent configuration was %s; review it as code that steers an agent." % word}]


GATES = (("secret", _gate_secret), ("test-weakened", _gate_test), ("dependency-loosened", _gate_dependency),
         ("agent-config", _gate_agent_config))


@_refusing("gates")
def cmd_gates(root, args):
    top = _top(root)
    rng = _make_range(top, args, args.base)
    findings = []
    for f in rng.files():
        shown = _shown(f["path"])
        for gate, fn in GATES:
            for item in fn(rng, f):
                cls = GATE_CLASS[gate]
                findings.append({
                    "id": "G%d" % (len(findings) + 1), "gate": gate, "class": cls,
                    "severity": "block" if gate == "secret" else "warn", "file": shown, "line": item["line"],
                    "summary": _redact(item["summary"]), "evidence": item["evidence"], "source": "gate",
                    "symbol": item["symbol"], "anchor": _redact(item["anchor"]),
                    "fingerprint": fingerprint(shown, item["symbol"], cls, _redact(item["anchor"]))})
    counts = {}
    for f in findings:
        counts[f["gate"]] = counts.get(f["gate"], 0) + 1
    rd = _run_dir(top, rng)
    blocked = any(f["severity"] == "block" for f in findings)
    res = {"ok": not blocked, "command": "review gates", "findings": findings, "counts": counts, "run_dir": rd}
    if rng.skipped:
        res["skipped"] = _skipped(rng)
    _write_json(os.path.join(rd, "gates.json"), res)
    return res, 1 if blocked else 0


def _gates_lines(res):
    if "error" in res:
        return ["Error: " + res["error"], "Fix: " + res["fix"]]
    out = ["[%s] %s:%d %s — %s" % (f["severity"], f["file"], f["line"], f["gate"], f["summary"])
           for f in res["findings"]]
    tally = ", ".join("%s %d" % kv for kv in sorted(res["counts"].items()))
    return out + ["%d finding(s)%s" % (len(res["findings"]), ": " + tally if tally else "")]


# --- dedup, add, ledger ---------------------------------------------------------------------

@_refusing("dedup")
def cmd_dedup(root, args):
    top = _top(root)
    good, rejected = _normalise_all(_read_findings(args.findings)[0], _text_of(top, args))
    merged = _dedup(good)
    return {"ok": True, "command": "review dedup", "findings": merged, "merged": len(good) - len(merged),
            "rejected": rejected}, 0


def _finding_line(r):
    sev = r["severity"] or "ungraded"
    return "[%s] %s:%d — %s (%s)" % (sev, r["file"], r["line"], _bound(r["summary"]), ", ".join(r["sources"]))


@_refusing("add")
def cmd_add(root, args):
    _cap(args.call, args.round)
    top = _top(root)
    recs, gate_batch = _read_findings(args.findings)
    key = _key(top, args.ledger)
    good, rejected = _normalise_all(recs, _text_of(top, args))
    batch = _dedup(good)
    path, led = _read_ledger(top, key)
    added, merged, persistent, oscillating = _apply(led, batch, args.call, args.round)
    if gate_batch and [args.call, args.round] not in led.setdefault("gate_rounds", []):
        led["gate_rounds"].append([args.call, args.round])
    if args.base:
        rng = _make_range(top, args, args.base)
        led["rounds"] = [r for r in led["rounds"] if (r.get("call"), r.get("round")) != (args.call, args.round)]
        led["rounds"].append({"call": args.call, "round": args.round, "base_sha": rng.base, "head_sha": rng.head,
                              "lines": rng.stats()["lines"]})
    _write_json(path, led)
    return {"ok": True, "command": "review add", "ledger": path, "added": added, "merged": merged,
            "persistent": persistent, "oscillating": oscillating, "rejected": rejected}, 0


def _unknown(fp):
    return _Refuse("unknown fingerprint %s" % re.sub(r"[^0-9A-Za-z=_-]", "?", fp)[:40],
                   "list fingerprints with review ledger")


@_refusing("ledger")
def cmd_ledger(root, args):
    top = _top(root)
    key = _key(top, args.ledger)
    path, led = _read_ledger(top, key)
    if args.reset:
        if os.path.exists(path):
            os.unlink(path)
        led = {"v": 1, "key": key, "findings": {}, "rounds": []}
    else:
        grades = []
        for g in args.grade:
            fp, _, sev = g.partition("=")
            if sev not in SEVERITIES:
                raise _Refuse("%s is not a severity" % _bound(sev), "use block, high, warn or suggest")
            grades.append((fp, sev))
        for fp in [g[0] for g in grades] + args.defer + args.drop:
            if fp not in led["findings"]:
                raise _unknown(fp)
        for fp in args.drop:
            if "gate" in led["findings"][fp]["sources"]:
                raise _Refuse("%s is a gate finding and cannot be dropped" % fp,
                              "defer it with --defer, or fix what the gate found")
        for fp, sev in grades:
            rec = led["findings"][fp]
            rec["severity"], rec["graded"] = sev, True
            _floor(rec)
        for fp in args.defer:
            led["findings"][fp]["status"] = "deferred"
        for fp in args.drop:
            led["findings"][fp]["status"] = "dropped"
        if grades or args.defer or args.drop:
            _write_json(path, led)
    return {"ok": True, "command": "review ledger", "ledger": path, "findings": list(led["findings"].values()),
            "rounds": led["rounds"]}, 0


def _ledger_lines(res):
    if "error" in res:
        return ["Error: " + res["error"], "Fix: " + res["fix"]]
    out = ["%s [%s] %s:%d — %s" % (r["fingerprint"], r["status"] + "/" + (r["severity"] or "ungraded"), r["file"],
                                   r["line"], _bound(r["summary"])) for r in res["findings"]]
    return out + ["%d finding(s) in %s" % (len(res["findings"]), res["ledger"])]


# --- verdict ------------------------------------------------------------------------------

def _src(spec):
    name, eq, rest = spec.partition("=")
    if not NAME_RE.match(name) or not eq or not (rest == "ran" or rest.startswith("skipped:")):
        raise argparse.ArgumentTypeError("expected NAME=ran or NAME=skipped:<reason>")
    return {"name": name, "ran": rest == "ran", "reason": None if rest == "ran" else rest[len("skipped:"):]}


def _runs(items):
    return {"configured": len(items), "ran": sum(1 for i in items if i["ran"]),
            "skipped": [{"name": i["name"], "reason": i["reason"]} for i in items if not i["ran"]]}


def _run_text(items):
    return ["%s ran" % i["name"] if i["ran"] else "%s skipped: %s" % (i["name"], _bound(i["reason"]))
            for i in items]


def _write_plan(root, top, led, args, verdict):
    rec = next((r for r in led["rounds"] if (r.get("call"), r.get("round")) == (args.call, args.round)), {})
    head = rec.get("head_sha") or state.git(top, "rev-parse", "HEAD").stdout.strip() or None
    stranded = []
    if verdict == "Approve":
        g = worktree.graph(root, args.plan)
        stranded = brief._scan(root, g)["stranded"] if g["ok"] else []
    return plan_mod.review_write(root, args.plan, verdict, head, args.round >= 2, stranded)


@_refusing("verdict")
def cmd_verdict(root, args):
    top = _top(root)
    key = _key(top, args.ledger)
    path, led = _read_ledger(top, key)
    fixed = _close_round(led, args.call, args.round)
    if fixed:
        _write_json(path, led)
    mine = [r for r in led["findings"].values() if r["last_round"][0] == args.call]
    gating = [r for r in mine if r["status"] in ("open", "oscillating") and r["actionable"]]
    counts = {s: sum(1 for r in gating if r["severity"] == s) for s in SEVERITIES}
    counts["ungraded"] = sum(1 for r in gating if r["severity"] is None)
    counts["deferred"] = sum(1 for r in mine if r["status"] == "deferred")
    counts["dropped"] = sum(1 for r in mine if r["status"] == "dropped")
    counts["oscillating"] = sum(1 for r in gating if r["status"] == "oscillating")
    by_source = {}
    for r in gating:
        for s in r["sources"]:
            by_source[s] = by_source.get(s, 0) + 1
    counts["by_source"] = by_source
    reasons = []
    if counts["block"]:
        verdict = "Request Changes"
        reasons.append("%d finding(s) at block" % counts["block"])
    else:
        verdict = "Approve"
    soft = counts["high"] + counts["warn"] + counts["ungraded"]
    needs = []
    if soft:
        needs.append("%d finding(s) at high or warn%s" % (
            soft, " (%d ungraded, counted at warn)" % counts["ungraded"] if counts["ungraded"] else ""))
    if args.gate == "red":
        needs.append("a deterministic gate is red")
    if args.convergence == "unconverged":
        needs.append("the review did not converge")
    if args.sources_completed == 0:
        needs.append("no review source completed")
    if needs:
        reasons += needs
        if verdict == "Approve":
            verdict = "Needs Work"
    if not reasons:
        reasons = ["no gating findings"]
    adv, fin = _runs(args.adversary), (_runs(args.finder) if args.finder else None)
    tagged = args.tier in TAG_TIERS
    order = sorted(gating, key=lambda r: (-(RANK[r["severity"]] or 2), r["file"], r["line"]))
    report = ["Verdict: %s (%s)" % (verdict, "; ".join(reasons)),
              "Findings: block %d · high %d · warn %d · suggest %d · ungraded %d · deferred %d" % (
                  counts["block"], counts["high"], counts["warn"], counts["suggest"], counts["ungraded"],
                  counts["deferred"]),
              "Gate: %s · Convergence: %s · Sources completed: %d" % (args.gate, args.convergence,
                                                                    args.sources_completed),
              "Finder: " + ("; ".join(_run_text(args.finder)) if args.finder else "none"),
              "Adversary: %d of %d ran%s" % (adv["ran"], adv["configured"],
                                             "".join("; " + _run_text([i])[0] for i in args.adversary
                                                     if not i["ran"]))]
    osc = [r for r in gating if r["status"] == "oscillating"]
    if osc:
        report.append("Oscillating: " + " ".join("%s %s:%d" % (r["fingerprint"], r["file"], r["line"]) for r in osc))
    for r in order:
        sev = r["severity"] or "ungraded"
        report.append("- %s%s:%d — %s (%s)" % ("[%s] " % sev if tagged else "", r["file"], r["line"],
                                              _bound(r["summary"]), ", ".join(r["sources"])))
    out = {"ok": True, "command": "review verdict", "verdict": verdict, "reasons": reasons, "counts": counts,
           "fixed": fixed, "adversary": adv, "finder": fin, "report": report}
    if args.plan:
        out["plan"] = _write_plan(root, top, led, args, verdict)
        w = out["plan"]
        report.append("Plan: %s %s -> %s%s" % (w["plan"], w["from"], w["to"], " (%s)" % "; ".join(
            w["wrote"] + ([w["note"]] if w["note"] else [])) if w["wrote"] or w["note"] else ""))
    return out, 0


# --- cli ------------------------------------------------------------------------------------

def _lines(verb, res):
    if "error" in res:
        return ["Error: " + res["error"], "Fix: " + res["fix"]]
    if verb == "anchor":
        return _anchor_lines(res)
    if verb == "partition":
        return _partition_lines(res)
    if verb == "gates":
        return _gates_lines(res)
    if verb == "dedup":
        return [_finding_line(r) for r in res["findings"]] + [
            "%d finding(s), %d merged, %d rejected" % (len(res["findings"]), res["merged"], len(res["rejected"]))]
    if verb == "add":
        return ["added %d, merged %d, persistent %d, oscillating %d, rejected %d" % (
            len(res["added"]), len(res["merged"]), len(res["persistent"]), len(res["oscillating"]),
            len(res["rejected"])), "ledger: " + res["ledger"]]
    if verb == "ledger":
        return _ledger_lines(res)
    return res["report"]


def _cli(args, root):
    verb = args.review_cmd
    res, code = {"anchor": cmd_anchor, "partition": cmd_partition, "gates": cmd_gates, "dedup": cmd_dedup,
                 "add": cmd_add, "ledger": cmd_ledger, "verdict": cmd_verdict}[verb](root, args)
    return res, _lines(verb, res), code


def register(sub):
    p = sub.add_parser("review", help="review range, seat inputs, deterministic gates, finding ledger, verdict")
    g = p.add_subparsers(dest="review_cmd", required=True)
    for verb in VERBS:
        v = g.add_parser(verb)
        v.add_argument("--json", action="store_true")
        if verb in ("anchor", "partition", "gates", "dedup", "add"):
            grp = v.add_mutually_exclusive_group()
            grp.add_argument("--head")
            grp.add_argument("--worktree", action="store_true")
        if verb == "anchor":
            v.add_argument("--base")
            v.add_argument("--anchor")
            v.add_argument("--fallback")
            v.add_argument("--fix-round", action="store_true")
            v.add_argument("--ledger")
            v.add_argument("--call", type=int)
        elif verb == "partition":
            v.add_argument("--base", required=True)
            v.add_argument("--seat", action="append", default=[])
        elif verb == "gates":
            v.add_argument("--base", required=True)
        elif verb == "dedup":
            v.add_argument("--findings", required=True)
        elif verb == "add":
            v.add_argument("--ledger")
            v.add_argument("--call", type=int, required=True)
            v.add_argument("--round", type=int, required=True)
            v.add_argument("--findings", required=True)
            v.add_argument("--base")
        elif verb == "ledger":
            v.add_argument("--ledger")
            v.add_argument("--grade", action="append", default=[])
            v.add_argument("--defer", action="append", default=[])
            v.add_argument("--drop", action="append", default=[])
            v.add_argument("--reset", action="store_true")
        else:
            v.add_argument("--ledger")
            v.add_argument("--call", type=int, required=True)
            v.add_argument("--round", type=int, required=True)
            v.add_argument("--tier", choices=TIERS)
            v.add_argument("--gate", choices=("green", "red", "none"), default="none")
            v.add_argument("--convergence", choices=("converged", "unconverged", "none"), default="none")
            v.add_argument("--sources-completed", type=int, default=1)
            v.add_argument("--adversary", action="append", default=[], type=_src)
            v.add_argument("--finder", action="append", default=[], type=_src)
            v.add_argument("--plan")
        v.set_defaults(func=_cli)


def selftest():
    failures = []
    a = fingerprint("f.py", "fn", "test", "  Return   X ")
    if a != fingerprint("f.py", "fn", "test", "return x") or a == fingerprint("f.py", "fn", "docs", "return x"):
        failures.append("review: the fingerprint ignores whitespace and case and keys on the class")
    one, two = ("def f():\n    return 1\n", "# a\n# b\ndef f():\n    return 1\n")
    r1, _ = _norm_finding({"file": "a.py", "line": 2, "summary": "s"}, lambda p: one)
    r2, _ = _norm_finding({"file": "a.py", "line": 4, "summary": "s"}, lambda p: two)
    if not (r1 and r2 and r1["symbol"] == "f" and r1["fingerprint"] == r2["fingerprint"]):
        failures.append("review: the fingerprint survives a line shift")
    echo = _bound('p"q\x07' + "x" * 300)
    if not (echo.startswith('"p\'q') and echo.endswith('…"') and len(echo) == 123 and "\x07" not in echo):
        failures.append("review: the echo bound")
    if ref_ok("-x") or ref_ok("a..b") or ref_ok("") or not ref_ok("feature/x-1"):
        failures.append("review: the ref check")
    if _redact("k = '" + "AKIA" + "QWERTYUIOPASDF12'") != "k = 'AKIA…'":
        failures.append("review: a secret shape is redacted to 4 characters")
    return failures


if __name__ == "__main__":
    sys.exit("run through hex.py review")
