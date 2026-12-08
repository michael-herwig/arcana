"""Tests for hex-core/workflows/drive.js: syntax, and the executor run against a scripted agent().

The Workflow runtime is not available here, so a small node harness supplies `args`, `agent`,
`log` and `phase`, wraps the script body in an async function, and runs it. Skipped (with the
reason) when node is not on PATH.
"""
import json
import shutil
import subprocess
from pathlib import Path

import pytest

DRIVE = Path(__file__).resolve().parents[1] / "hex-core" / "workflows" / "drive.js"
NODE = shutil.which("node")  # read at import: the autouse fixture narrows PATH to git and python3
needs_node = pytest.mark.skipif(NODE is None, reason="node not on PATH; drive.js not exercised")

HARNESS = r"""
const fs = require('fs')
const [src, argsJson, scriptJson] = process.argv.slice(2)
const body = fs.readFileSync(src, 'utf8').replace(/^export const meta/m, 'const meta')
const script = JSON.parse(scriptJson)  // {"<step>": [status, ...]} consumed per call
const calls = []
let live = 0, peak = 0
async function agent(prompt, opts) {
  calls.push({ prompt, opts })
  live++; peak = Math.max(peak, live)
  await new Promise((r) => setTimeout(r, 5))
  live--
  const step = /brief \S+ (\S+)`/.exec(prompt)[1]
  const status = (script[step] || []).shift() || 'done'
  if (status === 'null') return null
  if (status === 'nosha') return { status: 'done', sha: '', note: 'said done' }
  return { status, sha: status === 'done' ? 'a'.repeat(40) : '', note: status + ' note\nline two' }
}
const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor
const fn = new AsyncFunction('args', 'agent', 'log', 'phase', body)
fn(JSON.parse(argsJson), agent, () => {}, () => {})
  .then((out) => console.log(JSON.stringify({ out, calls, peak })))
  .catch((e) => { console.log(JSON.stringify({ error: String(e) })); process.exit(1) })
"""

CLASSES = {"light": {"model": "m-light", "effort": "low"}, "standard": {"model": "m-std", "effort": "medium"},
           "standard-high": {"model": "m-std", "effort": "high"}, "deep": {"model": "m-deep", "effort": "high"}}


def args(**over):
    a = {"plan": ".agents/plans/p.md", "spine": "/abs/hex.py", "root": "/abs/root", "width": 2,
         "classes": CLASSES,
         "chains": [{"id": "wave", "steps": ["wave"], "after": [], "class": "standard"},
                    {"id": "P1", "steps": ["P1.1", "P1.2"], "after": ["wave"], "class": "standard"},
                    {"id": "P2", "steps": ["P2.1"], "after": ["wave"], "class": "standard-high"},
                    {"id": "P3", "steps": ["P3.1"], "after": ["P1"], "class": "standard"}]}
    a.update(over)
    a.setdefault("briefs", {s: "python3 '/abs/my spine/hex.py' --root /abs/root brief .agents/plans/p.md " + s
                            for c in a["chains"] for s in c["steps"]})
    return a


def drive(tmp_path, a, script=None):
    h = tmp_path / "harness.js"
    h.write_text(HARNESS, encoding="utf-8")
    r = subprocess.run([NODE, str(h), str(DRIVE), json.dumps(a), json.dumps(script or {})],
                       capture_output=True, text=True, encoding="utf-8", timeout=60)
    assert r.returncode == 0, r.stdout + r.stderr
    return json.loads(r.stdout)


def by_step(res):
    return {s["step"]: s for s in res["out"]["steps"]}


def test_meta_is_a_literal_with_the_saved_name():
    text = DRIVE.read_text(encoding="utf-8")
    assert text.startswith("export const meta = {")
    assert "name: 'hex-drive'" in text
    for banned in ("Date.now", "Math.random", "new Date()"):
        assert banned not in text  # they throw in a workflow (resume)


@needs_node
def test_node_check(tmp_path):
    # node --check cannot parse top-level return in a module; check the body as a function instead.
    res = drive(tmp_path, {"chains": "not a list"})
    assert res["out"]["ok"] is False


