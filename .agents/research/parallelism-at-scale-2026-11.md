# Research: parallel agents at scale: limits, build isolation, coordination

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `parallel-resource-pitfalls.md`, `semaphore-containment-portability.md`, `hierarchical-execution-performance.md`, `liveness-heartbeat-precedent.md`, `discuss-exec-perf-adjacent-buildsystems.md` (each in part; see "Older files" under Findings for what stays valid)
**Feeds:** the width ADR (derived cap replacing `min(8, max-workers)`; `hex/DESIGN.md` Amendment 3, `DESIGN.md:1845-1858`), `hex-core/references/resources.md` and `workers.md` (Bazel and Cargo rows), adr_0013 (heartbeat premise; Proposed when read, now marked Superseded by adr_0020 and adr_0022), adr_0020 (20-minute wake fallback), plan_arcana_overhaul Phase 3 (`width`) and Phase 4 (`worktree`, hex-execute rewrite)
**Method:** Track P1. 12 research workers read vendor docs, release notes, GitHub issues and PRs, arXiv papers and tool source on 2026-11-27. One synthesis agent ranked the findings. 8 sceptics re-read the primary source behind the 8 key claims: 2 confirmed, 6 partly (verdicts below, corrections win). The lead's ledger folded in the sceptic and critic passes. Doc pages carry no dates, so "read 2026-11-27" means the content as of that day.

## Scope

Question: what limits the width of parallel agent runs in 2026-11, how to isolate builds across many worktrees on one host, and how to coordinate merges at width. The owner asked for two to four times the present width, with no fixed cap.

In: harness caps, quota pool, retries, merge evidence, build-cache isolation (Bazel, Cargo, sccache, ccache, uv, pnpm, Nx, Turbo), copy-on-write, host memory containment, liveness, WSL2. Out: model routing and review design. Codex CLI limits were requested but the dump has no verified Codex row.

## Direct answer

1. The harness no longer bounds width. Agent-tool sub-agents default to 20 concurrent, workflow agents to 16 (range 1 to 256). Hex's own `min(8, max-workers)` (`protocol.md:317-331`, `config.md:73`) is the binding cap.
2. The real bounds are one per-account quota pool, host RAM, disk and I/O. Amendment 3 rejected a higher cap on OOM evidence. That evidence argues for a derived cap: min(harness cap, token budget, host RAM and disk preflight), not for a constant 8.
3. Hex has no usage-limit failure mode. In `claude -p`, SDK, background and agent-team sessions an agent fails at the limit; only interactive workflow runs pause.
4. Serial integration is the first mechanism to collapse at width (Cursor: 20 agents fell to the throughput of 2 to 3; anecdotal). Declared disjoint scopes held conflicts at 0 in a scripted simulation (the sweep tests scopes only; merge order was a separate scenario). Keep contract-first stubs and one integration gate: a clean textual merge is not a correct merge.
5. Bazel gate-only is no longer required: one `--output_base` per worktree, shared disk cache, divided `--local_resources`.
6. Cargo cannot share a target dir between concurrent artifact-producing builds. sccache 0.20.0 (2026-11-23) helps registry crates only.
7. `CLAUDE_CODE_TOOL_MEMORY_LIMIT` gives one memory cgroup per session. If cgroup setup fails, commands run uncapped with no notice in tool results (only `claude --debug` says why), so verify it is active.
8. Sub-agents have a 10-minute stall kill. Hex's 20-minute wake fallback (`protocol.md:347-352`, an orchestrator wake interval, not a gate timeout) is looser than the harness; a gate longer than 10 minutes inside a sub-agent dies.
9. Width needs separate settings per phase: review and research fan out wide (token-bound), execute stays build-bound.

## Findings

Labels: **sceptic-confirmed**, **sceptic-partly** (corrected, see Sceptic corrections), **worker-read** (no sceptic), **single source**, **unverified**.

### A. Harness limits

