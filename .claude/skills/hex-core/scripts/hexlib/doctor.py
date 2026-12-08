"""doctor: health report for unattended use, and `--fix` for the two project files (adr_0025 decision 12).

Without `--fix` it reads settings files, runs `git --version` and the forge's read-only queries,
and writes nothing. `--fix` writes into the PROJECT only, never a home directory (below).

Checks (each {"id", "status": "ok"|"warn"|"fail"|"unknown", "detail"}), in this order:
    sandbox      Claude Code sandbox state from the first settings file that sets
                 `sandbox.enabled`, in precedence order: <root>/.claude/settings.local.json,
                 <root>/.claude/settings.json, ~/.claude/settings.json. false -> warn, none
                 sets it -> unknown ("not discoverable"). Unreadable JSON -> unknown naming
                 the file. The detail also says whether `bwrap` is on PATH (n/a off Linux).
                 true -> ok, except warn when (a) Linux without bwrap (Claude Code cannot start
                 the sandbox and runs unsandboxed unless failIfUnavailable is set), or (b) no
                 settings file's `sandbox.excludedCommands` holds `python3 <abs>/hex.py *`
                 (git writes under .git/worktrees fail inside the sandbox; the spine must run
                 outside it; the warning names the exact line to add).
    git-version  `git --version` against CVE-2026-111760, fixed in 2.56.1 and in
                 backports: version >= 2.56.1 -> ok; 2.56.0 -> fail; an older line ->
                 unknown ("unknown backport": never guess a backport); a vendor suffix
                 such as "(Apple Git-154)" -> unknown; git missing -> fail.
    forge-merge  forge.can_merge(): "no" -> ok (the login cannot merge: the forge-side
                 control holds), "yes" -> warn (the login can merge; protect the trunk),
                 "unknown" or no forge -> unknown.
    allow-rule   whether the exact-path allow rule (below) is present in any of the three
                 settings files' permissions.allow -> ok, else warn.
    unattended   `Workflow(hex-drive)` absent from every settings file's permissions.allow ->
                 warn, else ok. The detail always adds that an unattended run also needs allow
                 rules for the project's own test and build commands, which doctor cannot know
                 (step agents commit through the spine, so no git rule is needed).
    ignore-local     the worktree home, and the retro inbox when the retro home exists, are
                 ignored (the two paths memory.md > Version control says git ignores). One
                 `git check-ignore -q` probe each, on a path that does not exist and is never
                 created. Both ignored -> ok; one not ignored -> warn naming it; git exit 128
                 (not a repository, git error) -> unknown, never ok.
    ignore-versioned  no versioned home is ignored: the directory of hex.md, the plans, adrs,
                 research, discussions, goals and specs homes, the retro `ledger/`,
                 `.agents/workers/` and `.agents/workflows/`. One probe per home, named like
                 its artifacts (`hex-probe.md`; `hex-probe.json` in the ledger). `-q` decides;
                 `-v` only names the `<source>:<line>:<pattern>` of a hit. Hit -> warn listing
                 each home with its source; 128 -> unknown; clean -> ok.
    pointers     each `hex.md > Pointers` row whose value names a path in backticks (a token
                 with a `/` or ending `.md`, no spaces, no glob or placeholder, no `:`; a
                 trailing `#anchor` is cut) resolves to an existing path under the project
                 root; a missing one -> warn naming the row and its line. Rows naming no path
                 (and a slash command such as `/hex-discuss`, and the transient Worktrees row)
                 are skipped. No hex.md -> ok ("nothing to check").
    driver       the source `hex-core/workflows/drive.js` against <root>/.claude/workflows/hex-drive.js:
                 no source in this hex-core -> unknown; copy missing -> warn (run `doctor --fix`);
                 SHA-256 differs -> warn ("stale"); equal -> ok.
    rewrite-hook any settings file's `hooks.PreToolUse` entry whose matcher is absent, empty, `*`
                 or matches "Bash" (an `|` alternative or a regex), and which holds a hook without
                 the key `com.grimoire.managed` -> warn naming the file and the command (cut to
                 80 chars): if it rewrites commands, permission rules must name the rewritten
                 form. Otherwise ok. Unreadable files are skipped (`sandbox` reports them).
    guard        armed when a grim-managed dispatcher entry (`"com.grimoire.managed":
                 "hook-dispatcher"`, command `<dir>/grim-hook <client> <Event> <root-token>`)
                 exists in <root>/.claude/settings.local.json (project scope) or
                 ~/.claude/settings.json (global), and `<dir>/dispatch.json` (at most 1 MiB) has
                 roots[<token>].hooks[*].artifact == "hex-guard" -> ok naming the scope. Anything
                 else -> unknown: grim's other clients and scopes cannot be read from here.
    finder       the resolved `finder` (config.md): `none` -> ok ("no finder configured: the panel
                 runs"); else the skill name and its `high` and `xhigh` argument strings, and
                 whether a skill directory of that name exists under <root>/.claude/skills/ or
                 ~/.claude/skills/ -> ok, else warn "not found on disk (it may be a client
                 built-in)". Never fail: a client's built-in skill has no file. Read-only,
                 also under --fix.
    adversary    the resolved `adversary`: unset -> ok (the contract's per-tier default),
                 `none` -> ok; else each name in order (the fallback order below tier `max`),
                 each with the same on-disk lookup; any name not found -> warn, never fail.
                 A name that is not a plain token (letters, digits, `_ . : -`, not `.` or `..`) is not looked up.

The rule doctor writes:
    Bash(python3 <absolute path of this hex.py> *)
    No wildcard before the script name: a wildcard would also run a copy inside a
    checked-out pull request. The path is the resolved absolute path of the running
    hex.py (Path(__file__).resolve().parents[1] / "hex.py").

Functions
    git_version_status(text) -> {"status", "detail", "version": [maj, min, patch] or None}
    driver_source() -> Path of hex-core/workflows/drive.js (it may not exist)
    doctor(root, fix=False) -> {"ok": no check is "fail" and, with fix, nothing refused,
                                "command": "doctor", "checks": [...],
                                "would_write": {"allow_rule": str, "files": [settings path]},
                                "missing_permissions": [...],
                                "fix": None, or with fix {"written": [paths], "unchanged": [paths],
                                                          "refused": None or "<reason>"},
                                "guard": {"state": "armed"|"unknown", "scope": "project"|"global"|None,
                                          "detail": str}}
    The checks are computed after the fix, so they show the new state.
    "would_write"."files" is [<root>/.claude/settings.local.json], the uncommitted project file.
    The forge-merge check treats an exception from forge.detect / forge.can_merge as unknown.
    A settings file that is not a JSON object counts as unreadable.

--fix (writes only under <root>/.claude/; every target's resolved path must lie inside the project
root, so a symlink leading out is refused; a refusal writes nothing at all)
    1. <root>/.claude/settings.local.json: atomic JSON merge (temp file in the same directory,
       os.replace; indent=2, trailing newline; `.claude/` is created when missing). Existing
       content is kept as data; the allow rule is added to permissions.allow only when absent
       (the legacy `:*` form counts as present). A file that is not valid JSON, not an object,
       with `permissions` not an object or `allow` not a list is refused, naming file and reason.
    2. <root>/.claude/workflows/hex-drive.js: copied atomically from driver_source() when that
       exists and the copy is missing or differs by SHA-256. No source: nothing to copy.

CLI
    hex.py doctor [--json]          exit 1 when any check fails, else 0
    hex.py doctor --fix [--json]    writes as above and lists each written path; exit 0 when nothing
                                    was refused and no check fails, else 1
"""

