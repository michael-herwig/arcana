"""Tests for the spine's agents verb: the generated worker definitions, their invariants and installed state."""
import re
import shutil
from pathlib import Path



TRACKED = Path(__file__).resolve().parents[1] / "agents"
READ_ONLY = ("explorer", "architecture-explorer", "researcher", "reviewer", "doc-reviewer", "simulator")


def frontmatter(text):
    return text.split("\n---\n", 1)[0]


def tools_of(text):
    m = re.search(r'^  claude\.tools: "(.*)"$', text, re.M)
    return [t.strip() for t in m.group(1).split(",")] if m else None


def test_check_passes_on_tracked_and_fails_on_tamper(hex_run, tmp_path):
    code, _, out, _ = hex_run("agents", "render", "--out", TRACKED, "--check")
    assert code == 0, out
    copy = tmp_path / "agents"
    shutil.copytree(TRACKED, copy)
    assert hex_run("agents", "render", "--out", copy, "--check")[0] == 0
    (copy / "hex-builder.md").write_text("tampered\n", encoding="utf-8")
    (copy / "hex-tester.md").unlink()
    (copy / "hex-stray.md").write_text("x\n", encoding="utf-8")
    code, _, out, _ = hex_run("agents", "render", "--out", copy, "--check")
    assert code == 1
    assert "differs: hex-builder.md" in out and "missing: hex-tester.md" in out and "extra: hex-stray.md" in out
    assert (copy / "hex-builder.md").read_text(encoding="utf-8") == "tampered\n"  # --check writes nothing
    assert not (copy / "hex-tester.md").exists()


def test_render_writes_the_nine_files(hex_run, tmp_path):
    code, _, _, _ = hex_run("agents", "render", "--out", tmp_path / "out")
    assert code == 0 and len(list((tmp_path / "out").iterdir())) == 9
