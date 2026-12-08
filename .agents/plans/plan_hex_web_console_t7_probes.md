# Plan: hex web console, track 7a: the hex-gate pairing probes P-G1 and P-G2

## Status

- State:   done
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:     none
- Reviewed: 18808e31c20f66a204f8b5aac6f0407e5e392532
- Program: .agents/plans/plan_hex_web_console.md · Track: T7 (first half)

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0033_hex_gate_daemon.md` (Accepted, amendment 2026-12-05) § Migration and rollout (probes P-G1, P-G2), C-3303, C-3312, C-3314, C-3317 to C-3321, C-3339, C-3340, C-3344; `.agents/adrs/adr_0031_attested_consent.md` (Accepted) C-3119
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T7, first half. The daemon and the consent flow are `.agents/plans/plan_hex_web_console_t7_gate.md`, which executes after this plan.

Classification: scope medium (a few days, mostly unattended), reversibility
two-way. The probes ship nothing: the skeleton is a Cargo example of
`crates/hex-ui`, the browser runs are a separate Playwright config, and the
main plan deletes both in its integration step. `adr_0033` records that
pairing was never run in a browser ("pairing is unverified in a browser until
track T7's probe"); this plan runs it on this Linux machine and writes the
result into the record as a dated amendment note before the main plan builds
on it. Research: `.agents/research/hex-gate-pairing-2026-12.md` (no browser
was available then) and `.agents/research/hex-gate-t7-checks-2026-12.md`
(this run). Design: inline, citing `adr_0033`.

**Executes after** track T1 only. It needs the `crates/hex-ui` Playwright
harness and its pinned image, which landed with T3's contract wave (merge
commit `20c697d`); it waits for no T3 pipeline, no T2 verb and no T5 module.
It can run now, beside T2, T3, T5a and T6a.

## Objective

Prove or refute, in Chromium, Firefox and WebKit driven by Playwright in the
pinned image on this Linux machine, every browser fact `adr_0033`'s pairing
rests on: `hex-gate.localhost` and `s-<sid>.hex-gate.localhost` resolve to
loopback without a hosts file; the `file://` pairing page reaches `/pair`;
the non-extractable P-256 device key is created, kept in IndexedDB and
signs in the IEEE P1363 form a Rust verifier reads; the gate cookie is
host-only and survives a browser and a daemon restart; a session origin
reaches neither the gate cookie nor the device key, and its requests to a
sibling host arrive `same-site`. Prove on Linux the bind rules: the fixed
port against a taken port by either family, the exclusive bind against a
same-user and an other-user squatter, the IPv4-only fallback, and the
single-instance lock. End with a result file per probe, WebCrypto test
vectors the main plan's verifier tests reuse, and a dated `adr_0033`
amendment that keeps or changes each provisional fact and names what stays
unverified on macOS, Windows, WSL and Safari.

## Scope

### In Scope

- A throwaway daemon skeleton: the Cargo example `gate_probe` under
  `crates/hex-ui/examples/gate_probe/`, standard library only (the pattern of
  `crates/hex-ui/examples/gallery.rs`), so `Cargo.toml` and `Cargo.lock` stay
  untouched.
- Browser probes as `*.probe.ts` files with their own Playwright config under
  `crates/hex-ui/e2e/gate-probe/`, run in the pinned image
  (`taskfiles/web.taskfile.yml:13`) with the `chromium`, `firefox` and
  `webkit` projects.
- A bind matrix script with an other-user squatter and an IPv6-less namespace, both in containers.
- Result files, WebCrypto vectors, a research note and its `INDEX.md` row,
  the `adr_0033` amendment (and an `adr_0031` amendment only if C-3119's
  device proof fails).

### Out of Scope

- Any module of `crates/hex-gate`, `crates/hex` or `hex mcp`: the main plan.
- Ed25519, the envelope, the audit log, relaying: no browser fact rides on
  them.
- macOS, Windows, WSL and Safari runs: no such host exists here (memory
  note "No Windows host here"); they are listed per fact in
  `unverified_platforms` and in the amendment.