import hashlib
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from . import config, forge, state

FIXED_IN = (2, 56, 1)
CVE = "CVE-2026-111760"
UNATTENDED = ("Workflow(hex-drive)",)
MANAGED = "com.grimoire.managed"
DRIVER_REL = ".claude/workflows/hex-drive.js"
MAX_DISPATCH = 1 << 20
PROBE = "hex-probe"
# shortcut: workers and workflows homes are the defaults; a project that moves them via project
# context is not probed there. Upgrade when a Pointers row names them.
FIXED_VERSIONED = (".agents/workers", ".agents/workflows")
VERSION_RE = re.compile(r"^git version (\d+)\.(\d+)\.(\d+)(.*)$")


def spine_path():
    return Path(__file__).resolve().parents[1] / "hex.py"


def allow_rule():
    return "Bash(python3 %s *)" % spine_path()


def driver_source():
    return Path(__file__).resolve().parents[2] / "workflows" / "drive.js"


def _check(cid, status, detail):
    return {"id": cid, "status": status, "detail": detail}


def git_version_status(text):
    m = VERSION_RE.match(text.strip())
    if not m:
        return {"status": "unknown", "detail": "cannot parse %r" % text.strip(), "version": None}
    ver = [int(m.group(i)) for i in (1, 2, 3)]
    fixed = ".".join(map(str, FIXED_IN))
    # Git for Windows builds upstream git under its own suffix: the base version decides.
    if m.group(4).strip() and not re.fullmatch(r"\.windows\.\d+", m.group(4).strip()):
        return {"status": "unknown", "version": ver,
                "detail": "vendor build %r: cannot tell whether %s is fixed (needs %s or a backport)"
                          % (text.strip(), CVE, fixed)}
    if tuple(ver) >= FIXED_IN:
        return {"status": "ok", "detail": "%s is fixed in %s" % (CVE, fixed), "version": ver}
    if tuple(ver[:2]) == FIXED_IN[:2]:
        return {"status": "fail", "version": ver, "detail": "%s: %s is vulnerable to %s (fixed in %s)"
                                                            % (text.strip(), ".".join(map(str, ver)), CVE, fixed)}
    return {"status": "unknown", "version": ver,
            "detail": "unknown backport: %s is an older line than %s; check your distribution for a %s fix"
                      % (".".join(map(str, ver)), fixed, CVE)}


