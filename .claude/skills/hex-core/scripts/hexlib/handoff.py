"""handoff: the closing block every mode prints, rendered from state (adr_0025 decision 13).

A fixed state token, the one decision asked of the human first, evidence as
counts. Rendered only from state.status(); it narrates nothing.

Tokens, by precedence (the first that holds wins):
    FINALIZE-ARMED      an armed backup ref for the current branch
                        decision: "Re-enter /hex-finalize on <branch>, or release the lock: <git branch -m ...>"
    DISCUSSION-LOCKED   a discussion at State: active that is untracked or modified
                        decision: "Settle or park the discussion <path> before any edit."
    PLANS-AMBIGUOUS     more than one plan with a non-terminal State, or more than one
                        `Active plan:` line in hex.md > Memory
                        decision: "Name the active plan: <a>, <b>."
    PLAN-PLANNING       one open plan at planning       decision: "Approve the plan <path>?"
    PLAN-APPROVED       ... at plan-approved             decision: "Run /hex-execute <path>."
    PLAN-EXECUTING      ... at executing                 decision: "Resume /hex-execute <path>"
                        + " (<n> failed pipelines)" when the table has failed rows
    PLAN-REVIEW         ... at review                    decision: "Run /hex-review on <path>."
    PLAN-LANDING        ... at landing                   decision: "Confirm the landing of <path>."
    IDLE                nothing above                    decision: "None."
    --mode is echoed into the result and the first line; it never changes the token.
    A single open plan whose State is not one of the five above (a lint error, not a
    lifecycle step) holds no token: IDLE.
    PLANS-AMBIGUOUS names the open plans when there are several, else the `Active plan:` paths.
    The FINALIZE-ARMED release command is finalize.md > Backup-ref lifecycle's, with the armed
    ref's `git rev-parse --short` as <short sha>. Several locking discussions are joined with ", ".
    Evidence: pipelines_* sum the Status column over the open plans; goals_open counts goals
    with at least one open Definition-of-done item.

Functions
    render(root, mode=None) -> {"ok": true, "command": "handoff", "token", "mode", "decision",
        "evidence": {"plans_open", "pipelines_failed", "pipelines_pending", "pipelines_merged",
                     "discussions_locking", "armed_refs", "inert_refs", "worktrees", "goals_open"},
        "lines": [str, str, str]}
    lines: "State: <TOKEN>[ (<mode>)]", "Decision: <decision>", "Evidence: k=v, k=v, ..."
    (evidence keys in the order above; counts only, never prose).

CLI
    hex.py handoff [--mode NAME] [--json]     exit 0
"""


import shlex

from . import state

EVIDENCE_KEYS = ("plans_open", "pipelines_failed", "pipelines_pending", "pipelines_merged",
                 "discussions_locking", "armed_refs", "inert_refs", "worktrees", "goals_open")
PLAN_DECISIONS = {
    "planning": "Approve the plan %s?",
    "plan-approved": "Run /hex-execute %s.",
    "executing": "Resume /hex-execute %s",
    "review": "Run /hex-review on %s.",
    "landing": "Confirm the landing of %s.",
}
PLAN_TOKENS = {"planning": "PLAN-PLANNING", "plan-approved": "PLAN-APPROVED", "executing": "PLAN-EXECUTING",
               "review": "PLAN-REVIEW", "landing": "PLAN-LANDING"}


def _release_command(root, st):
    """finalize.md > Backup-ref lifecycle: the one command that releases the lock."""
    ref = st["finalize_lock"]["ref"]
    branch = st["branch"]
    sha = next((r["sha"] for r in st["backup_refs"] if r["name"] == ref), "")
    short = state.git(root, "rev-parse", "--short", "refs/heads/" + ref)
    short = short.stdout.strip() if short.returncode == 0 and short.stdout.strip() else sha[:7]
    # finalize.md > Scope: every placeholder is one quoted shell argument.
    return "git branch -m %s %s" % (shlex.quote("backup/%s-pre-finalize" % branch),
                                    shlex.quote("backup/%s-%s" % (branch, short)))


def _evidence(st):
    open_paths = set(st["open_plans"])
    pipe = {"failed": 0, "pending": 0, "merged": 0}
    for p in st["plans"]:
        if p["path"] in open_paths:
            for k in pipe:
                pipe[k] += p["pipeline_status"].get(k, 0)
    c = st["counts"]
    vals = (c["open_plans"], pipe["failed"], pipe["pending"], pipe["merged"], c["locking_discussions"],
            c["armed_refs"], c["inert_refs"], c["worktrees"], sum(1 for g in st["goals"] if g["open"] > 0))
    return dict(zip(EVIDENCE_KEYS, vals)), pipe["failed"]


def render(root, mode=None):
    st = state.status(root)
    ev, failed = _evidence(st)
    pointers = [p["path"] for p in st["active_plan_pointers"] if p["path"]]
    if st["finalize_lock"]["armed"]:
        token = "FINALIZE-ARMED"
        decision = "Re-enter /hex-finalize on %s, or release the lock: %s" % (st["branch"], _release_command(root, st))
    elif st["edit_lock"]["locked"]:
        token = "DISCUSSION-LOCKED"
        decision = "Settle or park the discussion %s before any edit." % ", ".join(st["edit_lock"]["by"])
    elif len(st["open_plans"]) > 1 or len(pointers) > 1:
        token = "PLANS-AMBIGUOUS"
        names = st["open_plans"] if len(st["open_plans"]) > 1 else pointers
        decision = "Name the active plan: %s." % ", ".join(names)
    else:
        token, decision = "IDLE", "None."
        if len(st["open_plans"]) == 1:
            plan = next(p for p in st["plans"] if p["path"] == st["open_plans"][0])
            if plan["state"] in PLAN_TOKENS:
                token = PLAN_TOKENS[plan["state"]]
                decision = PLAN_DECISIONS[plan["state"]] % plan["path"]
                if plan["state"] == "executing" and failed:
                    decision += " (%d failed pipelines)" % failed
    first = "State: " + token + (" (%s)" % mode if mode else "")
    lines = [first, "Decision: " + decision, "Evidence: " + ", ".join("%s=%d" % kv for kv in ev.items())]
    return {"ok": True, "command": "handoff", "token": token, "mode": mode, "decision": decision,
            "evidence": ev, "lines": lines}


def cli_handoff(args, root):
    res = render(root, args.mode)
    return res, res["lines"], 0


def register(sub):
    p = sub.add_parser("handoff", help="the closing block: state token, decision, evidence counts")
    p.add_argument("--mode")
    p.add_argument("--json", action="store_true")
    p.set_defaults(func=cli_handoff)


def selftest():
    import tempfile
    from pathlib import Path
    failures = []
    with tempfile.TemporaryDirectory() as tmp:
        res = render(Path(tmp), mode="x")
        if res["token"] != "IDLE" or res["lines"][0] != "State: IDLE (x)":
            failures.append("handoff: an empty directory renders IDLE")
        if list(res["evidence"]) != list(EVIDENCE_KEYS):
            failures.append("handoff: evidence keys in contract order")
    return failures
