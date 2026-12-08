"""forge: which forge, the CLI probe, the command map and read-only queries.

Source of truth: hex/hex-core/references/forge.md (§ Which forge, § Forge
writes) and finalize.md resolution (a). This module never mutates a forge: it
builds argv lists for the writes (the caller decides whether to run them)
and runs only the read-only queries below. Every subprocess goes through
run(), which never raises: a missing executable is {"present": False}.

`det` below is the dict detect() returns; functions that take it read
det["forge"], det["host"] and det["repo"].

Functions
    run(argv, cwd=None, timeout=60) -> {"code": int, "stdout": str, "stderr": str, "present": bool}
    remote_host(url) -> host or None
        https://host/..., ssh://[user@]host[:port]/..., user@host:path (SCP style).
    remote_repo(url) -> "owner/repo" or "group/.../project" (no .git), or None
    detect(root, homes=None) -> {"forge": "github"|"gitlab"|"none", "host": str or None,
                                 "repo": str or None, "source": "pointer"|"host"|"auth-probe"|"none"}
        Order (forge.md § Which forge): 1. Pointers `Forge:` row (github|gitlab|none,
        optional host); 2. the host of `git remote get-url origin`: github.com ->
        github, gitlab.com -> gitlab, any other host -> github when
        `gh auth status --hostname <host>` exits 0, else gitlab when
        `glab auth status --hostname <host>` exits 0; 3. none.
    probe(det) -> {"cli": "gh"|"glab"|None, "present", "authenticated", "identity",
                           "credential_source", "scopes": [..] or None, "raw_code"}
        Resolution (a). `gh auth status --hostname <host>` / `glab auth status --hostname <host>`.
        Both CLIs print the status on stderr or stdout depending on version: parse both.
        gh line: "Logged in to <host> account <login> (<source>)" (older: "as <login>");
        The printed source classifies the credential: an upper-case name containing TOKEN
        (GH_TOKEN, GITHUB_TOKEN, GH_ENTERPRISE_TOKEN, GITLAB_TOKEN, ...) -> "env:<NAME>";
        anything else (keyring, oauth_token, a config path) -> "ambient". Scopes from
        "Token scopes: 'a', 'b'"; a missing line or "none" -> None (unknown). With several
        accounts the block marked "Active account: true" decides, so a broken inactive
        account does not make the active one unauthenticated; a single account of the old
        format (no marker) needs exit 0. glab line: "Logged in to <host> as <login> (<source>)".
        Absent or unauthenticated CLI -> the caller selects the local-only rung (never a halt).
    command(det, act, **params) -> argv list (the § Forge writes table, one entry per act)
        acts: issue-create (argv only, never run by finalize), auth-status, merge-strategy, protection, required-checks, pr-view, pr-create,
        pr-edit-body, pr-retarget (listed, never run by finalize), pr-ready, workflow-dispatch,
        run-watch, run-rerun-failed, full-suite-runs, run-jobs, own-runs.
        params: branch, sha, workflow, run_id, number, body_file, title, base, repo, host.
        `gh api` / `glab api` acts (merge-strategy, protection, required-checks) get
        `--hostname <host>` when the host is not github.com / gitlab.com.
        Unknown act or missing param -> ValueError. Every value is one argv element
        (no shell string is ever built).
        own-runs (not in forge.md's table; it backs re-entry's `run`):
          gh: run list --commit <sha> --event workflow_dispatch --json databaseId,status,conclusion,url,workflowName,attempt
          glab: api projects/:id/pipelines?sha=<sha>   (the pipelines whose source is "api" or
                "web"; recorded as an open point)
    pr_for(root, det, branch) -> {"number", "base", "draft", "auto_merge", "state", "url"} or None
        gh: pr view <branch> --json number,baseRefName,isDraft,autoMergeRequest,state,url
        glab: mr view <branch> -F json (target_branch, draft, merge_when_pipeline_succeeds,
        state mapped per § Field names). A failed read (exit != 0, no PR) -> None.
    own_dispatch_runs(root, det, sha, branch) -> list of {"id", "status", "conclusion", "url",
                                                          "attempt", "workflow"} or None
        None when the read failed (missing CLI, exit != 0, bad JSON): never "no runs".
        [] only for a successful empty read. status normalized to queued|running|completed;
        conclusion success|failure|... or None; attempt is the run attempt (GitHub; None on
        GitLab), so a rerun ceiling can be counted per SHA.
    full_suite_run(root, det, sha, branch, workflow, job=None) -> {"state": "green"|"red"|
        "running"|"absent"|"unknown", "url"} per the full-suite row of § Forge writes (event
        push or pull_request on GitHub; GitLab job status). "unknown" = the read failed;
        "absent" = a successful read found no run or no such job (GitLab skipped and manual
        jobs read as absent). Only conclusion "success" is green: skipped, neutral,
        cancelled or a missing conclusion on a completed GitHub run are red.
    required_checks(root, det, branch) -> {"kind": "list"|"boolean", "value": [...] or bool or None,
                                             "state": "known"|"unknown"}
        GitHub: rules payload `repos/{owner}/{repo}/rules/branches/<branch>`, rules of type
        required_status_checks -> parameters.required_status_checks[].context; an empty
        array is "unknown", never "none" (empty is not none).
        GitLab: `glab api projects/:id` -> only_allow_merge_if_pipeline_succeeds (a boolean,
        not a list of jobs).
    can_merge(root, det) -> {"value": "yes"|"no"|"unknown", "detail": str}
        GitHub: `gh api repos/{owner}/{repo} --jq .permissions` -> push/maintain/admin true
        -> "yes" (branch protection may still refuse: detail says so); all false -> "no";
        an empty or key-less permissions object -> "unknown".
        GitLab: `glab api projects/:id` permissions.project_access/group_access access_level
        >= 40 -> "yes", 30 -> "unknown" (depends on protected-branch settings), < 30 -> "no".
        Any failed read -> "unknown". Used by doctor.

    merge_strategy(root, det) -> {"state": "known"|"unknown", "value": [..allowed..] or str or None}
        Not in the original contract; `finalize forge --reads` needs it. GitHub:
        allow_squash_merge / allow_merge_commit / allow_rebase_merge -> the subset of
        ["squash", "merge", "rebase"]; GitLab: the `merge_method` string.
    protection(root, det, branch) -> {"state": "known"|"unknown", "value": parsed payload or None}
        An empty payload is "unknown", never none (empty is not none).

command() additions: pr-create / pr-edit-body take `body` (text) in place of `body_file`;
glab has no body-file flag, so for GitLab the file is read here (the only file read).
pr-create adds --draft only with draft=True (the caller then flips with pr-ready).

CLI: none of its own; finalize registers `finalize forge` and calls into this module.

"""