- A real system opener (`xdg-open` into the desktop's default browser) and
  sandboxed snap or flatpak browsers: the run is unattended and headless;
  the skeleton writes the pairing file and the probe navigates to it, which
  stands in for the opener (C-001's `opener: "simulated"`).
- Editing `crates/hex-ui/playwright.config.ts`, `tsconfig.json`,
  `eslint.config.js`, `package.json` or `taskfiles/web.taskfile.yml`: the
  probe lives inside `e2e/`, which the TypeScript project already includes,
  and its file suffix keeps it out of T3's `*.spec.ts` run.

## Research

**Research artifacts:** `.agents/research/hex-gate-pairing-2026-12.md`
(findings 1 to 25: `*.localhost` per engine from source and bug trackers,
cookie jars, `file://` navigation, port squatting) and
`.agents/research/hex-gate-t7-checks-2026-12.md` (this run: crate versions,
port 7741, browser-automation tool names, Playwright and Linux bind facts).

The T7 checks already measured, in the pinned image without DNS, that
both host forms resolve in all three engines, that the non-extractable
key stores and signs, that the Strict cookie without `Secure` works, that
siblings are same-site and can toss a `Domain=hex-gate.localhost` cookie,
and that a `file://` POST arrives `Origin: null`, `cross-site`; and on
this machine that `127.0.0.1` and `[::1]` can each be bound while the
other is held. This plan repeats them inside the full flow (a real
skeleton, a persistent profile, two processes, other-uid squatters),
which no check ran.

Discover facts (2026-12-05, this machine): Linux x86_64, `docker` present,
Node from the ocx toolchain; `crates/hex-ui` carries `@playwright/test`
1.65.2 and the pinned image
`mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5`
(v1.65.2-noble, all three browsers); `scripts/container-test.sh` already
runs a host server against the image with `--network host`; T3's config
runs Chromium only, under `e2e/**/*.spec.ts`; `tsconfig.json` includes
`e2e`, and eslint's `projectService` rejects TypeScript outside the
project; `clippy.toml` bans `std::thread::sleep` and `std::process::exit`.

## Technical Approach

### Architecture Changes

```
crates/hex-ui/
├── examples/gate_probe/       throwaway skeleton, std only
│   ├── main.rs                argv: serve | bind-matrix | squat
│   ├── http.rs                request reader (16 KiB head cap), Host check, header log
│   ├── pages.rs               file page, /pair page, device-key script, gate and session pages
│   ├── pairing.rs             code, finish token, cookie, pairings in memory, vectors writer
│   └── bind.rs                dual-stack bind, try_lock, the bind matrix
├── e2e/gate-probe/
│   ├── playwright.config.ts   projects chromium, firefox, webkit; testMatch *.probe.ts
│   ├── fixtures.ts            skeleton log reader, persistent context helper, result writer
│   ├── pairing.probe.ts       P-G1 cases 1 to 6, 10, 11
│   ├── origins.probe.ts       P-G1 cases 7 to 9
│   └── results/               p-g1.json, p-g2.json, webcrypto-p256-vectors.json
└── scripts/
    ├── gate-probe.sh          skeleton on the host, Playwright in the pinned image
    └── gate-probe-bind.sh     the P-G2 matrix, other-user squatter in a container
```

### Key Decisions

| Decision | Rationale |
|---|---|
| Two plans: this probe plan, then `plan_hex_web_console_t7_gate.md`. | The probe needs only T1 and runs now; the main plan waits for T5 and T6b. A failed probe changes `adr_0033` by amendment before the main plan's contract wave reads it, which a single plan whose first pipeline is the probe would only order, not gate. The T5 track made the same split. |
| The skeleton is a `crates/hex-ui` example, std only. | Every other home edits a manifest or the lock that T2's and T6b's runs assert unchanged: `crates/hex/Cargo.toml` and `crates/hex/tests/probes/` are T2's and T5a's; a new `crates/*` member joins the workspace by glob and moves `Cargo.lock`. `examples/*/main.rs` is discovered without a manifest entry, and `examples/gallery.rs` already serves pages from std. |
| Rust never verifies the device signature in this plan; the browser's public JWK, message and signature are written as vectors. | Verifying P-256 needs a crate, which moves the lock. The main plan's pairing tests verify the vectors with the crate the record names, so the WebCrypto-to-Rust step is still proven, one plan later. |
| Probe files end in `.probe.ts` under `e2e/gate-probe/`, with their own config. | `e2e/` is in `tsconfig.json`'s `include`, so eslint and `tsc` accept the files unchanged; T3's config matches `**/*.spec.ts` only, so its Chromium-only run never picks them up. |
| Browsers run only in the pinned image, `--network host`, the skeleton on the host on port 7741. | The image carries all three engines and their system libraries; `container-test.sh` proves the host-server pattern. Natively only Chromium is installed (`web:install`). |
| The opener is simulated: the probe navigates to the pairing file's `file://` path, which a bind mount shows the container at the same path. | Headless and unattended: there is no desktop browser to open. What the opener does (argv holds only a path) is the main plan's test-seam test (`HEX_GATE_OPENER`). |
| The other-user squatter is Node in the pinned image with `--user 65534 --network host`. | Node is in the image, so no binary built on this host has to run against the image's glibc; Node's `net` exposes `reusePort` and `ipv6Only`, the two flags a squatter would try. |
| Persistence is proven with `launchPersistentContext` on a user-data directory kept between two browser launches and two skeleton processes. | It is the real profile mechanism; a plain context is discarded at close and cannot show "a second start needs no pairing action". |

## Constitution Deviations

None. Nothing here ships or touches `hex/`.

## Component Contracts

- **C-001** Result files `crates/hex-ui/e2e/gate-probe/results/p-g1.json`
  and `p-g2.json`: `{schema_version: 1, probe: "P-G1" | "P-G2", question,
  platform: "linux-x86_64", run_at (RFC 3339 UTC), image (digest),
  browsers {chromium, firefox, webkit: version} (P-G1 only), opener:
  "simulated", cases: [{id, title, engine?, observed (object), expected
  (string, citing the record's C- id), pass (bool)}], decision: "keep" |
  "amend", amend: [{contract, finding, proposal}], unverified_platforms:
  [{platform, facts: [string]}], notes (≤ 2,000 chars)}`. The writer keeps
  key order, refuses a `probe` that does not match the file name, replaces
  the file atomically, and writes no code, cookie value, token or seed.
  `decision` is `amend` when any case fails; every failed case has one
  `amend` row.
- **C-002** Vectors `results/webcrypto-p256-vectors.json`: `{schema_version:
  1, alg: "ECDSA-P256-SHA256-P1363", vectors: [{engine, jwk {kty, crv, x,
  y}, message_utf8, signature_b64url}]}`, one vector per engine and per
  purpose `enter`, `consent`, `renew`, with the message built exactly as
  `adr_0033` C-3321 states. The private key never leaves the browser
  (`extractable: false` is itself asserted, C-004 case 3).
- **C-003** Skeleton `gate_probe` (argv `gate_probe <mode> …`, std only):
  - `serve --port <p> --state <dir> --run <dir> [--host-only-v4]`: takes an
    exclusive `File::try_lock` on `<run>/gate.lock` (a second `serve`
    exits 1, `conflict`); binds `127.0.0.1:<p>` and `[::1]:<p>`, exiting 3
    `port_in_use` on `EADDRINUSE` from either and leaving IPv4 only on
    `EADDRNOTAVAIL` for `::1` (C-3344); prints `gate_probe: listening
    <families>` on stderr; refuses with 403 any `Host` that is not
    `hex-gate.localhost:<p>`, `localhost:<p>` or `s-<sid>.hex-gate.localhost:<p>`
    for a known `sid`; logs every request's method, path, `Host`,
    `Origin`, `Sec-Fetch-Site`, `Sec-Fetch-Mode` and cookie names (never
    values) as JSON lines to `<state>/requests.jsonl`.
  - Pages and routes, a reduced C-3313: `POST /_probe/offer` writes
    `<run>/pair-<16 hex>.html` (0600, the C-3317 step 2 page with its
    host-choosing inline script and a visible button) and answers its path;
    `POST /pair` checks the single-use code and answers the key page;
    `POST /pair/finish` stores the JWK and sets `hex_gate` with C-3318's
    attributes; `GET /` answers 401 without the cookie and the gate page
    with it; `POST /api/v1/challenge`; `POST /_probe/proof` stores a vector
    (C-002); `POST /api/v1/enter` mints a 30 s ticket after a device proof;
    `GET /_gate/enter` on a session host sets `hex_gs` (C-3340);
    `GET /_probe/sibling-cookie` on a session host answers a
    `Set-Cookie: probe=1; Domain=hex-gate.localhost`; `GET /lost` is the
    "lost its key" page with one button that re-offers pairing (C-3321).
    Every HTML response carries C-3314's headers, CSP and Trusted Types
    policy `hex-morph` included.
  - `bind-matrix --port <p> --out <file>`: the same-user half of C-005.
  - `squat --addr <ip:port> [--reuseaddr]`: binds and holds until killed.
- **C-004** P-G1 cases (`pairing.probe.ts`, `origins.probe.ts`), each run in
  `chromium`, `firefox` and `webkit`, each a C-001 case with the C- id it
  tests:
  1. Resolution: `http://hex-gate.localhost:7741/` and
     `http://s-0123456789abcdef.hex-gate.localhost:7741/` load with no hosts
     entry; record which family the skeleton saw (C-3312, C-3339).
  2. File page: navigation to the `file://` pairing page reaches `POST
     /pair` with no user action; record the arriving `Origin` and
     `Sec-Fetch-Site` and whether the inline script ran or the button was
     needed (C-3317 step 2, C-3314's `POST /pair` exception).
  3. Device key: `generateKey` P-256 with `extractable: false` succeeds;
     `exportKey("pkcs8")` rejects; the key is stored in and read back from
     IndexedDB `hex-gate` within a 10 s case timeout (a hang is recorded as
     `hang`, the WebKit 2388 issue the T7 checks cite);
     `navigator.storage.persist()` result per engine, raced against 2 s and
     never awaited beyond it (C-3317 step 4, C-3321). Expected from the T7
     checks: `false` headless in Chromium and WebKit, unsettled in
     Firefox; the case passes when pairing completes regardless.
  4. Cookie: after `/pair/finish`, `context.cookies()` shows `hex_gate` for
     exactly `hex-gate.localhost`, `HttpOnly`, `SameSite=Strict`, no
     `Secure`, about 30 days; the next `GET /` carries it; a request to the
     session host does not (C-3318, C-3339).
  5. Device proof: a signature over the C-3321 message has 64 bytes and is
     written to C-002 for each purpose.
  6. First-use count: from a fresh profile to the paired gate page, count
     the probe's simulated user inputs (clicks, key presses); expect 0, and
     at most 1 where case 2 needed the button (the owner's condition).
  7. Session origin isolation: on `s-<sid>…`, `indexedDB.databases()` lacks
     `hex-gate`; a credentialed `fetch` POST (no-cors included) to the gate
     origin and a WebSocket to a sibling session host arrive with `Origin`
     the session origin and `Sec-Fetch-Site: same-site`, and the gate
     cookie rides along (the T7 checks measured it), so the skeleton's
     strict check must be what refuses them (C-3314's rule that a sibling
     fails).
  8. Sibling cookie: the `Domain=hex-gate.localhost` cookie set by a session
     host is or is not stored and sent to the gate host; record which
     (C-3314's duplicate-cookie rule).
  9. Policy: the device-key script runs under the CSP with
     `require-trusted-types-for 'script'`; a raw `innerHTML` write is
     blocked where the engine enforces Trusted Types; record support per
     engine (C-3314).
  10. Restart: close the browser and kill the skeleton; start a new
      skeleton process on the same port and relaunch the persistent
      profile; `GET /` is authorised and a fresh device proof verifies
      against the stored JWK with zero user inputs (S-3302's browser half).
  11. Lost key: delete IndexedDB `hex-gate` with the cookie valid; `/lost`
      shows the one-button state; one click re-pairs (S-3325).
- **C-005** P-G2 matrix (`gate-probe-bind.sh`, Linux): for each holder
  state (skeleton holding both families; skeleton down) and each squatter
  (same user via `gate_probe squat`; other user via Node in the image as
  uid 65534 with `--network host`), each address (`127.0.0.1`, `[::1]`,
  `0.0.0.0`, `[::]` with `ipv6Only` false and true) and each flag set
  (plain, `SO_REUSEADDR`, `reusePort`), record bind success or the errno.
  Plus: a squatter on `127.0.0.1:7741` or on `[::1]:7741` before `serve`
  makes it exit 3 `port_in_use`; `serve` run inside the pinned image on
  its own network namespace with IPv6 off (`docker run --sysctl
  net.ipv6.conf.all.disable_ipv6=1`, the host-built example bind-mounted:
  host and image both carry glibc 2.39) binds IPv4 only (unprivileged
  `unshare` is refused here, `kernel.apparmor_restrict_unprivileged_userns
  = 1`); a second
  `serve` exits 1 `conflict` on the lock; `ss -ltnp` evidence per row.
  Pass when no squatter of any user can bind an address the browser would
  reach while the skeleton holds both families (C-3344), and every
  start-order outcome matches.
- **C-007** Result writer CLI `e2e/gate-probe/write-result.ts`: reads
  one C-001 object on stdin and writes it through the `fixtures.ts`
  writer (run by Node's type stripping), so `gate-probe-bind.sh` and the
  Rust `bind-matrix` output reach the same writer as the browser probes.
- **C-006** Amendment: `## Amendment 2026-12-<dd>: probe results P-G1 and
  P-G2` inserted in `.agents/adrs/adr_0033_hex_gate_daemon.md` directly
  above `## Changelog`, plus one Changelog row; the Status line's clause
  "pairing is unverified in a browser until track T7's probe" is replaced,
  line-neutrally, by a pointer to the amendment. One numbered line per
  fact of C-004 and C-005: kept or changed, the result file and case id,
  and for a change the contract text it overrides and the main-plan
  pipeline it moves. It also carries, from `hex-gate-t7-checks-2026-12.md`,
  the checks the record assigns to T7: port 7741 is IANA-assigned to
  `scriptview` (no Windows default exclusion found); the line records the
  fact and keeps 7741 unless T7A_G3 found a holder on this machine, because a
  later change re-pairs every browser and `port_in_use` plus `gate.toml`
  `port` already handle a collision, and it flags the choice to the owner;
  `persist()` is best effort (C-3317 step 4); the crate pins of C-3322.
  A closing list names, per platform (macOS with Safari
  before and from 26, Windows, WSL2 with a Windows browser), the facts no
  run covered. A failed C-3119 or C-3321 fact also amends
  `adr_0031` the same way. Text above the insertion point is otherwise
  untouched.

## User-Experience Scenarios

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | A maintainer runs `bash crates/hex-ui/scripts/gate-probe.sh` | The skeleton starts on 7741, the three projects run in the pinned image, `p-g1.json` and the vectors are written, the skeleton stops | Port 7741 taken: exit 1 naming the holder from `ss`; docker missing: `Error: docker not found` and a `Fix:` line before anything starts |
| S-002 | A maintainer runs `bash crates/hex-ui/scripts/gate-probe-bind.sh` | `p-g2.json` is written; every squatter and container is gone afterwards | `--sysctl` refused by the docker daemon: the IPv4-only row records `skipped` with the error and the amendment lists the fallback unverified; the rest still run |
| S-003 | Re-run either probe | Results replaced atomically; git shows the diff | An interrupted run leaves the previous file intact |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| T7A_G1 | Covers C-003; the skeleton | `crates/hex-ui/examples/gate_probe/main.rs`, `crates/hex-ui/examples/gate_probe/http.rs`, `crates/hex-ui/examples/gate_probe/pages.rs`, `crates/hex-ui/examples/gate_probe/pairing.rs`, `crates/hex-ui/examples/gate_probe/bind.rs` | 1 | — | | merged |
| T7A_G2 | Covers C-001, C-002, C-004, S-001, S-003; P-G1 in three engines | `crates/hex-ui/e2e/gate-probe/pairing.probe.ts`, `crates/hex-ui/e2e/gate-probe/origins.probe.ts`, `crates/hex-ui/scripts/gate-probe.sh`, `crates/hex-ui/e2e/gate-probe/results/p-g1.json`, `crates/hex-ui/e2e/gate-probe/results/webcrypto-p256-vectors.json` | 2 | T7A_G1 | | merged |
| T7A_G3 | Covers C-001, C-005, C-007, S-002, S-003; P-G2 bind matrix | `crates/hex-ui/scripts/gate-probe-bind.sh`, `crates/hex-ui/e2e/gate-probe/results/p-g2.json` | 3 | T7A_G1, T7A_G2 | | merged |
| T7A_G4 | Covers C-006; research note and the record amendment | `.agents/research/hex-gate-probe-2026-12.md`, `.agents/research/INDEX.md`, `.agents/adrs/adr_0033_hex_gate_daemon.md`, `.agents/adrs/adr_0031_attested_consent.md` | 4 | T7A_G2, T7A_G3 | | merged |

The contract wave commits `e2e/gate-probe/playwright.config.ts`,
`e2e/gate-probe/fixtures.ts` (the C-001 writer included), the C-007 writer
CLI and the C-003 argv
with every route answering 501; every pipeline consumes it.

```mermaid {title="T7 probe pipeline waves" desc="A contract wave comes first, then the skeleton pipeline, then the browser probe P-G1, then the bind matrix probe P-G2, one wave each, with later waves after."}
graph TD
    W0["Contract wave: probe config, fixtures, result writer and its CLI, skeleton argv and routes stubbed"]
    subgraph W1["Wave 1"]
        T7A_G1[T7A_G1 skeleton]
    end
    subgraph W2["Wave 2"]
        T7A_G2[T7A_G2 P-G1 browsers]
    end
    subgraph W3["Wave 3"]
        T7A_G3[T7A_G3 P-G2 bind matrix]
    end
    subgraph W4["Wave 4"]
        T7A_G4[T7A_G4 research note and amendment]
    end
    W0 --> T7A_G1
    T7A_G1 --> T7A_G2
    T7A_G1 --> T7A_G3
    T7A_G2 --> T7A_G3
    T7A_G2 --> T7A_G4
    T7A_G3 --> T7A_G4
```

**Critical path:** T7A_G1 → T7A_G2 → T7A_G3 → T7A_G4 (after the contract wave)

**Shippable after wave:** 4 — `adr_0033` carries measured browser and bind
facts, so the main plan's contract wave starts from a record that says what
held on Linux and what stays unverified elsewhere.

**Parallelization justification:** the skeleton is one small program every
probe drives, so wave 1 holds one pipeline; T7A_G3 squats port 7741, which T7A_G2's
skeleton holds, so T7A_G3 depends on T7A_G2 and the plan is a chain.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits the config, the
> fixtures and the skeleton's argv; inside each pipeline the first step
> writes the checks from the contracts, later steps make them run.
> **Step feedback:** T7A_G1 `cargo clippy -p hex-ui --examples --locked -- -D
> warnings` and `cargo run -p hex-ui --example gate_probe -- serve --port
> 0 …` smoke; T7A_G2 and T7A_G3 their scripts; every step `npm run check` in
> `crates/hex-ui` when it touches TypeScript. Steps follow the installed
> `rust-quality`, `typescript-quality` and `shell-quality` rules; scripts
> carry the `Kind:` and `bash-floor: 3.2` header of `container-test.sh`.

### Contract wave

- [x] **Probe harness and skeleton argv:** `e2e/gate-probe/playwright.config.ts`
  (testDir its own directory, `testMatch: "*.probe.ts"`, projects
  `chromium`, `firefox`, `webkit` from `devices`, `baseURL`
  `http://hex-gate.localhost:7741`, `workers: 1`, no `webServer`: the
  script starts the skeleton); `fixtures.ts` with the C-001 writer, the
  requests-log reader and a persistent-context helper; the skeleton's
  `main.rs` argv parser with `serve`, `bind-matrix`, `squat` and every
  route answering 501 `not built`. `npm run check` and `cargo clippy -p
  hex-ui --examples --locked -- -D warnings` pass; `git diff --exit-code
  Cargo.lock` holds.
  - Files: `crates/hex-ui/e2e/gate-probe/playwright.config.ts`, `crates/hex-ui/e2e/gate-probe/fixtures.ts`, `crates/hex-ui/e2e/gate-probe/write-result.ts`, `crates/hex-ui/e2e/gate-probe/result.ts`, `crates/hex-ui/examples/gate_probe/main.rs`
  - Covers: C-001, C-003, C-007

### Pipeline steps

- [x] **Step T7A_G1.1:** skeleton transport per C-003: lock, dual-stack bind
  with the exit codes, Host check, request log, the 16 KiB head cap; unit
  tests in the example (`#[cfg(test)]`) for the Host check and the head
  cap. Smoke: two `serve` on one `--run` dir, the second exits 1.
  - Files: `crates/hex-ui/examples/gate_probe/main.rs`, `crates/hex-ui/examples/gate_probe/http.rs`, `crates/hex-ui/examples/gate_probe/bind.rs`
  - Covers: C-003
- [x] **Step T7A_G1.2:** skeleton pages and pairing per C-003: the file page,
  `/pair`, `/pair/finish`, the cookie, challenges, the vector store,
  `enter` and `hex_gs`, the sibling-cookie route, `/lost`, the headers
  and CSP; unit tests for the code's single use and the cookie
  attributes.
  - Files: `crates/hex-ui/examples/gate_probe/pages.rs`, `crates/hex-ui/examples/gate_probe/pairing.rs`, `crates/hex-ui/examples/gate_probe/main.rs`, `crates/hex-ui/examples/gate_probe/http.rs`
  - Covers: C-003
- [x] **Step T7A_G2.1:** `gate-probe.sh` (build the example in the debug
  profile, start it on the host on 7741 with a temp state and run dir
  bind-mounted at the same path in the container, run the config in the
  pinned image with `--network host`, stop the skeleton on every exit
  path) and `pairing.probe.ts`: C-004 cases 1 to 6, 10 and 11. Each case
  writes its C-001 row whatever it observes; the run fails only when a
  result file could not be written.
  - Files: `crates/hex-ui/scripts/gate-probe.sh`, `crates/hex-ui/e2e/gate-probe/pairing.probe.ts`
  - Covers: C-004, S-001
- [x] **Step T7A_G2.1b:** `origins.probe.ts`: C-004 cases 7 to 9, run by the
  same script.
  - Files: `crates/hex-ui/e2e/gate-probe/origins.probe.ts`, `crates/hex-ui/e2e/gate-probe/pairing.probe.ts`
  - Covers: C-004
- [x] **Step T7A_G2.2:** run it twice (S-003); commit `p-g1.json` and the
  vectors; a case that differs between the two runs is recorded as flaky in
  `notes` and counts as failed.
  - Files: `crates/hex-ui/e2e/gate-probe/results/p-g1.json`, `crates/hex-ui/e2e/gate-probe/results/webcrypto-p256-vectors.json`
  - Covers: C-001, C-002, S-003
- [x] **Step T7A_G3.1:** `gate-probe-bind.sh` per C-005, writing through the
  C-007 CLI and cleaning up every squatter and container on every exit
  path; run it; commit `p-g2.json`.
  - Files: `crates/hex-ui/scripts/gate-probe-bind.sh`, `crates/hex-ui/e2e/gate-probe/results/p-g2.json`
  - Covers: C-001, C-005, S-002, S-003
- [x] **Step T7A_G4.1:** research note `.agents/research/hex-gate-probe-2026-12.md`
  (header fields of `INDEX.md`, `Feeds: adr_0033, adr_0031,
  plan_hex_web_console_t7_gate`) summarising both result files, and its
  `INDEX.md` row; then the C-006 amendment. `python3
  .claude/skills/hex-core/scripts/hex.py kb lint` clean. When `decision` is
  `amend` in either result, the step also lists the affected main-plan
  pipelines in the amendment and in this plan's Execution Log, so the main
  plan's contract wave re-reads them. `adr_0031` is edited only when a
  C-3119 or C-3321 fact failed; otherwise it stays untouched. The
  amendment cites the result files at `crates/hex-ui/e2e/gate-probe/results/`,
  which the main plan keeps when it deletes the probe's code.
  - Files: `.agents/research/hex-gate-probe-2026-12.md`, `.agents/research/INDEX.md`, `.agents/adrs/adr_0033_hex_gate_daemon.md`, `.agents/adrs/adr_0031_attested_consent.md`
  - Covers: C-006

### Integration and review

- [x] All pipelines merged; `Cargo.toml` and `Cargo.lock` unchanged; `task
  web:check` and `task web:test` (T3's own run, which must not see the
  probe files) green.
- [x] `/hex-review` over the landed range; the amendment is checked against
  the result files line by line.

## Dependencies

### Code Dependencies

None new. Rust std; `@playwright/test` 1.65.2 from `crates/hex-ui`'s lock.

### Service Dependencies

| Service | Status | Notes |
|---|---|---|
| docker and the pinned Playwright image | Available | pulled by digest |
| docker `--sysctl` on a container network namespace | Expected (root daemon) | the IPv4-only row records `skipped` when refused; unprivileged `unshare` is off on this machine |
| port 7741 free | Checked by the script | the script names the holder and stops |

## Rollback Plan

1. Delete `crates/hex-ui/examples/gate_probe/`, the probe files under
   `crates/hex-ui/e2e/gate-probe/` other than `results/`, and the two
   scripts; nothing depends on them but the main plan's vector copy.
2. Revert the amendment commit; the record returns to "unverified in a
   browser".

## Risks

| Risk | Mitigation |
|---|---|
| Playwright's WebKit on Linux is not Safari: it uses its own network stack and the OS resolver, which on this machine returns `::1` first for `*.localhost`. | The amendment says so for every WebKit row; Safari stays in `unverified_platforms`. Binding both families is what C-3344 already requires. |
| `--network host` shares the host's loopback, so a stray local service on 7741 skews a run. | The script checks the port before starting and names the holder. |
| Headless engines differ from headed ones for `storage.persist()` prompts. | Recorded as observed headless; the prompt question stays open for the manual Safari checklist T8 keeps. |
| Docker's other-user squatter sees the host's network but not the host's user namespace rules for `SO_REUSEPORT`. | Uid 65534 is a real different uid to the kernel under `--network host`; the row records the uid the kernel saw (`ss -ltnpe`). |

## Open Questions

None.

## Checklist

### Before Starting

- [x] `adr_0033` and `adr_0031` Accepted
- [x] T1 merged; `crates/hex-ui` harness on the branch (`20c697d`)
- [x] Feature branch resolved (`hex/hex-web-console`)

### Before PR

- [x] All probes ran and their result files are committed
- [x] No linting errors
- [x] Self-review complete

### Before Merge

- [x] Code review approved
- [x] The amendment matches the result files

## Notes

**Done criterion this plan feeds** (quoted from the program plan's T7
inputs): "Daemon tests: two sessions listed with their open decisions, a
second start needs no pairing action." Case 10 is the browser half of the
second; the main plan's `first-use.gate.ts` › "first use needs at most one
setup action, a restart needs none" proves it with the real daemon.

## Schedule log

## Execution Log

- 2026-12-05, run start (unattended `/hex-execute`, the meta brief is the
  gate approval). Two plan edits before the first step, both mechanical:
  1. Pipeline ids `G1`…`G4` became `T7A_G1`…`T7A_G4` (step ids likewise).
     The spine derives worktree paths from the pipeline id alone
     (`.agents/worktrees/<id slug>`), and `plan_hex_web_console_t7_gate.md`
     also has a pipeline `G1`; the meta brief requires every worktree and
     branch of this run to carry `t7a`. `P-G1`, `P-G2` and the result file
     names are unchanged.
  2. Wrapped `- Files:` sub-bullets were joined onto one line each: the
     spine reads only the first line, so a step's commit command refused its
     second and third files.
- The contract wave has no `Step` line, so the spine reports it merged
  without a branch. It runs by hand on worktree `.agents/worktrees/t7a-wave`,
  branch `t7a-wave`, merged `--no-ff` before `T7A_G1.1` starts.
- Contract wave merged. Added file `e2e/gate-probe/result.ts`: the pure
  C-001 and C-002 writers, so the C-007 CLI runs under plain `node` without
  loading `@playwright/test`; `fixtures.ts` re-exports it. Decision where
  C-001 is silent: an `amend` row names its case by a `finding` that starts
  with `<case id>: `, and the writer demands exactly one such row per failed
  case. `HEX_GATE_PROBE_RESULTS` overrides the results directory.
- `T7A_G1.1` committed (`0f93eee`): transport, lock, dual-stack bind,
  Host check, request log, `squat`, same-user `bind-matrix`. Std sets
  `SO_REUSEADDR` on every Unix listener and has no setter, so the matrix's
  `reuseaddr` rows read `unsupported_in_std` and the plain rows are
  effectively `SO_REUSEADDR` rows; `T7A_G3` reads them that way.
  `T7A_G1.2` gains `main.rs` and `http.rs` in its Files: its routes plug
  into the `handle` seam and `App` fields there (same pipeline, no overlap).
- `T7A_G1.2` committed (`7dc4e02`), `T7A_G2.1` committed (`e602f6d`).
  Trial run: Chromium and Firefox pass cases 1-6, 10, 11; WebKit 27.2 fails
  2 and 6 because Playwright's WebKit driver throws `Assertion error` in
  `_WKPage._onTargetCreated` when a `file://` page navigates to a response
  carrying `Cross-Origin-Opener-Policy: same-origin` (reproduced bare in
  the pinned image): a harness defect, not a browser fact. Decision: the
  skeleton gains a probe-only `?nocoop=1` variant of `/_probe/offer` and
  `POST /pair` that omits only COOP, so WebKit's `file://` to `/pair` facts
  (Origin, `Sec-Fetch-Site`, script or button) are measured; the WebKit row
  with COOP stays recorded as a driver failure and the COOP-plus-`file://`
  step joins the Safari list. Second defect: the skeleton logged
  `cookies`, C-003 says `cookie_names`; fixed on the skeleton side. Both
  fixes land on `T7A_G1`'s branch (its files); `T7A_G2.1b` gains
  `pairing.probe.ts` to adopt them.
- Skeleton fix committed on `T7A_G1` (`11dbcd5`), merged into `T7A_G2`;
  `T7A_G2.1b` committed (`db1bce5`). Trial: 31 of 33 rows pass. Case 7
  fails in Firefox and WebKit: a `no-cors` POST from the session origin
  arrives with `Origin: null`, not the session origin; the strict check
  still refused every one. WebKit took the Safari branch (`localhost` gate
  host), so its session-origin POSTs were cross-site and carried no
  `hex_gate`. Both go to the amendment.
- `T7A_G2.2` committed (`549a7c0`): two runs, no flaky case; Chromium
  159.0.8154.6, Firefox 159.0, WebKit 27.2; 31 of 33 rows pass in both,
  case 7 fails in Firefox and WebKit identically; `decision: amend`; 9
  vectors. `T7A_G3.1` committed (`f65f20e`): 45 of 45 rows pass,
  `decision: keep`; 7741 had no holder; docker accepted `--sysctl`. Two
  early runs failed when the uid-65534 squatter gave no row within 60 s
  (one an image pull, one unexplained) and left `Created` containers the
  worker removed by hand: a cleanup gap on that failure path.
- Verdict for the amendment (orchestrator): case 7 is a wrong plan
  expectation, not a broken record rule. `Origin: null` never equals the
  own origin, so C-3314 refused every session-origin POST; the amendment
  clarifies C-3314 (null handling, the Safari `localhost` branch where
  only the code guards `POST /pair`) and proposes `Sec-Fetch-Mode:
  navigate` on `POST /pair`. Gate-plan pipelines it moves: D3, P1, X1.
  `adr_0031` untouched: no C-3119 or C-3321 fact failed.
- `T7A_G4.1` committed (`10f9a64`); all four pipelines merged
  (`7c526f2`, `6ed39eb`, `bfb1492`, `bcf8f82`) and reaped.
- Review call 1 (tier high, panel, ledger `plan-hex-web-console-t7-probes`):
  three seats (skeleton; probes and scripts with the wave seams; amendment
  against the result files), no finder or adversary configured. 25
  findings, 2 high. Fixed in one pass: the amendment's persist() and case 7
  wording and citations (F1); the assembly completeness check, typed JSON
  guards and ticket redaction in the request log (F2); the bind script's
  bounded `serve`, strict `EADDRINUSE`, sysctl-only skip, scratch subdir and
  container cleanup, with `p-g2.json` regenerated (F3). Deferred, because
  the skeleton and probes are throwaway and the gate plan's real daemon
  owns the behaviour: the skeleton's WebSocket upgrade refusal, its
  `same_origin` and route-level cookie tests, security headers on transport
  errors, logging of unparsed requests, the `bind-matrix` label; the probe
  amend-row text (the amendment is authoritative), the case 7 refusal-cause
  and WebSocket assertions (the amendment states the evidence precisely),
  the C-3321 message assertion (all 9 vectors checked by inspection), the
  writer's secret deny scan.
- Integration gate green twice (at `bcf8f82`, then at `db8f747` after the
  fixes): manifests untouched by every t7a merge, `cargo build --workspace
  --locked`, clippy on the examples, the `gate_probe` tests, `task
  web:check`, no asset drift, T3's config lists no probe file, `task
  web:test:container` 889 passed, `kb lint` clean. `cargo test -p hex-ui`
  as a whole fails in `tests/manifest.rs` (`directives_equal_the_record_table_row_by_row`)
  before and without this plan's change: T3's, reported, not fixed here.
- Review call 1: round 1 Needs Work (2 high, 8 warn), fix pass `9f6c6e3`
  merged as `db8f747`; round 2 Needs Work (one stale run time in the
  research note), fixed in `18808e3`; round 3 Approve, 11 deferred. State
  `done` written by the verdict.