def _settings_files(root):
    home = Path(os.path.expanduser("~"))
    out = []
    for p in (Path(root) / ".claude" / "settings.local.json", Path(root) / ".claude" / "settings.json",
              home / ".claude" / "settings.json"):
        entry = {"path": str(p), "data": None, "error": None}
        if p.is_file():
            try:
                data = json.loads(p.read_text(encoding="utf-8"))
                if isinstance(data, dict):
                    entry["data"] = data
                else:
                    entry["error"] = "not a JSON object"
            except (OSError, ValueError) as e:
                entry["error"] = str(e)
        out.append(entry)
    return out


def _allow(entry):
    perms = (entry["data"] or {}).get("permissions")
    allow = perms.get("allow") if isinstance(perms, dict) else None
    # The legacy `Bash(cmd:*)` prefix form means the same rule as `Bash(cmd *)`.
    return [re.sub(r":\*\)$", " *)", a) for a in allow if isinstance(a, str)] if isinstance(allow, list) else []


def _is_linux():
    return sys.platform.startswith("linux")


def _excluded(files):
    want = "python3 %s *" % spine_path()
    for f in files:
        sb = (f["data"] or {}).get("sandbox")
        ex = sb.get("excludedCommands") if isinstance(sb, dict) else None
        if isinstance(ex, list) and want in ex:
            return True
    return False


def _sandbox(files):
    for f in files:
        if f["error"]:
            return _check("sandbox", "unknown", "cannot read %s: %s" % (f["path"], f["error"]))
        sb = (f["data"] or {}).get("sandbox")
        val = sb.get("enabled") if isinstance(sb, dict) else None
        if isinstance(val, bool):
            bwrap = ("on PATH" if shutil.which("bwrap") else "not on PATH") if _is_linux() else "n/a"
            detail = "sandbox.enabled is %s in %s; bwrap: %s" % (str(val).lower(), f["path"], bwrap)
            if not val:
                return _check("sandbox", "warn", detail)
            warns = []
            if _is_linux() and bwrap != "on PATH":
                warns.append("Claude Code cannot start the sandbox here and runs unsandboxed unless failIfUnavailable is set")
            if not _excluded(files):
                warns.append('git writes under .git/worktrees fail inside the sandbox; the spine must run outside it: '
                             'add "excludedCommands": ["python3 %s *"] to sandbox' % spine_path())
            return _check("sandbox", "warn" if warns else "ok", "; ".join([detail] + warns))
    return _check("sandbox", "unknown", "not discoverable: no settings file sets sandbox.enabled")