import json
import os
import re
import subprocess

from hexlib import state

LOGGED_IN_RE = re.compile(r"(Logged in to|Failed to log in to) (\S+) (?:account|as) (\S+)(?: \(([^)]*)\))?")
ACTIVE_RE = re.compile(r"Active account:\s*(true|false)", re.I)
SCOPES_RE = re.compile(r"Token scopes:\s*(.*)")
ENV_NAME_RE = re.compile(r"^[A-Z][A-Z0-9_]*$")
URL_RE = re.compile(r"^([A-Za-z][A-Za-z0-9+.-]*)://(?:[^@/]*@)?(\[[^\]]+\]|[^/:@]+)(?::(\d+))?(?:/(.*))?$")
SCP_RE = re.compile(r"^(?:[^@/:\s]+@)?([^/:@\s]+):(?!//)(.+)$")


def run(argv, cwd=None, timeout=60):
    """Run argv (a list, never a shell); never raises."""
    env = dict(os.environ)
    env.update({"GH_PROMPT_DISABLED": "1", "NO_COLOR": "1"})
    try:
        r = subprocess.run(list(argv), cwd=str(cwd) if cwd else None, capture_output=True, text=True,
                           encoding="utf-8", errors="replace", env=env, timeout=timeout)
    except FileNotFoundError:
        return {"code": 127, "stdout": "", "stderr": "%s: not found" % argv[0], "present": False}
    except PermissionError:
        return {"code": 126, "stdout": "", "stderr": "%s: not executable" % argv[0], "present": False}
    except subprocess.TimeoutExpired:
        return {"code": 124, "stdout": "", "stderr": "%s: timed out after %ss" % (argv[0], timeout), "present": True}
    return {"code": r.returncode, "stdout": r.stdout, "stderr": r.stderr, "present": True}


