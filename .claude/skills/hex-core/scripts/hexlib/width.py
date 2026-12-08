"""width: how many workers to run at once (plan "Width", ADR 0022 decision 9).

Build-bound phases: width = min(ready pipelines, preference, cores bound,
RAM bound, disk bound). Build-free phases (research, review, docs,
mechanical edits): width = min(items, preference). Preference is
`limits.max-workers` from config.resolve(): `auto` (the default) means no
preference bound. Width is at least 1 whenever items >= 1, and 0 for 0 items.

Machine figures (machine() reads them; tests inject a dict instead):
    cores    len(os.sched_getaffinity(0)) where available, else os.cpu_count()
    ram      MemAvailable from /proc/meminfo; elsewhere os.sysconf SC_AVPHYS_PAGES or
             SC_PHYS_PAGES x SC_PAGE_SIZE; unreadable -> None (that bound is dropped
             and named in "unknown")
    disk     shutil.disk_usage(free) of the worktrees home's nearest existing parent;
             on WSL (/proc/sys/kernel/osrelease contains "microsoft", or
             WSL_DISTRO_NAME set) the Windows volume /mnt/c instead, because the
             WSL disk image lives there; "disk_path" names what was read
Per-worker cost (assumed, overridable; no shipped file states a figure, so the
JSON marks them "assumed": true -- an open point for a measured run):
    cores_per_worker 2, ram_per_worker_gb 4, disk_per_worker_gb 10
    bound = floor(figure / per-worker cost), at least 1.

Functions
    machine(root) -> {"cores": int, "ram_gb": float or None, "disk_free_gb": float or None,
                      "disk_path": str, "wsl": bool}
        The worktrees home is the state.homes() `worktrees` path under root (default
        .agents/worktrees); disk_free_gb is None when the disk cannot be read.
    width(root, kind="build", items=None, plan=None, preference=None, machine_info=None,
          cores_per_worker=2, ram_per_worker_gb=4, disk_per_worker_gb=10) -> {
        "ok", "command": "width", "kind": "build"|"free", "width": int,
        "inputs": {"items", "items_source": "flag"|"plan", "preference", "preference_source":
                   "flag"|"config"|"default", machine figures..., per-worker costs, "assumed": true},
        "bounds": {"items": n, "preference": n or None, "cores": n, "ram": n or None, "disk": n or None},
        "bound_by": [names of the bounds equal to the result, in the order above],
        "unknown": [bounds dropped because a figure was unreadable]}
      items: --items N, else with --plan the count of plan.args(...)["ready"]; neither (for
      either kind), a plan that cannot be read, or a per-worker cost <= 0 -> ok false with
      "error", exit 2. preference None -> config.resolve(root) max-workers.
      Build-free ignores the machine bounds (they appear as None).

CLI
    hex.py width [--kind build|free] [--items N | --plan PLAN] [--preference N|auto]
                 [--cores-per-worker N] [--ram-per-worker-gb N] [--disk-per-worker-gb N] [--json]
"""

import math
import os
import re
import shutil
from pathlib import Path

from hexlib import config, state
from hexlib import plan as _plan

GB = 1024.0 ** 3
ASSUMED = {"cores_per_worker": 2, "ram_per_worker_gb": 4, "disk_per_worker_gb": 10}


def _osrelease():
    try:
        return Path("/proc/sys/kernel/osrelease").read_text(encoding="utf-8")
    except OSError:
        return ""


def _is_wsl():
    return "microsoft" in _osrelease().lower() or bool(os.environ.get("WSL_DISTRO_NAME"))


def _meminfo_gb():
    try:
        for ln in Path("/proc/meminfo").read_text(encoding="utf-8").splitlines():
            if ln.startswith("MemAvailable:"):
                return int(ln.split()[1]) / (1024.0 * 1024.0)  # kB -> GB
    except (OSError, ValueError, IndexError):
        pass
    try:
        pages = os.sysconf("SC_AVPHYS_PAGES") if "SC_AVPHYS_PAGES" in os.sysconf_names else os.sysconf("SC_PHYS_PAGES")
        return pages * os.sysconf("SC_PAGE_SIZE") / GB
    except (ValueError, OSError, AttributeError):
        return None


def machine(root):
    try:
        cores = len(os.sched_getaffinity(0))
    except AttributeError:
        cores = os.cpu_count() or 1
    wsl = _is_wsl()
    try:
        home = state.homes(root, state.find_memory(root))["worktrees"]["path"]
    except Exception:  # a broken hex.md must not stop the width
        home = ".agents/worktrees"
    probe = Path(root) / home
    while not probe.exists() and probe != probe.parent:
        probe = probe.parent
    if wsl and Path("/mnt/c").is_dir():
        probe = Path("/mnt/c")
    try:
        disk = shutil.disk_usage(str(probe)).free / GB
    except OSError:
        disk = None
    return {"cores": cores, "ram_gb": _meminfo_gb(), "disk_free_gb": disk, "disk_path": str(probe), "wsl": wsl}


def _bound(figure, cost):
    return None if figure is None else max(1, int(math.floor(figure / cost)))


def _fail(error, **extra):
    res = {"ok": False, "command": "width", "error": error}
    res.update(extra)
    return res


