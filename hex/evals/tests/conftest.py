import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))


@pytest.fixture(autouse=True)
def hex_shim_version(monkeypatch):
    """Code that builds the C-2901 call reads the version from the env; no test needs cargo for it."""
    monkeypatch.setenv("HEX_SHIM_VERSION", "0.0.0-test")
