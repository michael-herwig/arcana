# Research: running a pinned ocx package from an agent skill on any client

## Metadata

**Date:** 2026-12-05
**Domain:** cli | packaging
**Triggered by:** `/hex-architect` run for adr_0029 (Rust spine shipped as ocx package `ocx.sh/hex/core`), technology/tooling axis
**Expires:** 2027-03-05
**Status:** current
**Supersedes:** none
**Feeds:** `.agents/adrs/adr_0029_rust_spine_runtime_floor.md`

## Direct Answer

1. Use `ocx package exec`, not `ocx exec`. Recommended line: `ocx package exec ocx.sh/hex/core:<ver> -- hex <verb> --json`. It needs no `ocx.toml`, no lock and no cwd; `ocx exec` needs a project file with a fresh lock and exits 64/78/65 without one.
2. First use auto-installs: a missing package is resolved through the index and pulled, no prompt. Pull progress goes to stderr (measured on `ocx lock`). A blocked first pull is the only slow path; warm calls are fast.
3. Stdout, stderr and stdin pass through untouched. On Unix ocx `exec(2)`s into the child, so the child's exit code (hex 0/1/2) is exact. On Windows ocx spawns and forwards the code. Do not pass `--format json`: it only matters for ocx's own failures.
4. ocx's own failures use sysexits codes 64, 65, 69, 74, 75, 77, 78, 79, 80, 81, 82 and print `error: ...` on stderr with an empty stdout. Only exit 1 (internal ocx failure) collides with hex's 1; a skill can tell them apart by "stdout empty and stderr starts with `error:`".
5. Measured warm overhead: about 11 ms per call (14.2 ms through `ocx package exec` against 3.4 ms for the bare binary). The current Python spine costs 206 ms per `hex.py status --json`, so the Rust spine is about 14x faster even through ocx. 32 parallel calls all exit 0 (78 ms wall).
6. Pin by tag in the skill text (`:0.7.0`; floating `:0.7` and `:0` also exist), or by digest. Semver ranges do not exist. A digest is per platform, so one digest cannot sit in a cross-platform skill; a project `ocx.lock` records one digest per platform if a project wants the strong pin.
7. Missing `ocx`: the shell prints `ocx: command not found` and exits 127 (measured on bash and dash). Windows `cmd` gives 9009 (not measured). There is no machine-readable "ocx absent" signal; the skill text must say "exit 127 means install ocx" and give the installer line.
8. Install: `curl -fsSL https://setup.ocx.sh/sh | sh` or `irm https://setup.ocx.sh/pwsh | iex`. Linux gnu and musl, macOS, Windows (native `.exe`), amd64 and arm64. The installer registers a session PATH for GUI launchers, which matters for MCP clients started outside a login shell.
9. grim templates nothing into an MCP descriptor: `args` is literal, only `${VAR}` host env refs exist. The version is a literal in `hex-mcp.toml`, so the descriptor must be re-released with every `hex` bump (candidate in finding 11).
10. Version-skew handling that has precedent: MCP `initialize` negotiates `protocolVersion`; ocx itself publishes a `contract` integer map from `ocx --format json version`; Claude Code plugins declare `engines.claude-code` semver ranges. Hex should add `hex version --json` with a `contract` integer and have skills compare it, not rely on the tag alone.

## Findings

### 1. CLI surface: run without a prior install

