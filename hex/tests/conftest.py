"""Shared fixtures for the spine tests.

Every test runs with an isolated HOME and git config, and a PATH that holds
only `git`, `python3` and the fake forge CLIs a test installs. The real `gh`
or `glab` on the machine is never reachable, so no test contacts a forge.

Fixtures:
    repo         a git repository on `main` with one commit (Repo helper)
    remote       a bare repository added to `repo` as `origin`, `main` pushed
    fake_forge   writes fake `gh` / `glab` executables answering from a rule table
    hex_run      runs the HEX_SPINE_BIN binary as a subprocess, parses --json output
    hex_prefix   the binary's compiled invocation, `ocx package exec ocx.sh/arcana/hex:<V> -- hex`

The spine is the Rust binary: HEX_SPINE_BIN names it (`task hex:spine` builds
it and exports the variable). Without it a test that uses `hex_run` or
`hex_prefix` fails at setup with the MISSING_BIN line.
`spine_expect(python_value, binary_value)` returns `binary_value`: the
Python spine is gone, the pair stays so a test keeps its two readings.
"""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

sys.dont_write_bytecode = True  # the spine and its tests never write __pycache__

MISSING_BIN = "HEX_SPINE_BIN is not set: build with cargo build -p hex"


def spine_bin():
    """The binary under test; fails the requesting test's setup when HEX_SPINE_BIN is unset."""
    path = os.environ.get("HEX_SPINE_BIN")
    if not path:
        pytest.fail(MISSING_BIN, pytrace=False)
    return path


def install_native_fake(script):
    """On Windows, which runs no `#!` script, put hex-fake-cli beside `script` as `<script>.exe`.

    The launcher runs the script with the interpreter of its first line: this Python.
    """
    text = script.read_text(encoding="utf-8").split("\n", 1)[1]
    script.write_text("#!%s\n%s" % (sys.executable, text), encoding="utf-8")
    shutil.copyfile(Path(spine_bin()).with_name("hex-fake-cli.exe"), str(script) + ".exe")


def spine_expect(python_value, binary_value):
    """The value a test expects where adr_0029 lets the binary differ from the old Python spine."""
    return binary_value


GITCONFIG = """[user]
\tname = Test User
\temail = test@example.com
[init]
\tdefaultBranch = main
[commit]
\tgpgsign = false
[tag]
\tgpgsign = false
[protocol "file"]
\tallow = always
[advice]
\tdetachedHead = false
"""

FAKE_CLI = r'''#!/usr/bin/env python3
"""Fake forge CLI: answers from the JSON rule table in $FAKE_FORGE_RULES."""
import json, os, sys
name = os.path.basename(sys.argv[0])
args = sys.argv[1:]
with open(os.environ["FAKE_FORGE_LOG"], "a") as log:
    log.write(json.dumps({"cli": name, "args": args, "cwd": os.getcwd(),
                          "env": {k: os.environ[k] for k in ("GH_TOKEN", "GITHUB_TOKEN", "GITLAB_TOKEN", "GH_HOST")
                                  if k in os.environ}}) + "\n")
with open(os.environ["FAKE_FORGE_RULES"]) as f:
    rules = json.load(f).get(name, [])
best = None
for r in rules:
    pre = r["args"]
    if args[:len(pre)] == pre and (not r.get("exact") or len(args) == len(pre)):
        if best is None or len(pre) > len(best["args"]):
            best = r
if best is None:
    sys.stderr.write("fake %s: no rule for %r\n" % (name, args))
    sys.exit(1)
sys.stdout.write(best.get("stdout", ""))
sys.stderr.write(best.get("stderr", ""))
sys.exit(best.get("code", 0))
'''


@pytest.fixture(autouse=True)
def isolated_env(tmp_path_factory, monkeypatch):
    base = tmp_path_factory.mktemp("env")
    home, sysbin, fakebin = base / "home", base / "sysbin", base / "fakebin"
    for d in (home, sysbin, fakebin):
        d.mkdir()
    (home / ".gitconfig").write_text(GITCONFIG, encoding="utf-8")
    path = [str(fakebin), str(sysbin)]
    if os.name == "nt":
        # CreateProcess looks for git.exe, not a link named git, and git.exe needs the DLLs beside it:
        # put the real directories on PATH instead of links.
        # Git for Windows' cmd\git.exe puts its own sh on PATH: without it a push to a local
        # bare repository cannot start receive-pack.
        git = Path(shutil.which("git"))
        launcher = next((d / "cmd" for d in git.parents if (d / "cmd" / "git.exe").is_file()), git.parent)
        path += [str(launcher), os.path.dirname(sys.executable)]
    else:
        for tool, target in (("git", shutil.which("git")), ("python3", sys.executable)):
            os.symlink(target, str(sysbin / tool))
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setenv("USERPROFILE", str(home))  # expanduser on Windows
    monkeypatch.setenv("GIT_CONFIG_GLOBAL", str(home / ".gitconfig"))
    monkeypatch.setenv("GIT_CONFIG_NOSYSTEM", "1")
    monkeypatch.setenv("PATH", os.pathsep.join(path))
    monkeypatch.setenv("PYTHONDONTWRITEBYTECODE", "1")
    monkeypatch.setenv("GIT_CEILING_DIRECTORIES", str(Path(str(tmp_path_factory.getbasetemp())).parent))
    for var in ("GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN", "GITLAB_TOKEN", "GH_HOST", "GIT_DIR",
                "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY", "GIT_AUTHOR_NAME",
                "GIT_AUTHOR_EMAIL", "GIT_COMMITTER_NAME", "GIT_COMMITTER_EMAIL", "XDG_CONFIG_HOME", "CLAUDE_PROJECT_DIR", "WSL_DISTRO_NAME"):
        monkeypatch.delenv(var, raising=False)
    monkeypatch.setenv("FAKE_FORGE_RULES", str(base / "rules.json"))
    monkeypatch.setenv("FAKE_FORGE_LOG", str(base / "calls.jsonl"))
    (base / "rules.json").write_text("{}", encoding="utf-8")
    return {"home": home, "fakebin": fakebin, "base": base}


