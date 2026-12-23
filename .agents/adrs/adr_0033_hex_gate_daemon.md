# ADR: hex-gate, a per-user daemon that is the paired browser origin, relay and signer for every hex session console

## Metadata

**Status:** Accepted (under the owner's ratification of `discussions/hex-web-console.md` of 2026-12-05 and the owner's choice of a local daemon now; the on-demand start without a user service, the fixed origin `hex-gate.localhost:7741`, the Ed25519 key in a 0600 file and the automatic pairing page were decided by the unattended loop run and are flagged to the owner; pairing was probed in three Linux browser engines, see § Amendment 2026-12-05: probe results P-G1 and P-G2)
**Date:** 2026-12-05
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`hex-web-console.md`](../discussions/hex-web-console.md) (source discussion) · [`plan_hex_web_console.md`](../plans/plan_hex_web_console.md) (tracks T7 and T8) · [0029](adr_0029_rust_spine_runtime_floor.md) · [0030](adr_0030_hex_console.md) · [0031](adr_0031_attested_consent.md) · [0032](adr_0032_loop_autonomy.md) · [0022](adr_0022_runtime_stance.md)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified: see § Architectural deviations
**Domain Tags:** security | api | integration | infrastructure
**Supersedes:** none. Fills the seams 0029 (`ocx.sh/hex/gate` physical
path, user state directory), 0030 (C-3081 `gate` class, C-3087 key) and
0032 (C-3223 signature slot) left to this record.

## Context

The human settled four inputs. A local daemon ships now and may later
reach a dedicated server for fleets, which this record must not design
out. Attested-browser consent is acceptable only when pairing is at most a
one-time setup per machine or automatic, with no UX cost. The per-session
web servers of 0030 stay; the daemon is an origin in front of them. One
inbox and overview lists every session on the machine.

Facts that shape the design:

- 0030 serves each session on `http://127.0.0.1:<random port>`. Cookies
  ignore ports (C-3063), so no session origin can carry a ratify
  credential.
- 0031 (committed) defines `paired` and `signed` input. Both need a
  daemon signature, verified in process against a pinned trust file
  (0031 C-3102, C-3106, C-3108).
- Claude Code may SIGKILL or orphan an MCP child, so `hex mcp` cannot
  manage a daemon's life (research lifecycle 1-2).
- `ocx package exec` execs on Unix and stays resident as parent on
  Windows. It composes the caller's environment plus the package's.
- A same-user process can read any key file, cookie store or token and
  can drive the browser. Against it the ceiling is evidence of rewrites,
  not prevention, and a key holder's forward forgery stays undetected.
- Safari on macOS 15 and older does not resolve `*.localhost`; Safari
  drops `Secure` cookies from `http://localhost`.
- Relayed session pages carry agent-written text. They must not share an
  origin with any credential that can sign.

## Decision Drivers

- **No UX cost.** Pairing happens by itself, once per browser profile; no
  prompt per answer.
- **Fail closed.** No signature, no trust pin or no daemon means no
  ratify-class effect; typed answers stay valid.
- **No daemon-wide secret leaves the daemon.** Each session gets only its
  own secret; credentials that sign never share an origin with relayed
  content.
- **One origin, one key, one daemon** across sessions of different
  versions, without a restart fight.
- **Versioned seams** for the fleet server.

## Industry Context & Research

**Research artifacts:** `.agents/research/hex-gate-lifecycle-2026-12.md`,
`hex-gate-pairing-2026-12.md`, `hex-gate-signing-2026-12.md`,
`attested-consent-2026-12.md`; earlier `discuss-hex-web-console-*.md`.

| Pattern | Precedent | Taken |
|---|---|---|
| on-demand single instance | gpg-agent; sccache (10-minute idle exit) | start by clients, lock, idle exit |
| version skew | Bazel replaces a wrong-version server; Gradle runs one per version | replace, never downgrade |
| secret out of argv | Jupyter's `file://` redirect page | single-use, 0600, auto-POST |
| loopback cookie and Host check | VS Code `serve-web`; Ollama CVE-2024-28224 | `SameSite=Strict; HttpOnly`; exact Host |
| exact-bytes signing, witnesses | DSSE; Sigsum, RFC 9162 | PAE envelope; witness heads outside the daemon |
| `*.localhost` | Chromium 2015, Firefox 84, Safari only macOS 26 (WebKit 160504, 232088) | dedicated name; `localhost` for old Safari; no `Secure` |
| per-tenant origins | GitHub user content and Google `googleusercontent.com` isolate untrusted content on separate hosts | one host per session |

**Key insight:** no surveyed tool binds a browser credential to its
listener. An origin-bound non-extractable WebCrypto key does, at no UX
cost, and per-session host names keep relayed content away from it.

## Considered Options

| Option | Description |
|---|---|
| O1 Origin and relay | `hex-gate` serves a first-party gate origin (overview, confirm view, pairing) and one relay origin per session; it signs relayed input and consent and keeps the log |
| O2 Signer only | the gate origin serves overview and confirm view; full pages stay on 0030's session origins, whose cookies carry `link` input only, so two-way answers there stay proposals |
| O3 No daemon | each session server pairs a browser itself and signs with a shared key file |
| O4 OS-user daemon | O1, but the daemon and key run as a second OS user installed as a system service |

Scores 1 (poor) to 5 (best).

| Criterion | Weight | O1 | O2 | O3 | O4 |
|---|---|---|---|---|---|
| Owner's UX bar: one-time pairing, one inbox, two-way answers anywhere | 0.25 | 5 | 3 | 1 | 3 |
| Prevention against other users and web pages | 0.20 | 4 | 4 | 3 | 5 |
| Same-user: steps forced, witnessed history kept | 0.10 | 2 | 2 | 1 | 3 |
| Fit with 0030 | 0.15 | 2 | 4 | 4 | 2 |
| Build and upkeep | 0.15 | 2 | 3 | 3 | 1 |
| Fleet seam | 0.15 | 5 | 3 | 1 | 4 |
| **Weighted** | | **3.60** | **3.25** | **2.15** | **3.10** |

Sensitivity: O1 leads O2 by 2 × (UX weight) − 0.15. With UX at 0.10 and
the freed weight moved to build cost, O2 wins (3.25 against 3.15). The
human's settled bar fixes the UX weight. O3 pairs per session port, which
breaks that bar. O4 removes only offline minting from a stolen key file;
cookie theft and browser driving remain, and install needs privilege. O4
stays a deployment of O1 (C-3338).

### Sub-choices (one-way doors)

| Axis | Chosen | Rejected, with reason |
|---|---|---|
| Lifecycle | on demand by `hex mcp`, self-detached, idle exit; no user service in v1 | user service: ocx has no floating tag, so a unit pins one `<V>` that goes stale on upgrade and loses to "never downgrade" |
| Single instance | `File::try_lock` on a lock file | pid file (reuse, crash); bind-as-lock (squattable) |
| Registration | `hex mcp` registers over the authenticated control channel with a per-session secret | pointer files read by the daemon: secret-free, so anyone could claim a port and receive a credential |
| Daemon to session credential | per-session bearer secret, after an HMAC identity challenge on each connection | one daemon-wide token: one leak opens every session and the control API; per-request signatures: more code, same effect once registration is authenticated |
| Origins | `hex-gate.localhost` for first-party pages; `s-<server id>.hex-gate.localhost` per session for relayed content | one origin for everything: relayed script would run beside the signing credentials |
| Fallback host | `localhost` only for Safari on macOS < 26, with no relayed pages | `127.0.0.1`: jar shared with every 0030 session, no WebAuthn RP ID |
| Port | fixed default 7741, configurable, no automatic fallback; both address families bound or none | random port: loses IndexedDB per start; auto-fallback: the old port's squatter catches the cookie |
| Browser credential | cookie plus an origin-bound non-extractable P-256 device key, self-healing | cookie only: any copy acts; per-act WebAuthn: no Linux platform authenticator (0031 C-3120 reserves `uv`) |
| Key storage | Ed25519 seed in a 0600 file under an owner-checked 0700 dir | keyring: macOS prompts after each ad-hoc-signed upgrade, Secret Service has no per-app barrier; hardware keys: P-256 only, and same-user can still request signatures |
| Envelope | DSSE-shaped Ed25519 over `PAE(type, exact bytes)`, `kid` in the body | JWS: a header to parse and an EdDSA backend to choose for what PAE does in one line, and no rule against re-parsing; PASETO: one more dependency; JCS: a second serialiser |
| Trust | trust on first use, then a pin outside the state dir; a reset needs a human act | in-memory pins only: lost on restart; repo pin: per-developer keys churn merges |
| Exit codes | hex's family (0/1/2/3), JSON on every normal exit | sysexits 64: collides with ocx 64-82 (0029 C-2908) |

## Decision Outcome

**Chosen Option:** O1, with the sub-choices above.

**Rationale:** it alone meets the owner's bar and gives 0031 an origin
whose credentials no session port and no relayed page can carry. It keeps
0030's servers behind the `/gate/v1` class. Its envelope, trust pin and
versioned APIs are the fleet seam.

### Consequences

**Positive:**
- One URL lists every session and its open decisions; pairing is
  automatic once per browser profile.
- Relayed content cannot reach the signing credentials; a hostile session
  page reaches only its own session.
- Ratify-class effects need a daemon signature that the session server
  and the spine verify in process against a pinned key.

**Negative:**
- A second long-lived process per user, a second ocx package, a release
  matrix of two.
- The daemon lives up to 15 minutes beyond the last session.
- Safari on macOS < 26 gets overview and confirm view only.
- A key reset or a lost pin needs one human command.

**Risks:**
- The agent's own browser tools can drive the paired profile (threat
  model). Mitigation: guard on exact tool names, 0031's doctor warning, a
  separate browser profile; `uv` stays reserved.
- An ocx garbage collection might remove a running daemon's binary
  (unverified). Mitigation: the next `start` respawns (C-3306).
- Corporate PAC proxies may send `*.hex-gate.localhost` to a proxy
  (unverified). Mitigation: `status` prints the URL; `gate.toml` `host`.

## Architectural deviations

1. `hex/DESIGN.md` § Runtime: "No shipped file requires … a background
   process, a daemon". The daemon starts only with the opt-in console and
   `console.gate` on; no core skill needs it (0029 decision 22). 0029's
   replacement bullet already says the daemon is opt-in.
2. `rust-quality` EXIT-03, EXIT-04, EXIT-08 and UX-AGENT-10: `hex-gate`
   joins 0029 C-2906's carve-out. Usage is 2, environment 3, retryability
   in JSON only (C-3333).
3. `hex-gate` prints one JSON object on exit 2 (UX-AGENT-03), unlike
   C-2906's empty stdout for `hex`. ocx never writes stdout on its own
   failures, so C-2908 still tells them apart.
4. The settled pairing item says "one-time per machine" and "on first
   start". This record pairs once per browser profile, and offers pairing
   when the first one-way decision waits or the human clicks "Pair this
   browser" (C-3317). A pop-up at first start, before any decision exists,
   costs attention for nothing. Re-pair triggers: a new browser or
   profile, cleared site data, a lost device key; each costs one click.
5. Two human terminal acts break "zero actions": `key reset` and `trust
   accept` (C-3342), both rare. Without them a swapped trust file would
   be accepted silently.
6. The settled item says the pairing secret never appears "in the agent's
   context". Restated: it is in no argv, environment, link, repo or tool
   result; a same-user agent must take a deliberate, guard-denied step.
7. On a filesystem without modes, 0030 starts read-only; `hex-gate` exits
   3 `state_unusable`, because a key there is readable by others.
8. Windows: no owner or DACL check (safe Rust cannot read a DACL);
   files rely on the inherited `%LOCALAPPDATA%` ACL (C-3341).

## System design

### C4 Context

| Actor | Talks to | Over |
|---|---|---|
| Human | browser | keyboard, pointer |
| Browser | gate origin and session origins on port 7741 | HTTP, WebSocket |
| Claude Code session | `hex mcp` | stdio (0029 C-2913) |
| Future fleet server | `hex-gate` | outbound-only link (C-3338), not built |

### C4 Container

