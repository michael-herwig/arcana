"""Follow-ups of the 2026-12-31 retrospective: the node_modules symlink check and two text rules."""
import os
import shutil
import subprocess
from pathlib import Path

import pytest

HEX = Path(__file__).resolve().parents[1]
SCRIPTS = HEX.parent / "crates" / "hex-ui" / "scripts"
REFS = HEX / "hex-core" / "references"
SYSTEM_PATH = os.environ["PATH"]  # conftest strips PATH per test; the scripts need bash and coreutils


@pytest.mark.skipif(os.name == "nt", reason="POSIX scripts and symlinks")
@pytest.mark.parametrize("script,args", [("container-test.sh", ["img@sha256:0"]), ("gate-e2e.sh", [])])
def test_a_linked_node_modules_stops_before_any_build(tmp_path, script, args):
    crate = tmp_path / "crates" / "hex-ui"
    (crate / "scripts").mkdir(parents=True)
    shutil.copy(SCRIPTS / script, crate / "scripts" / script)
    (tmp_path / "real").mkdir()
    (crate / "node_modules").symlink_to(tmp_path / "real")
    stubs = tmp_path / "bin"
    stubs.mkdir()
    called = tmp_path / "called"
    for tool in ("cargo", "docker", "ss", "jq"):
        stub = stubs / tool
        stub.write_text(f'#!/bin/sh\necho {tool} >> "{called}"\nexit 99\n')
        stub.chmod(0o755)
    env = {**os.environ, "PATH": f"{stubs}{os.pathsep}{SYSTEM_PATH}"}
    run = subprocess.run(["bash", str(crate / "scripts" / script), *args], env=env,
                         capture_output=True, text=True, timeout=30)
    assert run.returncode == 1, run.stderr
    assert [line.split(":")[0] for line in run.stderr.splitlines()] == ["Error", "Fix"]
    assert not called.exists(), called.read_text()


def flat(name):
    return " ".join((REFS / name).read_text().split())


def test_console_links_name_the_choice_prefix():
    links = flat("record-blocks.md").split("## Console links")[1].split("## Asking the owner")[0]
    assert "`choice` takes the prefix `x-`: `{#port}` is linked as `#x-port`" in links


def test_worktree_cleanup_names_one_temp_directory_per_worktree():
    cleanup = flat("resources.md").split("## Worktree cleanup")[1].split("## Per-ecosystem")[0]
    assert "One temp directory per worktree" in cleanup
    assert "passed as `TMPDIR`" in cleanup
    assert "empties only its own" in cleanup
