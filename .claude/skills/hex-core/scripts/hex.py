#!/usr/bin/env python3
"""hex.py -- the hex spine: state readers, checks, routing and renders.

Stdlib only, Python 3.9+. Called as `python3 <path>/hex.py`, never through a
shebang (grim drops exec bits). Never writes into the skill directory and
never contacts the network itself (adr_0025 decisions 1-4); `finalize` runs
git and the forge CLI only where its verb says so.

Usage:
    python3 hex.py [--root DIR] status [--json]
    python3 hex.py [--root DIR] plan lint|transition|args ... [--json]
    python3 hex.py [--root DIR] finalize preflight|arm|inert|route|recompose|verify-series|forge|git ...
    python3 hex.py [--root DIR] config resolve|check [--json]
    python3 hex.py [--root DIR] width ... [--json]
    python3 hex.py [--root DIR] handoff [--json]
    python3 hex.py [--root DIR] doctor [--fix] [--json]
    python3 hex.py [--root DIR] kb lint [--strict-budgets] [--json]
    python3 hex.py [--root DIR] kb index [--check] [--json]
    python3 hex.py [--root DIR] agents [--json]
    python3 hex.py [--root DIR] agents render --out DIR [--check] [--json]
    python3 hex.py [--root DIR] goal render|needs|start|check|pause|resume|status ... [--json]
    python3 hex.py [--root DIR] review anchor|partition|gates|dedup|add|ledger|verdict ... [--json]
    python3 hex.py selftest

With --json every command prints exactly one JSON object carrying at least
"ok" (bool) and "command" (str).

Exit codes:
    0 - ok (warnings allowed)
    1 - findings with error level, a halt, a refused move, or selftest failure
    2 - usage error, or a verb that is not implemented yet
"""

import sys

# Before the hexlib import: the spine must not write __pycache__ into the
# skill directory (grim build would pack it).
sys.dont_write_bytecode = True

import argparse  # noqa: E402
import json  # noqa: E402
from pathlib import Path  # noqa: E402

from hexlib import agents, brief, config, doctor, finalize, goal, handoff, kb, plan, review, state, width, worktree  # noqa: E402

# Each module exposes register(subparsers) and, optionally, selftest() -> [failure].
# A registered parser sets func(args, root) -> (result dict, text lines, exit code).
MODULES = (state, plan, finalize, config, width, handoff, doctor, worktree, brief, goal, agents, review)


def find_root(arg):
    if arg:
        root = Path(arg).resolve()
        if not root.is_dir():
            sys.exit("Error: --root " + str(root) + " is not a directory")
        return root
    return state.project_root(Path.cwd())


def emit(result, as_json, lines):
    if as_json:
        print(json.dumps(result, indent=2))
    else:
        for line in lines:
            print(line)


def cli_kb(args, root):
    if args.kb_cmd == "lint":
        result = kb.lint(root, strict_budgets=args.strict_budgets)
        return result, kb.format_lint(result), 0 if result["ok"] else 1
    result = kb.index(root, check=args.check)
    return result, kb.format_index(result), 0 if result["ok"] else 1


def selftest():
    failures = list(kb.selftest())
    for mod in MODULES:
        if hasattr(mod, "selftest"):
            failures.extend(mod.selftest())
    return failures


def build_parser():
    p = argparse.ArgumentParser(prog="hex.py", description="hex spine")
    p.add_argument("--root", help="project root (default: nearest parent holding .agents/memory/hex.md)")
    sub = p.add_subparsers(dest="cmd", required=True)
    kbp = sub.add_parser("kb", help="record checks").add_subparsers(dest="kb_cmd", required=True)
    lint = kbp.add_parser("lint", help="check ADRs, plans, research and budgets")
    lint.add_argument("--strict-budgets", action="store_true", help="report instruction budgets as errors")
    lint.add_argument("--json", action="store_true")
    lint.set_defaults(func=cli_kb)
    index = kbp.add_parser("index", help="print or check research index rows")
    index.add_argument("--check", action="store_true", help="compare INDEX.md rows to headers")
    index.add_argument("--json", action="store_true")
    index.set_defaults(func=cli_kb)
    for mod in MODULES:
        mod.register(sub)
    sub.add_parser("selftest", help="run the built-in self-test")
    return p


def main(argv=None):
    args = build_parser().parse_args(argv)
    if args.cmd == "selftest":
        failures = selftest()
        for f in failures:
            print("FAIL " + f, file=sys.stderr)
        print("selftest: " + ("FAILED" if failures else "ok"))
        return 1 if failures else 0
    root = find_root(args.root)
    result, lines, code = args.func(args, root)
    emit(result, getattr(args, "json", False), lines)
    return code


if __name__ == "__main__":
    sys.exit(main())