def _git_check():
    try:
        r = subprocess.run(["git", "--version"], capture_output=True, text=True, timeout=30,
                           env=dict(os.environ, LC_ALL="C"))
    except (OSError, subprocess.SubprocessError) as e:
        return _check("git-version", "fail", "git is not runnable: %s" % e)
    if r.returncode != 0:
        return _check("git-version", "fail", "git --version exited %d" % r.returncode)
    res = git_version_status(r.stdout)
    return _check("git-version", res["status"], res["detail"])


def _forge_check(root):
    try:
        det = forge.detect(root)
        if det.get("forge") == "none":
            return _check("forge-merge", "unknown", "no forge detected: the merge control cannot be checked")
        cm = forge.can_merge(root, det)
        value, detail = cm.get("value"), cm.get("detail") or ""
    except Exception as e:  # a failed read is unknown, never ok
        return _check("forge-merge", "unknown", "cannot read the forge: %s" % (str(e) or type(e).__name__))
    if value == "no":
        return _check("forge-merge", "ok", "the login cannot merge: the forge-side control holds. " + detail)
    if value == "yes":
        return _check("forge-merge", "warn", "the login can merge: protect the trunk on the forge. " + detail)
    return _check("forge-merge", "unknown", "cannot tell whether the login can merge. " + detail)


def _ignored(root, rel):
    """True, False or None (unknown): `git check-ignore -q` on a path that never exists."""
    r = state.git(root, "check-ignore", "-q", rel)
    return True if r.returncode == 0 else False if r.returncode == 1 else None


def _source(root, rel):
    r = state.git(root, "check-ignore", "-v", rel)
    return r.stdout.split("\t")[0].strip() if r.returncode == 0 and r.stdout.strip() else "unknown source"


def _project_root(root):
    mem = state.find_memory(root)
    return (mem.parents[2] if mem else Path(root)), mem


def _ignore_local_check(root):
    root, mem = _project_root(root)
    hs = state.homes(root, mem)
    probes = {"worktree home": "%s/%s" % (hs["worktrees"]["path"], PROBE)}
    if (root / hs["retro"]["path"]).is_dir():
        probes["retro inbox"] = "%s/inbox/%s.json" % (hs["retro"]["path"], PROBE)
    res = {name: _ignored(root, rel) for name, rel in probes.items()}
    bad = [n for n, v in res.items() if v is False]
    unk = [n for n, v in res.items() if v is None]
    if bad:
        return _check("ignore-local", "warn", "not ignored: %s. Add the ignore line (memory.md > Version control)"
                      % ", ".join("%s (%s)" % (n, probes[n].rsplit("/", 1)[0] + "/") for n in bad))
    if unk:
        return _check("ignore-local", "unknown", "git could not decide for: " + ", ".join(unk))
    return _check("ignore-local", "ok", "ignored: " + ", ".join(res))


def _versioned_probes(root, mem, hs):
    probes = {}  # probe path -> home name; one probe per path
    probes["%s/%s.md" % (mem.parent.relative_to(root).as_posix() if mem else ".agents/memory", PROBE)] = "hex.md directory"
    for name in ("plans", "adrs", "research", "discussions", "goals", "specs"):
        probes.setdefault("%s/%s.md" % (hs[name]["path"], PROBE), name + " home")
    probes.setdefault("%s/ledger/%s.json" % (hs["retro"]["path"], PROBE), "retro ledger")
    for d in FIXED_VERSIONED:
        probes.setdefault("%s/%s.md" % (d, PROBE), d + "/")
    return probes


