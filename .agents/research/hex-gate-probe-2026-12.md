# Research: hex-gate probe results, pairing in three browser engines and the bind matrix (P-G1, P-G2)

## Metadata

**Date:** 2026-12-05
**Domain:** web | security
**Triggered by:** `plan_hex_web_console_t7_probes.md` step T7A_G4.1 (C-004, C-005, C-006): the probe's two result files measured the predictions of `hex-gate-pairing-2026-12.md` and `hex-gate-t7-checks-2026-12.md`
**Expires:** 2027-03-05, or when the pinned Playwright image changes, or when a run on macOS, Windows or WSL2 with a Windows browser replaces a row of the closing list
**Status:** current
**Supersedes:** none (the two notes above stay as dated records; this one replaces their predictions with measurements)
**Feeds:** adr_0033, adr_0031, plan_hex_web_console_t7_gate

Result files: `crates/hex-ui/e2e/gate-probe/results/p-g1.json` (run 2026-12-05T13:12Z), `p-g2.json` (13:50Z) and `webcrypto-p256-vectors.json` (9 vectors), all `schema_version` 1; `p-g1.json` and `p-g2.json` carry platform `linux-x86_64` and image `sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5`. The record's amendment (`adr_0033` § Amendment 2026-12-05: probe results P-G1 and P-G2) carries the contract verdicts; this note carries the method and the numbers.

## Direct Answer

The pairing flow of `adr_0033` holds in Chromium 159.0.8154.6, Firefox 159.0 and WebKit 27.2 on Linux: 0 user inputs from a fresh profile to the paired gate page, a non-extractable device key, 64-byte P1363 proofs, a host-only Strict cookie, and a restart that needs no re-pairing. 31 of 33 P-G1 rows passed outright. The two failures (case 7 in Firefox and WebKit) are a wrong expectation in the plan, not a hole: no session-origin request was ever accepted. All 45 P-G2 rows passed: no squatter takes an address while the skeleton holds both families. `decision` is `amend` in P-G1 (C-3314 clarified, no contract number changes) and `keep` in P-G2.

## Method

- **Skeleton and browsers.** The probe skeleton `gate_probe` (std-only Rust, the reduced C-3313 routes of the probe plan C-003) ran on the host, bound to `127.0.0.1:7741` and `[::1]:7741`. The browsers ran in the pinned Playwright noble image with `--network host`, so they reached the host's loopback.
- **Why `--network host` still tests the claim.** The names `hex-gate.localhost` and `s-<sid>.hex-gate.localhost` were resolved by each browser itself. The image's hosts file has no `hex-gate` entry (`hosts_file_has_hex_gate: false` in case 1) and no DNS answered, so a load that succeeds proves in-browser resolution (C-3312, C-3339), not a local resolver or hosts line.
- **Opener.** Simulated: the probe navigates to the `file://` pairing page the skeleton wrote (0600). A real `xdg-open`, `open` or `start` was not run.
- **WebKit and COOP.** Playwright's WebKit driver throws an `Assertion error` in `_WKPage._onTargetCreated` when a `file://` page navigates to a response with `Cross-Origin-Opener-Policy: same-origin` (reproduced bare in the image). Chromium and Firefox ran with COOP; WebKit ran against the probe-only `/pair?nocoop=1` variant that omits only COOP. The COOP-plus-`file://` step is therefore unverified for WebKit and Safari.
- **Gate host per engine.** WebKit took the Safari branch of C-3317 step 2 and paired on `localhost`; Chromium and Firefox paired on `hex-gate.localhost`.
- **P-G2.** Squatters are Node `net.createServer().listen` (same user uid 1000, Node 26.13.1; uid 65534, Node 26.14.0, in the image). Node sets `SO_REUSEADDR` on every Unix listener and cannot unset it, and Rust std cannot either, so the plain rows are `SO_REUSEADDR` rows and a squatter without that flag is not measured. The IPv4-only row ran in the pinned image on a network namespace with `net.ipv6.conf.all.disable_ipv6=1` (glibc 2.39 on host and image).

## Findings

### 1. P-G1 per case (`p-g1.json`)