1. Two exec commands, different inputs. `ocx exec [NAMES]... -- <ARGV>...` takes binding names from the nearest `ocx.toml` plus its `ocx.lock` and "Names are binding names from `ocx.toml`, not OCI identifiers; for those use `ocx package exec`" (`ocx/website/src/content/docs/reference/command-line/commands.md:134-185`, `ocx exec --help`). `ocx package exec [OPTIONS] <PACKAGES>... <COMMAND>...` takes OCI identifiers and "auto-installed when missing" (`reference/command-line/package-consuming.md:78-101`). Alias `x` for both.
2. Identifier forms. Tag `ocx.sh/hex/core:0.7.0`, digest `ocx.sh/rtk-ai/rtk@sha256:966de4d3...`, both work (digest form measured offline, exit 0). Registry defaults to `ocx.sh`, so `hex/core:0.7.0` also parses (`reference/glossary.md:202-205`). Rolling tags `:3`, `:3.14`, `:latest` (`guides/choose-versions.mdx:30-42`).
3. `--` is required in practice. Measured: `ocx package exec ocx.sh/rtk-ai/rtk:latest rtk --version` exits 64 (`unexpected argument '--version'`, tip "use `-- --version`"). With `--` it runs. `ocx exec` makes `--` mandatory by spec.
4. First use auto-pulls, no prompt. `ocx exec` doc: "A binding missing from the object store is installed during composition, and one with index-listed publishers or a covering `[[trust.policy]]` is signature-verified first (opt out with `OCX_NO_VERIFY`)" (`commands.md:150`). `ocx package exec`: "resolved through the index and installed when missing; ... signature-verified before it runs" (`package-consuming.md:82`). Measured on `ocx lock`: progress `pulling count=1` and the "no trust policy covers" notice arrive on stderr; stdout held only the report table. I could not measure a cold pull without downloading, so the cold-path latency of `ocx.sh/hex/core` is unmeasured.
5. Offline and frozen flags. `--offline` / `OCX_OFFLINE`: no network ever; an unpinned tag missing from the local index exits 81 (measured: `offline mode refused to resolve unpinned reference`); a digest-pinned identifier that is already in the store runs (measured exit 0). `--frozen` / `OCX_FROZEN`: tag resolves from the local index only, known content may still download (`guides/work-offline.mdx:9-40`, `guides/lock-and-reproduce.mdx:63-77`).
6. Passthrough. "Stdin is always inherited ... On Unix ocx replaces itself with the command, so signals reach it directly and it keeps ocx's process id. On Windows ocx spawns the command, waits, and forwards its exit code" (`ocx package exec --help`). `--rm` keeps ocx resident and is the exception; never use it in a loop. `machine-interface.md:"Error Document"`: "A child run by `ocx exec` is the one case where the exit code is not OCX's own: the child's code is forwarded unchanged". Measured: child `sh -c 'echo out; echo err >&2; exit 2'` gave exit 2, stdout `out`, stderr `err`, nothing added. `--format json` with a child adds no wrapper on success (measured: `rtk 1.1.0` unchanged).
7. Environment leakage. By default the composition layers onto the calling environment; `--clean` and `--isolate` change that. In ocx 0.6.8 the lookup list in the "does not resolve" error includes ambient `/usr/bin`, which contradicts the doc claim "never the ambient `PATH`" (measured `ocx exec rtk -- sh -c ...` found `sh`). Irrelevant to `hex` (the package ships it), but do not rely on the doc claim for hermeticity.
8. Side effect. `ocx exec` records a consent stamp for the project directory by default (`ocx exec --help`, `--consent`/`--no-consent`, `OCX_NO_CONSENT`). `ocx package exec` has no such flag. Another reason to prefer it.
9. Latency, measured on this machine (ocx 0.6.8, 30 runs each, warm store, `rtk --version` as the payload):

   | Call | Mean |
   |---|---|
   | bare binary | 3.4 ms |
   | `ocx package exec ocx.sh/rtk-ai/rtk:latest -- rtk --version` | 15.9 ms |
   | same with `--offline` | 14.2 ms |
   | `ocx exec rtk -- rtk --version` (project with lock) | 14.7 ms |
   | `ocx version` | 7.6 ms |
   | `python3 hex.py status --json` (today's spine) | 205.8 ms |
   | `python3 -c pass` | 30.5 ms |

   Overhead is about 11 ms per call, flat across the two exec forms.
10. Concurrency. 32 parallel `ocx exec` calls on a warm store: all exit 0, all printed the same line, 78 ms wall. Docs: "Concurrent pulls of one digest are safe" (`package-consuming.md:279`); project-state writes (`ocx lock`, `add`, `update`) serialize under `$OCX_HOME/locks` and a loser exits 75 after the contention budget; plain reads take no lock (`explanation/project-toolchain.md:104`). Unsafe: `ocx clean` while other ocx runs, and `--rm` (`commands.md:85`, `package-consuming.md:94`). A cold first call by two workers at once relies on the documented "concurrent pulls of one digest are safe"; I did not stress it.

### 2. Pinning, locks, worktrees

1. `ocx.toml` `[tools]` maps a binding name to an identifier; `[group.<g>.tools]` adds groups (`reference/project-file.md:133-234`; this repo's `ocx.toml:4-5`). Pin forms: tag (rolling or exact), digest. No semver range syntax exists in `ocx.toml` or on the CLI (grep of `project-file.md` and `choose-versions.mdx`: none). `ocx update` re-resolves declared tags; `ocx upgrade` moves tags to the newest release.
2. `ocx.lock` (`lock_version = 4` from 0.6.8, `declaration_hash`, `[tool.platforms]` map from `os/arch[+libc]` to `sha256:`) pins one digest per platform. Written by `ocx lock`; `ocx lock --check` is the CI gate; a missing lock exits 78 and a stale one exits 65 on `ocx exec` (measured both; messages "run `ocx lock`"). Docs recommend `.gitattributes` `ocx.lock merge=union` (measured warning).
3. One digest cannot be shared across platforms: "A `sha256:` digest pin selects the platform-specific package digest ... pin by tag, so each runner resolves its own platform digest" (`guides/install-options.mdx:228-229`). So a cross-platform skill line pins by tag. `tag@digest` asserts content but is still per platform.
4. Project-local versus global. `ocx exec` loads only the nearest `ocx.toml` and its lock; the global toolchain `$OCX_HOME/ocx.toml` is selected only by `-g` before the subcommand and "never composes into project resolution" (`ocx --help`: `-g/--global`). `ocx package exec` consults neither.
5. Worktree behaviour, measured. The walk for `ocx.toml` stops at the first `.git` entry (file or directory) (`reference/environment.md:172-178`, `OCX_CEILING_PATH`). A `git worktree add` sibling checkout that contains a tracked `ocx.toml` and `ocx.lock` ran `ocx exec` fine (exit 0). A repo whose parent directory holds `ocx.toml` but whose own root does not: exit 64 `no ocx.toml found in <cwd> or any parent`. A worktree of a project that tracks no `ocx.toml` (the usual consumer project) also fails with `ocx exec`. `--project <path>` / `OCX_PROJECT` override.
6. Yank handling. A yanked tag exits 65 unless `OCX_ALLOW_YANKED=1`; a digest or a lock-pinned tag is unaffected (`guides/choose-versions.mdx:61-69`). A skill pinned to an exact tag survives a yank only if the lock or digest carries it.
7. `ocx.sh` index gate. For namespace `ocx.sh`, a package must be announced in the index at `https://index.ocx.sh`. Measured today: `ocx package exec ocx.sh/hex/core:1 -- hex` exits 79 `is not in the index at https://index.ocx.sh, which is authoritative for every name in registry 'ocx.sh'`. Expected before first release; the release pipeline in recon §C must announce `hex/core` (namespace `hex`, name `core`, two segments).

### 3. Missing-tool behaviour

| Situation | Exit | Stdout | Stderr (first line) | Measured |
|---|---|---|---|---|
| `ocx` not on PATH | 127 | empty | shell: `ocx: command not found` (bash) / `ocx: not found` (dash) | yes |
| `ocx` absent, Windows cmd | 9009 | empty | `'ocx' is not recognized...` | no (known cmd behaviour) |
| Package not in index | 79 | empty | `error: failed to find package: ... is not in the index at https://index.ocx.sh` | yes |
| `--offline`, tag not cached | 81 | empty | `error: ... offline mode refused to resolve unpinned reference` | yes |
| Registry unreachable | 75 | empty | `warning: Could not fetch ...` then `error: ... transient registry failure: could not connect` | yes |
| `ocx exec`, no `ocx.toml` | 64 | empty | `error: no ocx.toml found in <cwd> or any parent; run ocx init` | yes |
| `ocx exec`, no lock | 78 | empty | `error: ocx.lock not found ...; run ocx lock` | yes |
| `ocx exec`, stale lock | 65 | empty | `error: ocx.lock is stale ...; run ocx lock` | yes |
| Command not in composed env | 65 | empty | `error: "nosuchbin" does not resolve in the composed environment; searched: [...]` | yes |
| Missing `--` or empty command | 64 | empty | clap usage error | yes |

1. Exit-code map is stable: "Values are stable across releases, so branching on `$?` is supported" (`reference/exit-codes.md:1-12`): 64 usage, 65 data, 69 unavailable, 74 io, 75 temp fail (retryable), 77 permission, 78 config, 79 not found, 80 auth, 81 policy blocked (offline and frozen refusals), 82 unsupported. Exit 1 is "failure, no more specific code applies". Hex's contract is 0/1/2, so ocx codes 64 to 82 never collide; only 1 can.
2. Machine-readable mode exists: `ocx --format json <cmd>` prints one error document on stdout `{"schema_version":1,"command":"package exec","exit_code":75,"error":{"kind":"temp_fail","detail":"registry_transient","message":...,"context":{}}}` (measured; `reference/machine-interface.md` "Error Document"). `error.detail` is a stable slug; `message` is not. Cost: a failed ocx would then put a JSON object on stdout, which a naive reader of "hex's one JSON object" would mistake for a hex result. Recommend against `--format json` in skill lines. A caller that wants it can key on `schema_version` plus `exit_code`, absent from hex output.
3. `ocx version` (no `--version` flag: `ocx --version` exits 64) prints `0.6.8`; `ocx --format json version` returns `version`, `commit`, `build` and a `contract` object of integers (`errors`, `reports`, `commands`). That is the in-house handshake precedent (finding 6).

### 4. Installing ocx

1. POSIX: `curl -fsSL https://setup.ocx.sh/sh | sh`. PowerShell: `irm https://setup.ocx.sh/pwsh | iex`. fish and nu have their own installers; on Windows Git Bash/MSYS2/Cygwin the `sh` one-liner installs the same Windows build (`guides/install-options.mdx:169-177`, `getting-started/install-ocx.mdx`). Flags: `--no-modify-path`, `OCX_INSTALL_VERSION=x.y.z`, pinned URL `https://setup.ocx.sh/sh/0.5.0` (`install-options.mdx:39,85-118`). The installer verifies SHA-256 against `dist.json`.
2. Platforms (release archives, `install-ocx.mdx` table): linux x86_64 and aarch64 (gnu), linux x86_64 and aarch64 musl (static), macOS aarch64 and x86_64, Windows x86_64 and aarch64 (`gnullvm` builds, native `ocx.exe`, no WSL needed). `ocx about` prints platform and libc.
3. Binary lands at `~/.ocx/symlinks/ocx.sh/ocx/cli/current/content/bin/ocx` (measured `which ocx`), registered on PATH through a profile block and a session PATH (Windows user env, systemd `environment.d`, macOS LaunchAgent). "The `cmd.exe` shell, desktop launchers, IDEs and background services never [read profiles]" and rely on the session registration (`install-options.mdx:64-68`). A client started from a GUI before re-login may not see `ocx`; the absolute path above is the fallback for `command = ...` in a descriptor (but it is not portable across `OCX_HOME` or Windows).
4. `ocx self update` updates ocx; the hex tag in skills is independent of the ocx version. No minimum-ocx-version check exists in `ocx package exec`; use `ocx version` if a floor matters.

### 5. grim MCP descriptor

1. Format (`.claude/skills/grim-authoring/references/mcp-spec.md:12-67`; `grimoire/docs/src/content/docs/mcp-servers.md:84-100`): one `.toml`, build with `grim build --kind mcp`; top-level `description` required; `[server]` with `transport = "stdio"`, `command` required, `args`, `env`, `timeout` (ms), `always_load`, `cwd` optional. Unknown field is exit 65.
2. No templating. Only `${VAR}` references to host environment, in `env` values and headers; `${VAR:-default}` is rejected (`mcp-spec.md:75-95`). `args` is literal. So the ocx tag is a literal and the descriptor is its own versioned grim artifact: bump `args` and re-release with each `hex` version. Whether `${VAR}` expands inside `args` is not documented; do not rely on it.
3. `timeout` projects to Claude, OpenCode, Qoder, Codex (`startup_timeout_ms`), Junie; others drop it (`mcp-servers.md:98`). Set it generous (cold first pull happens inside the client's startup window), or pre-warm in the install step with `ocx package pull ocx.sh/hex/core:<ver>`.
4. Candidate `hex-mcp.toml`:

   ```toml
   description = "Hex records, state and gates over MCP, served by the hex binary from the ocx package ocx.sh/hex/core."
   summary = "hex as an MCP server"
   keywords = "hex,mcp,agents"
   repository = "https://github.com/michael-herwig/arcana"

   [server]
   transport = "stdio"
   command = "ocx"
   args = ["package", "exec", "ocx.sh/hex/core:0.7.0", "--", "hex", "mcp"]
   timeout = 60000
   ```

   `ocx package exec` inherits stdin and, on Unix, replaces itself with `hex`, so JSON-RPC bytes flow with no wrapper; ocx diagnostics go to stderr, which stdio clients treat as logs. On Windows ocx stays as the parent and still forwards stdio and the exit code. `--offline` must not appear (first run needs the pull).
5. Per-client rendering is grim's job; OpenCode receives `command` as one array `["ocx","package","exec",...]`, Codex a `[mcp_servers.hex]` table (`mcp-spec.md:113-137`). Grim `${VAR}` skip list does not apply, since the descriptor has no `${VAR}`. Skills-only clients and the `agents` target decline the kind; they keep the skills-plus-shell path.
6. Repo has no `command = "ocx"` example anywhere (recon §B7). This candidate is untested against a real client; `grim build --kind mcp` is the first check.

### 6. Precedent: compiled helper beside markdown, and skew handling

1. **uvx-launched MCP server.** `{"command": "uvx", "args": ["mcp-server-git"]}` (`github.com/modelcontextprotocol/servers/blob/main/src/git/README.md`), unpinned in the README. Pinning: `uvx ruff@0.3.0 check`, `uvx --from 'ruff==0.3.0' ruff check`, ranges only via `--from` (`docs.astral.sh/uv/guides/tools/`). Skew: none beyond the package version; the server declares `mcp>=2.3,<3` on its SDK dependency.
2. **MCP protocol itself.** Client sends `protocolVersion` in `initialize`; the server must answer the same version or its own latest; a client that cannot speak it disconnects; `serverInfo.version` is informational (`modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle`). This is the right layer for `hex mcp`; `hex mcp` should report `serverInfo.version` and a hex contract integer.
3. **mise.** `mise x node@24 python@3.13 -- node ./app.js`; tools "that aren't installed are installed first, unless `exec_auto_install` or `auto_install` is off" (`mise.jdx.dev/cli/exec.html`). Exit-code passthrough is not stated on that page. Pin is the version spec, with `mise.lock` for digests.
4. **aqua.** `aqua exec -- gh version` (proxy calls this); `aqua.yaml` `packages: - name: cli/cli@v2.0.0`; `aqua update-checksum` writes `aqua-checksums.json` (`aquaproj.github.io/docs/reference/usage/`). Closest to ocx: tag in config plus a per-platform checksum lock.
5. **Claude Code plugins.** `bin/` executables are "on the Bash tool's `PATH` while the plugin is enabled, so Claude runs them as bare commands"; `.mcp.json` entries use `${CLAUDE_PLUGIN_ROOT}`; `engines.claude-code` takes a semver range and `dependencies` take `{name, marketplace, version}` (`code.claude.com/docs/en/plugins-reference`, Standard layout, Fields). Claude-only; not available on Codex, Copilot, Cursor or opencode, so it cannot be hex's common path, and a grim skill cannot ship exec bits anyway (recon §E9).
6. **ocx's own contract.** `ocx --format json version` carries `contract.errors`, `contract.reports`, `contract.commands`, each an integer that "increases on any break" and does not change on additions (`machine-interface.md` "Versions"). Reports carry `schema_version` first. Best in-house template for a hex skew handshake.
7. Skew options ranked for hex: (a) a `schema_version` plus `contract` integer in every `--json` document and in `hex version --json`, with the skill stating the lowest contract it speaks; (b) tag in the skill line, bumped by the bundle release (same lockstep as `hex-mcp.toml`); (c) a `requires` floor in the skill that runs `hex version --json` once per session. Only (a) catches a stale skill running against a newer cached binary, because the tag pins the binary only when the skill text is current.

## negative:

- Cold-start time for `ocx.sh/hex/core` (index fetch, layer download, extract, signature check): not measured; no pull was allowed and the package is not announced (exit 79 today).
- Windows behaviour (exit-code forwarding, `cmd` 9009 on missing ocx, GUI PATH visibility): read from docs only; this machine has no Windows host.
- First-pull progress stream confirmed on stderr only for `ocx lock`, not for a cold `ocx package exec` or `ocx exec`.
- Cold concurrent first call by two workers: relies on the documented safety of concurrent pulls of one digest; not stressed.
- Whether any grim client expands `${VAR}` in `args`, and whether any client's MCP startup timeout survives a cold pull: not found in docs.
- `npx`/`bunx` MCP launch lines and their pin syntax were not fetched; uvx, mise, aqua and the Claude plugin forms were.
- No minimum-ocx-version mechanism exists on `ocx package exec`; none found in the 0.6.8 help or docs.

## leads:

- Run `grim build --kind mcp` on the candidate `hex-mcp.toml`, then a real Claude Code, Codex and opencode install to see the rendered `command`/`args` and the timeout field.
- After the first `hex/core` release, re-measure cold `ocx package exec` and a two-process cold race on a throwaway `OCX_HOME`.
- Decide the skew contract in the ADR: `hex version --json` with a `contract` integer, mirroring `ocx --format json version`.
- Add a stderr-and-empty-stdout rule to the skill text: "no JSON on stdout, exit 127 or 64 to 82 means ocx or the package is missing, not a hex verdict".
- Check `OCX_NO_UPDATE_CHECK`-style or telemetry network chatter per call (`guides/telemetry.mdx`) before declaring warm calls network-silent.
- Ask ocx upstream whether `ocx package exec` should gain `--no-consent`-style parity and a documented minimum-version flag.

## Addendum: warm tag calls without network (orchestrator measurement, 2026-12-05)

Measured on ocx 0.6.8 after the findings above, to settle the hook argv.

- `ocx --offline package exec ocx.sh/rtk-ai/rtk:latest -- rtk --version` exits 0 on this machine, where the tag was resolved online before.
- The same call with no flag and the network blocked (`HTTPS_PROXY=http://127.0.0.1:9`) also exits 0.
- A tag never resolved through the local index exits 81 under `--offline` (`offline mode refused to resolve unpinned reference`) and 75 with no flag and no network (`index request to https://index.ocx.sh/config.json failed`). A legacy entry under `~/.ocx/tags/` does not count as resolved.
- So a warm exact-addressed call needs no network; the first call for a tag does. An exact semver tag, as opposed to `latest`, was not measured.