def _ignore_versioned_check(root):
    root, mem = _project_root(root)
    probes = _versioned_probes(root, mem, state.homes(root, mem))
    hits, unk = [], []
    for rel, name in probes.items():
        v = _ignored(root, rel)
        if v:
            hits.append("%s (%s)" % (name, _source(root, rel)))
        elif v is None:
            unk.append(name)
    if hits:
        return _check("ignore-versioned", "warn", "versioned home ignored: %s. Delete or narrow the line, never add an un-ignore"
                      % "; ".join(hits))
    if unk:
        return _check("ignore-versioned", "unknown", "git could not decide for: " + ", ".join(unk))
    return _check("ignore-versioned", "ok", "no versioned home is ignored (%d probes)" % len(probes))


def _pointer_paths(value):
    out = []
    for tok in state.TICK_RE.findall(value):
        tok = tok.split("#", 1)[0]
        slash_command = re.fullmatch(r"/[\w-]+", tok)
        if tok and ("/" in tok or tok.endswith(".md")) and not slash_command and not re.search(r"[\s*?<>{}$:]", tok):
            out.append(tok)
    return out


def _pointers_check(root):
    root, mem = _project_root(root)
    if not mem:
        return _check("pointers", "ok", "no hex.md: nothing to check")
    missing = []
    for p in state.pointers(mem):
        if p["key"] == "worktrees":  # transient: exists only while /hex-execute runs
            continue
        for tok in _pointer_paths(p["value"]):
            if not (root / tok).exists():
                missing.append("%s (hex.md line %d): %s" % (p["label"], p["line"], tok))
    if missing:
        return _check("pointers", "warn", "pointer target missing: " + "; ".join(missing))
    return _check("pointers", "ok", "every pointer path resolves")


def _skill_state(root, name):
    """-> detail fragment: where a skill directory of this name sits, else the not-found note."""
    if re.fullmatch(r"[\w.:-]+", name) and name not in (".", ".."):
        for base, label in ((Path(root), ".claude/skills/"), (Path(os.path.expanduser("~")), "~/.claude/skills/")):
            if (base / ".claude" / "skills" / name).is_dir():
                return True, "%s (found under %s)" % (name, label)
    return False, "%s (not found on disk (it may be a client built-in))" % name


def _finder_check(root, vals):
    f = vals["finder"]["value"]
    if not f:
        return _check("finder", "ok", "none: no finder configured, the panel runs")
    found, text = _skill_state(root, f["skill"])
    return _check("finder", "ok" if found else "warn",
                  "%s; high: %s; xhigh: %s" % (text, f["high"] or "(empty)", f["xhigh"] or "(empty)"))


def _adversary_check(root, vals):
    a = vals["adversary"]["value"]
    if a is None:
        return _check("adversary", "ok", "unset: the adversary contract's per-tier default applies")
    if a == "none":
        return _check("adversary", "ok", "none")
    names = [a] if isinstance(a, str) else a
    states = [_skill_state(root, n) for n in names]
    listing = "; ".join("%d. %s" % (i, t) for i, (_, t) in enumerate(states, 1))
    return _check("adversary", "ok" if all(f for f, _ in states) else "warn",
                  "in fallback order below tier max: " + listing)


def _sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def _driver_check(root):
    src, dest = driver_source(), Path(root) / DRIVER_REL
    if not src.is_file():
        return _check("driver", "unknown", "no driver ships in this hex-core")
    if not dest.is_file():
        return _check("driver", "warn", "%s is missing: run `hex.py doctor --fix`" % DRIVER_REL)
    if _sha(src) != _sha(dest):
        return _check("driver", "warn", "%s is stale (differs from the shipped driver): run `hex.py doctor --fix`" % DRIVER_REL)
    return _check("driver", "ok", "%s matches the shipped driver" % DRIVER_REL)


def _matches_bash(matcher):
    if not isinstance(matcher, str) or matcher in ("", "*"):
        return True
    if "Bash" in matcher.split("|"):
        return True
    try:
        return re.fullmatch(matcher, "Bash") is not None
    except re.error:
        return False