def _split(url):
    """-> (host, path) or (None, None)."""
    url = (url or "").strip()
    m = URL_RE.match(url)
    if m:
        host, path = m.group(2), m.group(4) or ""
        if m.group(3) and m.group(1).lower() in ("http", "https"):  # an https port names the host; ssh's does not
            host += ":" + m.group(3)
    elif "://" in url:
        return None, None
    else:
        m = SCP_RE.match(url)
        if not m or len(m.group(1)) == 1:  # a one-letter "host" is a Windows drive
            return None, None
        host, path = m.group(1), m.group(2)
    path = path.strip("/")
    if path.endswith(".git"):
        path = path[:-4]
    return host.lower(), path or None


def remote_host(url):
    return _split(url)[0]


def remote_repo(url):
    host, path = _split(url)
    return path if host and path and "/" in path else None


def _origin_url(root):
    r = state.git(root, "remote", "get-url", "origin")
    return r.stdout.strip() if r.returncode == 0 else ""


def detect(root, homes=None):
    if homes is None:
        homes = state.homes(root, state.find_memory(root))
    url = _origin_url(root)
    rhost, rrepo = remote_host(url), remote_repo(url)
    ptr = homes.get("forge")
    if ptr and ptr["value"] in ("github", "gitlab", "none"):
        if ptr["value"] == "none":
            return {"forge": "none", "host": ptr.get("host"), "repo": None, "source": "pointer"}
        return {"forge": ptr["value"], "host": ptr.get("host") or rhost, "repo": rrepo, "source": "pointer"}
    if rhost in ("github.com", "gitlab.com"):
        return {"forge": "github" if rhost == "github.com" else "gitlab", "host": rhost, "repo": rrepo,
                "source": "host"}
    if rhost:
        for cli, name in (("gh", "github"), ("glab", "gitlab")):
            if run([cli, "auth", "status", "--hostname", rhost], cwd=root)["code"] == 0:
                return {"forge": name, "host": rhost, "repo": rrepo, "source": "auth-probe"}
    return {"forge": "none", "host": rhost, "repo": rrepo, "source": "none"}


def _cli(det):
    return {"github": "gh", "gitlab": "glab"}.get(det.get("forge"))


