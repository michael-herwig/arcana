#!/usr/bin/env python3
"""Arming test for the hex-native bundle (hex-guard hook, hex-permissions settings, nine agents).

Not a pytest module (the name does not match `test_*.py`): run it with
`task hex:arming`. It releases every member and the bundle to a throwaway local
registry, installs the bundle into a scratch grim project, checks that grim
armed the client configuration and wrote the agent files (native frontmatter,
body kept byte for byte: the spine `agents` verb reports each `current`), then
pipes a Claude-native PreToolUse payload through grim's launcher and checks the
guard's decision end to end.

The guard hook runs `ocx package exec ocx.sh/arcana/hex:<V> -- hex ...`; the test puts the shim
`crates/hex/tests/shim/ocx` first on PATH, which runs `$HEX_SPINE_BIN` (a prebuilt binary, else
`cargo build -p hex`) and pins `HEX_SHIM_VERSION` to the `hex` package version. Without `cargo` the
test prints `arming skipped: no cargo` and exits 0.

Registry: `HEX_ARMING_REGISTRY=host:port` uses an existing insecure registry
(the CI service); otherwise a `registry:2` container is started on a free
localhost port and always removed. Everything else lives under one temp dir;
grim runs with HOME, XDG_* and GRIM_HOME inside it, so nothing under the real
home directory is read or written. Needs grim 0.17 or later, git, python3 3.9+.
Stdlib only. Prints one PASS/FAIL line per assertion; exit 1 on any failure.
"""
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SHIM = ROOT / "crates/hex/tests/shim"
NS = "hex-arming"
VERSION = "0.0.1"
MATCHERS = ("Bash", "Edit|Write|MultiEdit|NotebookEdit")
ASK_RULES = ("Bash(gh pr merge:*)", "Bash(git push origin main)")
MANAGED_KEY = "com.grimoire.managed"
AGENTS = ("hex-explorer", "hex-architecture-explorer", "hex-researcher", "hex-reviewer",
          "hex-doc-reviewer", "hex-simulator", "hex-architect-worker", "hex-builder", "hex-tester")

failures = 0


def check(name, ok, detail=""):
    global failures
    if not ok:
        failures += 1
    print("%s %s%s" % ("PASS" if ok else "FAIL", name, "" if ok or not detail else ": " + detail))
    return ok


def guard_entries():
    """Sorted (event, matcher or None) of every `[[hooks]]` entry in hex-guard's hook.toml.

    A line parse, not tomllib: the test promises python3 3.9+.
    """
    entries = []
    for block in (ROOT / "hex/hex-guard/hook.toml").read_text().split("[[hooks]]")[1:]:
        found = dict(re.findall(r'^(event|matcher) = "([^"]*)"$', block, re.M))
        entries.append((found.get("event"), found.get("matcher")))
    return sorted(entries, key=lambda e: (e[0] or "", e[1] or ""))


def guard_pins():
    """Sorted distinct `ocx.sh/arcana/hex:<V>` package ids in hook.toml's `argv` lines."""
    text = (ROOT / "hex/hex-guard/hook.toml").read_text()
    return sorted(set(re.findall(r'^argv = \[.*"(ocx\.sh/arcana/hex:[^"]*)"', text, re.M)))


def allow_rule(version):
    """The one allow rule hex-permissions ships (C-2905), for the hex package `version`."""
    return "Bash(ocx package exec ocx.sh/arcana/hex:%s -- hex *)" % version


def allow_call(version):
    """The call the allow rule covers, without arguments."""
    return "ocx package exec ocx.sh/arcana/hex:%s -- hex" % version


def allow_negatives(version):
    """Commands S-2906 says need a fresh approval under `allow_rule(version)`."""
    line = allow_call(version)
    other = line.replace(version, version + "1")
    return [line + " status && rm x", line + " status $(cmd)", "X=1 " + line + " status",
            line + " status; rm x", line + " status | sh", line + " status `cmd`",
            "ocx package exec ocx.sh/arcana/hex:0.0.1 -- hex status", other + " status",
            "ocx package exec ocx.sh/arcana/hex:%s -- sh -c x" % version, line + "x status",
            "ocx package exec other/pkg:%s -- hex status" % version, "rm x"]