| Case | Chromium | Firefox | WebKit |
|---|---|---|---|
| 1 resolution | pass; both forms, no hosts entry; skeleton saw `::1` | pass; saw `127.0.0.1` | pass; saw `::1` |
| 2 file page | pass; `POST /pair` Origin `null`, `cross-site`, mode `navigate`; inline script ran; no button | pass; same | pass; same, with `?nocoop=1` |
| 3 device key | pass; `extractable: false`; pkcs8 export `InvalidAccessError`; read-back 1 ms; `persist()` false | pass; 92 ms; `persist()` unsettled | pass; 4 ms; `persist()` false |
| 4 cookie | pass; `hex_gate` host-only, HttpOnly, Strict, no `Secure`, 30 days; carried on `GET /`; session host 401, not carried | pass | pass; pairing host `localhost` |
| 5 device proof | pass; `enter`, `consent`, `renew` 64 bytes, verify | pass | pass |
| 6 first use | pass; 0 inputs, 508 ms | pass; 0 inputs, 585 ms | pass; 0 inputs, 602 ms (`?nocoop=1`) |
| 7 session isolation | pass | fail (plan expectation) | fail (plan expectation) |
| 8 sibling cookie | pass | pass | pass |
| 9 policy | pass | pass | pass |
| 10 restart | pass | pass | pass |
| 11 lost key | pass; 1 click | pass; 1 click | pass; 1 click (`?nocoop=1`) |

Case 7, observed:

| Engine | Gate host | `cors` POST to gate | `no-cors` POST to gate |
|---|---|---|---|
| Chromium | `hex-gate.localhost` | Origin session origin, `same-site`, mode `cors`, `hex_gate` carried | Origin session origin, `same-site`, mode `no-cors`, `hex_gate` carried |
| Firefox | `hex-gate.localhost` | Origin session origin, `same-site`, mode `cors`, `hex_gate` carried, refused 403 | Origin `null`, `same-site`, mode `no-cors`, `hex_gate` carried, refused 403 |
| WebKit | `localhost` | Origin session origin, `cross-site`, mode `cors`, no cookie | Origin `null`, `cross-site`, mode `no-cors`, no cookie |

In all three engines: `indexedDB.databases()` on the session origin is empty and `hex-gate` opens empty; a fetch from the page is blocked by its own CSP (`TypeError`, `reached_skeleton: false`). The cross-origin POSTs were measured against `/api/v1/repair` (`cors` and `no-cors`); the `POST /pair` consequences (the `null` exception, the Safari `localhost` branch where only the single-use code guards `/pair`) follow from C-3314's text and were not measured. A 403 from the strict check was observed directly only in Firefox (`driver_status` 403); in Chromium and WebKit the evidence is "arrived, no state change" (`offer_written: false`), and in WebKit the gate cookie did not ride along, so the refusal cause there is not isolated to the Origin check. The plan expected Origin to be the session origin on every row; Firefox and WebKit send `null` on a `no-cors` POST. WebKit's session origins are `cross-site` to `localhost`, so `hex_gate` never rode along.

The WebSocket to a sibling session host arrived with the session origin and no cookie, then errored: `Sec-Fetch-Site` `same-site` in Firefox and WebKit, not reported in Chromium. The skeleton did not implement the upgrade refusal, so this row is observation only. The gate plan's D3 must test that an upgrade from a sibling is refused (C-3314 "every upgrade"), and D3 or X1 should assert a session-origin `no-cors` `POST /pair` row, which no run measured.

Case 8, observed: a `Domain=hex-gate.localhost` cookie set by a session host is stored in all three (`.hex-gate.localhost`; Chromium and WebKit `Lax`, Firefox `None`) and sent to the setting host and to another session host in all three. It is sent to the gate host in Chromium and Firefox, not in WebKit, whose gate host is `localhost`.

Case 9, observed: Trusted Types is supported and enforced in all three engines (`trusted_types_supported: true`, `trusted_types_enforced: true`); a raw `innerHTML` string throws `TypeError`, the `hex-morph` policy writes. The device script ran under the CSP and reached `paired`.

