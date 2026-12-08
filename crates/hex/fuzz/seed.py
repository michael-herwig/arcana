#!/usr/bin/env python3
"""Seed corpus/diagram_source deterministically, files named by SHA-256.

Sources: every `.mmd` fixture under crates/hex/tests/fixtures/diagrams/
(repo, note, docs, hostile) and every ```mermaid fence of a git-tracked
markdown file outside .claude/ (the pitfall snippets live in those).
Run from anywhere; rerun after fixtures change. `cargo fuzz cmin` (CI only)
shrinks the result further.
"""
import hashlib
import pathlib
import re
import subprocess

fuzz = pathlib.Path(__file__).resolve().parent
root = fuzz.parents[2]
out = fuzz / "corpus" / "diagram_source"
out.mkdir(parents=True, exist_ok=True)

sources: list[bytes] = []
for p in sorted((root / "crates/hex/tests/fixtures/diagrams").rglob("*.mmd")):
    sources.append(p.read_bytes())

fence = re.compile(rb"^```mermaid[^\n]*\n(.*?)^```", re.S | re.M)
tracked = subprocess.run(
    ["git", "-C", str(root), "ls-files", "-z", "*.md", ":!:.claude/*"],
    check=True, capture_output=True,
).stdout.split(b"\0")
for name in sorted(n for n in tracked if n):
    path = root / name.decode()
    if path.is_file():
        sources.extend(m.group(1) for m in fence.finditer(path.read_bytes()))

wanted = {hashlib.sha256(s).hexdigest(): s for s in sources}
for old in out.iterdir():
    if old.name not in wanted:
        old.unlink()
for digest, data in wanted.items():
    (out / digest).write_bytes(data)
total = sum(len(d) for d in wanted.values())
assert total <= 2 * 1024 * 1024, f"corpus is {total} bytes"
print(f"{len(wanted)} files, {total} bytes")