def auto_approved(allow, command):
    """Model of Claude Code's Bash allow matching, conservative on compound commands.

    A `*` in a rule matches anything; a command with a list, pipe, background, newline,
    substitution or redirection operator is never auto-approved, because the client checks
    each part and the model stays on the safe side. Not Claude Code itself: S-2906 is checked
    against the rule text, not the client.
    """
    if re.search(r"&&|\|\||[;|&\n`<>]|\$\(", command):
        return False
    for rule in allow:
        m = re.fullmatch(r"Bash\((.*)\)", rule)
        if m and re.fullmatch(".*".join(map(re.escape, m.group(1).split("*"))), command):
            return True
    return False


def parse_decision(stdout):
    """Return (permissionDecision or None, parsed): `parsed` is False when stdout is not JSON."""
    try:
        out = json.loads(stdout) if stdout.strip() else {}
    except ValueError:
        return None, False
    return out.get("hookSpecificOutput", {}).get("permissionDecision"), True


def run(cmd, env=None, cwd=None, stdin=None, check_rc=True, timeout=120):
    feed = {"input": stdin} if isinstance(stdin, str) else {"stdin": stdin}
    p = subprocess.run(cmd, env=env, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                       universal_newlines=True, timeout=timeout, **feed)
    if check_rc and p.returncode != 0:
        raise RuntimeError("%s -> exit %d\n%s" % (" ".join(map(str, cmd)), p.returncode, p.stdout))
    return p