def probe(det):
    cli = _cli(det)
    out = {"cli": cli, "present": False, "authenticated": False, "identity": None,
           "credential_source": None, "scopes": None, "raw_code": None}
    if not cli:
        return out
    argv = [cli, "auth", "status"] + (["--hostname", det["host"]] if det.get("host") else [])
    r = run(argv)
    out["present"], out["raw_code"] = r["present"], r["code"]
    if not r["present"]:
        return out
    # One block per account. With several accounts the exit code reflects any broken one, so the
    # active account's block decides, not the code (a single old-format account still needs code 0).
    blocks = []
    for ln in (r["stdout"] + "\n" + r["stderr"]).splitlines():
        m = LOGGED_IN_RE.search(ln)
        if m:
            blocks.append({"ok": m.group(1) == "Logged in to", "login": m.group(3), "source": m.group(4) or "",
                           "active": None, "scopes": None})
        elif blocks:
            am, sm = ACTIVE_RE.search(ln), SCOPES_RE.search(ln)
            if am:
                blocks[-1]["active"] = am.group(1).lower() == "true"
            if sm:
                blocks[-1]["scopes"] = sm.group(1).strip()
    chosen = next((b for b in blocks if b["active"]), None)
    if chosen is None and not any(b["active"] is not None for b in blocks) and r["code"] == 0:
        chosen = next((b for b in blocks if b["ok"]), None)
    if not chosen or not chosen["ok"]:
        return out
    out["authenticated"], out["identity"] = True, chosen["login"]
    src = chosen["source"]
    out["credential_source"] = "env:" + src if ENV_NAME_RE.match(src) and "TOKEN" in src else "ambient"
    sc = chosen["scopes"]
    if sc and sc.lower() != "none":
        out["scopes"] = [x.strip(" '\"") for x in sc.split(",") if x.strip(" '\"")]
    return out


# --- command map ---------------------------------------------------------------

def _need(params, *names):
    for n in names:
        if not params.get(n):
            raise ValueError("missing parameter %r" % n)
    return [params[n] for n in names]


def _tracker(p):
    """`-R <host>/<owner/repo>`: name the host whenever it is known (forge.md: Issue create)."""
    repo = _need(p, "repo")[0]
    return "%s/%s" % (p["host"], repo) if p.get("host") else repo


def _ref(params):
    """A PR is addressed by number, else by branch."""
    if params.get("number"):
        return str(params["number"])
    return _need(params, "branch")[0]


def _body(params, forge_name):
    if params.get("body") is not None:
        text = params["body"]
    elif params.get("body_file"):
        if forge_name == "github":
            return ["--body-file", params["body_file"]]
        try:
            with open(params["body_file"], encoding="utf-8") as f:
                text = f.read()
        except OSError as e:
            raise ValueError("body_file unreadable: %s" % e)
    else:
        raise ValueError("missing parameter 'body_file'")
    return ["--body" if forge_name == "github" else "--description", text]


DEFAULT_HOSTS = ("github.com", "gitlab.com")
API_ACTS = ("merge-strategy", "protection", "required-checks")


def _host_flag(det, p):
    host = p.get("host") or det.get("host")
    return ["--hostname", host] if host and host not in DEFAULT_HOSTS else []


def _gh(act, p):
    if act == "auth-status":
        return ["gh", "auth", "status"] + (["--hostname", p["host"]] if p.get("host") else [])
    if act == "merge-strategy":
        return ["gh", "api", "repos/{owner}/{repo}"]
    if act in ("protection", "required-checks"):
        return ["gh", "api", "repos/{owner}/{repo}/rules/branches/" + _need(p, "branch")[0]]
    if act == "issue-create":
        return ["gh", "issue", "create", "-R", _tracker(p), "--title", _need(p, "title")[0]] + _body(p, "github")
    if act == "pr-view":
        return ["gh", "pr", "view", _ref(p), "--json", "number,baseRefName,isDraft,autoMergeRequest,state,url"]
    if act == "pr-create":
        b, base, title = _need(p, "branch", "base", "title")
        return ["gh", "pr", "create", "--head", b, "--base", base, "--title", title] + _body(p, "github") + \
            (["--draft"] if p.get("draft") else [])
    if act == "pr-edit-body":
        return ["gh", "pr", "edit", _ref(p)] + (["--title", p["title"]] if p.get("title") else []) + _body(p, "github")
    if act == "pr-retarget":
        return ["gh", "pr", "edit", _ref(p), "--base", _need(p, "base")[0]]
    if act == "pr-ready":
        return ["gh", "pr", "ready", _ref(p)]
    if act == "workflow-dispatch":
        w, b = _need(p, "workflow", "branch")
        return ["gh", "workflow", "run", w, "--ref", b]
    if act == "run-watch":
        return ["gh", "run", "watch", str(_need(p, "run_id")[0])]
    if act == "run-rerun-failed":
        return ["gh", "run", "rerun", str(_need(p, "run_id")[0]), "--failed"]
    if act == "full-suite-runs":
        s, w = _need(p, "sha", "workflow")
        return ["gh", "run", "list", "--commit", s, "--workflow", w, "--json", "databaseId,event,status,conclusion,url"]
    if act == "run-jobs":
        return ["gh", "run", "view", str(_need(p, "run_id")[0]), "--json", "jobs"]
    if act == "own-runs":
        return ["gh", "run", "list", "--commit", _need(p, "sha")[0], "--event", "workflow_dispatch", "--json",
                "databaseId,status,conclusion,url,workflowName,attempt"]
    return None


