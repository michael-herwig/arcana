"""Suite-wide isolation: no test may reach the user's real state directory.

`api.review` appends to the call log under `$XDG_STATE_HOME/nox`, and the T4b
fallback for a repository-controlled `$XDG_STATE_HOME` lands under `$HOME`. With
neither redirected, every unit test that completes a review wrote a stub row into
the developer's real `calls.jsonl`.
"""

from __future__ import annotations

from typing import TYPE_CHECKING

import pytest

if TYPE_CHECKING:
    from pathlib import Path


@pytest.fixture(autouse=True)
def _isolated_state_dir(tmp_path_factory: pytest.TempPathFactory, monkeypatch: pytest.MonkeyPatch) -> Path:
    """Point `$XDG_STATE_HOME` and `$HOME` at a temp dir outside `tmp_path`, so a repo built there cannot contain it."""
    home = tmp_path_factory.mktemp("isolated-home")
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setenv("XDG_STATE_HOME", str(home / "state"))
    return home