| Container | Process | Talks to |
|---|---|---|
| `hex mcp` (0030) | one per session | client; browser on its own port; `hex-gate` control port (registration); files |
| `hex-gate` | one per user, detached | browser; each registered session's `/gate/v1`; `hex mcp` (control); its state files |
| `hex` spine verbs | foreground | trust, pin and audit log, read-only |
| `hex guard` | hook | denies agent access to gate paths, verbs and URLs |

### C4 Component

| Module | Crate | Owns |
|---|---|---|
| `paths` | `hex` lib | user directories and their safety checks (C-3307, C-3341) |
| `gate::envelope`, `gate::trust` | `hex` lib | PAE, verify, trust and pin load (C-3322 to C-3327, C-3342) |
| `gate::audit` | `hex` lib | log reader, link checks (C-3329, C-3331) |
| `console::gate` | `hex mcp` | registration task, `/gate/v1` routes, input and consent receipt (C-3302, C-3311, C-3343) |
| `daemon` | `hex-gate` | lock, start, drain, idle, control (C-3301 to C-3306, C-3309, C-3310) |
| `origin`, `relay` | `hex-gate` | hosts, checks, relays, limits (C-3312 to C-3316, C-3339, C-3340, C-3344, C-3345) |
| `pair` | `hex-gate` | pairing, cookies, device key (C-3317 to C-3321) |
| `sign`, `audit` | `hex-gate` | key, trust, signing, log appends (C-3322, C-3323, C-3328 to C-3330) |
| gate pages | `hex-ui` | overview, pairing pages, device-key script (C-3313, C-3317) |

No crate depends on `hex-gate` (0029 C-2914). Signing code exists only in
`hex-gate`; the `hex` lib verifies only.

## Contracts

IDs run C-3301 upward. Revision 1 keeps every ID and appends C-3339 to
C-3346. Tiers T0 to T3 are the `ux-quality-reference` action scale: T0
reversible, T1 lossy, T2 external, T3 catastrophic.

### 1. Process and lifecycle

**C-3301 Launch form.** (Amended 2026-12-08, § Amendment 2026-12-08: one CLI.) `hex mcp` runs, as a child it waits for, the
gate invocation (C-3346) plus `start --json`. `start` spawns
`current_exe() serve --detached` with null stdio and exits once the
daemon is ready. Unix: the child calls `rustix::process::setsid()`
first; no `process_group`. Windows: `creation_flags` `0x8 | 0x200 |
0x0100_0000`, retried without `0x0100_0000` on `ERROR_ACCESS_DENIED`. The
daemon has no ocx or `hex mcp` parent on any platform.

**C-3302 Who starts it.** `hex mcp` with the console enabled runs C-3301
on a task after `initialize`, never before it (0029 C-2913), with a 30 s
deadline. It then registers (C-3309). Every 60 s it sends a heartbeat;
a failure re-runs C-3301 with backoff of 1, 2, 4, 8, then 10 minutes.
`console.gate` in `hex.md` › Preferences (`on` by default with the console
bundle, or `off`) disables it. No user service ships; `serve` without
`--detached` runs in the foreground for tests.

**C-3303 Single instance.** The daemon holds an exclusive
`File::try_lock` on `<R>/gate.lock` for its whole life. A second `serve`
that gets `WouldBlock` exits 1, class `conflict`. Each 60 s tick checks
that the lock file's device and inode and `<R>/control.token` are
unchanged; if not (Linux removes `XDG_RUNTIME_DIR` at final logout), it
drains. Users who need the daemon after logout enable linger.

**C-3304 Start order.** Resolve and check dirs (C-3307, C-3341) → take
the lock → check the audit head (C-3329) → load or create key, trust and
pin (C-3322, C-3342) → bind the origin (C-3344) → bind the control
listener on `127.0.0.1:0` → write a new 256-bit `control.token` → write
`gate.json` → offer pairing if due (C-3317) → serve. `start` waits up to
5 s for `gate.json` to name the child's pid and for a verified `hello`
(C-3310), else exits 3 `unavailable` naming the log path. `gate.json`
(schema_version 1, no secret): `{schema_version, pid, version,
protocol: [min, max], api_gate: [min, max], origin, control_port, state:
running|draining, paired, key: ok|missing, kid, started}`. `paired` is
true when a live pairing exists.

**C-3305 Version skew.** One daemon per user, newest wins, never
downgrade. `start` at version `Vc` with protocol `Pc` reads the running
`Vd` and range `[min, max]`:

| Case | Outcome |
|---|---|
| `Vd ≥ Vc` and `Pc` in range | use it; exit 0, `outcome` `already` |
| `Vd ≥ Vc` and `Pc` out of range | exit 3 `incompatible`; no drain |
| `Vd < Vc` | `POST /control/v1/drain`, wait for the lock (≤ 10 s), spawn its own; exit 0, `outcome` `replaced` |

A daemon relays every session whose `api.gate` lies in its range and
lists others `incompatible`. It signs at the envelope `v` the session's
`api.gate` implies (`api.gate` 1 ↔ `v` 1). A state file with a higher
`schema_version` makes the daemon exit 3 `state_too_new`, naming the
writer's version; it never rewrites the file.

**C-3306 Drain, idle exit, signals, crash.** Drain: refuse new requests
with 503 `unavailable` `retry_after_seconds` 2, close browser sockets with
4102, persist the audit head, release the lock, exit 0. A hard timeout
of 5 s aborts what is left. Idle: zero registered sessions and no pairing
pending for 15 minutes starts a drain. SIGTERM, SIGINT and Ctrl-C drain,
then re-raise (EXIT-05). After a crash the lock is free; the next C-3302
heartbeat respawns, and `start` ignores a `gate.json` whose lock is
free. Detached logs go to `<S>/log/gate.log`, 10 MiB, 3 files rotated;
no secret, query string or cookie value is logged (ERR-17).

### 2. Paths

**C-3307 User directories.** Resolved once per process by the `hex` lib
from the `directories` crate; `hex`, `hex mcp`, `hex guard` and
`hex-gate` share the function (CLI-13).

| Name | Linux | macOS | Windows |
|---|---|---|---|
| `<user state dir>` | `$XDG_STATE_HOME`, else `~/.local/state` | `~/Library/Application Support` | `%LOCALAPPDATA%` (known folder) |
| `<config dir>` | `$XDG_CONFIG_HOME`, else `~/.config` | `~/Library/Application Support` | `%APPDATA%` (known folder) |
| `<S>` | `<user state dir>/hex-gate` | same | same |
| `<R>` | `$XDG_RUNTIME_DIR/hex-gate`, else `<S>/run` | `<S>/run` | `<S>\run` |

0030's `<user state dir>/hex/...` resolves under the same base.

**C-3308 Files.**

| Path | Mode | Content | Writer |
|---|---|---|---|
| `<S>/key/<kid>.json` | 0600 | `{v: 1, kid, alg: "ed25519", seed: b64url(32)}` | daemon |
| `<S>/trust.json` | 0600 | C-3323 | daemon |
| `<S>/pairings.json` | 0600 | C-3320 | daemon |
| `<S>/pair-offer.json` | 0600 | `{last_offer_at, last_post_at}` | daemon |
| `<S>/audit.jsonl`, `<S>/audit-<n>.jsonl` | 0600 | C-3329 | daemon |
| `<S>/audit.head` | 0600 | `{seq, head}` at drain | daemon |
| `<S>/log/gate.log*` | 0600 | diagnostics | daemon |
| `<R>/gate.lock`, `<R>/gate.json` | 0600 | C-3303, C-3304 | daemon |
| `<R>/control.token` | 0600 | 64 hex, new per start; read by `hex mcp` and the CLI | daemon |
| `<R>/pair-<16 hex>.html` | 0600 | C-3317; deleted on use or at TTL | daemon |
| `<config dir>/hex/gate-pin.json` | 0600 | C-3342 | daemon at genesis; `key reset`, `trust accept` |
| `<config dir>/hex/gate.toml` | 0600 | `port`, `host` (`auto`, `localhost`), `allowed_host` [list] | human |

Directories are 0700. Files are created with their final mode and
`create_new`, written to a temp name, fsynced and renamed; the mode is
verified after creation (0030 C-3085). A filesystem that ignores modes
(WSL drvfs, FAT) makes the daemon exit 3 `state_unusable`. An unknown
`gate.toml` key exits 3 `config_invalid`.

**C-3341 Directory safety.** Before use, every component from the base
directory down to `<S>`, `<R>` and `<config dir>/hex` is checked with
`symlink_metadata`. Unix: each must be a real directory (no symlink),
owned by the effective uid, and not group- or world-writable; files the
same, opened with `O_NOFOLLOW`. A base inside a git work tree is refused,
because an environment variable from a repo's MCP config could point it
there. Any failure exits 3 `state_unusable` naming the path. Windows: the
bases come from known folders, not the environment; only the symlink
check runs, and owner and DACL stay unverified.

### 3. Registration and the session-side routes

**C-3309 Registration.** `hex mcp` creates a 256-bit `gate_secret` at
start and keeps it in memory. It calls `GET /control/v1/hello` and
verifies the signed answer (C-3310) before sending anything else. It then
sends `POST /control/v1/register` with `{server_id, epoch, port,
session_id, worktree, common_dir, client {name, version}, api, version,
pid, gate_secret}` and the control token. Every 60 s it sends `POST
/control/v1/heartbeat {server_id}`. Clean exit sends `unregister`. The
daemon holds registrations in memory only:
- the first registration of a `server_id` wins; a second with another
  secret gets 409 `conflict` and a `refused` entry;
- `port` must be 1024-65535 and pass C-3311's identity challenge;
- no heartbeat for 150 s drops the entry;
- a session without `session_id` is listed `unbound`, and input to it
  gets 409 `conflict`.

The daemon never reads 0030's pointer files.

**C-3310 Control listener.** `127.0.0.1:<control_port>` only. Every route
but `hello` needs `Authorization: Bearer <control.token>`, compared in
constant time. A request carrying `Origin` is refused 403; `Host` must be
`127.0.0.1:<control_port>`. The control token never leaves this
listener: the daemon sends it nowhere.

| Route | Answer |
|---|---|
| `GET /control/v1/hello?nonce=<32 hex>` | a `hello` envelope (C-3325) over `{v, kid, nonce, origin, control_port, version, protocol, pid, iat}` |
| `POST /control/v1/register`, `heartbeat`, `unregister` | C-3309 |
| `GET /control/v1/status` | C-3332's `status` object |
| `POST /control/v1/drain` | `{schema_version, draining: true}`, then C-3306 |
| `POST /control/v1/pair` | `{mode: auto\|manual}`; C-3317, C-3319 |
| `POST /control/v1/pair/confirm` | `{code, accept}` from the manual terminal (C-3319); answers `{schema_version}` or 404 `not_pending`; the terminal first long-polls `GET /control/v1/pair/pending?code=`, held 25 s, answering `{ua, origin}` or 204 (Erratum 2026-12-07, item 3) |
| `POST /control/v1/unpair` | `{ids}` or `{all: true}` (C-3320) |
| `POST /control/v1/key/reset` | `{confirm: <old kid>}` (C-3323); answers `{old_kid, kid, trust_seq}`, or 409 `confirm` on a wrong kid (Erratum 2026-12-07, item 3) |

The daemon cannot tell a human's terminal from an agent's Bash call on
these routes. The guard (C-3337) and the typed or `[y/N]` confirmations
are the only separation, and they are best effort.

**C-3311 Session-server routes** (`/gate/v1/*`, 0030 C-3081's `gate`
class). The session server implements them; the daemon is their only
client.
- **Identity challenge.** `GET /gate/v1/identity?challenge=<32 hex>`
  needs no credential and answers `{schema_version, server_id, epoch,
  api, proof}`, `proof` = hex HMAC-SHA256(`gate_secret`,
  `hex-gate.identity.v1\n<challenge>\n<server_id>\n<epoch>\n<port>`), with
  `port` the session's own listening port, so a proof does not relay to
  another listener. The daemon
  runs it on every new connection before sending the secret.
- **Credential** for every other route: `Authorization: Bearer
  <gate_secret>` of that session, constant-time compared.
- The daemon sends `Host: 127.0.0.1:<port>` and, on an upgrade, `Origin:
  http://127.0.0.1:<port>`, so 0030 C-3082 holds unchanged.

