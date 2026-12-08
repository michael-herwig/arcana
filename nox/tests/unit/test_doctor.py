"""`nox.doctor`: one model-free probe per registered adapter (ADR 0027 item 7)."""

import os
from types import MappingProxyType

import pytest

from nox import adapters
from nox.adapters import ADAPTERS
from nox.doctor import DoctorRow, doctor
from nox.harness import HarnessUnavailable
from nox.outcome import FailureReason
from tests.unit.stubs import FakeRunner, info_for

_STAGED: dict[str, object] = {}
PROBE_ARGV = ("probe-bin", "--version")


def staged_a() -> object:
    return _STAGED["a"]


def staged_b() -> object:
    return _STAGED["b"]


class _Probing:
    """An adapter whose probe spawns one argv and then answers as scripted.

    Everything past `probe` counts a call, so a test can pin that doctor never
    reaches the sandbox probe, `prepare` or `authorize`.
    """

    BINARY = "probe-bin"
    CONFIG_READS = ()
    MODELS = MappingProxyType({})

    def __init__(self, name: str, *, answer: object = None) -> None:
        self.name = name
        self.answer = answer
        self.later_calls = 0

    def probe(self, runner, cfg, env, cwd):
        del cfg, cwd
        runner.spawn(_Invocation(PROBE_ARGV, env))
        if isinstance(self.answer, BaseException):
            raise self.answer
        return self.answer or info_for(self.name, executable="/opt/bin/probe-bin", version="9.9.9", profile="2")

    def sandbox_probe(self, *args):
        self.later_calls += 1
        return True

    def containment_plan(self, *args):
        self.later_calls += 1

    def prepare(self, *args):
        self.later_calls += 1

    def parse(self, *args):
        self.later_calls += 1


def _Invocation(argv, env):
    from pathlib import Path

    from nox.runner import Invocation

    return Invocation(argv=argv, cwd=Path("/"), env=dict(env))


@pytest.fixture
def install(monkeypatch):
    """Replace the registry with `a` and `b` stubs, in that order."""

    def _install(a: _Probing, b: _Probing | None = None) -> None:
        registry = {"stuba": f"{__name__}:staged_a"}
        _STAGED["a"] = a
        if b is not None:
            _STAGED["b"] = b
            registry["stubb"] = f"{__name__}:staged_b"
        monkeypatch.setattr(adapters, "ADAPTERS", MappingProxyType(registry))

    yield _install
    _STAGED.clear()


def test_an_ok_probe_reports_version_path_profile_and_flattened_warnings(install, tmp_path):
    stub = _Probing(
        "stuba", answer=info_for("stuba", version="1\x1b[31m.0", warnings=("a\nb",), executable="/x/y", profile="1")
    )
    install(stub)
    (row,) = doctor(FakeRunner(), start=tmp_path)
    assert row == DoctorRow("stuba", "ok", version="1 [31m.0", path="/x/y", profile="1", warnings=("a b",), detail=None)


def test_a_probe_with_no_version_keeps_none(install, tmp_path):
    install(_Probing("stuba", answer=info_for("stuba", version=None)))
    assert doctor(FakeRunner(), start=tmp_path)[0].version is None


@pytest.mark.parametrize("reason", [FailureReason.ABSENT, FailureReason.INCOMPATIBLE, FailureReason.UNAUTHENTICATED])
def test_a_refusal_is_a_row_carrying_its_reason_and_flattened_detail(install, tmp_path, reason):
    install(_Probing("stuba", answer=HarnessUnavailable(reason, "line one\nline two")))
    (row,) = doctor(FakeRunner(), start=tmp_path)
    assert row == DoctorRow("stuba", reason.value, detail="line one line two")


def test_an_adapter_bug_is_an_indeterminate_row_never_a_traceback(install, tmp_path):
    install(_Probing("stuba", answer=RuntimeError("secret-token-value")))
    (row,) = doctor(FakeRunner(), start=tmp_path)
    assert row.status == "indeterminate"
    assert row.detail == "an unexpected RuntimeError escaped the adapter probe"


def test_rows_follow_registry_order_and_one_failure_does_not_stop_the_rest(install, tmp_path):
    install(_Probing("stuba", answer=HarnessUnavailable(FailureReason.ABSENT, "x")), _Probing("stubb"))
    rows = doctor(FakeRunner(), start=tmp_path)
    assert [(row.harness, row.status) for row in rows] == [("stuba", "absent"), ("stubb", "ok")]


def test_only_probe_argv_is_spawned_and_no_later_stage_runs(install, tmp_path):
    first, second = _Probing("stuba"), _Probing("stubb")
    install(first, second)
    runner = FakeRunner()
    doctor(runner, start=tmp_path)
    assert [inv.argv for inv in runner.spawned] == [PROBE_ARGV, PROBE_ARGV]
    assert first.later_calls == second.later_calls == 0


def test_the_probe_sees_the_minimal_environment_not_the_ambient_one(install, tmp_path, monkeypatch):
    monkeypatch.setenv("ANTHROPIC_API_KEY", "sk-ambient")
    install(_Probing("stuba"))
    runner = FakeRunner()
    doctor(runner, start=tmp_path)
    assert "ANTHROPIC_API_KEY" not in runner.spawned[0].env


def test_start_defaults_to_the_current_directory(install, tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    install(_Probing("stuba"))
    assert doctor(FakeRunner())[0].status == "ok"


def test_the_default_runner_is_the_real_one(install, tmp_path):
    """No runner given: the real `SubprocessRunner` spawns `probe-bin`, which is not installed."""
    install(_Probing("stuba"))
    (row,) = doctor(start=tmp_path)
    assert row.status == "indeterminate"  # FileNotFoundError out of the stub's spawn: the boundary holds


def test_the_real_registry_yields_one_row_per_adapter_without_raising(tmp_path, monkeypatch):
    monkeypatch.setenv("PATH", os.devnull)  # nothing resolves: every adapter reads absent, offline
    rows = doctor(FakeRunner(), start=tmp_path)
    assert [row.harness for row in rows] == list(ADAPTERS)
    assert {row.status for row in rows} == {"absent"}