@needs_node
def test_all_done_order_and_explicit_model(tmp_path):
    res = drive(tmp_path, args())
    out = res["out"]
    assert out["chains"] == {"wave": "complete", "P1": "complete", "P2": "complete", "P3": "complete"}
    order = [c["prompt"].split(" brief ")[1].split()[1].rstrip("`") for c in res["calls"]]
    assert order[0] == "wave" and order.index("P1.1") < order.index("P1.2") < order.index("P3.1")
    for c in res["calls"]:
        assert c["opts"]["model"] and c["opts"]["effort"] and c["opts"]["schema"]
        assert "\n" not in c["prompt"]
        assert c["prompt"].startswith("Run `python3 '/abs/my spine/hex.py' --root /abs/root brief .agents/plans/p.md ")
    p2 = [c for c in res["calls"] if " P2.1`" in c["prompt"]][0]
    assert p2["opts"]["model"] == "m-std" and p2["opts"]["effort"] == "high"


@needs_node
def test_agent_type_is_passed_only_when_args_carry_one(tmp_path):
    res = drive(tmp_path, args(agent="hex-builder"))
    assert res["calls"] and all(c["opts"]["agentType"] == "hex-builder" for c in res["calls"])
    assert all(c["opts"]["model"] and c["opts"]["effort"] for c in res["calls"])  # model and effort stay per spawn
    res = drive(tmp_path, args())
    assert res["calls"] and all("agentType" not in c["opts"] for c in res["calls"])
    res = drive(tmp_path, args(agent=None))
    assert all("agentType" not in c["opts"] for c in res["calls"])


@needs_node
def test_width_bounds_concurrent_chains(tmp_path):
    chains = [{"id": "C%d" % i, "steps": ["C%d.1" % i], "after": [], "class": "standard"} for i in range(6)]
    assert drive(tmp_path, args(chains=chains, width=2))["peak"] == 2
    assert drive(tmp_path, args(chains=chains, width=1))["peak"] == 1


@needs_node
def test_retry_ladder_same_class_then_one_up(tmp_path):
    res = drive(tmp_path, args(), {"P1.1": ["failed", "failed", "done"]})
    s = by_step(res)["P1.1"]
    assert s["status"] == "done"
    assert [a["class"] for a in s["attempts"]] == ["standard", "standard", "standard-high"]
    retries = [c for c in res["calls"] if " P1.1`" in c["prompt"]]
    assert "previous attempt failed" in retries[1]["prompt"] and "\n" not in retries[1]["prompt"]


@needs_node
def test_residue_stops_chain_and_strands_dependents(tmp_path):
    res = drive(tmp_path, args(), {"P1.1": ["failed", "failed", "failed"]})
    s = by_step(res)
    assert s["P1.1"]["status"] == "failed" and s["P1.1"]["residue"]
    assert s["P1.2"]["status"] == "not-run" and s["P3.1"]["status"] == "stranded"
    assert s["P2.1"]["status"] == "done"
    assert res["out"]["chains"]["P1"] == "stopped" and res["out"]["chains"]["P3"] == "stopped"


@needs_node
def test_infeasible_and_blocked_are_not_retried(tmp_path):
    res = drive(tmp_path, args(), {"P2.1": ["infeasible"], "P1.1": ["blocked"]})
    s = by_step(res)
    assert len(s["P2.1"]["attempts"]) == 1 and s["P2.1"]["status"] == "infeasible"
    assert len(s["P1.1"]["attempts"]) == 1 and s["P1.1"]["status"] == "blocked"


@needs_node
def test_null_agent_counts_as_failed(tmp_path):
    res = drive(tmp_path, args(), {"wave": ["null", "done"]})
    assert by_step(res)["wave"]["attempts"][0]["status"] == "failed"
    assert res["out"]["chains"]["P3"] == "complete"


@needs_node
def test_dependency_outside_args_is_complete(tmp_path):
    chains = [{"id": "P3", "steps": ["P3.1"], "after": ["P1"], "class": "standard"}]
    assert drive(tmp_path, args(chains=chains))["out"]["chains"] == {"P3": "complete"}


@needs_node
def test_done_without_a_sha_is_retried(tmp_path):
    a = args(chains=[{"id": "P1", "steps": ["P1.1"], "after": [], "class": "standard"}])
    res = drive(tmp_path, a, {"P1.1": ["nosha", "done"]})
    s = by_step(res)["P1.1"]
    assert s["status"] == "done" and len(s["attempts"]) == 2
    assert "without a commit sha" in res["calls"][1]["prompt"]


@needs_node
def test_missing_brief_command_or_effort(tmp_path):
    a = args()
    del a["briefs"]["P3.1"]
    assert drive(tmp_path, a)["out"]["ok"] is False
    classes = dict(CLASSES, standard={"model": "m-std"})
    res = drive(tmp_path, args(classes=classes, chains=[{"id": "P1", "steps": ["P1.1"], "after": [], "class": "standard"}]))
    assert res["calls"][0]["opts"]["effort"] == "high"