| Route | Content |
|---|---|
| `GET /gate/v1/summary` | `{schema_version, server_id, session_id, worktree, client, state, read_only, decisions: [{id, class, title ≤ 200, created}], inbox {pending}, total, truncated}`; at most 50 decisions |
| `GET /gate/v1/subject/<decision id>` | the exact `question.json` bytes and the record state (0031 C-3107, C-3112) |
| `GET /gate/v1/c/<path>` | a 0030 read route (C-3315's allowlist) |
| `GET /gate/v1/c/ws/v1` | 0030's WebSocket for read actions; any input action is acked `policy` |
| `POST /gate/v1/input` | C-3343 |
| `POST /gate/v1/consent` | `{envelope, note}` ≤ 24 KiB (Erratum 2026-12-07, item 4); 0031 C-3108 receipt; `{outcome: applied\|refused, reason?}` |

Pages on `/gate/v1/c/*` carry `<html data-hex-gate="1">` and set no
cookie. With `--read-only`, `input` and `consent` answer `policy` (0030
C-3056).

### 4. Browser origins

**C-3312 Host and port.** The gate origin is `http://<host>:<port>`.
`host` is `hex-gate.localhost`; `localhost` is also accepted and used
only by C-3317's Safari rule or `gate.toml` `host = "localhost"`. Each
pairing records the origin it was made on. `port` defaults to 7741 on
every machine and every user; a second OS user on one machine sets
`port` in `gate.toml`, which the `port_in_use` hint says. Each
`allowed_host` entry (`host:port`, for an SSH forward) is accepted as an
extra gate host with its own pairings and, like `localhost`, serves no
relayed pages (C-3339). Changing host or port is a new
origin and pairs again. T7 checks 7741 against the IANA registry and the
Windows excluded ranges before the first release.

**C-3339 Session origins.** Relayed content for session `<sid>` is
served only on `http://s-<lowercase server_id>.hex-gate.localhost:<port>`.
Paths map one to one onto `/gate/v1/c/<path>`. The gate origin never
serves relayed content, and session origins never serve gate pages or
the device-key script. Host-only cookies and IndexedDB are not shared
across these hosts. On the `localhost` host there are no subdomains, so
no relayed pages exist: the overview links to 0030's own session URLs and
says why.

**C-3340 Entering a session origin.** The overview's "Open" runs, on the
gate origin, a device proof with purpose `enter` (C-3321) and `POST
/api/v1/enter {server_id, path}`. It gets a ticket (single use, 30 s,
bound to pairing and `server_id`) and navigates to
`http://s-<sid>…/_gate/enter?t=<ticket>&next=<path>`. That route sets
`hex_gs=<256-bit random>`: host-only, `HttpOnly`, `SameSite=Strict`,
`Max-Age=43200`. It answers 303 to `next`, which must pass C-3315's
allowlist. `hex_gs` grants read and paired input (0031 C-3103) for that
one session. An expired `hex_gs` answers a page that returns to the
overview.

**C-3313 Routes.**

| Host | Route | Credential |
|---|---|---|
| gate | `/`: overview of sessions and open decisions | gate cookie |
| gate | `/open/<sid>?path=`: runs C-3340 | gate cookie |
| gate | `/confirm/<sid>/<decision id>`: 0031's confirm view | gate cookie |
| gate | `GET /api/v1/sessions` | gate cookie |
| gate | `POST /api/v1/challenge` → `{nonce, exp}`, 60 s, single use | gate cookie |
| gate | `POST /api/v1/enter` (C-3340), `POST /api/v1/consent` (C-3328) | gate cookie and device proof |
| gate | `POST /api/v1/repair` (C-3321) | gate cookie |
| gate | `/ws/v1`: overview stream | gate cookie |
| gate | `POST /pair/request`, `GET /pair`, `POST /pair`, `POST /pair/finish`, `POST /pair/renew` | C-3317 to C-3319 |
| gate | `/assets/<hash>/<file>`: the daemon's own `hex-ui` | none |
| session | `/_gate/enter` | ticket |
| session | allowlisted 0030 paths and `/ws/v1` (C-3315, C-3316) | `hex_gs` |

Overview text from sessions (`title`, worktree) renders escaped in a box
labelled "Written by the agent, not verified" (0031 C-3117's rule).

**C-3314 Checks and headers.** Every request: `Host` must equal one of
the daemon's hosts at its port, else 403. A request carrying more than
one cookie of one name (a sibling host can set a `Domain=hex-gate.localhost`
cookie) is accepted only if one value matches the stored hash; the reply
expires the others with `Domain=hex-gate.localhost`, and no match is 401.
State-changing routes and every upgrade, on the gate host and on each
session host: `Origin` must be present and equal the request's own origin, and
`Sec-Fetch-Site` must be present and `same-origin` (0031 C-3119); a
sibling host is `same-site` and fails. Gate GET navigations accept
`Sec-Fetch-Site` `same-origin`, `same-site` or `none`. Exceptions: `POST
/pair` accepts `Origin: null` only with `Sec-Fetch-Site` `cross-site` or `none` and `Sec-Fetch-Mode: navigate` (the `file://`
page; § Amendment 2026-12-05: `POST /pair` fetch mode); its code is the credential. Every response: `X-Content-Type-Options:
nosniff`, `Cross-Origin-Resource-Policy: same-origin`, `Referrer-Policy:
no-referrer`, `Cache-Control: no-store` (hashed assets immutable). HTML
adds `Content-Security-Policy: default-src 'none'; script-src 'self';
style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src
'self' ws://<this host>:<port>; base-uri 'none'; form-action 'none';
frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types
hex-morph`, `Cross-Origin-Opener-Policy: same-origin` and
`X-Frame-Options: DENY`. Pairing pages submit by script, never by form,
so `form-action 'none'` holds. Errors use 0030 C-3073's `error` object.

**C-3315 HTTP relay.**
- Path: decoded once, then refused with 404 on every 0030 C-3089 case
  (encoded separators, NUL, `..`, backslash, `:`, `~` plus digit, empty
  segments, `//`). It must then match the allowlist `/`, `/r/…`, `/t/…`,
  `/inbox`, `/inbox/…`, `/activity`, `/records`, `/f/…`, `/assets/…`, `/ws/v1`, or
  `/gallery` in development builds.
- Request headers: only `Accept`, `Accept-Language`, `If-None-Match`,
  `If-Modified-Since` pass. The daemon adds `Host` and `Authorization`.
  `Cookie` never passes.
- Response headers: only `Content-Type`, `Content-Length`, `ETag`,
  `Last-Modified`, `Content-Encoding`, `Vary`. `Location` passes only as
  a path, and a `127.0.0.1:<port>` absolute URL is cut to its path; any
  other is 502. Everything else is dropped, `Set-Cookie`, `Refresh`,
  `Link`, CORS, `Clear-Site-Data`, `Service-Worker-Allowed` and HSTS
  included. C-3314's headers are added. A session's
  `Content-Security-Policy: sandbox` on non-HTML passes.
- Content types: `text/html`, `text/css`, `text/javascript`,
  `application/json`, `image/png|jpeg|gif|webp|svg+xml`, `font/woff2`;
  anything else is 502.

Failures, each with C-3073's body: unknown `sid` 404 `not_found`;
`incompatible` 409 `conflict`; refused connection or failed identity 502
`unavailable` `retry_after_seconds` 5; no answer in 10 s 504 `timeout`;
draining 503 `unavailable`.

**C-3316 Socket relay.** At the upgrade the daemon opens
`/gate/v1/c/ws/v1` with subprotocol `hex.console.v1` and echoes exactly
that to the browser, no extensions. Server frames pass verbatim. Client
read frames (`hello`, `subscribe`, `unsubscribe`) pass verbatim. Each
client input frame (0030 C-3034) becomes one C-3343 POST; its answer
returns to the browser as an ack frame `{schema_version, type: "ack",
re, ok, outcome, error?}`. A binary frame closes 1003. Session close codes
1000, 1001 and 4000-4099 pass through. Daemon codes, never reused: 4101
session gone (terminal), 4102 daemon draining (reconnect), 4103 pairing
revoked (terminal), 4104 `hex_gs` expired (return to the overview).

**C-3344 Bind and self-probe.** The origin listener binds
`127.0.0.1:<port>` and `[::1]:<port>`. `EADDRINUSE` on either exits 3
`port_in_use`. `EADDRNOTAVAIL` on `::1` (no IPv6 loopback) leaves IPv4
only, because nothing can bind `::1` then. Windows `WSAEACCES` exits 3
`port_excluded` with the `netsh int ipv4 show excludedportrange
protocol=tcp` hint. Windows exclusive-address use is set if a safe API
exposes it; otherwise Windows' default rule that refuses a port to
another account is relied on, unverified. At start and every 60 s the
daemon connects to its gate host by both families and requests
`/_gate/probe?n=<nonce>`; a reply without its own per-start nonce drains
it with reason `port_squatted`. WSL2 with a Windows browser goes through
Windows localhost forwarding; a Windows-side listener on the port is not
visible to the probe (residual, threat model).

**C-3345 Server limits.** hyper-util `auto::Builder` with `TokioTimer`
and a 10 s header-read timeout, headers ≤ 16 KiB, at most 64 connections
after authentication. Request bodies ≤ 24 KiB on the session's gate APIs. WebSocket
client messages ≤ 16 KiB, server messages ≤ 256 KiB, each direction one frame in flight and no queue
(the rest sits in kernel buffers), a 10 s send deadline, 2 s for the closing frame, close 4008 when it can be delivered (0030 C-3039). (Erratum 2026-12-07, items 2 and 4.)
Drain aborts upgraded connections at its 5 s timeout.

### 5. Pairing

**C-3317 Automatic pairing.** Triggers:
- a registered session reports an open `one_way` decision while no live
  pairing exists, and `pair-offer.json` shows no offer in 24 h;
- the human clicks "Pair this browser" on the gate's 401 page (`POST
  /pair/request`, exact `Origin`, at most once per minute);
- `pair` from the CLI.

Only on macOS, Windows, or Linux with `DISPLAY` or `WAYLAND_DISPLAY`,
not WSL, without `SSH_CONNECTION`. Steps:
1. Mint a 256-bit single-use code, valid 300 s.
2. Write `<R>/pair-<16 hex>.html` (0600). Its inline script picks the
   host: `localhost` when the user agent is Safari (not Chrome, Edge,
   Firefox) and the daemon runs on macOS < 26, else `hex-gate.localhost`.
   It then submits the code by navigation to `/pair`, with a visible
   button as the no-script path.
3. Open `file://<path>` with the `webbrowser` crate, `hardened` off; argv
   holds a path, never the code. Debug builds honour `HEX_GATE_OPENER` as
   a test seam.
4. `POST /pair` answers a page that creates an ECDSA P-256 key with
   `extractable: false` and stores it in IndexedDB `hex-gate`. It calls
   `navigator.storage.persist()` only in Chromium, which grants without a
   prompt. It POSTs the public JWK with a single-use 60 s finish token to
   `/pair/finish`. A failed IndexedDB write shows "Private windows cannot
   pair. Open hex-gate in a normal window."
5. `/pair/finish` stores the pairing, sets the cookie (C-3318), logs
   `pair`, and the page goes to `/`.

Without a `POST /pair` within 60 s, `status` and `/healthz` report
`pairing_stalled` with the hint that a sandboxed (snap or flatpak)
browser cannot open the file and `pair --manual` works. Rate limit: 10
`/pair` attempts per minute across codes; 30 failures lock `/pair` for
15 minutes and log `refused`. Stale pairing files are swept at start.

**C-3318 Gate cookie.** `hex_gate=<256-bit random, base64url>`; `Path=/;
HttpOnly; SameSite=Strict; Max-Age=2592000` (30 days); host-only; no
`Secure`, no `__Host-` (Safari). The daemon stores only its SHA-256.
Every authenticated gate HTML response re-issues it. Past expiry, the
401 page renews silently by `POST /pair/renew` with a device proof. The
cookie alone grants read of gate pages; entry, consent and renewal also
need the device key.

**C-3319 Manual pairing.** `pair --manual` prints the gate URL `/pair`
for each host and `allowed_host`, and an 8-character code (base32, 300 s,
single use, 5 wrong tries burn it). It keeps running. `GET /pair` shows a
code field submitted by script. When a browser submits, the terminal
prints `Pair browser "<user agent, 60 chars>" on <origin>? [y/N]`; only
`y` completes. Without a terminal, `--manual` exits 2. This is the path
for SSH forwards, headless hosts and WSL.

**C-3320 Pairings and unpair.** `pairings.json` (schema_version 1):
`{pairings: [{id: "p" + ULID, origin, created, last_seen,
cookie_sha256, device_jwk {kty, crv, x, y}, ua ≤ 120 chars}]}`. At most
32; a 33rd is refused with "unpair one first". A pairing unused for 400
days expires and logs `revoke` with reason `expired`. `unpair <id>|--all`
deletes entries, closes their sockets with 4103 and logs `revoke`.
Every `hex_gs` minted under a pairing (C-3340) is recorded with it and
dies with it on unpair, expiry and `key reset`.

**C-3321 Device proof.** An ECDSA P-256 SHA-256 signature (WebCrypto
IEEE P1363) by the pairing's device key over the UTF-8 bytes
`hex-gate.device.v1\n<purpose>\n<challenge nonce>\n<binding>`.

| `purpose` | `binding` |
|---|---|
| `enter` | `server_id` |
| `consent` | display nonce `\n` option key `\n` note SHA-256 hex, or empty |
| `renew` | pairing id |

Challenges come from `/api/v1/challenge`: single use, 60 s. A gate page
whose IndexedDB lacks the key while the cookie is valid shows "This
browser lost its hex-gate key" and one button, `POST /api/v1/repair`.
That opens a new pairing page in the local browser (C-3317 steps 1-5), at
most once per 5 minutes. A cookie alone therefore cannot enrol a key. Per
action, paired input needs no device proof: `hex_gs` was minted with one,
and relayed script cannot reach the gate origin's key. Consent needs one
per click (0031 C-3119). Safari may evict script-written storage after 7
days without interaction; whether that applies to `*.localhost` is
unverified, and the repair button covers it. A per-act WebAuthn
assertion is 0031's reserved `uv`; v1 builds none.

### 6. Key and trust

**C-3322 Key.** Ed25519 (`ed25519-dalek` 3 with `zeroize`; T7 re-checks
the current version and RustSec), seed from the OS RNG. `kid` = lowercase
hex of the first 16 bytes of SHA-256(raw 32-byte public key), 32
characters. At first start with no trust file the daemon writes the key,
the genesis record and the pin (C-3342). With the active key's file
missing it starts with `key: missing` and signs nothing; the fix line
names `key reset`. The key signs only C-3325's types.

**C-3323 Trust file.** `<S>/trust.json`, schema_version 1: `{seq, keys:
[{kid, pub: b64url(32), status: active|revoked, created, revoked_at?}],
records: [envelope]}`. Exactly one key is `active`. Records use type
`application/vnd.hex.gate.trust.v1+json`, body `{v: 1, seq, kind:
genesis|reset, new {kid, pub}, revoke: [kid], at}`, signed by the new
key. `seq` rises by 1 per record. `key reset --confirm=<old kid>` (T3)
writes a new key and a `reset` record, marks the old key `revoked`,
deletes its seed, and rewrites the pin. Weak keys are refused at load.
Rotation with dual signatures is an extension (C-3338).

**C-3342 Pin.** `<config dir>/hex/gate-pin.json` (schema_version 1):
`{kid, trust_seq, accepted_at, accepted_by: first_run|key_reset|human}`.
Every verifier (session server, spine, `hex consent`) requires the trust
file's active `kid` to equal the pin's.
- Pin missing, trust present: refuse `trust_missing`.
- Different `kid`: refuse `untrusted_key`.
- Both missing: no verification is possible; ratify fails closed.
- Pin present, trust missing: refuse `trust_missing`; the daemon starts
  with `key: missing` and never adopts a new genesis over an existing pin.

The fix line, in both refusals, is `<gate invocation> trust accept <kid>`
after the human compares `status`. `trust accept` is a terminal act that
writes the pin. First-run genesis is trust on first use: a state dir and
pin planted before the first run are accepted (threat model).

**C-3324 Running sessions.** A session server pins `(kid, trust_seq)` at
start. Before each verify it re-reads the trust and pin files when their
size or mtime changed, at most once per second. On any change of `kid`
or `seq` it latches: every `input` and `consent` is refused
`untrusted_key` until the session restarts, old key and new key alike.
`hex mcp` shows the latch in `/healthz` `gate.reason`.

### 7. Envelope and verification

**C-3325 Wire.** `{"payloadType": <type>, "payload": b64url(body bytes),
"signatures": [{"keyid": <kid>, "sig": b64url(64 bytes)}]}`, base64url
without padding, ≤ 16 KiB, exactly one signature. Ed25519 over `PAE(type,
body) = "DSSEv1" SP LEN(type) SP type SP LEN(body) SP body`, `LEN` in
ASCII decimal.

| `payloadType` | Body | Signed when |
|---|---|---|
| `application/vnd.hex.gate.input.v1+json` | C-3326 | each relayed input action |
| `application/vnd.hex.consent.v1+json` | 0031 C-3105 | a confirm click (C-3328) |
| `application/vnd.hex.gate.hello.v1+json` | C-3310 | each `hello` |
| `application/vnd.hex.gate.trust.v1+json` | C-3323 | genesis, reset |

A verifier refuses any type but the one its route expects.

**C-3326 Input body** (0031 C-3102's fields; unknown fields refused):
`{v: 1, kid, server_id, epoch, session_id, action_id, action_kind,
data_sha256, pairing, nonce, iat, exp}`. All strings except `v`, `iat`,
`exp` (int, Unix seconds, `exp` = `iat` + 60). `epoch` is the server's
ULID string (0030 C-3087). `session_id` is never null. `data_sha256` is
the SHA-256 hex of the raw `data` bytes as sent. `nonce` is 16 random
bytes, base64url. ULIDs compare as 16 raw bytes.

**C-3327 Verify function** (`hex` lib; used by `hex mcp`, `hex consent`
and 0032's `queue::answer`): `gate::verify(envelope: &[u8], trust:
&Trust, pin: &Pin, expect: &Expect) -> Result<Verified, VerifyError>`.
`Expect` = type, optional `server_id`, `epoch`, `session_id`, `now`,
`mode` (`live` or `stored`). Steps:
1. Parse the wrapper with a reader that refuses duplicate keys and
   unknown fields.
2. Check the type; check the pin (C-3342).
3. Select the key by `keyid`; only the `active` key verifies. The `kid`
   must equal lowercase hex of SHA-256(`pub`)[..16], recomputed here and
   at trust load, else `untrusted_key` (fixture: a swapped `pub` under the
   pinned `kid`).
4. `verify_strict` over PAE.
5. Parse the verified bytes, duplicate keys refused; body `kid` must
   equal `keyid`; `v` supported; bindings equal.
6. `live` only: `iat` ≤ `now` + 60 and `now` ≤ `exp`.

`stored` differs from `live` only by skipping step 6. `Verified` holds
the verified byte slice; callers store the envelope as received and
never re-serialise. Slugs: `malformed`, `wrong_type`, `untrusted_key`,
`revoked_key`, `bad_signature`, `binding_mismatch`, `expired`,
`unsupported_version`, `trust_missing`; 0031 C-3114 maps each.

**C-3343 Input receipt** (`POST /gate/v1/input`, 0031 C-3102). Body
`{envelope, action: {id, type, data}}`, ≤ 16 KiB, duplicate keys refused,
`data` kept as raw bytes. Before dispatch the session server requires:
`gate::verify` `live`; signed `action_id` = `action.id`, `action_kind` =
`action.type`, `data_sha256` = SHA-256 of the raw `data` bytes; nonce
unseen in 65 s (a store that survives socket reconnects). A repeated
`action.id` gets 0030 C-3034's idempotent ack, no second effect. Only
then is the action dispatched with credential `paired`. Any failure
answers `policy` with the slug and never relabels the input `link`.

**C-3328 Consent click.** `POST /api/v1/consent {display_nonce, option,
note?, device {nonce, sig}}` with the gate cookie and C-3314's strict
checks. The daemon checks, in order:
1. the device proof (C-3321);
2. the display nonce: single use, 10 minutes, bound to pairing,
   `server_id`, decision and `subject_sha256`, and issued at least 1,000
   ms before the click (0031 C-3119);
3. a re-fetched subject and state (0031 C-3112);
4. `option` is a key of the record's `options` (0032 C-3211; for a
   `consent` record, 0031 C-3104's `a` or `b`).

Under the log lock it takes `seq` and `prev`, builds 0031's body with
`audit {seq, prev}`, signs, and appends the `consent` entry with
`outcome: signed` (0031 C-3109). It then POSTs `/gate/v1/consent`, logs
`delivered`, and returns the outcome. If delivery fails, the outcome is
`unavailable`. No route, verb or socket signs caller-supplied bytes.

### 8. Audit log

**C-3329 Log.** `<S>/audit.jsonl`, opened `O_APPEND`, one JSON object per
line ≤ 64 KiB, fsynced per line before the act it records leaves the
daemon. At 64 MiB it continues in `audit-<n>.jsonl`; nothing is deleted.
Line: `{v: 1, seq, ts (unix ms), event, ...fields, prev}`. `seq` runs from
1 across files; `prev` is the SHA-256 hex of the previous line's bytes
without its newline (64 zeros first). The head is that hash of the last
line. At drain the daemon writes `{seq, head}` to `<S>/audit.head`. At
start, a log whose tail is shorter than `audit.head` or whose line at
that `seq` hashes differently makes the daemon exit 3 `state_unusable`,
reason `audit_rewind`. No signed checkpoints in v1 (C-3338).

**C-3330 Interface.** (Amended 2026-12-08, § Amendment 2026-12-08: one CLI.) In `hex-gate`: `audit.append(event, fields) ->
Receipt {seq, head}` and `audit.sign_and_append(type, build: FnOnce(seq,
prev) -> Body, event, fields) -> (envelope bytes, Receipt)` under one
lock. 0031 C-3109 owns the fields of `relay`, `consent` and `refused`;
entries store `envelope_sha256`, never an envelope. A `relay` entry is
written with `outcome: signed` before the POST of C-3343. A `delivered`
entry follows every relay and consent. This record's events:

| `event` | Fields |
|---|---|
| `start`, `stop` | `version`, `kid`, `reason?` |
| `pair` | `pairing`, `origin`, `method` (`auto`, `manual`, `repair`, `renew`) |
| `revoke` | `pairing`, `reason` (`unpair`, `expired`) |
| `rotate` | `kind` (`genesis`, `reset`), `kid`, `prev?`, `trust_seq` |
| `delivered` | `ref` (record id or action id), `server_id`, `outcome` (`applied`, `refused`, `unavailable`), `reason?` |

No line holds a cookie value, token, code, seed, secret or comment body.

**C-3331 Witnesses and verification.** (Amended 2026-12-08, § Amendment 2026-12-08: one CLI.) The `hex` lib exposes
`audit::read(dir, from_seq, to_seq)` and `audit::check_links`. Session
servers persist their last `(seq, head)` in `<git common
dir>/hex/console/gate-head.json` and check links up to a consent's
`audit.seq` (0031 C-3110). `hex-gate audit verify` checks `seq`
contiguity, links, `audit.head`, and each `consent` entry's
`envelope_sha256` against `<git common dir>/hex/consent/` when given
`--repo <path>`; `--witness <seq>:<head>` adds a head. It reads files
only and needs no daemon. What this detects and what it cannot is in the
threat model.

### 9. Command line

**C-3346 Gate invocation.** (Amended 2026-12-08, § Amendment 2026-12-08: one CLI.) A compiled constant `ocx package exec
ocx.sh/hex/gate:` + `CARGO_PKG_VERSION` + ` -- hex-gate`, shared by
`hex`, `hex mcp` and `hex-gate`. `HEX_GATE_INVOCATION` replaces it only
in builds with `debug_assertions` (0029 C-2904's rule). Every printed fix
or hint names a command in this full form. No tracked file under `hex/`
contains `ocx.sh/hex/gate:`; a test fails otherwise.

**C-3332 Commands.** (Amended 2026-12-08, § Amendment 2026-12-08: one CLI.) Global `--json` before or after the subcommand.
Text results go to stdout, diagnostics to stderr; errors read `error:`,
`note:`, then `help:` (UX-TEXT-05).

| Command | Tier | Agent | Effect |
|---|---|---|---|
| `start` | T0 | through `hex mcp` only | C-3301, C-3305 |
| `serve [--detached]` | T0 | no | the daemon in this process |
| `stop` | T0 | no | drain; not running is exit 0 "already stopped" |
| `status` | read | yes | the object below |
| `pair [--manual]` | T0 | no | C-3317, C-3319 |
| `unpair <id>\|--all` | T0 | no | C-3320; prints each removed pairing and `pair` as the re-do |
| `key reset --confirm=<old kid> [--dry-run]` | T3 | no | C-3323 |
| `trust accept <kid> [--dry-run]` | T1 | no | writes the pin; refuses without `--force`, with `Try:` then `Override:` |
| `audit verify [--repo p] [--witness s:h]` | read | yes | C-3331 |
| `version`, `--version` | read | yes | `hex-gate <V>`; JSON `{version, protocol, api_gate, envelope: 1}` |

`status` object: `{running, reachable, version, protocol, pid, origin,
hosts, control_port, state, kid, trust_seq, pin_kid, key, pairings: [{id,
origin, created, last_seen}], sessions: [{server_id, session_id,
worktree, state: live|unbound|incompatible, open_decisions}], audit
{seq, head}, pairing_stalled}`; it holds no secret. When the control
port is unreachable (a sandboxed Bash), `status` reads `gate.json`,
trust, pin and the audit head itself, sets `reachable: false`, and exits
3 `unavailable` with that object under `error.partial`. Bare `hex-gate`
prints usage and exits 2.

**C-3333 Exit codes** (Amended 2026-12-08, § Amendment 2026-12-08: one CLI.) (0029 C-2906's family; recorded carve-out of
EXIT-03/04/08 and UX-AGENT-10): 0 ok; 1 refused or a finding (`--force`
or `--confirm` missing, `audit verify` finding, `conflict`); 2 usage; 3
environment (`unavailable`, `incompatible`, `port_in_use`,
`port_excluded`, `state_unusable`, `state_too_new`, `config_invalid`,
`timeout`); 101 panic; 141 closed stdout; signals re-raised. Never 64-82.

**C-3334 JSON.** (Amended 2026-12-08, § Amendment 2026-12-08: one CLI; 2026-12-23, § Amendment 2026-12-23.) With `--json`, exits 0 to 3 print exactly one object on
stdout: `{schema_version: 1, ok, command, ...}`, or `{schema_version: 1,
ok: false, command, exit_code, error {class, kind, retryable, retry_after_seconds?,
message, hint?, exit, context, partial?}}`. Exits 101, 141 and signals print
nothing on stdout, as 0029 C-2906 allows. Schemas live in
`crates/hex-gate/schemas/` under 0030 C-3037's schema-diff test.

### 10. Without a daemon

**C-3335 Degraded mode.** `hex mcp`'s `/healthz` (0030 C-3093) gains
`gate {state: running|starting|unavailable|disabled, origin, version,
paired, reason}`. `reason` is one of `not_running`, `ocx_failed`,
`port_in_use`, `port_excluded`, `state_unusable`, `state_too_new`,
`incompatible`, `key_missing`, `trust_missing`, `untrusted_key`,
`not_paired`, `pairing_stalled`, `disabled`, or null. Without a running,
paired daemon and a matching pin, a session page shows one-way decisions
read-only with 0031 C-3116's card line; the typed path stays (0032
C-3222). Two-way answers from the session port stay `link` proposals
(0030 C-3087). `hex doctor` adds a row: gate state, origin, paired, `kid`,
pin.

### 11. Packaging and guard

**C-3336 Package.** (Amended 2026-12-08, § Amendment 2026-12-08: one CLI.)
- Logical `ocx.sh/hex/gate`; physical
  `ghcr.io/michael-herwig/arcana/hex-gate:<V>`. The grim name `hex-gate`
  under `arcana/` is reserved for it.
- `packaging/hex-gate/metadata.json`: binaries `["hex-gate"]`, `PATH`
  env, the shape of `packaging/hex/metadata.json`.
- `.github/workflows/release-ocx.yml` gains a matrix `{hex/core,
  hex-cli, hex}` and `{hex/gate, hex-gate, hex-gate}` with the same
  signing identity and environment (0029 C-2916). It refuses an existing
  `<V>` per package; both push the train `<V>`.
- The `hex/gate` index claim lists `publishers` with the C-2916 identity
  and merges before the first release (C-2923, C-2924).
- Smoke (C-2917) per runner: `version --json`; `start`, `status`, `stop`;
  on Windows, `ocx` has exited while the daemon runs.
- No allow rule ships for `ocx.sh/hex/gate`. No grim bundle carries it:
  `hex-mcp` (in `hex-console`) starts it and ocx pulls it on first use.

**C-3337 Guard additions** (Amended 2026-12-08, § Amendment 2026-12-08: one CLI.) to 0030 C-3086 and 0031 C-3121 (rule I):
- `P_gate` covers `<S>/**`, `<R>/**`, `<config dir>/hex/gate.toml` and
  `<config dir>/hex/gate-pin.json`.
- Bash: deny `hex-gate`, `ocx.sh/hex/gate` or the gate invocation with
  any subcommand but `status`, `version` and `audit verify`.
- WebFetch and Bash: deny a URL or word naming the gate port or the
  `control_port` with any loopback form: `localhost`, `*.localhost`,
  `127.0.0.0/8` in dotted, decimal or hex form, `[::1]`, `0.0.0.0`. Bash
  words checked include `curl`, `wget`, `nc`, `/dev/tcp/`, `python -c`,
  `open`, `xdg-open`.
- Exact MCP tool names of browser-automation servers found by T7's
  inventory (Claude in Chrome, Playwright MCP) are armed in `hook.toml`;
  a URL argument matching the rule above is denied.

The guard is not a boundary. It misses `sh -c`, scripts, interpreter
sockets and any MCP name not armed.

### 12. Fleet seam

**C-3338 Extension points** (designed in, not built):
- Every interface is versioned: `/api/v1`, `/control/v1`, `/gate/v1`
  with `api.gate`, envelope `v` and `payloadType`, every state file's
  `schema_version`.
- A remote server attaches through an outbound-only link the daemon
  opens (`gate.toml` key `remote`, reserved). It receives summaries,
  signed envelopes and audit heads; it never calls into a listener.
- That server, or a committed head, is the external anchor that would
  make a key holder's forward forgery visible; signed checkpoints return
  with it (`application/vnd.hex.gate.checkpoint.v1+json`, reserved).
- Dual-signed rotation (`rotate` kind, reserved) and an OS-user daemon
  (only `<S>` moves) fit the same trust file.
- Reserved names: audit events `remote.*`, `/control/v1/remote`.

## Scenarios

| ID | Given | When | Then |
|---|---|---|---|
| S-3301 | clean machine, display, opener stub | first `one_way` decision waits | the stub receives a `file://` path once; the page pairs; `pair method=auto`; no terminal step |
| S-3302 | paired, daemon stopped | a new session starts | daemon starts; no page opens; overview loads |
| S-3303 | two registered sessions, one open decision each | `GET /` | both sessions and decisions listed; titles boxed as agent text |
| S-3304 | paired browser, `one_way` decision | Approve after the arm | `consent` then `delivered applied`; session stores the 0031 record |
| S-3305a | as S-3304 | consent without cookie | 401; nothing signed |
| S-3305b | as S-3304 | consent with foreign or absent `Origin`, or `Sec-Fetch-Site: same-site` | 403; `refused` entry |
| S-3305c | as S-3304 | consent without device proof, or within 1,000 ms of render | 403; `refused` entry |
| S-3306 | envelope signed by a key not pinned | POST to `/gate/v1/consent` or `hex consent verify` | `untrusted_key`; not applied |
| S-3307 | another program on 7741 by IPv4 or IPv6 | `start` | exit 3 `port_in_use`; `/healthz` reason `port_in_use` |
| S-3308 | daemon `0.3.0` | `start` from `0.4.0`, then from `0.3.0` | `replaced`; then `already`, no drain |
| S-3309 | daemon killed by SIGKILL | next heartbeat | respawned; sessions re-register; pages reconnect |
| S-3310a | relayed page open | session exits cleanly | `unregister`; socket closes 4101; next GET 404 `not_found` |
| S-3310b | relayed page open | session process killed | next GET 502 `unavailable`; after 150 s, 404 |
| S-3311 | session running, pinned | `key reset --confirm=<kid>` | session latches `untrusted_key` for old and new key until restart |
| S-3312 | session head at `seq` 40 | a line before 40 is edited | next consent refused `audit_fork`; `audit verify` exits 1 |
| S-3313 | a copy of the gate cookie only | `enter`, `consent`, `repair` | 401 or 403 for the first two; `repair` opens a page in the owner's browser only |
| S-3314 | no daemon | `one_way` card on a session page | read-only with 0031's line; typed answer applies only with a witnessed turn (`adr_0031` witness route amendment, item 3) |
| S-3315 | SSH session, no display | `pair --manual`, code entered in a forwarded browser | terminal asks `[y/N]`; `y` pairs; `N` refuses |
| S-3316 | no session for 15 minutes | idle timer | drain, head persisted, exit 0, lock free |
| S-3317 | a fake listener echoing a real `server_id` | it registers without the control token, or answers the identity challenge without the secret | 401; or 502, and no secret sent |
| S-3318 | session `--read-only` | relayed input or consent | `policy` "console is read-only" |
| S-3319 | `status --json`, `--bogus --json` | through ocx | one object each; exits 0 and 2 |
| S-3320 | hostile-markdown fixture (script, SVG, `javascript:` link) | rendered on its session origin | no script runs; gate cookie and IndexedDB unreachable from that origin; a WebSocket or POST from it to a sibling session host is 403 (Origin) |
| S-3321 | each C-3089 path case and a `Location` to another host | relayed | 404 or 502; no request reaches `/gate/v1/consent`, `/hook/v1`, `/auth` |
| S-3322 | an input envelope | resent, or with altered `data`, kind or id | first applies once; altered refused `policy` |
| S-3323 | `XDG_STATE_HOME` points to a symlink, another uid's dir, or a repo | daemon starts | exit 3 `state_unusable` naming the path |
| S-3324 | trust pin deleted | next verify | `trust_missing`; `trust accept` restores |
| S-3325 | IndexedDB cleared, cookie valid | open the overview | "lost its key" state; one click re-pairs |

S-3301, S-3304, S-3315, S-3320 and S-3325 run in Playwright on Chromium,
Firefox and WebKit; Safari on macOS has a manual checklist.

## Threat model

| Actor | Capability | Can forge `paired` or `signed`? | What stops or detects it |
|---|---|---|---|
| Web page in the user's browser | CSRF, WebSocket hijack, DNS rebinding | no | stopped: exact Host, Origin, `Sec-Fetch-Site`; `SameSite=Strict`; `frame-ancestors 'none'` |
| Other local OS user | connects to ports; squats 7741 while the daemon is down and catches the gate cookie | no; a caught cookie reads gate pages only | stopped: 0700 dirs, per-session secrets, device key for entry and consent, both families bound, self-probe. Windows: exclusive bind unverified, the self-probe detects a squatter within 60 s |
| Windows-side process under WSL2 forwarding | listens on the Windows loopback port | no for consent; may phish | residual; WSL pairs manually with `[y/N]` |
| Hostile or XSS'd session content | runs script on its own session origin | `paired` for its own session only; never `signed` | contained: per-session origin, no gate credential there (C-3339); a null-origin `POST /pair` needs `Sec-Fetch-Mode: navigate` (C-3314) |
| Prompt-injected agent | tool calls, rendered text | no | stopped: guard (best effort), no signing route for supplied bytes, 0031's confirm view |
| Agent's browser-automation tools | drive the paired profile; CDP clicks are trusted | **yes** | residual: guard on armed tool names, 0031 doctor warning, separate profile; `uv` reserved |
| Same-user process taking deliberate steps | reads seed, tokens, cookies, IndexedDB; drives input | **yes** | detected: rewrite of witnessed history (`audit_fork`), consent envelope without its entry (`not_logged`; relay input carries no `audit` field), log rewind (`audit_rewind`). Undetected: forward forgery with valid entries, rewrite before any witness, a pin planted before first run |
| Release supply chain | a malicious `hex-gate` build | yes | ocx signature check against `publishers` (0029 C-2923); otherwise none |

Against a same-user process this record prevents nothing. It forces
deliberate steps and keeps witnessed history; only an external anchor
(C-3338) would expose forward forgery.

## Seams

**0029:** lockstep `<V>` (C-2903); C-3346 follows C-2904; the `hex` lib
gains `paths` and `gate` with `ed25519-dalek` 3, `sha2`, `hmac`,
`base64`, `directories` (C-2914's crate row stands); C-3336 extends
C-2916, C-2917, C-2923, C-2924; C-3307 is the user state directory 0030
attributed to 0029.

**0030 (accepted; amendment rows, for its owner):** C-3081 `gate` class =
C-3311's identity challenge and per-session bearer. C-3082 holds as
written. C-3083's headers are replaced only on the daemon's hosts. C-3086
gains C-3337. C-3087's pinned key = C-3342 and C-3327. C-3088's
user-state pointer is no longer read by the daemon; `hex mcp` registers
by C-3309 and keeps `gate_secret` in memory. C-3093 `/healthz` gains
`gate` (additive). C-3056 covers C-3311. `hex-ui`: under `data-hex-gate`
input goes through the relayed socket, and a one-way `hex-decision`
links to the gate's `/confirm/…`. Proposed, additive: `hex_console_link`
returns `gate_url` (`/open/<sid>?path=`).

**0031 (committed 86adcbb):** the five asks are applied: `epoch` is a ULID
string (C-3326); trailers are out of the threat table and open questions;
the guard rule is I; C-3328 checks the record's options. Edits 0031 needs:

| Record | Contract | Field | Current | Required |
|---|---|---|---|---|
| 0031 | C-3105 | `kid` | "16 hex" | "32 hex, the first 16 bytes of SHA-256(public key) (0033 C-3322)" |
| 0031 | C-3109 | 0033 event list | "`delivered`, `pair`, `revoke`, `rotate`, `start`, `stop`, `checkpoint`, `pruned`" | "`delivered`, `pair`, `revoke`, `rotate`, `start`, `stop`" (no checkpoints or pruning in v1) |
| 0031 | C-3109 | `relay` timing | written once with outcome `applied` or `refused` | written before the POST with `outcome: signed`; the verdict follows in `delivered` (0033 C-3330) |
| 0031 | C-3106, C-3116 | trust check | "the pinned `<S>/trust.json`" | "`<S>/trust.json` whose active `kid` equals the pin `<config dir>/hex/gate-pin.json` (0033 C-3342)" |
| 0031 | C-3117 | origin | "0033 C-3312: `hex-gate.localhost`, port 7741" | add: "relayed session pages live on `s-<sid>.hex-gate.localhost` (0033 C-3339); the confirm view only on the gate origin" |
| 0031 | C-3121 | `P_gate` | "`<S>/**` and `<R>/**`" | add `<config dir>/hex/gate.toml` and `gate-pin.json` |
| 0031 | C-3119 | device proof | "over that nonce and the selection" | "purpose `consent`, binding display nonce, option key, note SHA-256 (0033 C-3321)" |

**0032 (accepted 7fb6724):** one `signature` shape for all three records.

| Record | Contract | Field | Current | Required |
|---|---|---|---|---|
| 0032 | C-3223 | binding | `{decision, question_sha256, class, option, note_sha256, server_id, epoch}` | 0031 C-3105's consent body; `subject_sha256` is `question_sha256`, and `class` is inside `question.json`, so the hash binds it |
| 0032 | C-3223 | key and `alg` | "0033 the key and `alg`" | Ed25519 over DSSE PAE, `kid` per 0033 C-3322, verified by `gate::verify` (0033 C-3327) against the pin |
| 0032 | C-3220 | `signature?` and `answer.json` | unspecified | `signature {payload_type, kid, record_id, envelope_sha256}`; the envelope lives once in `consent/` (0031 C-3108) |
| 0032 | C-3220 | callers | "the session server …, later `hex-gate`" | "`hex queue answer` and the session server"; `hex-gate` never writes the queue |
| 0032 | C-3221 | `paired` source | "console input with the pairing cookie (0031)" | "input relayed by `hex-gate` in a verified relay envelope (0031 C-3102)" |
| 0032 | C-3221 | `signed` source | "an answer relayed by `hex-gate` with a valid signature (0033)" | "a consent envelope verified per 0031 C-3106" |

**`hex/DESIGN.md`:** § Replaced, not yet shipped. It replaced that
section's `adr_0029` entry (31 words) with this one, 31 words by
`split()`, in the 2026-12-05 reconciliation, beside 0031's row:

```markdown
- `adr_0029`, `adr_0033`: `hex` (ocx package `ocx.sh/hex/core`) is to
  replace `hex.py`, `retro.py` and `guard.py`, so core skills need `ocx`;
  opt-in `ocx.sh/hex/gate` serves the console's paired origin. § Runtime
  stands until then.
```

T8 removes the entry, as 0029 (c) says. No § Runtime or § Safety and
consent text is needed beyond 0029's and 0031's.

## Non-Functional Requirements

| Axis | Impact of this decision |
|---|---|
| Scalability | One user; 32 pairings; sessions bounded by 0030; one socket per session for the overview; C-3345 caps |
| Availability | Sessions work without it; respawn within one heartbeat; drain ≤ 5 s hard; typed path always open |
| Latency | relay overhead p95 ≤ 5 ms; input sign plus log append p95 ≤ 20 ms on Linux, ≤ 50 ms on macOS (`F_FULLFSYNC`) and Windows; warm `start` ≤ 1 s; cold first start (ocx pull, about 10 MB) may pass the 30 s deadline, so the backoff retries off the session's path |
| Security | C-3311, C-3314, C-3321, C-3327, C-3339, C-3341 to C-3344; threat model; same-user: evidence of rewrites only |
| Cost | ≤ 30 MB resident idle; about 300 bytes of log per act; no network but the ocx pull |
| Operability | `status` (also without the daemon), `audit verify`, `/healthz` `gate`, `hex doctor` row, one log file, idle exit |

## Migration and rollout

| Step | Ships | Behaviour |
|---|---|---|
| Before T7 | nothing | `/gate/v1/*` answers 503 (0030 C-3081); one-way answers typed only (0032 C-3224) |
| T7 | `hex` lib `paths` and `gate`; `hex mcp` routes and registration; `crates/hex-gate`; `hex-ui` gate pages; probes P-G1 (first pairing per browser) and P-G2 (dual-stack and Windows bind) first | source builds only |
| T8 | packaging, release matrix, index claim, smoke, Playwright gate | daemon on demand; § Replaced entry removed |
| Rollback | `console.gate: off`, or remove `hex-console` | degraded mode (C-3335) |

## Implementation Plan

1. [ ] Probes P-G1 and P-G2.
2. [ ] `hex` lib: `paths` with C-3341, `gate::envelope`, `trust`, pin,
   `audit` reader; one fixture per verify slug.
3. [ ] `hex-gate` core: lock, `start`, `serve`, drain, idle, control,
   registration (C-3301 to C-3310).
4. [ ] Hosts, checks, relays, bind, limits (C-3312 to C-3316, C-3339,
   C-3340, C-3344, C-3345).
5. [ ] Pairing, cookies, device key, repair (C-3317 to C-3321).
6. [ ] Key, trust, pin, signing, log, consent click (C-3322 to C-3331,
   C-3342), with 0031's confirm view.
7. [ ] `hex mcp`: registration, `/gate/v1`, input receipt, latch,
   `/healthz` (C-3302, C-3311, C-3324, C-3335, C-3343).
8. [ ] CLI, invocation, schemas, guard (C-3332 to C-3334, C-3337,
   C-3346).
9. [ ] T8: packaging, release, smoke, Playwright gate (C-3336).

## Validation

- [ ] One test per C-id at its boundary; S-3301 to S-3325 automated;
      lifecycle scenarios on Linux, macOS and Windows runners.
- [ ] Playwright on Chromium, Firefox and WebKit for pairing, repair and
      consent, plus the manual Safari checklist; T8's release waits for
      both.
- [ ] Security: one fixture per C-3089 case and per dropped header;
      reused code, ticket, challenge and display nonce; duplicate JSON
      keys; fake registrant and fake responder; the hostile-markdown
      fixture.
- [ ] `ux-cli` matrix (`--usage-code 2`) and `json_output_check.py`;
      `hex/DESIGN.md` ≤ 5,000 words; `kb lint` clean.

## Open questions

- [NEEDS CLARIFICATION: ship the optional user service in v1?]
  Recommended: no — on-demand start meets "no manual step", and without
  an ocx floating tag a unit pins one version that goes stale.
- [NEEDS CLARIFICATION: build the per-act WebAuthn presence (`uv`) in
  v1?] Recommended: no — Linux has no platform authenticator, so it fails
  the owner's bar here; C-3321 and 0031 C-3120 keep the slot.
- [NEEDS CLARIFICATION: add an external anchor (a committed audit head
  or the fleet witness) to expose forward forgery by a key holder?]
  Recommended: not in v1 — a committed head churns merges across
  developers; C-3338 keeps the seam for the fleet witness.

## Links

- Source: [`hex-web-console.md`](../discussions/hex-web-console.md)
- Research: [`hex-gate-lifecycle-2026-12.md`](../research/hex-gate-lifecycle-2026-12.md),
  [`hex-gate-pairing-2026-12.md`](../research/hex-gate-pairing-2026-12.md),
  [`hex-gate-signing-2026-12.md`](../research/hex-gate-signing-2026-12.md),
  [`attested-consent-2026-12.md`](../research/attested-consent-2026-12.md)
- DSSE: https://github.com/secure-systems-lab/dsse/blob/master/protocol.md

## Amendment 2026-12-05: reconciliation with adr_0030, adr_0031 and adr_0032

Ids stay as they are. No contract of this record changes; this note
records where its § Seams rows landed. Status is unchanged.

1. **0031.** The seven rows are applied as written (0031 § Amendment
   2026-12-05). Guard rule I stays 0031's; 0032's rule is H.
2. **0032.** The six rows are applied (0032 § Amendment 2026-12-05):
   `answer.json` carries `signature {payload_type, kid, record_id,
   envelope_sha256}`, C-3223 binds 0031 C-3105's body, and `hex-gate`
   never writes the queue.
3. **0030.** The amendment rows are applied (0030 § Amendment
   2026-12-05); 0030 drops the user-state pointer instead of keeping it
   unread. The proposed `gate_url` output of `hex_console_link` is not
   applied: it changes a tool schema, and the overview's "Open" covers
   it. It stays a proposal here.
4. **`hex/DESIGN.md`.** The merged `adr_0029`, `adr_0033` row is applied
   with 0031's row.

## Amendment 2026-12-05: probe results P-G1 and P-G2

Ids stay as they are. Two clarifications (lines 3 and 7), no contract
number changes. Probe: track T7, Linux x86_64, Chromium 159.0.8154.6, Firefox
159.0, WebKit 27.2 (Playwright image `sha256:d25b33f3…`), simulated
opener, skeleton on the host with the browsers on `--network host`.
Result files, kept by the gate plan: `crates/hex-ui/e2e/gate-probe/results/p-g1.json`,
`p-g2.json` and `webcrypto-p256-vectors.json` (9 vectors). Method and
numbers: [`hex-gate-probe-2026-12.md`](../research/hex-gate-probe-2026-12.md).
0031 stays unchanged: no C-3119 or C-3321 fact failed (non-extractable
key, IndexedDB read-back and 64-byte P1363 signatures for `enter`,
`consent` and `renew` in all three engines); Rust verification of the
vectors is the gate plan's pipeline P1 test.

1. **Resolution (C-3312, C-3339): kept.** Both host forms resolved with no hosts entry in all three engines (`p-g1.json`, `1-resolution:*`); Chromium and WebKit connected over `::1`, Firefox over `127.0.0.1`, which C-3344's both-family bind covers.
2. **File page (C-3317 step 2, C-3314's `POST /pair` exception): kept.** `POST /pair` arrived with `Origin: null`, `Sec-Fetch-Site: cross-site`, `Sec-Fetch-Mode: navigate`, the inline script ran and no button was needed in all three (`2-file-page:*`); WebKit ran the probe-only `?nocoop=1` variant because Playwright's WebKit driver asserts on a `file://` page navigating to a COOP `same-origin` response, so `file://` to COOP is unverified for WebKit and Safari; the probe's file page submitted as a form navigation from `file://`, outside the daemon's CSP, and C-3314's "pairing pages submit by script, never by form" still governs daemon-served pages.
3. **Device key (C-3317 step 4, C-3321): clarified, no number changes.** The device-key facts held: `extractable: false`, `exportKey("pkcs8")` rejected `InvalidAccessError` and IndexedDB `hex-gate` read back in 1, 92 and 4 ms (`3-device-key:*`). C-3317 step 4's "grants without a prompt" was not observed: headless `persist()` was false in Chromium (`3-device-key:chromium`), unsettled in Firefox and false in WebKit. `persist()` is best effort and never gates pairing; the lost-key repair flow (S-3325, case 11) is the guarantee. Headed behaviour stays unverified. Affected gate-plan pipeline: P1 (pairing, C-012) must not treat a false `persist()` as an error.
4. **Cookie (C-3318, C-3339): kept.** `hex_gate` was host-only, HttpOnly, SameSite Strict, no `Secure`, 30 days, carried on the next `GET /` and not sent to the session host (`4-cookie:*`; WebKit's pairing host was `localhost`).
5. **Device proof (C-3321; probe plan C-002): kept.** Signatures for `enter`, `consent` and `renew` were 64 bytes and verified against the stored public key in all three (`5-device-proof:*`), and `webcrypto-p256-vectors.json` holds 9 vectors. All 9 messages were checked by inspection to have the C-3321 form `hex-gate.device.v1\n<purpose>\n<nonce>\n<binding>` (for `consent` the binding is the display nonce, option key and note SHA-256).
6. **First use (the owner's condition): kept.** From a fresh profile to the paired gate page took 0 user inputs in all three engines (`6-first-use:*`, 508, 585 and 602 ms), which meets the owner's condition that attested-browser consent is acceptable "if and only if it is at most a one time setup on machine or happens automatically - it should not impact ux", on Linux with a simulated opener.
7. **Session origin isolation (C-3314, C-3339): clarified, no number changes.** Session origins saw no `hex-gate` IndexedDB in any engine and no request wrote an offer (`7-session-isolation:*`). Measured: `cors` and `no-cors` POSTs from a session origin to `/api/v1/repair` on the gate host, and a WebSocket to a sibling session host. The plan's expectation that Origin is the session origin was wrong: (a) Firefox and WebKit send `Origin: null` on a `no-cors` POST, and `null` never equals a request's own origin, so C-3314's strict rule refuses it on every state-changing route and upgrade; Chromium sent the session origin, `same-site`, with `hex_gate` riding along on both `cors` and `no-cors`, as did Firefox on `cors`. Refusal evidence: a 403 from the strict check was observed directly only in Firefox (`driver_status` 403, both modes); in Chromium and WebKit the evidence is "arrived, no state change (no offer written)", and in WebKit the gate cookie did not ride along, so the refusal cause there is not isolated to the Origin check. (b) Not measured, following from C-3314's text: `POST /pair` accepts `null` only from `cross-site` or `none`, so a session origin's `same-site` null POST is refused; on the Safari `localhost` branch WebKit made session origins `cross-site`, where a session origin's `no-cors` `POST /pair` would arrive `Origin: null`, `cross-site`, indistinguishable from the file page by those two headers, so the single-use code stays the only guard there, as C-3314 already says. Proposals for the gate plan: also require `Sec-Fetch-Mode: navigate` on `POST /pair`, because the observed `no-cors` rows carry mode `no-cors` and the file page carries `navigate` (`7-session-isolation:*` against `2-file-page:*`); and D3 or X1 asserts a session-origin `no-cors` `POST /pair` row, since none was measured. (c) The WebSocket to a sibling arrived with the session origin in all three engines, `Sec-Fetch-Site` `same-site` in Firefox and WebKit (not reported in Chromium) and no `hex_gate`; the skeleton did not implement the upgrade refusal, so that row is observation only, and D3 must test that an upgrade from a sibling is refused (C-3314 "every upgrade"). Affected gate-plan pipelines (`plan_hex_web_console_t7_gate.md`): D3 (origin checks, C-010), P1 (pairing, C-012) and X1 (e2e and threat suite, C-027).
8. **Sibling cookie (C-3314 duplicate-cookie rule): kept.** A `Domain=hex-gate.localhost` cookie set by a session host was stored and sent to other session hosts in all three, and to the gate host in Chromium and Firefox but not in WebKit, whose gate host is `localhost` (`8-sibling-cookie:*`); the duplicate-name rule is what guards this, so the gate plan's D3 tests must include a same-name `hex_gate` from a sibling.
9. **CSP and Trusted Types (C-3314): kept.** The device script ran under the CSP and reached `paired`, and Trusted Types was supported and enforced in Chromium, Firefox and WebKit (a raw `innerHTML` string threw `TypeError`, the `hex-morph` policy wrote) (`9-policy:*`).
10. **Restart (S-3302 browser half): kept.** A new skeleton process on the same profile authorised `GET /`, a fresh proof verified against the stored JWK, the public key was unchanged and 0 inputs were needed (`10-restart:*`).
11. **Lost key (S-3325): kept.** With IndexedDB `hex-gate` deleted and the cookie valid, `/lost` showed the one-button state and one click re-paired with a new key (`11-lost-key:*`).
12. **Port and bind (C-3344): kept.** 45 of 45 rows passed: with the skeleton holding both families, no squatter (same uid or uid 65534) bound `127.0.0.1`, `[::1]`, `0.0.0.0` or `[::]` (`ipv6Only` true and false) with `SO_REUSEADDR` or `SO_REUSEPORT`; a squatter before `serve` exits 3 `port_in_use`, a second `serve` exits 1 `conflict`, and an IPv6-less namespace leaves IPv4 only (`p-g2.json`, `bind:held:*`, `start:*`); caveat: Node and Rust std both set `SO_REUSEADDR`, so a squatter without it is not measured.
13. **Checks assigned to T7.** Port 7741 is IANA-assigned to `scriptview` and no Windows exclusion report was found (both from `hex-gate-t7-checks-2026-12.md`); it had no holder on this machine before the run (`p-g2.json`, `precheck:port-free`). So 7741 stays: a later change re-pairs every browser, and `port_in_use` plus `gate.toml` `port` handle a collision; the owner is asked to confirm the choice; `persist()` is best effort and its "grants without a prompt" claim was not observed headless (line 3); the crate pins of C-3322 stand as `hex-gate-t7-checks-2026-12.md` states them (`curve25519-dalek >= 5.1.0`, `crypto-bigint >= 0.7.9`, `tokio >= 1.54.1`, `webbrowser >= 1.2.2` without `hardened`, `ed25519-dalek` 3 with `rand_core`, no `target-cpu=native`).

Facts no run covered, per platform:

- **macOS, Safari before 26:** `*.localhost` does not resolve, so C-3317's `localhost` branch is untested in real Safari; COOP plus `file://`; every case above; the BSD bind matrix.
- **macOS, Safari from 26:** Playwright WebKit on Linux is not Safari (network stack, ITP and storage policy differ); COOP plus `file://`; every case above; the BSD bind matrix, wildcard against loopback and the `IPV6_V6ONLY` default.
- **Windows:** the `file://` URL form, the 0600 pairing file and the system opener; `SO_EXCLUSIVEADDRUSE` against `SO_REUSEADDR`; excluded port ranges over 7741; `WSAEACCES` against `EADDRINUSE`; every case above.
- **WSL2 with a Windows browser:** `pair --manual` (C-3319) and the gate URL through localhost forwarding, which side wins a held port and whether `[::1]` is forwarded; every case above.
- **All platforms:** real openers (`xdg-open`, `open`, `start`, snap and flatpak browsers), manual pairing (C-3319) and headed `persist()` prompts.

## Amendment 2026-12-05: `POST /pair` fetch mode

Ids and Status are unchanged. C-3314 and the threat-model row "Hostile or
XSS'd session content" are edited in place, line-neutrally. Decided by the
unattended loop run, on the proposal in the probe amendment (item 7 (b)),
and flagged to the owner.

1. **Rule (C-3314).** `POST /pair` with `Origin: null` is admitted only
   when `Sec-Fetch-Site` is `cross-site` or `none` and `Sec-Fetch-Mode` is
   `navigate`. A missing `Sec-Fetch-Mode`, or any other value, is refused
   like any failed origin check. A `POST /pair` with a non-null `Origin`
   stays under the strict rule (own origin, `same-origin`), which the
   manual page of C-3319 meets.
2. **Reason.** The file page submits by navigation, scripted or by its
   no-script button (C-3317 step 2), and the probe saw `navigate` in all
   three engines (item 2). The measured session-origin `no-cors` POSTs
   carry `no-cors` (item 7). On the Safari `localhost` branch a session
   origin is `cross-site`, so a session page's `no-cors` `POST /pair`
   matched the file page on `Origin` and `Sec-Fetch-Site`, and the
   single-use code was the only guard. The mode now refuses it at the
   server, whatever the page's CSP did. In the browser, the
   `connect-src 'self'` that C-3315 adds to relayed HTML already blocks a
   scripted `fetch` to the gate host, and a navigation POST needs a form,
   which the `form-action 'none'` it adds refuses; the code stays the
   last guard.
3. **No new browser floor.** C-3314 already refuses every state-changing
   request without `Sec-Fetch-Site`. `Sec-Fetch-Mode` shipped in the same
   release as `Sec-Fetch-Site` in each engine (Chromium 76, Firefox 90,
   Safari 16.4; MDN browser-compat-data), and the probe saw both on the
   file page. A client that sent `Sec-Fetch-Site` without
   `Sec-Fetch-Mode` would now be refused, the stricter rule; `pair
   --manual` (C-3319) stays its path.
4. **Gate plan.** `plan_hex_web_console_t7_gate.md` C-010, C-012, the
   threat-table row and pipelines D3, P1 and X1 carry the rule and its
   tests: a null-origin `POST /pair` without `navigate` refused, a
   session-origin `no-cors` `POST /pair` refused, an upgrade from a
   sibling session host refused, and a `persist()` that returns false or
   never settles is not an error (C-3317 step 4, item 3).

## Amendment 2026-12-07: errata (records catch-up of the web console program)

Ids and Status are unchanged. Edited in place, line-neutrally: C-3311's consent row, C-3345 and the C-3310 routes table.

1. **C-3305 and C-3306 hold as written.** The code first returned `already_running` and drained in 6 s. It now follows the record: `start` reports `already` and 5 s bounds the whole drain. No text changes. [`plan_hex_web_console_t7_gate.md` § Execution Log, 2026-12-06 gap run; a2d0c39, 6c82004, merge 2b02e82]
2. **C-3345 Server limits.** The relay keeps one frame in flight per direction and has no queue; the rest sits in kernel buffers. Each send has a 10 s deadline. The closing frame gets 2 s. The relay sends close code 4008 when it can deliver it. A stalled browser whose pipe is full sees no close code. `Limits::ws_queue_frames` (1,024) and `ws_queue_bytes` (4 MiB) are defined but enforced by nothing. The text now says this in place. [`plan_hex_web_console_t7_gate.md` § Execution Log, 2026-12-06 gap run and review call 3; 800202f, 4008 test 6ffa951]
3. **C-3310 routes: keys the record did not name.** `GET /control/v1/pair/pending?code=` holds the request 25 s and answers `{ua, origin}` or 204. `pair/confirm` answers `{schema_version}`, or 404 with slug `not_pending`. `key/reset` answers `{old_kid, kid, trust_seq}`, or 409 with slug `confirm` on a wrong kid. [`plan_hex_web_console_t7_gate.md` § Execution Log, 2026-12-06 D1 and D2.4 entries; `crates/hex-gate/src/control/routes.rs`, `admin.rs`]
4. **Session body cap, C-3311 consent row and C-3345.** The session server caps `input` and `consent` bodies at 24 KiB, not 16 KiB. The browser frame stays at 16 KiB and the signed envelope wraps it, so a 16 KiB cap refused full frames. The daemon's own overview API stays at 16 KiB. Owner accepted. [meta ruling 2026-12-06, 6; `plan_hex_web_console_t7_gate.md` § Execution Log, RV1.4 and review call entries; `crates/hex/src/console/gate/routes.rs` `BODY_MAX`]

---

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-12-05 | /hex-architect | Initial draft, aligned with the 0031 and 0032 drafts of the same day |
| 2026-12-05 | /hex-architect | Revision 1: Round 1 panel and cross-model findings |
| 2026-12-05 | /hex-architect | Re-validation fixes: `kid` recomputed from `pub`, port in the identity proof, duplicate-cookie rule, own-origin check on session hosts, `hex_gs` revoked with its pairing, pin-without-trust fails closed, threat rows narrowed |
| 2026-12-05 | /hex-architect | Amendment: § Seams rows applied in 0030, 0031 and 0032; `gate_url` kept as a proposal; § Replaced row applied (reconciliation) |
| 2026-12-05 | /hex-execute (T7A_G4.1) | Amendment: probe results P-G1 and P-G2; C-3314 session-origin rule clarified (`Origin: null` on no-cors, WebKit cross-site), `Sec-Fetch-Mode: navigate` on `POST /pair` proposed; C-3317 step 4 `persist()` claim clarified (not observed headless; never gates pairing); session-origin item separates measured rows from `POST /pair` consequences that were not measured; 7741 kept and flagged; Status clause points here |
| 2026-12-05 | /hex-architect | Amendment: a null-origin `POST /pair` also needs `Sec-Fetch-Mode: navigate` (C-3314, threat row; loop decision, flagged to the owner); no new browser floor |
| 2026-12-07 | /hex-architect | Errata, line-neutral (records catch-up of the web console program): C-3345 as built, 24 KiB session body cap, control route keys named, C-3305 and C-3306 hold as written |
| 2026-12-08 | /hex-architect | Amendment, owner decision "One CLI, in this PR": the daemon is the subcommand `hex gate`, one binary, one ocx package `ocx.sh/arcana/hex`; crate `hex-gate` folded into `crates/hex`; C-3301, C-3330, C-3331, C-3332, C-3333, C-3334, C-3336, C-3337, C-3346 amended |
| 2026-12-08 | meta ruling 21 | Windows detached spawn clears handle inheritance; the only unsafe in the workspace, scoped to `crates/hex-winproc/src/lib.rs` (`keep_std_handles_from_children`, called by the `hex gate` daemon's `spawn_detached` in `hex::gate_daemon`) |

## Amendment 2026-12-08: one CLI

Ids and Status are unchanged. Marked clauses are edited in place, line-neutrally, with a pointer to this section. The block "For adr_0029" below carries the same decision for the spine and the release. Other records (0030 to 0032, 0034, 0035) that name the `hex-gate` binary, `ocx.sh/hex/core`, `ocx.sh/hex/gate` or `crates/hex-gate` read the new names.

**Decision.** The owner, typed 2026-12-08: "One CLI, in this PR". The `hex-gate` daemon binary is merged into the `hex` CLI as the subcommand `hex gate <args>`, beside `hex mcp`. There is one shipped binary, `hex`.

**What changes.**

1. **Command name (C-3332, C-3333, C-3334, C-3330, C-3331, C-3346).** Every `hex-gate <args>` reads `hex gate <args>`; bare `hex gate` prints usage and exits 2; `version` reports the `hex` version. The compiled gate invocation (C-3346) is `ocx package exec ocx.sh/arcana/hex:` + `CARGO_PKG_VERSION` + ` -- hex gate`; `HEX_GATE_INVOCATION` and the "no tracked file under `hex/`" test now name `ocx.sh/arcana/hex:` followed by ` -- hex gate`. The exit-code carve-out of the `hex-gate` exits (C-3333) attaches to the `gate` subcommand.
2. **Launch (C-3301).** The daemon still runs as its own process. `hex gate start`, and the session server's on-demand start, spawn `current_exe() gate serve --detached` as a separate detached process, with the same flags and lifecycle as before. The daemon has no ocx or `hex mcp` parent.
3. **Signing key and the process boundary.** The session server (`hex mcp`) never holds the gate's key; the key is loaded only in the daemon process, and the 0600 key file stays daemon-owned (C-3307, C-3322). What is withdrawn: "signing code exists only in `hex-gate`; the `hex` lib verifies only" (§ C4 Component, 0029 C-2914) and the dependency-contract test that the release `hex` links no signer. The shipped `hex` binary now links the signing code (`ed25519-dalek` with `rand_core` and `zeroize`, the pairing and relay stack). The security property rests on the process boundary, not on what the binary links. The threat row "a malicious `hex-gate` build" reads "a malicious `hex` build"; the mitigation (0029 C-2923) is unchanged.
4. **Package (C-3336).** One ocx package `ocx.sh/arcana/hex` (index path `arcana/hex`) replaces `ocx.sh/hex/core` and `ocx.sh/hex/gate`. The physical repo is `ghcr.io/michael-herwig/arcana/hex-cli` (that of the former `hex/core`); `ghcr.io/michael-herwig/arcana/hex-gate` is no longer pushed and the grim name `hex-gate` is not used. `packaging/hex-gate/metadata.json` is removed. The `release-ocx.yml` matrix has the single row `{arcana/hex, hex-cli, hex}`; there is one `publishers` index claim. The Windows smoke (C-2917) runs `hex gate start`, `status`, `stop`. Call forms: `ocx package exec ocx.sh/arcana/hex:<V> -- hex ...` and `... -- hex gate ...`. The 0029 allow rule already covers `-- hex *`, so `hex gate` needs no new rule.
5. **Guard (C-3337).** The Bash deny names `hex gate` (and `ocx.sh/arcana/hex:` followed by `hex gate`) with any subcommand but `status`, `version` and `audit verify`. Because the allow rule now covers `hex gate *`, this deny is the only guard; it matches on the `gate` word after `hex`, not on the binary name.
6. **Crate layout.** `crates/hex-gate` is folded into `crates/hex` as module `hex::gate_daemon`, source under `crates/hex/src/gate_daemon/`. `hex-gate` depended on the `hex` library, so `hex` depending back on it would be a cyclic package dependency; it therefore cannot stay a separate library crate that the `hex` binary links. Its integration tests keep their file names under `crates/hex/tests/`. Schemas move from `crates/hex-gate/schemas/` to `crates/hex/gate-schemas/`, outside the console schema set of 0030 C-3037. Other crates stay under `crates/`.
7. **Binary size.** The `hex` size ceiling in `crates/hex/size.toml` applies to the one binary. Measured: 22,923,064 B before (64283e31), 25,734,696 B after (stripped dist x86_64 gnu, HTTP/1.1-only gate origin), over the old `max_bytes` 24,045,336 B by 1,689,360 B. Owner ruling 2026-12-08: ceiling raised to merged size + 5% because hex-gate's bytes previously shipped as a separate, unbudgeted binary; one download replaces two; h2 cut 0bd98465 applied first. `max_bytes` is 27,021,431 B.

**For adr_0029.** adr_0029 is frozen at its line count (the diagram backfill gate), so its share of this decision is recorded here; its marked clauses point to this section.

1. **Package id (C-2901, C-2902, C-2904, C-2905, C-2909, C-2912, C-2913, C-2916, C-2920, C-2922, C-2923, C-2924).** Every `ocx.sh/hex/core` in adr_0029 reads `ocx.sh/arcana/hex` (index path `arcana/hex`, replacing `hex/core`). The call form is `ocx package exec ocx.sh/arcana/hex:<V> -- hex <command> [args]`; the allow rule is `Bash(ocx package exec ocx.sh/arcana/hex:<V> -- hex *)`; the compiled constant of C-2904 is `ocx package exec ocx.sh/arcana/hex:` + `CARGO_PKG_VERSION` + ` -- hex`. The six C-2902 pin sites carry the new literal. The `hex/core` index claim, its `publishers` list and the first-release dispatch (C-2923, C-2924) name `arcana/hex`. Exit-code behaviour and the exit-code table (C-2906) are unchanged.
2. **Physical path and one package (C-2916).** The physical push path is `ghcr.io/michael-herwig/arcana/hex-cli:<V>`, mapped by `ocx package announce arcana/hex`. `ghcr.io/michael-herwig/arcana/hex-gate` is no longer pushed. The two-package release (`hex/core` and `hex/gate`, 0033 C-3336) is one package with one matrix row. The sentence "the physical path of `ocx.sh/hex/gate` is adr_0033's" is void.
3. **Workspace (C-2914).** `crates/hex-gate/` is gone from the crate table. The daemon is module `hex::gate_daemon` in `crates/hex/` (`crates/hex/src/gate_daemon/`), a sub-part of the `hex` lib and bin. `hex-gate` depended on the `hex` library, so `hex` depending back on it would be a cyclic package dependency; it cannot stay a separate library crate that the `hex` binary links. The `hex` row now reads "lib `hex`, bin `hex`: ... `mcp` with the session console, `gate` the daemon". The statement "the state readers live in the `hex` lib target, which `hex-gate` shares" and "no crate depends on `hex-gate`" no longer apply. Core verbs still open no socket; only `hex mcp` and `hex gate` do. The `mimalloc` rule names the one `hex` binary. Other crates stay under `crates/`.
4. **Signer.** The earlier claim "the release `hex` links no signer", with its dependency-contract test, is withdrawn. The shipped `hex` binary links the signing code (`ed25519-dalek` with `rand_core` and `zeroize`, the pairing and relay stack). The security property rests on the process boundary: `hex mcp` never holds the gate's key; the key is loaded only in the `hex gate serve --detached` process (0033 C-3301, C-3322).
5. **Binary size.** The `hex` size ceiling in `crates/hex/size.toml` applies to the one binary. Measured: 22,923,064 B before (64283e31), 25,734,696 B after (stripped dist x86_64 gnu, HTTP/1.1-only gate origin), over the old `max_bytes` 24,045,336 B by 1,689,360 B. Owner ruling 2026-12-08: ceiling raised to merged size + 5% because hex-gate's bytes previously shipped as a separate, unbudgeted binary; one download replaces two; h2 cut 0bd98465 applied first. `max_bytes` is 27,021,431 B.
6. **Exit carve-out (C-2906, 0033 C-3333).** The `gate` subcommand keeps its exits and its one JSON object on exit 2 as 0033 C-3333 records; it does not change C-2906's empty stdout for the other verbs.

**What stands in adr_0029.** The runtime floor: an ocx package, exact-tag pin, one call form, signature verification, goldens and the differential oracle, the MCP descriptor shape, the allow rule's narrowness (by package, version and the ` -- hex ` boundary), platforms (C-2915) and release order (C-2917). The daemon stays opt-in (decision 22).

**What stands.** The daemon design: lifecycle (C-3301 to C-3306, other than the executable name), paths, registration, origins, pairing, trust, the envelope, the audit log, fleet seam, and the state directory name `<user state dir>/hex-gate`, the host `hex-gate.localhost` and port 7741, the IndexedDB name and every other wire or storage identifier containing `hex-gate`. The daemon stays opt-in and its start stays on demand (0029 decision 22). Process isolation of the key is unchanged.

## Amendment 2026-12-23: family names in the error document

Ids and Status are unchanged. Edited in place, line-neutrally: C-3334. Reason: the UX-AGENT-09 check (`json_output_check.py`) now requires the error envelope the tool family shares.

1. **Added fields.** An error document also carries top-level `exit_code` (the value of `error.exit`), `error.kind` (the value of `error.class`) and `error.context` (an object, empty today). `class` and `exit` stay, so `schema_version` stays 1 (0030 C-3037: an added optional field keeps the version).
2. **No `null` in an error document.** `error.partial` (C-3332) leaves out a member it does not know instead of sending it as `null`. The `status` result on exit 0 is unchanged.