- **Sub-agent cap.** The Agent tool refuses to spawn at 20 running sub-agents by default. `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` (v2.1.217+) takes any positive whole number; invalid values are ignored, so the cap can be tuned both ways but not disabled. Ultracode sessions are exempt. Resumes of finished sub-agents and `/subtask` forks bypass the check. The old per-session cap of 200 was removed in v2.1.224 (worker-read). Source: env-vars, sub-agents and workflows docs; anthropics/claude-code#80082 (2026-07-22). Sceptic-confirmed.
- **Workflow cap.** Up to 16 concurrent agents by default, "fewer when Claude Code has fewer CPUs"; `CLAUDE_CODE_WORKFLOW_MAX_CONCURRENT_AGENTS` accepts 1 to 256 (v2.1.269+, 2026-09-11 per a worker); 1,000 agents per run; 4,096 items per `parallel()` or `pipeline()` call. Concurrency is per run; out-of-range values keep the default. A "Large workflow" warning appears above 25 agents or 1.5M tokens. Sceptic-confirmed. The formula `min(16, CPUs-2)` is a user inference from #90483 (2026-08-29, 2 vCPU gives 2) and #63938, not vendor text.
- **Depth.** Spawn depth defaults to 3. The two-level limit (`protocol.md:303-306`) is a hex rule. Worker-read; the premise check adds that sub-agents always lose `Workflow` and `ScheduleWakeup`, and forks keep the parent's tools.
- **Stall kill and monitors.** Sub-agents get a stall kill at 10 minutes (`CLAUDE_ASYNC_AGENT_STALL_TIMEOUT_MS`). Monitor deadlines: 5 minutes default, 30 maximum. Foreground `sleep` is blocked. `/tasks` shows one count for shells, monitors, agents and workflows since 2.1.329. Worker-read, docs plus release notes 2026-04 to 2026-11.

### B. Quota pool and retries

- **One pool.** Local, background and cloud sessions, sub-agents, workflow agents and teammates share one per-account allowance with Claude chat (Pro and Max: 5-hour plus weekly windows; weekly only on Ultra; separate weekly Fable cap; Team and Enterprise per seat). Ten agents use quota "roughly ten times as fast" (agent view docs). Agent teams use about 7x tokens (digest, single source). Sceptic-partly.
- **At the limit.** An interactive workflow run pauses and resumes after the reset (v2.1.271+, `autoContinueAtUsageLimit` on, subscription without usage-based billing, reset within 24 h, at most two waits). In `claude -p`, SDK, background, Remote Control and agent-team teammate sessions the agent fails. Plain sub-agents and teammates have no documented pause. Sceptic-partly. Usage credits are the only elastic lever.
- **429 behaviour.** Claude Code retries 10 times (`CLAUDE_CODE_MAX_RETRIES`). Ramp limits can return 429 on a burst below the per-minute rate. Cache reads do not count toward ITPM; cache writes do. Workflows stagger matching siblings by up to 5 s. Source: rate-limits docs; `nox/src/nox/adapters/claude.py:55-56,209`. Worker-read. nox treats RATE_LIMITED as terminal.
- **Unpublished:** absolute sizes of subscription windows and the ramp-limit step (unverified).

### C. Coordination and merge evidence