def _glab(act, p):
    if act == "auth-status":
        return ["glab", "auth", "status"] + (["--hostname", p["host"]] if p.get("host") else [])
    if act in ("merge-strategy", "required-checks"):
        return ["glab", "api", "projects/:id"]
    if act == "protection":
        return ["glab", "api", "projects/:id/protected_branches"]
    if act == "issue-create":
        return ["glab", "issue", "create", "-R", _tracker(p), "--title", _need(p, "title")[0]] + _body(p, "gitlab")
    if act == "own-runs":
        return ["glab", "api", "projects/:id/pipelines?sha=" + _need(p, "sha")[0]]
    if act == "pr-view":
        return ["glab", "mr", "view", _ref(p), "-F", "json"]
    if act == "pr-create":
        b, base, title = _need(p, "branch", "base", "title")
        return ["glab", "mr", "create", "--source-branch", b, "--target-branch", base, "--title", title,
                "--yes"] + _body(p, "gitlab") + (["--draft"] if p.get("draft") else [])
    if act == "pr-edit-body":
        return ["glab", "mr", "update", _ref(p)] + (["--title", p["title"]] if p.get("title") else []) + \
            _body(p, "gitlab")
    if act == "pr-retarget":
        return ["glab", "mr", "update", _ref(p), "--target-branch", _need(p, "base")[0]]
    if act == "pr-ready":
        return ["glab", "mr", "update", _ref(p), "--ready"]
    if act == "workflow-dispatch":
        return ["glab", "ci", "run", "--branch", _need(p, "branch")[0]]
    if act == "run-watch":
        return ["glab", "ci", "status", "--branch", _need(p, "branch")[0]]
    if act == "run-rerun-failed":
        return ["glab", "ci", "retry"]
    if act in ("full-suite-runs", "run-jobs"):
        return ["glab", "ci", "get", "--branch", _need(p, "branch")[0], "--output", "json"]
    return None


ACTS = ("issue-create", "auth-status", "merge-strategy", "protection", "required-checks", "pr-view", "pr-create",
        "pr-edit-body", "pr-retarget", "pr-ready", "workflow-dispatch", "run-watch", "run-rerun-failed",
        "full-suite-runs", "run-jobs", "own-runs")


def command(det, act, **params):
    if act not in ACTS:
        raise ValueError("unknown act %r" % act)
    name = det.get("forge")
    if name not in ("github", "gitlab"):
        raise ValueError("no forge to build %r for" % act)
    if act in ("auth-status", "issue-create") and not params.get("host"):
        params["host"] = det.get("host")
    if act == "issue-create" and not params.get("repo"):
        params["repo"] = det.get("repo")
    argv = (_gh if name == "github" else _glab)(act, params)
    return argv + _host_flag(det, params) if act in API_ACTS else argv


# --- reads ---------------------------------------------------------------------

def _json(res):
    if not res["present"] or res["code"] != 0:
        return None
    try:
        return json.loads(res["stdout"])
    except ValueError:
        return None


