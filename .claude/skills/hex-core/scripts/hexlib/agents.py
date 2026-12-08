"""agents: the nine hex worker roles as generated grim `agent` definitions (adr_0026, items 7-10).

The role text has one source: the first fenced block of hex-core/references/workers/<role>.md.
`render` turns it into hex/agents/hex-<role>.md, shipped in the opt-in `hex-native` bundle. A spawn
uses the definition as its agent type only when an installed copy is current; otherwise the brief
carries the role text inline. Model and effort are never part of a definition: every spawn passes
them from `hex.py config resolve`.

Constants
    ROLES  ordered {role: {"tools": Claude tool allowlist, "omit": bool}}. Every role has an allowlist,
        so no role can spawn and none inherits the session's web or MCP tools; omit sets
        `claude.omit-claude-md` (roles that need no project rules).

Functions
    role_block(role) -> the first fenced block of the role file ("" when unreadable)
    name(role) -> "hex-" + role, except architect -> "hex-architect-worker"
    body(role) -> one-line header, a blank line, the role block with markdown links reduced to their text
    render(role) -> the full definition file (frontmatter, `---`, blank line, body, newline); deterministic
    status(root) -> {"ok", "command": "agents", "roles": {role: {"name", "path": str or None,
        "current": bool}}, "installed": n, "current": n}
        Looks at <root>/.claude/agents/<name>.md, then ~/.claude/agents/<name>.md. `current` means the
        found file contains body(role) and carries the role's tool list and omit flag: a stale or
        hand-edited definition is not used.
    agent_type(root, role) -> name(role) when that role is current, else None

CLI
    hex.py agents [--json]                      one line per role and a summary; exit 0
    hex.py agents render --out DIR [--check]    write the nine files; with --check write nothing and
        exit 1 listing each file that is missing, differs, or is extra (a hex-*.md that is no role)
"""

import argparse
import json
import os
import re
from pathlib import Path

CORE_DIR = Path(__file__).resolve().parents[2]
WORKERS = CORE_DIR / "references" / "workers"

ROLES = {
    "explorer": {"tools": "Read, Grep, Glob", "omit": True},
    "architecture-explorer": {"tools": "Read, Grep, Glob", "omit": False},
    "researcher": {"tools": "Read, Grep, Glob, WebSearch, WebFetch", "omit": True},
    "reviewer": {"tools": "Read, Grep, Glob, Bash", "omit": False},
    "doc-reviewer": {"tools": "Read, Grep, Glob, Bash", "omit": False},
    "simulator": {"tools": "Read, Grep, Glob, Bash", "omit": False},
    "architect": {"tools": "Read, Grep, Glob, Write, Edit", "omit": False},
    "builder": {"tools": "Read, Grep, Glob, Edit, Write, Bash", "omit": False},
    "tester": {"tools": "Read, Grep, Glob, Edit, Write, Bash", "omit": False},
}
MAX_DESCRIPTION = 1024
LINK_RE = re.compile(r"\[([^\]]*)\]\([^)]*\)")


def _text(role):
    try:
        return (WORKERS / (role + ".md")).read_text(encoding="utf-8")
    except OSError:
        return ""


def role_block(role):
    m = re.search(r"^```\n(.*?)^```", _text(role), re.S | re.M)
    return m.group(1).rstrip() if m else ""


# The skill hex-architect owns that name: on Claude Code and as the OCI repository
# ghcr.io/michael-herwig/arcana/hex-architect, where an agent release would overwrite its tags.
NAMES = {"architect": "hex-architect-worker"}


def name(role):
    return NAMES.get(role, "hex-" + role)


def body(role):
    writes = "Edit" in ROLES[role]["tools"]  # a role without an edit tool must not write through its shell either
    head = ("You are the hex %s worker, a leaf. Do not start sub-agents, push or merge: those acts belong "
            "to the orchestrator. %s Your spawn prompt fills in the fields of the role text below."
            % (role, "Commit only when your brief says so." if writes
               else "Change no project file and commit nothing: your result is your return message."))
    return head + "\n\n" + LINK_RE.sub(r"\1", role_block(role))


def _mission(role):
    m = re.search(r"^\*\*Mission\*\*\s*[—-]\s*(.*?)(?:\n\s*\n|\Z)", _text(role), re.S | re.M)
    para = " ".join(m.group(1).split()) if m else ""
    return re.split(r"(?<=[.!?])\s", para, maxsplit=1)[0].replace("**", "")


