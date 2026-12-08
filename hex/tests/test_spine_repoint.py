"""HEX_SPINE_BIN names the executable `hex_run` runs; without it the test fails at setup.

A stub executable stands in for the Rust binary: it answers one JSON object
carrying its argv and cwd, and exits with the code in STUB_EXIT.
"""

import json
import os
import sys

import pytest
from conftest import MISSING_BIN, spine_expect

STUB = """#!{python}
import json, os, sys
if sys.argv[1:] == ["version", "--json"]:
    print(json.dumps({{"version": "9.8.7"}}))
    sys.exit(0)
print(json.dumps({{"stub": True, "argv": sys.argv[1:], "cwd": os.getcwd()}}))
sys.stderr.write("stub stderr\\n")
sys.exit(int(os.environ.get("STUB_EXIT", "0")))
"""


@pytest.fixture
def stub(tmp_path, monkeypatch):
    path = tmp_path / "stub-hex"
    path.write_text(STUB.format(python=sys.executable), encoding="utf-8")
    path.chmod(0o755)
    if os.name == "nt":
        # Windows runs no shebang script: a batch file hands the stub to this Python.
        script, path = path, tmp_path / "stub-hex.cmd"
        path.write_text('@"%s" "%s" %%*\n' % (sys.executable, script), encoding="utf-8")
    monkeypatch.setenv("HEX_SPINE_BIN", str(path))
    return path


@pytest.mark.parametrize("fixture", ["hex_run", "hex_prefix"])
def test_c003_unset_binary_fails_setup_with_the_named_line(request, monkeypatch, fixture):
    monkeypatch.delenv("HEX_SPINE_BIN", raising=False)
    with pytest.raises(pytest.fail.Exception) as err:
        request.getfixturevalue(fixture)
    assert str(err.value) == MISSING_BIN == "HEX_SPINE_BIN is not set: build with cargo build -p hex"


def test_c003_hex_run_runs_the_binary_with_the_same_arguments(stub, hex_run, repo):
    code, data, _, _ = hex_run("status", "--json", cwd=repo.path)
    assert code == 0
    assert data["stub"] is True
    assert data["argv"] == ["status", "--json"]
    assert os.path.samefile(data["cwd"], repo.path)


def test_c003_leading_root_pair_is_passed_through(stub, hex_run, repo):
    _, data, _, _ = hex_run("--root", repo.path, "status", "--json")
    assert data["argv"] == ["--root", str(repo.path), "status", "--json"]


def test_c003_return_shape_carries_code_stdout_and_stderr(stub, hex_run, repo, monkeypatch):
    monkeypatch.setenv("STUB_EXIT", "3")
    code, data, out, err = hex_run("status", "--json", cwd=repo.path)
    assert code == 3
    assert json.loads(out) == data
    assert err == "stub stderr\n"


def test_c003_hex_prefix_names_the_binary_version(stub, hex_prefix):
    assert hex_prefix == "ocx package exec ocx.sh/arcana/hex:9.8.7 -- hex"


def test_c008_spine_expect_returns_the_binary_value():
    assert spine_expect("python", "binary") == "binary"