def _rewrite_hook_check(files):
    found = []
    for f in files:
        hooks = (f["data"] or {}).get("hooks")
        groups = hooks.get("PreToolUse") if isinstance(hooks, dict) else None
        for g in groups if isinstance(groups, list) else []:
            if not isinstance(g, dict) or not _matches_bash(g.get("matcher")) or MANAGED in g:
                continue
            inner = g.get("hooks")
            for h in inner if isinstance(inner, list) else []:
                if isinstance(h, dict) and MANAGED not in h:
                    cmd = str(h.get("command", h.get("type", "")))
                    found.append("%s: %s" % (f["path"], cmd if len(cmd) <= 80 else cmd[:77] + "..."))
    if found:
        return _check("rewrite-hook", "warn", "a PreToolUse hook not managed by grim covers Bash (%s): if it rewrites "
                      "commands, permission rules must name the rewritten form" % "; ".join(found))
    return _check("rewrite-hook", "ok", "no unmanaged PreToolUse hook covers Bash")


def _managed_hooks(entry):
    """Yield every grim dispatcher hook dict of one settings entry."""
    hooks = (entry["data"] or {}).get("hooks")
    for groups in hooks.values() if isinstance(hooks, dict) else []:
        for g in groups if isinstance(groups, list) else []:
            inner = g.get("hooks") if isinstance(g, dict) else None
            for h in inner if isinstance(inner, list) else []:
                if isinstance(h, dict) and (h.get(MANAGED) == "hook-dispatcher" or g.get(MANAGED) == "hook-dispatcher"):
                    yield h


def _guard(files):
    scopes = (("project", files[0]), ("global", files[2]))
    for scope, entry in scopes:
        for h in _managed_hooks(entry):
            cmd = h.get("command")
            try:
                parts = shlex.split(cmd) if isinstance(cmd, str) else []
            except ValueError:
                parts = []
            if len(parts) < 4 or not Path(parts[0]).name.startswith("grim-hook"):
                continue
            disp = Path(parts[0]).parent / "dispatch.json"
            try:
                if disp.stat().st_size > MAX_DISPATCH:
                    continue
                roots = json.loads(disp.read_text(encoding="utf-8")).get("roots")
                hs = roots[parts[-1]].get("hooks")
                if any(isinstance(x, dict) and x.get("artifact") == "hex-guard" for x in hs):
                    return {"state": "armed", "scope": scope,
                            "detail": "hex-guard is armed through grim's dispatcher (%s scope, %s)" % (scope, entry["path"])}
            except (OSError, ValueError, AttributeError, KeyError, TypeError):
                continue
    return {"state": "unknown", "scope": None,
            "detail": "no grim dispatcher entry with hex-guard in the project or global Claude settings; grim's "
                      "other clients and scopes cannot be read from here"}


def _inside(root, target):
    r, t = Path(os.path.realpath(root)), Path(os.path.realpath(target))
    return t == r or r in t.parents


def _atomic_write(path, data):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=str(path.parent), prefix="." + path.name + ".", suffix=".tmp")
    try:
        with os.fdopen(fd, "wb") as fh:
            fh.write(data)
        os.chmod(tmp, 0o644)
        os.replace(tmp, str(path))
    except BaseException:
        if os.path.exists(tmp):
            os.unlink(tmp)
        raise


def _merged_settings(path, rule):
    """(bytes to write or None when the rule is already present, refusal or None)."""
    data = {}
    if path.exists():
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as e:
            return None, "%s is not valid JSON: %s" % (path, e)
        if not isinstance(data, dict):
            return None, "%s is not a JSON object" % path
    perms = data.setdefault("permissions", {})
    if not isinstance(perms, dict):
        return None, "%s: permissions is not an object" % path
    allow = perms.setdefault("allow", [])
    if not isinstance(allow, list):
        return None, "%s: permissions.allow is not a list" % path
    if rule in _allow({"data": data}):
        return None, None
    allow.append(rule)
    return (json.dumps(data, indent=2, ensure_ascii=False) + "\n").encode("utf-8"), None