def _read(root, det, act, **params):
    """Run a read-only act; -> parsed JSON or None."""
    return _json(run(command(det, act, **params), cwd=root))


GL_STATE = {"opened": "OPEN", "merged": "MERGED", "closed": "CLOSED", "locked": "CLOSED"}


def pr_for(root, det, branch):
    if det.get("forge") not in ("github", "gitlab"):
        return None
    d = _read(root, det, "pr-view", branch=branch)
    if not isinstance(d, dict):
        return None
    if det["forge"] == "github":
        return {"number": d.get("number"), "base": d.get("baseRefName"), "draft": bool(d.get("isDraft")),
                "auto_merge": bool(d.get("autoMergeRequest")), "state": d.get("state"), "url": d.get("url")}
    return {"number": d.get("iid"), "base": d.get("target_branch"),
            "draft": bool(d.get("draft") or d.get("work_in_progress")),
            "auto_merge": bool(d.get("merge_when_pipeline_succeeds") or d.get("auto_merge_enabled")),
            "state": GL_STATE.get(d.get("state")), "url": d.get("web_url")}


GH_STATUS = {"queued": "queued", "waiting": "queued", "requested": "queued", "pending": "queued",
             "in_progress": "running", "completed": "completed"}
GL_STATUS = {"success": ("completed", "success"), "failed": ("completed", "failure"),
             "canceled": ("completed", "cancelled"), "skipped": ("completed", "skipped"),
             "running": ("running", None)}


def own_dispatch_runs(root, det, sha, branch):
    """None on a failed read (never "no runs"); [] only for a successful empty read."""
    if det.get("forge") == "github":
        d = _read(root, det, "own-runs", sha=sha)
        if not isinstance(d, list):
            return None
        return [{"id": r.get("databaseId"), "status": GH_STATUS.get(r.get("status"), "queued"),
                 "conclusion": r.get("conclusion") or None, "url": r.get("url"),
                 "attempt": r.get("attempt"), "workflow": r.get("workflowName")} for r in d]
    if det.get("forge") == "gitlab":
        d = _read(root, det, "own-runs", sha=sha)
        if not isinstance(d, list):
            return None
        out = []
        for p in d:
            if p.get("sha") == sha and p.get("source") in ("api", "web"):
                status, concl = GL_STATUS.get(p.get("status"), ("queued", None))
                out.append({"id": p.get("id"), "status": status, "conclusion": concl, "url": p.get("web_url"),
                            "attempt": None, "workflow": None})
        return out
    return None


def _gh_state(status, conclusion):
    # Only conclusion "success" is green; skipped, neutral, cancelled or a missing conclusion count as red.
    if status != "completed":
        return "running"
    return "green" if conclusion == "success" else "red"


GL_JOB_STATE = {"success": "green", "failed": "red", "canceled": "red", "skipped": "absent", "manual": "absent"}


def full_suite_run(root, det, sha, branch, workflow, job=None):
    """state: green|red|running|absent (a successful read finds no run or job) |unknown (the read failed)."""
    absent = {"state": "absent", "url": None}
    unknown = {"state": "unknown", "url": None}
    if det.get("forge") == "github":
        d = _read(root, det, "full-suite-runs", sha=sha, workflow=workflow)
        if not isinstance(d, list):
            return unknown
        runs = [r for r in d if r.get("event") in ("push", "pull_request")]
        if not runs:
            return absent
        r = runs[0]
        if not job:
            return {"state": _gh_state(r.get("status"), r.get("conclusion")), "url": r.get("url")}
        jobs = _read(root, det, "run-jobs", run_id=r.get("databaseId"))
        if not isinstance(jobs, dict):
            return unknown
        for j in jobs.get("jobs") or []:
            if j.get("name") == job:
                return {"state": _gh_state(j.get("status"), j.get("conclusion")), "url": r.get("url")}
        return absent
    if det.get("forge") == "gitlab":
        d = _read(root, det, "full-suite-runs", branch=branch)
        if not isinstance(d, dict):
            return unknown
        if d.get("sha") != sha:
            return absent
        for j in d.get("jobs") or []:
            if j.get("name") == (job or workflow):
                state_ = GL_JOB_STATE.get(j.get("status"), "running")
                return {"state": state_, "url": d.get("web_url")}
    return absent


