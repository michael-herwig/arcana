"""`python -P -m nox`: the spelling every in-repo invocation of the module uses.

`python -m nox` puts the current directory first on `sys.path`, so run inside a
checked-out branch it can import a branch-authored `nox` package instead of the
installed one. `-P` (Python 3.11+, nox's floor) drops that entry. The installed
skill runs `python3 nox.pyz`, which puts the archive first, and needs no flag.
"""

import re
from pathlib import Path

import pytest

NOX = Path(__file__).resolve().parents[2]
SPELLINGS = {
    "Taskfile": NOX / "Taskfile.yml",
    "workflow": NOX.parent / ".github" / "workflows" / "nox-ci.yml",
    "README": NOX / "README.md",
}
INVOCATION = re.compile(r"python3?\s+(?:-\S+\s+)*-m\s+nox\b")


@pytest.mark.parametrize("path", SPELLINGS.values(), ids=SPELLINGS.keys())
def test_every_module_invocation_drops_the_cwd_from_sys_path(path):
    invocations = INVOCATION.findall(path.read_text(encoding="utf-8"))
    assert invocations, f"{path.name} no longer runs the module; update this test"
    assert all(re.search(r"\s-P\s", invocation) for invocation in invocations), invocations