- **Integrator collapse.** Cursor, cursor.com/blog/scaling-agents (2026-01-14): "Twenty agents would slow down to the effective throughput of two or three"; locking "became a bottleneck"; the integrator "created more bottlenecks than it solved"; workers handle conflicts and optimistic concurrency replaced locks. Vendor self-report, anecdotal. Sceptic-partly.
- **Scopes plus order.** arXiv 2610.07261 (2026-10-05, single author): a planner with declared disjoint scopes plus producer-before-consumer merge order holds conflicts at 0 for N in {2..32}; without it conflicts grow as N-1. Scripted, deterministic, N agents rewriting one hot file with hand-declared, advisory scopes. The N-sweep tests scope partitioning only; merge order was evaluated in separate scenarios. Live runs reached only N=2, 4, 8 consumers plus one producer. Sceptic-partly. The dump calls the paper "NP-Bench" in the digest and "Muku" in the sceptic verdict; the arXiv ID is the same.
- **Clean merge is not correct merge.** ParallACT (arXiv 2611.00314, 2026-10-30, N=2 only, 155 instances): contradictory tasks pass 62% single-agent, 16% parallel and unaware, 26% peer-aware; complementary failures often merge cleanly but diverge on a name, signature or shape. Digest: 53% of complementary failures merged cleanly; peers read 21 to 23% of their messages before acting. Worker-read; the percentages beyond the 62/16/26 are from the digest only.
- **Conflict base rates.** 27.67% of 107,026 simulated agent-authored PRs conflict; by agent 15.2% (Copilot) to 31.9% (Codex); about 9.9% at 2 changed lines, 32 to 33% at medium size. In a separate sample of 716 replayed pairs, same-agent pairs conflict 19.8% and cross-agent pairs 41.7%; manifests or lockfiles appear in 19.2% of pairs. Textual conflicts only; no source relates the rate to the number of concurrent branches. Worker-read.
- **Vendor envelopes.** `/batch` decomposes into 5 to 30 units, each in its own worktree with its own PR. Teams advice is 3 to 5. Large measured runs (16 agents; several hundred at Cursor) were greenfield with no human gate. Worker-read. A plan with 30+ pipelines behind one shared gate exceeds every documented envelope.
- **Repo rules at risk.** Orchestrator-only conflict judgment and serial merge (`worktree.md:36-53`, C-306 at `worktree.md:158-169`) suit single-digit width and are the first rules to relax. The Google scaling paper (arXiv 2512.08296 v3, 2026-04-08) comes from 3 to 4 agents; its error-amplification effect is not significant (p=0.658) and its SWE-bench Verified subsets (20 instances each) show every multi-agent architecture slightly worse than one agent.

### D. Build isolation