Case 10, observed: after the skeleton was killed and a new process started on the same profile, `GET /` was 200 with the cookie, a fresh proof verified against the stored JWK, the public key was unchanged, 0 inputs.

### 2. P-G2 per group (`p-g2.json`, 45 rows, all pass)

| Group | Rows | Result |
|---|---|---|
| `precheck:port-free` | 1 | no holder of 7741 on this machine before the run |
| `bind:held:*` | 20 | skeleton holding both families; squatter same-user (uid 1000) or uid 65534, on `127.0.0.1`, `[::1]`, `0.0.0.0`, `[::]` with `ipv6Only` false and true, plain and `reusePort`: every bind failed `EADDRINUSE` (-98), `squatter binds that succeeded: 0` |
| `bind:down:*` | 20 | control, skeleton down: every bind succeeded; `127.0.0.1` and `[::1]` reach the squatter independently, `[::]` with `ipv6Only` false reaches both, with `ipv6Only` true only `::1` |
| `start:*` | 4 | squatter on `127.0.0.1:7741` or `[::1]:7741` before `serve`: exit 3 `port_in_use`, 1 listener left; second `serve` on the same run: exit 1 `conflict` on `gate.lock`; IPv6 off: `[::1]:7741 not available, IPv4 only`, listening `127.0.0.1:7741` |

### 3. Checks assigned to T7 (`hex-gate-t7-checks-2026-12.md`)

- Port 7741 is IANA-assigned to `scriptview` (tcp and udp, 2010-08-19); no Windows default exclusion was found; no holder on this machine before the run (`p-g2.json`, `precheck:port-free`). The amendment keeps 7741 and flags it to the owner: changing the port later re-pairs every browser, and `port_in_use` plus `gate.toml` `port` handle a collision.
- `persist()` is best effort: Chromium false, Firefox unsettled, WebKit false, headless (`p-g1.json`, case 3). The prediction that Chromium "grants without a prompt" (C-3317 step 4) was not observed headless. `persist()` never gates pairing, because the lost-key repair flow (S-3325, case 11) is the guarantee, so the gate plan's P1 must not treat a false result as an error. Headed behaviour stays unverified.
- Crate pins for C-3322 stand as that note states them: `ed25519-dalek` 3 with `rand_core`, `curve25519-dalek >= 5.1.0`, `crypto-bigint >= 0.7.9`, `tokio >= 1.54.1`, `webbrowser >= 1.2.2` without `hardened`, no `target-cpu=native`, and `p256` verify through `ecdsa` 0.17 with a hand-built SEC1 key that accepts high-S. Rust verification of `webcrypto-p256-vectors.json` is the gate plan's pipeline P1 test, not this probe.

## Not covered by any run

- **macOS, Safari before 26:** `*.localhost` does not resolve, so the file page's `localhost` branch is untested in real Safari; COOP plus `file://`; every P-G1 case.
- **macOS, Safari from 26:** Playwright WebKit on Linux is not Safari (network stack, ITP, storage policy differ); COOP plus `file://`; every P-G1 case; the whole BSD bind matrix (`SO_REUSEADDR` and `SO_REUSEPORT` semantics, wildcard against loopback, `IPV6_V6ONLY` default).
- **Windows:** the `file://` URL form, the 0600 pairing file and the system opener; `SO_EXCLUSIVEADDRUSE` against `SO_REUSEADDR`; excluded port ranges over 7741; `WSAEACCES` against `EADDRINUSE`; every P-G1 case.
- **WSL2 with a Windows browser:** `pair --manual` (C-3319) and the gate URL through localhost forwarding, which side wins a port both hold, and whether `[::1]` is forwarded; every P-G1 case.
- **Everywhere:** a real opener (`xdg-open`, `open`, `start`, snap or flatpak browsers), manual pairing (C-3319), headed `persist()` prompts, a squatter without `SO_REUSEADDR`.

Sources: the three result files named above; `.agents/research/hex-gate-t7-checks-2026-12.md`; `.agents/research/hex-gate-pairing-2026-12.md`; https://www.iana.org/assignments/service-names-port-numbers/service-names-port-numbers.csv (2026-12-05).
