"""`nox doctor`: which registered harnesses would pass their launch probe here (ADR 0027 item 7).

One `probe_harness` per adapter, under the C-1008 minimal environment a review
would run in, and nothing else. **No model call, no `sandbox_probe`, no
`prepare`, no `authorize`**: the probe is `--version`, `--help` and the bogus-value
config-load checks, all of which fail before a provider is reached (C-1014). That
is what lets CI run it weekly against the latest harness CLIs for free.

The result is a status per harness, never a verdict: `incompatible`,
`indeterminate` and `unsupported` are the rows a caller acts on (a dropped flag,
a version below a containment floor, an adapter crash, a failed preflight),
while `absent` and `unauthenticated` only describe this machine. The exit
mapping belongs to the shell (C-1011), so nothing here reads one.
"""

from __future__ import annotations

import secrets
import tempfile
from dataclasses import dataclass
from pathlib import Path
from types import MappingProxyType
from typing import TYPE_CHECKING

from nox import adapters
from nox.api import safe_detail
from nox.config import HarnessConfig, minimal_env
from nox.harness import HarnessUnavailable, probe_harness
from nox.runner import SubprocessRunner
from nox.workspace import WORKTREE_PREFIX

if TYPE_CHECKING:
    from nox.runner import Runner

__all__ = ["DoctorRow", "doctor"]


@dataclass(frozen=True, slots=True)
class DoctorRow:
    """One harness's probe result.

    Attributes:
        harness: The registry key.
        status: `"ok"`, or the `FailureReason` value the probe refused with —
            `"indeterminate"` where an adapter bug escaped the probe.
        version: The probed version string, `None` where none was established.
        path: The resolved executable realpath, `None` where the probe did not
            get as far as resolving one.
        profile: The adapter-chosen dialect (OpenCode), `None` for single-profile
            adapters.
        warnings: Non-fatal probe advisories, each flattened to one line.
        detail: nox's account of a refusal, flattened like `Review.detail`;
            `None` on `ok`. Never an environment value (C-1035).
    """

    harness: str
    status: str
    version: str | None = None
    path: str | None = None
    profile: str | None = None
    warnings: tuple[str, ...] = ()
    detail: str | None = None


def _probe(name: str, runner: Runner, env: MappingProxyType[str, str]) -> DoctorRow:
    """Probe one adapter; total, like `api.review()` (C-1029)."""
    try:
        info = probe_harness(adapters.load(name), runner, HarnessConfig(), env)
    except HarnessUnavailable as exc:
        return DoctorRow(name, exc.reason.value, detail=safe_detail(exc.detail))
    except Exception as exc:  # the plugin boundary (C-1029): an adapter bug is a row, never a traceback
        return DoctorRow(
            name, "indeterminate", detail=safe_detail(f"an unexpected {type(exc).__name__} escaped the adapter probe")
        )
    return DoctorRow(
        name,
        "ok",
        version=None if info.version is None else safe_detail(info.version),
        path=info.executable,
        profile=info.profile,
        warnings=tuple(safe_detail(warning) for warning in info.warnings),
    )


def doctor(runner: Runner | None = None, *, start: Path | None = None) -> tuple[DoctorRow, ...]:
    """Probe every registered adapter, in `ADAPTERS` order, without a model call.

    Args:
        runner: The process seam. Defaults to `SubprocessRunner`.
        start: The directory the minimal environment is built against, so a
            repo-relative `PATH` entry is dropped as it would be for a review in
            that repository. Defaults to the current directory; no repository is
            required.

    Returns:
        One row per adapter.
    """
    reserved = Path(tempfile.gettempdir()) / f"{WORKTREE_PREFIX}{secrets.token_hex(8)}"
    built, _dropped = minimal_env(Path.cwd() if start is None else start, reserved)
    env = MappingProxyType(built)
    proc_runner = SubprocessRunner() if runner is None else runner
    return tuple(_probe(name, proc_runner, env) for name in adapters.ADAPTERS)