def width(root, kind="build", items=None, plan=None, preference=None, machine_info=None,
          cores_per_worker=2, ram_per_worker_gb=4, disk_per_worker_gb=10):
    costs = {"cores_per_worker": cores_per_worker, "ram_per_worker_gb": ram_per_worker_gb,
             "disk_per_worker_gb": disk_per_worker_gb}
    if not all(isinstance(c, (int, float)) and math.isfinite(c) and c > 0 for c in costs.values()):
        return _fail("per-worker costs must be finite and positive")
    items_source = "flag"
    if items is None:
        if plan is None:
            return _fail("%s width needs --items N or --plan PLAN" % kind)
        try:
            res = _plan.args(root, plan)
        except Exception as e:  # plan.args may raise on a missing or unreadable plan
            return _fail("cannot read the ready pipelines of %s: %s" % (plan, e))
        if not isinstance(res, dict) or not res.get("ok", True) or not isinstance(res.get("ready"), list):
            errs = res.get("errors") if isinstance(res, dict) else None
            msgs = [e.get("message", str(e)) if isinstance(e, dict) else str(e) for e in (errs or [])]
            return _fail("cannot read the ready pipelines of %s: %s" % (plan, "; ".join(msgs) or "no ready list"))
        items, items_source = len(res["ready"]), "plan"
    if items < 0:
        return _fail("--items must be >= 0")
    if preference is None:
        v = config.resolve(root)["values"]["limits.max-workers"]
        preference, pref_source = v["value"], ("default" if v["source"] == "default" else "config")
    else:
        pref_source = "flag"
    try:
        pref = None if preference == "auto" else int(preference)
    except (TypeError, ValueError):
        return _fail("--preference must be 'auto' or an integer >= 1")
    if pref is not None and pref < 1:
        return _fail("--preference must be 'auto' or an integer >= 1")
    mach = None
    bounds = {"items": items, "preference": pref, "cores": None, "ram": None, "disk": None}
    unknown = []
    if kind == "build":
        mach = machine_info if machine_info is not None else machine(root)
        bounds["cores"] = _bound(mach.get("cores"), cores_per_worker)
        bounds["ram"] = _bound(mach.get("ram_gb"), ram_per_worker_gb)
        bounds["disk"] = _bound(mach.get("disk_free_gb"), disk_per_worker_gb)
        unknown = [n for n, k in (("cores", "cores"), ("ram", "ram"), ("disk", "disk")) if bounds[k] is None]
    live = [v for v in bounds.values() if v is not None]
    w = 0 if items == 0 else max(1, min(live))
    inputs = {"items": items, "items_source": items_source, "preference": preference,
              "preference_source": pref_source, "assumed": True}
    inputs.update(costs)
    inputs.update({k: (mach or {}).get(k) for k in ("cores", "ram_gb", "disk_free_gb", "disk_path", "wsl")})
    return {"ok": True, "command": "width", "kind": kind, "width": w, "inputs": inputs, "bounds": bounds,
            "bound_by": [n for n in ("items", "preference", "cores", "ram", "disk") if bounds[n] == w],
            "unknown": unknown}


def format_width(res):
    if not res["ok"]:
        return ["width: " + res["error"]]
    b = res["bounds"]
    out = ["width: %d (%s)" % (res["width"], res["kind"]),
           "  bounds: " + ", ".join("%s %s" % (k, "-" if v is None else v) for k, v in b.items()),
           "  bound by: " + (", ".join(res["bound_by"]) or "-")]
    if res["unknown"]:
        out.append("  unknown (dropped): " + ", ".join(res["unknown"]))
    return out


def cli_width(a, root):
    pref = None
    if a.preference is not None:
        if a.preference != "auto" and not re.fullmatch(r"[0-9]+", a.preference):
            res = _fail("--preference must be 'auto' or an integer >= 1")
            return res, format_width(res), 2
        pref = a.preference
    res = width(root, a.kind, a.items, a.plan, pref, None, a.cores_per_worker, a.ram_per_worker_gb,
                a.disk_per_worker_gb)
    return res, format_width(res), 0 if res["ok"] else 2


def register(sub):
    p = sub.add_parser("width", help="derived worker width for a phase")
    p.add_argument("--kind", choices=("build", "free"), default="build")
    p.add_argument("--items", type=int)
    p.add_argument("--plan")
    p.add_argument("--preference")
    p.add_argument("--cores-per-worker", type=float, default=2)
    p.add_argument("--ram-per-worker-gb", type=float, default=4)
    p.add_argument("--disk-per-worker-gb", type=float, default=10)
    p.add_argument("--json", action="store_true")
    p.set_defaults(func=cli_width)


def selftest():
    fails = []
    m = {"cores": 8, "ram_gb": 16.0, "disk_free_gb": 100.0, "disk_path": "/", "wsl": False}
    r = width(Path("/nonexistent-hex-selftest"), "build", 9, None, "auto", m)
    if r["width"] != 4 or r["bound_by"] != ["cores", "ram"]:
        fails.append("width: min of the machine bounds")
    if width(Path("/nonexistent-hex-selftest"), "free", 0, None, "auto")["width"] != 0:
        fails.append("width: 0 items")
    return fails