class Repo:
    def __init__(self, path):
        self.path = Path(path)

    def git(self, *args, check=True):
        r = subprocess.run(["git", "-C", str(self.path)] + list(args), capture_output=True, text=True, encoding="utf-8")
        if check and r.returncode != 0:
            raise AssertionError("git %s failed (exit %d): %s" % (" ".join(args), r.returncode, r.stderr))
        return r.stdout.strip()

    def write(self, rel, text):
        p = self.path / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")
        return p

    def commit(self, files, msg, author=None):
        """files: {rel path: text}. author: 'Name <email>' or None. -> new HEAD sha."""
        for rel, text in files.items():
            self.write(rel, text)
        self.git("add", "--", *files)
        extra = ["--author", author] if author else []
        self.git("commit", "-q", "--no-verify", "-m", msg, *extra)
        return self.sha("HEAD")

    def sha(self, ref="HEAD"):
        return self.git("rev-parse", ref)


@pytest.fixture
def repo(tmp_path):
    path = tmp_path / "repo"
    path.mkdir()
    r = Repo(path)
    r.git("init", "-q", "-b", "main")
    r.commit({"README.md": "hello\n"}, "chore: initial commit")
    return r


@pytest.fixture
def remote(tmp_path, repo):
    bare = tmp_path / "origin.git"
    subprocess.run(["git", "init", "-q", "--bare", "-b", "main", str(bare)], check=True)
    repo.git("remote", "add", "origin", str(bare))
    repo.git("push", "-q", "origin", "main")
    repo.git("remote", "set-head", "origin", "main")
    return bare


class FakeForge:
    def __init__(self, env):
        self.bin = env["fakebin"]
        self.rules_path = env["base"] / "rules.json"
        self.log_path = env["base"] / "calls.jsonl"

    def install(self, *clis):
        for cli in clis:
            p = self.bin / cli
            p.write_text(FAKE_CLI, encoding="utf-8")
            p.chmod(0o755)
            if os.name == "nt":
                install_native_fake(p)

    def respond(self, cli, args, stdout="", code=0, stderr="", exact=False):
        """Answer `cli <args...>` (prefix match, longest wins) with stdout/code."""
        self.install(cli)
        rules = json.loads(self.rules_path.read_text(encoding="utf-8"))
        rules.setdefault(cli, []).append({"args": list(args), "stdout": stdout, "code": code,
                                          "stderr": stderr, "exact": exact})
        self.rules_path.write_text(json.dumps(rules), encoding="utf-8")

    def calls(self, cli=None):
        if not self.log_path.is_file():
            return []
        out = [json.loads(ln) for ln in self.log_path.read_text(encoding="utf-8").splitlines() if ln]
        return [c for c in out if cli is None or c["cli"] == cli]


@pytest.fixture
def fake_forge(isolated_env):
    return FakeForge(isolated_env)


@pytest.fixture
def hex_run():
    """hex_run(*args, cwd=None) -> (returncode, parsed JSON or None, stdout, stderr).

    Runs HEX_SPINE_BIN with the same arguments."""
    binary = spine_bin()

    def run(*args, cwd=None):
        r = subprocess.run([binary] + [str(a) for a in args], capture_output=True, text=True, encoding="utf-8",
                           cwd=str(cwd) if cwd else None)
        data = json.loads(r.stdout) if "--json" in args else None
        return r.returncode, data, r.stdout, r.stderr
    return run


@pytest.fixture
def hex_prefix():
    """The binary's compiled invocation, `<V>` from `hex version --json`."""
    out = subprocess.run([spine_bin(), "version", "--json"], capture_output=True, text=True, encoding="utf-8", check=True)
    return "ocx package exec ocx.sh/arcana/hex:%s -- hex" % json.loads(out.stdout)["version"]