def start_registry():
    """Return (host:port, container name or None)."""
    given = os.environ.get("HEX_ARMING_REGISTRY")
    if given:
        return given, None
    name = "hex-arming-%s" % uuid.uuid4().hex[:8]
    run(["docker", "run", "-d", "--rm", "--name", name, "-p", "127.0.0.1::5000", "registry:2"])
    try:
        port = run(["docker", "port", name, "5000/tcp"]).stdout.split()[-1].rsplit(":", 1)[1]
    except BaseException:
        subprocess.run(["docker", "rm", "-f", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        raise
    return "127.0.0.1:%s" % port, name


def wait_registry(addr):
    import time
    import urllib.request
    for _ in range(40):
        try:
            urllib.request.urlopen("http://%s/v2/" % addr, timeout=2).close()
            return
        except Exception:
            time.sleep(0.5)
    raise RuntimeError("registry %s did not come up" % addr)


def frontmatter(text):
    """Top-level `key: value` pairs of a Markdown file's YAML frontmatter (scalars only, quotes stripped)."""
    out = {}
    lines = text.split("\n")
    if lines and lines[0] == "---":
        for line in lines[1:]:
            if line == "---":
                break
            if line[:1] not in (" ", "#", "") and ":" in line:
                k, v = line.split(":", 1)
                out[k.strip()] = v.strip().strip("'\"")
    return out


def managed_entries(settings):
    """Yield (event, entry) for every grim-managed hook entry in a Claude settings dict."""
    for event, entries in (settings.get("hooks") or {}).items():
        for entry in entries:
            if MANAGED_KEY in json.dumps(entry):
                yield event, entry


def spine():
    """Return (spine binary, hex package version), or None without cargo.

    `HEX_SPINE_BIN` takes a prebuilt binary; otherwise `cargo build -p hex` makes one. Runs before
    the scratch HOME is set, so cargo and rustup see the real one.
    """
    if shutil.which("cargo") is None:
        return None
    manifest = str(ROOT / "Cargo.toml")
    meta = json.loads(run(["cargo", "metadata", "--no-deps", "--format-version", "1",
                           "--manifest-path", manifest]).stdout)
    version = next(p["version"] for p in meta["packages"] if p["name"] == "hex")
    binary = os.environ.get("HEX_SPINE_BIN")
    if not binary:
        run(["cargo", "build", "-p", "hex", "--manifest-path", manifest, "-j", "4"], timeout=1800)
        binary = str(Path(meta["target_directory"]) / "debug" / "hex")
    # The launcher runs with cwd=<project>, so a relative path would not resolve there.
    return str(Path(binary).resolve()), version


def main():
    built = spine()
    if built is None:
        print("arming skipped: no cargo")
        return
    spine_bin, spine_version = built
    tmp = Path(tempfile.mkdtemp(prefix="hex-arming-"))
    container = None
    try:
        addr, container = start_registry()
        wait_registry(addr)
        home = tmp / "home"
        grim_home = tmp / "grimhome"
        proj = tmp / "proj"
        for d in (home, grim_home, proj):
            d.mkdir()
        env = dict(os.environ, HOME=str(home), GRIM_HOME=str(grim_home),
                   XDG_CONFIG_HOME=str(home / ".config"), XDG_DATA_HOME=str(home / ".local/share"),
                   XDG_CACHE_HOME=str(home / ".cache"), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null",
                   GIT_AUTHOR_NAME="arming", GIT_AUTHOR_EMAIL="arming@example.invalid",
                   GIT_COMMITTER_NAME="arming", GIT_COMMITTER_EMAIL="arming@example.invalid",
                   HEX_SPINE_BIN=spine_bin, HEX_SHIM_VERSION=spine_version,
                   PATH=os.pathsep.join([str(SHIM), os.environ.get("PATH", "")]))
        for k in ("GRIM_DEFAULT_REGISTRY", "GRIM_REGISTRY"):
            env.pop(k, None)

        def grim(*args, **kw):
            return run(["grim"] + list(args), env=env, cwd=str(proj), **kw)

        def git(*args, **kw):
            return run(["git"] + list(args), env=env, cwd=str(proj), **kw)

        # A hex project: hex.md with a Pointers heading, committed.
        git("init", "-q", "-b", "main")
        memory = proj / ".agents" / "memory"
        memory.mkdir(parents=True)
        (memory / "hex.md").write_text("# hex memory\n\n## Pointers\n")
        git("add", ".agents")
        git("commit", "-q", "-m", "init")

        grim("init")
        grim("config", "set", "options.experimental.hooks", "true")
        grim("config", "set", "options.experimental.settings", "true")
        grim("config", "set", "options.clients", "claude")
        grim("config", "registry", "add", "local", "--oci", addr, "--insecure", "--default")
        # Members and bundle share one namespace; the bundle names members as `./<name>:latest`,
        # and a release cascades its version to `latest`.
        base = "%s/%s" % (addr, NS)
        grim("release", str(ROOT / "hex/hex-guard"), "%s/hex-guard:%s" % (base, VERSION))
        grim("release", str(ROOT / "hex/settings/hex-permissions.toml"),
             "%s/hex-permissions:%s" % (base, VERSION), "--kind", "settings")
        for a in AGENTS:
            grim("release", str(ROOT / "hex/agents" / (a + ".md")), "%s/%s:%s" % (base, a, VERSION),
                 "--kind", "agent")
        bundle_ref = "%s/hex-native:%s" % (base, VERSION)
        grim("release", str(ROOT / "hex/hex-native.toml"), bundle_ref, "--kind", "bundle")
        grim("add", "--kind", "bundle", bundle_ref, "--trust-workspace", "--install",
             stdin=subprocess.DEVNULL)

        # Arming: the client's own settings file.
        local = proj / ".claude" / "settings.local.json"
        settings = json.loads(local.read_text()) if local.exists() else {}
        managed = list(managed_entries(settings))
        pre = [e for ev, e in managed if ev == "PreToolUse"]
        stop = [e for ev, e in managed if ev == "Stop"]
        for m in MATCHERS:
            check("settings.local.json: managed PreToolUse entry for matcher %s" % m,
                  any(e.get("matcher") == m for e in pre), "got %s" % [e.get("matcher") for e in pre])
        check("settings.local.json: managed Stop entry", len(stop) >= 1)

        # Launcher command and root token from the first managed entry.
        launcher, token = None, None
        for _ev, e in managed:
            for h in e.get("hooks", []):
                parts = shlex.split(h.get("command", ""))
                if len(parts) >= 4 and parts[0].endswith("grim-hook"):
                    launcher, token = parts[0], parts[3]
        check("settings.local.json: managed command is the grim-hook launcher", launcher is not None)

        dispatch_path = grim_home / "hooks" / "dispatch.json"
        dispatch = json.loads(dispatch_path.read_text()) if dispatch_path.exists() else {}
        hooks = [h for r in (dispatch.get("roots") or {}).values() for h in r.get("hooks", [])
                 if h.get("artifact") == "hex-guard"]
        got = sorted(((h.get("event"), h.get("matcher")) for h in hooks),
                     key=lambda e: (e[0] or "", e[1] or ""))
        want = guard_entries()
        pins = guard_pins()
        check("hook.toml: every argv pins ocx.sh/arcana/hex at the hex package version",
              pins == ["ocx.sh/arcana/hex:%s" % spine_version], "got %s, hex is %s" % (pins, spine_version))
        check("dispatch.json: artifact hex-guard with every hook.toml entry", got == want,
              "got %d, want %d: %s" % (len(got), len(want), sorted(set(got) ^ set(want), key=str)))

        # Settings: permissions.ask in whichever claude settings file grim wrote.
        asks = []
        for f in (proj / ".claude").glob("settings*.json"):
            asks += (json.loads(f.read_text()).get("permissions") or {}).get("ask", [])
        check("permissions.ask holds the settings rules", all(r in asks for r in ASK_RULES),
              "got %s" % asks)

        allows = []
        for f in (proj / ".claude").glob("settings*.json"):
            allows += (json.loads(f.read_text()).get("permissions") or {}).get("allow", [])
        check("permissions.allow is exactly the pinned hex call", allows == [allow_rule(spine_version)],
              "got %s" % allows)
        approved = [c for c in allow_negatives(spine_version) if auto_approved(allows, c)]
        check("permissions.allow: the hex call is approved, no S-2906 negative is",
              auto_approved(allows, allow_call(spine_version) + " status") and not approved,
              "approved %s" % approved)

        # Agents: grim writes each member as <proj>/.claude/agents/<name>.md.
        agents_dir = proj / ".claude" / "agents"
        texts = {a: (agents_dir / (a + ".md")).read_text() if (agents_dir / (a + ".md")).exists() else None
                 for a in AGENTS}
        check("agents: all nine files in .claude/agents", all(t is not None for t in texts.values()),
              "missing %s" % [a for a, t in texts.items() if t is None])
        fm = {a: frontmatter(t) for a, t in texts.items() if t is not None}
        exp = fm.get("hex-explorer", {})
        tools = [t.strip() for t in exp.get("tools", "").split(",")]
        check("hex-explorer frontmatter: native tools field lists Read, Grep, Glob",
              all(t in tools for t in ("Read", "Grep", "Glob")), "got %r" % exp.get("tools"))
        check("hex-explorer frontmatter: omitClaudeMd is true", exp.get("omitClaudeMd") == "true",
              "got %r" % exp.get("omitClaudeMd"))
        bld = [t.strip() for t in fm.get("hex-builder", {}).get("tools", "").split(",")]
        check("hex-builder frontmatter: native tools allowlist without Agent", "Edit" in bld and "Agent" not in bld,
              "got %r" % fm.get("hex-builder", {}).get("tools"))
        check("agents: no model or effort key in any frontmatter",
              not [a for a, f in fm.items() if "model" in f or "effort" in f],
              "got %s" % [a for a, f in fm.items() if "model" in f or "effort" in f])
        p = run([spine_bin, "--root", str(proj), "agents", "--json"], env=env, cwd=str(proj), check_rc=False)
        try:
            report = json.loads(p.stdout)
        except ValueError:
            report = None
        check("spine agents --json parses", report is not None, p.stdout[:300])
        # {"roles": {<role>: {"name": ..., "path": ..., "current": bool}}}
        names = {r.get("name"): r.get("current") for r in ((report or {}).get("roles") or {}).values()}
        check("spine agents --json: all nine current (grim kept the body byte for byte)",
              all(names.get(a) is True for a in AGENTS), "got %s" % names)

        # End to end through the launcher.
        if launcher is None:
            check("launcher: deny a commit on the locked branch", False, "no launcher found")
            check("launcher: git status gets no deny", False, "no launcher found")
            return
        git("checkout", "-q", "-b", "feat")
        git("branch", "backup/feat-pre-finalize")

        def decide(command):
            payload = {"session_id": "arming", "transcript_path": str(tmp / "t.jsonl"), "cwd": str(proj),
                       "hook_event_name": "PreToolUse", "tool_name": "Bash",
                       "tool_input": {"command": command}, "tool_use_id": "toolu_arming",
                       "permission_mode": "default"}
            p = run([launcher, "claude", "PreToolUse", token], env=env, cwd=str(proj),
                    stdin=json.dumps(payload), check_rc=False)
            decision, parsed = parse_decision(p.stdout)
            return decision, parsed, p.returncode, p.stdout.strip()

        d, _parsed, _rc, raw = decide("git commit -m x")
        check("launcher: deny a commit on the finalize-locked branch", d == "deny", raw[:300])
        d, parsed, rc, raw = decide("git status")
        check("launcher: git status gets no deny", d != "deny" and parsed and rc == 0,
              "exit %d, %s" % (rc, raw[:300]))
    finally:
        if container:
            subprocess.run(["docker", "rm", "-f", container], stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL)
        shutil.rmtree(str(tmp), ignore_errors=True)


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:  # setup failure: report as one FAIL and exit 1
        failures += 1
        print("FAIL arming setup: %s" % exc)
    sys.exit(1 if failures else 0)