def _fix(root):
    root = Path(root)
    res = {"written": [], "unchanged": [], "refused": None}
    settings = root / ".claude" / "settings.local.json"
    dest, src = root / DRIVER_REL, driver_source()
    for t in (settings, dest):
        if not _inside(root, t):
            res["refused"] = "%s resolves outside the project root %s" % (t, root)
            return res
    body, res["refused"] = _merged_settings(settings, allow_rule())
    if res["refused"]:
        return res
    copy = src.is_file() and (not dest.is_file() or _sha(src) != _sha(dest))
    plan = [(settings, body)] if body is not None else []
    if copy:
        plan.append((dest, src.read_bytes()))
    for t, data in plan:
        _atomic_write(t, data)
        res["written"].append(str(t))
    if body is None:
        res["unchanged"].append(str(settings))
    if src.is_file() and not copy:
        res["unchanged"].append(str(dest))
    return res


def doctor(root, fix=False):
    fixed = _fix(root) if fix else None
    files = _settings_files(root)
    rule = allow_rule()
    allowed = set(a for f in files for a in _allow(f))
    missing = [p for p in UNATTENDED if p not in allowed]
    note = "an unattended run also needs allow rules for the project's own test and build commands, which doctor cannot know"
    guard = _guard(files)
    vals = config.resolve(root)["values"]
    checks = [
        _sandbox(files),
        _git_check(),
        _forge_check(root),
        _check("allow-rule", "ok" if rule in allowed else "warn",
               "present in permissions.allow" if rule in allowed else "missing from permissions.allow: " + rule),
        _check("unattended", "warn" if missing else "ok",
               ("missing from permissions.allow: " + ", ".join(missing) if missing else "all present") + "; " + note),
        _ignore_local_check(root),
        _ignore_versioned_check(root),
        _pointers_check(root),
        _driver_check(root),
        _rewrite_hook_check(files),
        _check("guard", "ok" if guard["state"] == "armed" else "unknown", guard["detail"]),
        _finder_check(root, vals),
        _adversary_check(root, vals),
    ]
    ok = not any(c["status"] == "fail" for c in checks) and not (fixed and fixed["refused"])
    return {"ok": ok, "command": "doctor", "checks": checks,
            "would_write": {"allow_rule": rule, "files": [str(Path(root) / ".claude" / "settings.local.json")]},
            "missing_permissions": missing, "fix": fixed, "guard": guard}


def cli_doctor(args, root):
    res = doctor(root, fix=args.fix)
    lines = ["doctor: %s %s: %s" % (c["status"], c["id"], c["detail"]) for c in res["checks"]]
    if args.fix:
        f = res["fix"]
        lines += ["doctor --fix: wrote " + p for p in f["written"]]
        lines += ["doctor --fix: unchanged " + p for p in f["unchanged"]]
        if f["refused"]:
            lines.append("doctor --fix: refused, nothing written: " + f["refused"])
        elif not f["written"]:
            lines.append("doctor --fix: nothing to write")
    return res, lines, 0 if res["ok"] else 1


def register(sub):
    p = sub.add_parser("doctor", help="sandbox, git version, forge login, permissions, ignore rules, pointers, driver, guard, finder, adversary; --fix writes the project allow rule and driver copy")
    p.add_argument("--fix", action="store_true")
    p.add_argument("--json", action="store_true")
    p.set_defaults(func=cli_doctor)


def selftest():
    failures = []
    for text, want in (("git version 2.56.1", "ok"), ("git version 2.56.0", "fail"), ("git version 2.43.0", "unknown"),
                       ("git version 2.39.5 (Apple Git-154)", "unknown"), ("nonsense", "unknown")):
        if git_version_status(text)["status"] != want:
            failures.append("doctor: git_version_status(%r) is %s" % (text, want))
    path = allow_rule()[len("Bash(python3 "):-len(" *)")]
    if not allow_rule().startswith("Bash(python3 ") or not Path(path).is_absolute() or not path.endswith("hex.py"):
        failures.append("doctor: the allow rule is an absolute path to hex.py with no wildcard before it")
    return failures