def required_checks(root, det, branch):
    if det.get("forge") == "github":
        d = _read(root, det, "required-checks", branch=branch)
        names = []
        for rule in d if isinstance(d, list) else []:
            if rule.get("type") == "required_status_checks":
                for c in (rule.get("parameters") or {}).get("required_status_checks") or []:
                    if c.get("context"):
                        names.append(c["context"])
        # An empty rules payload is "unknown": classic branch protection answers 200 with [].
        return {"kind": "list", "value": names, "state": "known"} if names else \
            {"kind": "list", "value": None, "state": "unknown"}
    if det.get("forge") == "gitlab":
        d = _read(root, det, "required-checks", branch=branch)
        if isinstance(d, dict) and "only_allow_merge_if_pipeline_succeeds" in d:
            return {"kind": "boolean", "value": bool(d["only_allow_merge_if_pipeline_succeeds"]), "state": "known"}
        return {"kind": "boolean", "value": None, "state": "unknown"}
    return {"kind": "list", "value": None, "state": "unknown"}


def merge_strategy(root, det):
    if det.get("forge") not in ("github", "gitlab"):
        return {"state": "unknown", "value": None}
    d = _read(root, det, "merge-strategy")
    if not isinstance(d, dict):
        return {"state": "unknown", "value": None}
    if det["forge"] == "github":
        allowed = [n for n, k in (("squash", "allow_squash_merge"), ("merge", "allow_merge_commit"),
                                  ("rebase", "allow_rebase_merge")) if d.get(k)]
        return {"state": "known", "value": allowed} if allowed else {"state": "unknown", "value": None}
    return {"state": "known", "value": d["merge_method"]} if d.get("merge_method") else \
        {"state": "unknown", "value": None}


def protection(root, det, branch):
    if det.get("forge") not in ("github", "gitlab"):
        return {"state": "unknown", "value": None}
    d = _read(root, det, "protection", branch=branch)
    if not d:  # None, [] and {}: empty is not none
        return {"state": "unknown", "value": None}
    return {"state": "known", "value": d}


def can_merge(root, det):
    unknown = {"value": "unknown", "detail": "permission read failed or no forge"}
    name = det.get("forge")
    if name == "github":
        res = run(command(det, "merge-strategy") + ["--jq", ".permissions"], cwd=root)
        d = _json(res)
        if isinstance(d, dict) and isinstance(d.get("permissions"), dict):
            d = d["permissions"]
        if not isinstance(d, dict) or not any(k in d for k in ("admin", "maintain", "push")):
            return unknown
        if d.get("push") or d.get("maintain") or d.get("admin"):
            return {"value": "yes", "detail": "push access; branch protection may still refuse the merge"}
        return {"value": "no", "detail": "no push, maintain or admin permission"}
    if name == "gitlab":
        d = _read(root, det, "merge-strategy")
        perms = (d or {}).get("permissions") if isinstance(d, dict) else None
        if not isinstance(perms, dict):
            return unknown
        levels = [(perms.get(k) or {}).get("access_level") for k in ("project_access", "group_access")]
        levels = [lv for lv in levels if isinstance(lv, int)]
        if not levels:
            return unknown
        top = max(levels)
        if top >= 40:
            return {"value": "yes", "detail": "access level %d (maintainer or above)" % top}
        if top >= 30:
            return {"value": "unknown", "detail": "access level 30 (developer): depends on protected-branch settings"}
        return {"value": "no", "detail": "access level %d is below developer" % top}
    return unknown