def render(role):
    spec = ROLES[role]
    mission = _mission(role)
    desc = "hex %s worker. %s Spawned by hex orchestrators with a brief; model and effort come with each spawn." % (
        role, mission[:1].upper() + mission[1:])
    assert len(desc) <= MAX_DESCRIPTION, "%s: description is %d characters" % (role, len(desc))
    lines = ["---",
             "# Generated from hex-core/references/workers/%s.md by hex.py agents render; edit the source, "
             "not this file." % role,
             "name: " + name(role),
             "description: " + json.dumps(desc, ensure_ascii=False),
             "metadata:",
             "  summary: " + json.dumps("hex %s worker definition" % role),
             "  keywords: " + json.dumps("hex,worker,agent,%s" % role),
             "  license: Apache-2.0",
             "  repository: https://github.com/michael-herwig/arcana"]
    lines.append('  claude.tools: "%s"' % spec["tools"])
    if spec["omit"]:
        lines.append('  claude.omit-claude-md: "true"')
    lines += ["---", "", body(role)]
    return "\n".join(lines) + "\n"


# --- installed definitions -----------------------------------------------------

def _found(root, role):
    for base in (Path(root) / ".claude" / "agents", Path(os.path.expanduser("~")) / ".claude" / "agents"):
        p = base / (name(role) + ".md")
        if p.is_file():
            return p
    return None


def _limits_match(role, text):
    """The installed frontmatter carries this role's tool list and omit flag, in grim's native
    Claude form (`tools: ...`, `omitClaudeMd: true`) or as authored (`claude.tools: "..."`)."""
    spec = ROLES[role]
    fm = text.split("\n---", 1)[0]
    tools = re.search(r'^\s*(?:claude\.)?tools:\s*"?([^"\n]*)"?\s*$', fm, re.M)
    omit = re.search(r'^\s*(?:omitClaudeMd|claude\.omit-claude-md):\s*"?true"?\s*$', fm, re.M)
    return bool(tools) and tools.group(1).strip() == spec["tools"] and bool(omit) == spec["omit"]


def status(root):
    roles, current = {}, 0
    for role in ROLES:
        p = _found(root, role)
        ok = False
        if p:
            try:
                text = p.read_text(encoding="utf-8")
                ok = body(role) in text and _limits_match(role, text)
            except (OSError, UnicodeError):  # unreadable: not current, the brief carries the role
                pass
        current += ok
        roles[role] = {"name": name(role), "path": str(p) if p else None, "current": ok}
    return {"ok": True, "command": "agents", "roles": roles,
            "installed": sum(1 for r in roles.values() if r["path"]), "current": current}


def agent_type(root, role):
    return name(role) if status(root)["roles"][role]["current"] else None


# --- CLI -----------------------------------------------------------------------

def cli_agents(args, root):
    res = status(root)
    lines = [("%-26s %-8s %s" % (r["name"], "current" if r["current"] else "stale" if r["path"] else "absent",
                                 r["path"] or "")).rstrip() for r in res["roles"].values()]
    lines.append("%d of %d installed, %d current" % (res["installed"], len(ROLES), res["current"]))
    return res, lines, 0


def cli_render(args, root):
    out = Path(args.out)
    want = {name(r) + ".md": render(r) for r in ROLES}
    res = {"ok": True, "command": "agents render", "out": str(out), "files": sorted(want)}
    if not args.check:
        out.mkdir(parents=True, exist_ok=True)
        for fname, text in want.items():
            (out / fname).write_bytes(text.encode("utf-8"))
        return res, ["wrote %d files to %s" % (len(want), out)], 0
    problems = []
    for fname, text in want.items():
        p = out / fname
        if not p.is_file():
            problems.append("missing: " + fname)
        elif p.read_bytes() != text.encode("utf-8"):
            problems.append("differs: " + fname)
    if out.is_dir():
        problems += ["extra: " + p.name for p in sorted(out.glob("hex-*.md")) if p.name not in want]
    res.update(ok=not problems, problems=problems)
    lines = problems + ["run: python3 hex.py agents render --out %s" % out] if problems else [
        "agents: %d files match the role sources" % len(want)]
    return res, lines, 1 if problems else 0


def register(sub):
    a = sub.add_parser("agents", help="worker agent definitions: installed state, render")
    a.add_argument("--json", action="store_true")
    a.set_defaults(func=cli_agents)
    s = a.add_subparsers(dest="agents_cmd")
    r = s.add_parser("render", help="write the nine hex-<role>.md definitions")
    r.add_argument("--out", required=True, help="output directory")
    r.add_argument("--check", action="store_true", help="write nothing; exit 1 when a file is missing, differs or is extra")
    r.add_argument("--json", action="store_true", default=argparse.SUPPRESS)
    r.set_defaults(func=cli_render)


def selftest():
    fails = []
    for role in ROLES:
        try:
            text = render(role)
        except Exception as e:  # noqa: BLE001
            fails.append("agents: %s does not render: %s" % (role, e))
            continue
        if not role_block(role):
            fails.append("agents: %s has no fenced role block" % role)
        m = re.search(r"^description: (.*)$", text, re.M)
        if not m or len(json.loads(m.group(1))) > MAX_DESCRIPTION:
            fails.append("agents: %s description missing or over %d characters" % (role, MAX_DESCRIPTION))
        if re.search(r"^\s*(claude\.)?(model|effort)\s*:", text.split("\n---\n", 1)[0], re.M):
            fails.append("agents: %s carries a model or effort key" % role)
    return fails