- **Bazel.** One `--output_base` per worktree; keep `--output_user_root`, repo cache and `--disk_cache` shared; divide `--local_resources` because each server defaults to all host CPUs and 0.67 of host RAM (`ExecutionOptions.java`); low `--max_idle_secs` (default 3 h); teardown is shutdown plus `clean --expunge`, because output bases are named by path hash and orphan. Disk-cache entries deleted by a concurrent GC count as misses from 9.3.0 (2026-10-07) and 8.9.0 (2026-11-19). GC is off by default. `--high_priority_workers` was removed in 7.0. Sceptic-partly: the docs do not promise shared-cache safety; it follows from the fix. Per-server RSS is unmeasured.
- **Cargo.** Stable Cargo (through 1.100, 2026-11-12) takes the coarse artifact-dir lock for artifact-producing builds, so two builds on one target dir serialize. `cargo check` skips that lock since 1.93. Fine-grain locking exists only behind nightly `-Zfine-grain-locking` (cargo#4282 open; PR 16155 merged 2025-12-30) and protects fingerprint reads with a shared per-unit lock. `build.build-dir` (stable since 1.91 per the Cargo changelog, worker-read) relocates intermediates to a separate budgeted volume without shrinking them. The 1.100 changelog announces a new intermediate-artifact layout and calls it "not a stable interface"; "Layout v2 stable in 1.100" is unverified. Sceptic-partly. "Do not share target" stays.
- **sccache.** 0.20.0 (2026-11-23) is the first release where `SCCACHE_BASEDIRS` applies to Rust compiles (PR #2918, follow-up #3022) and `CARGO_TARGET_DIR` and `CARGO_BUILD_*` are no longer hashed (#3050). Crates that invoke the system linker (bin, dylib, cdylib, proc-macro) stay uncached; incremental crates are uncached unless `SCCACHE_ALLOW_INCREMENTAL=cache`. PR #2794 (cross-checkout guards) is open. It speeds registry crates; it does not shrink per-worktree size. Sceptic-partly. Cross-worktree hit rate is unmeasured.
- **Reflink warm start.** Cargo compares source mtime with dep-info mtime and hashes relative paths, so a reflinked `target/` is correct only if mtimes are preserved or re-stamped. One open third-party PR measured 74 s cold, 9 s warm copy, 0 s recompile (single source). Reflink needs XFS or btrfs; the default WSL2 root is ext4 and a second disk needs admin rights (`wsl --mount`). WSL PR #14377 (`--fs-type`), sccache PR #2739 and cargo PR #17512 are open; benchmarks are the authors' own. Worker-read.
- **Other caches.** uv's Linux default link mode is `clone` since 0.10.5; its shared cache is concurrency-safe. pnpm 12.0.0 `auto` tries hardlink before clone; `node-linker=hardlink` is not a valid key (use `packageImportMethod`); an experimental, off-by-default global virtual store (`enableGlobalVirtualStore`) makes extra worktrees nearly free and is recommended by pnpm.io/git-worktrees; pnpm warns against one writable store for mutually untrusted agents. Nx evicts by LRU and age; Nx 23.2.0 shares its worktree cache under `~/.nx`; Turbo shares the main worktree's cache and has opt-in eviction since 2.10.0; Jest has no eviction. ccache: `base_dir` rewrites absolute paths, `hash_dir` matters only for `-g` builds, default `max_size` 5 GiB; concurrent-writer safety is not stated. Worker-read.
- **Jobserver.** A fifo jobserver can share one build budget across worktrees. Clients: make 4.4+, Ninja 1.13+, cargo and rustc. jobserver-rs has non-blocking `try_acquire`. Bazel and nextest are not clients; cargo hoards tokens (cargo#17391, 2026-08-25); SIGKILL leaks tokens; no benchmark against a static `floor(jobs/N)` split exists. An option next to the static split in `resources.md:16-23`, not a replacement. Worker-read.

### E. Host memory, disk, liveness

- **Memory cgroup.** `CLAUDE_CODE_TOOL_MEMORY_LIMIT` (v2.1.233, 2026-08-14) puts all of a session's Bash, PowerShell and Monitor commands under one cap (Monitor only from v2.1.246). `CLAUDE_CODE_TOOL_MEMORY_CGROUP_EXCLUDE` can bring lsp, mcp and other helper processes under it. If cgroup setup fails commands run uncapped; only `claude --debug` says why. The cap is per session, not per command, so host budget is sessions times cap, and the kernel kills an arbitrary command. Sceptic-partly.
- **Runaway commands and RAM.** A Bash command that hits its timeout is moved to the background, not killed. anthropics/claude-code#98092 (2026-09-29, open): re-runs of one test suite grew about 2.5 GB/min and the OOM killer took `systemd --user`. #104891 (2026-10-24, open): enabling the sandbox in worktree fleets grew sessions from 2 GB to 6 to 8 GB. Healthy headless sessions sit at 0.3 to 0.5 GB RSS; leaks of 10 to 15 GB are reported. All single-reporter issues. "An agent costs about 0 RAM" is wrong for separate sessions.
- **WSL2.** Default guest memory is 50% of host RAM (no 8 GB cap); swap 25% of that; 1 TB default VHDX; `wsl --manage <distro> --compact` since 2.9.8; a `wsl-user` cgroup holds `memory.max` at max minus 32 MiB; no automatic VHDX shrink. Guest `df` reports virtual space, so a disk gate must read the Windows volume. Source: learn.microsoft.com wsl-config (2026-10-16). Worker-read.
- **Wake and liveness.** Harness primitives now cover most needs: completion notices, Monitor, `notify_when_idle` (main conversation, local only), `pgrep -A`, `wait -n -p`. The field pattern of about 700 sleep calls and 642 polls of one lock is therefore a prompt problem. Worker-read; the field counts were not found in repo files (unverified).

### Older files

- `parallel-resource-pitfalls.md` (2026-09-05): partly stale. Items 2, 9, 10, 14, 15, 23 to 26, the "agent ~0 RAM" claim and the node row need refresh (lld default since 1.90; uv clones; Nx and Turbo evict; the WSL 8 GB claim is wrong).
- `semaphore-containment-portability.md` (2026-09-05): flock facts hold; its semaphore was deleted by commit 353f5da (2026-10-04, adr_0020); it omits jobservers and the harness cgroup.
- `hierarchical-execution-performance.md` (2026-07-19): centralized-gate rule holds only at small width; the graphite bors source returns 404.
- `liveness-heartbeat-precedent.md` (2026-09-05): item 14 outdated. adr_0013 was Proposed when read; the working tree now marks it Superseded by adr_0020 and adr_0022.
- `discuss-exec-perf-adjacent-buildsystems.md` (2026-08-30): section 1 lacks per-server Bazel budgets; test-selection sections not re-fetched.

## Sceptic corrections

| Claim as first stated | What is true |
|---|---|
| Sub-agent cap "raises" to any value | Any positive integer, lowers too, cannot be disabled. Agent-tool spawns only. |
| Workflow default is `min(16, CPUs-2)` | Docs say 16, "fewer" on fewer CPUs. The formula is a user inference. |
| Limit pauses interactive runs | Pause needs v2.1.271+, `autoContinueAtUsageLimit`, no usage-based billing, reset within 24 h, at most two waits. Not documented for plain sub-agents or teammates. |
| Memory cgroup applies to Bash | Bash, PowerShell and Monitor (Monitor from v2.1.246). Failure is silent in tool results, logged by `--debug`. |
| Fine-grain locking leaves fingerprint reads unprotected | PR 16155 takes a shared per-unit lock before the fingerprint check. Nightly only. |
| sccache 0.20 covers Rust | Link-producing crates stay uncached; incremental needs `SCCACHE_ALLOW_INCREMENTAL=cache`. PR #2794 is a follow-up, not the origin. |
| Bazel docs say servers can share a disk cache | The cited pages do not. The sources are the 9.3.0 and 8.9.0 release notes and `ExecutionOptions.java`. |
| Scopes plus order give 0 conflicts to N=32 | Scripted simulation on one hot file; the sweep tests scopes only. Anthropic's Scion post does not support the claim. |
| Hex's 20-minute fallback is safe | It is a wake interval, looser than the 10-minute stall kill that ends silent sub-agents. |

## Open items

- Upper clamp on `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`: set 50 in a throwaway session.
- Codex CLI width limits and quota: no verified row.
- sccache 0.20 cross-worktree hit rate; Bazel per-server RSS and disk-cache growth; jobserver against static split: measure.
- Conflict rate against N on a real repository: no source; hex could log merge results.
- `build.build-dir` since 1.91, Layout v2 in 1.100, "agent teams use about 7x tokens": not sceptic-checked.
- adr_0002 and adr_0010 are probably touched; checked by title only.
- Practitioner reports for 2026-07 to 2026-11 are uncovered (web search budget exhausted); the 700-sleep and 642-poll counts are not sourced.

## Sources

Vendor docs (undated, read 2026-11-27): code.claude.com/docs/en/ env-vars, sub-agents, workflows, costs, agent-view, agent-teams, claude-code-on-the-web, tools-reference (memory limit); support.claude.com article 11145838; platform.claude.com/docs/en/api/rate-limits.
Issues and PRs: anthropics/claude-code #80082, #90483, #63938, #92311, #98092, #104891, #57377; rust-lang/cargo #4282, #16155, #17512, #17391; mozilla/sccache v0.20.0 release, #2794, #2739; microsoft/WSL #14377.
Release notes and docs: Bazel 9.3.0 and 8.9.0; Cargo CHANGELOG and build-cache reference; bazel.build/remote/caching and /remote/output-directories; pnpm.io/git-worktrees; learn.microsoft.com wsl-config and wsl2-mount-disk.
Coordination: cursor.com/blog/scaling-agents (2026-01-14); anthropic.com/engineering/redesigning-source-control (2026-10-13); arXiv 2610.07261v1, 2611.00314, 2512.08296 v3.
Repo files: `hex/hex-core/references/protocol.md:303-331,347-352`, `config.md:73`, `resources.md:16-31,78`, `worktree.md:31-53,158-169`, `workers.md:71`, `hex/hex-execute/SKILL.md:131`, `hex/DESIGN.md:1845-1858`, `nox/src/nox/adapters/claude.py:55-56,209`, `.agents/plans/plan_arcana_overhaul.md` (Appendix B).
Working evidence (not in the repository): the lead's ledger section "P1 parallelism at scale", the premise-check and critic sections, and the P1 dump of the 2026-11-27 round.
