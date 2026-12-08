# Research: hex-gate checks left to track T7 (crates, port 7741, browser tools, browsers, bind)

## Metadata

**Date:** 2026-12-05
**Domain:** security | rust | web
**Triggered by:** `/hex-plan` for track T7 (`plan_hex_web_console_t7_probes.md`, `plan_hex_web_console_t7_gate.md`); the checks `adr_0033` assigns to T7 (C-3312 port, C-3322 crate and RustSec, C-3337 tool inventory)
**Expires:** 2027-03-05, or when Playwright moves past 1.65, `ed25519-dalek` or `p256` ships a new major, or the Claude in Chrome tool set changes
**Status:** current
**Supersedes:** none
**Feeds:** adr_0033, plan_hex_web_console_t7_probes, plan_hex_web_console_t7_gate

Crate numbers come from the crates.io API and the RustSec advisory-db checkout of 2026-12-05. Browser facts were measured in the Playwright 1.65.2 noble image (Chromium 159, Firefox 159, WebKit 2388) with `--network none`, so no DNS answered. Bind facts were measured on this machine, Linux 6.8, same uid; the other-uid rows rest on kernel source and are not run. Scratch scripts were not kept.

## Direct Answer

The record's crate choices hold, with three pins; port 7741 is IANA-assigned to another service; the browser facts pairing rests on hold in all three Playwright engines on Linux, which cannot stand in for Safari before macOS 26; and each loopback family can be squatted while the other is held, so binding both is required, as C-3344 says.

## Findings

### 1. Crates and advisories

| Crate | Stable | MSRV | Note |
|---|---|---|---|
| `ed25519-dalek` | 3.0.0 (2026-07-06) | 1.85 | Stable. `zeroize` default; `verify_strict` present; key generation needs feature `rand_core`. |
| `p256` | 0.14.0 | 1.85 | Verify through `ecdsa` 0.17 (`VerifyingKey::from_sec1_bytes`, `Signature::from_slice`, 64-byte r‖s). No `jwk` feature: build SEC1 `0x04‖x‖y` from the JWK. It does not reject high-S, and WebCrypto may emit high-S, so the verifier must not normalise-reject. |
| `sha2` | 0.11.3 | 1.88 | Highest MSRV of the set; the pinned toolchain 1.100.1 covers it. |
| `hmac` | 0.13.0 | 1.85 | |
| `base64` | 0.23.1 | 1.71 | |
| `directories` | 6.0.0 | none | RUSTSEC-2020-0054 withdrawn 2021-04-19. |
| `rustix` | 1.1.6 | 1.65 | `process::setsid` needs feature `process`; 1.1.6 fixes RUSTSEC-2026-0486 (xattr, unused here). |
| `webbrowser` | 1.2.8 | 1.85 | `hardened` is a compile-time feature that rejects `file://`; it must stay off for every dependent (feature unification). RUSTSEC-2026-0257 (`BROWSER` argument injection) patched in 1.2.2. |
| `hyper` / `hyper-util` | 1.13.0 / 0.1.21 | 1.63 / 1.85 | `server::conn::auto::Builder` needs `server-auto`; `header_read_timeout` panics without `TokioTimer`. |
| `tokio-tungstenite` | 0.30.0 | 1.85 | tungstenite 0.30, past RUSTSEC-2023-0065. |
| `tokio` | 1.54.1 | | 1.54.0 carries RUSTSEC-2026-0384 (`Interval` race). |
| `subtle`, `ulid`, `zeroize`, `fs4` | 2.6.1, 3.0.0, 1.9.2, 1.1.1 | | No advisories. `fs4` is not needed: `File::try_lock` is std since Rust 1.89.0. |

Pins the lock must hold: `curve25519-dalek >= 5.1.0` (RUSTSEC-2026-0620, AVX-512 backend miscompute; bites only with that cfg or `-C target-cpu=native` on AVX-512, so ship no `target-cpu=native`); `crypto-bigint >= 0.7.9` (RUSTSEC-2026-0387, through `elliptic-curve` 0.14; timing, low risk for verify-only use); `tokio >= 1.54.1`; `webbrowser >= 1.2.2` without `hardened`.

Sources: https://crates.io/api/v1/crates/<name>, https://github.com/rustsec/advisory-db, https://rustsec.org/advisories/RUSTSEC-2026-0620.html, https://blog.rust-lang.org/2025/08/07/Rust-1.89.0/.

### 2. Port 7741

- IANA: assigned, `scriptview` "ScriptView Network", tcp and udp, registered 2010-08-19. https://www.iana.org/assignments/service-names-port-numbers/service-names-port-numbers.csv (2026-12-05).
- Windows: the default dynamic range is 49152-65535 (https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/default-dynamic-port-range-tcpip-chang). Hyper-V and WinNAT exclusions are per-machine 100-port blocks; no report found covering 7741. `port_excluded` stays necessary.

### 3. Browser-automation MCP tool names (for C-3337)

- **Claude in Chrome:** server `claude-in-chrome`, tools `mcp__claude-in-chrome__<tool>`. No official list; `/mcp` shows it (https://code.claude.com/docs/en/chrome). Unofficial inventory (https://gist.github.com/sshh12/e352c053627ccbe1636781f73d6d715b): `computer`, `navigate`, `read_page`, `form_input`, `find`, `get_page_text`, `javascript_tool`, `tabs_context`, `tabs_create`, `tabs_context_mcp`, `tabs_create_mcp`, `read_console_messages`, `read_network_requests`, `upload_image`, `file_upload`, `resize_window`, `gif_creator`, `shortcuts_list`, `shortcuts_execute`, `update_plan`, `turn_answer_start`; the docs add `switch_browser`, `browser_batch`. The set drifts.
- **Playwright MCP** (`@playwright/mcp` 0.0.86, https://github.com/microsoft/playwright-mcp): `browser_navigate`, `browser_navigate_back`, `browser_tabs`, `browser_evaluate`, `browser_run_code_unsafe`, `browser_click`, `browser_type`, `browser_fill_form`, `browser_press_key`, `browser_snapshot`, `browser_take_screenshot`, `browser_wait_for`, `browser_network_requests`, `browser_network_request`, `browser_console_messages`, `browser_file_upload`, `browser_handle_dialog`, `browser_hover`, `browser_drag`, `browser_drop`, `browser_select_option`, `browser_resize`, `browser_close`, `browser_find`, `browser_annotate`, `browser_emulate_media`, plus opt-in `browser_cookie_*`, `browser_localstorage_*`, `browser_sessionstorage_*`, `browser_storage_state`, `browser_set_storage_state`, `browser_route*`, `browser_mouse_*`. Its origin filters are documented as not a security boundary.
- **Chrome DevTools MCP** (npm 1.15.0, https://github.com/ChromeDevTools/chrome-devtools-mcp/blob/main/docs/tool-reference.md): `navigate_page`, `new_page`, `select_page`, `close_page`, `list_pages`, `wait_for`, `click`, `click_at`, `fill`, `fill_form`, `drag`, `hover`, `press_key`, `type_text`, `upload_file`, `handle_dialog`, `evaluate_script`, `take_snapshot`, `take_screenshot`, `list_network_requests`, `get_network_request`, `list_console_messages`, `emulate`, `resize_page` and newer groups; prefix follows the user's server name, usually `mcp__chrome-devtools__`.
- Script-evaluating tools (`javascript_tool`, `browser_evaluate`, `browser_run_code_unsafe`, `evaluate_script`) can reach the gate without a URL argument, so a rule that inspects URL arguments alone misses them.

### 4. Browsers under Playwright on Linux (measured)

- `hex-gate.localhost:7741` and `s-abc.hex-gate.localhost:7741` load in Chromium, Firefox and WebKit with no hosts entry and no DNS; `getent` resolves nothing for them. Playwright's WebKit on Linux therefore does not reproduce Safari before macOS 26 (https://bugs.webkit.org/show_bug.cgi?id=160504).
- All three report a secure context on `http://*.localhost`. A non-extractable ECDSA P-256 key stores in IndexedDB, reads back non-extractable, signs 64-byte P1363 signatures, exports its public JWK and refuses a private export. Firefox's JWK carries an extra `alg`. Playwright issue https://github.com/microsoft/playwright/issues/44116 reports WebKit 2388 hanging an IndexedDB store of a non-extractable key on macOS, fixed in 2392; not reproduced here with ECDSA.
- `navigator.storage.persist()`: headless `false` in Chromium and WebKit; in Firefox the promise did not settle within 5 s. Chromium grants by engagement heuristics (https://web.dev/articles/persistent-storage), not unconditionally.
- `Set-Cookie … HttpOnly; SameSite=Strict` without `Secure` is stored and sent on `http://hex-gate.localhost` in all three.
- `s-abc.hex-gate.localhost` and `hex-gate.localhost` are same-site: a credentialed `fetch`, a no-cors POST included, from the session origin carries the gate cookie with `Origin: http://s-abc…` and `Sec-Fetch-Site: same-site`. A sibling can set `Domain=hex-gate.localhost` and shadow the host-only cookie in all three; WebKit sends the injected cookie first.
- A form POST from a `file://` page to `/pair` arrives with `Origin: null`, `Sec-Fetch-Site: cross-site` and no cookie in all three.
- Windows WebKit in Playwright sends Strict cookies cross-site (https://github.com/microsoft/playwright/issues/44141); this is Playwright's Windows build, not Safari.

### 5. Linux bind and lock (measured, same uid)

- With `127.0.0.1:7741` listening, a second bind on it fails `EADDRINUSE` with or without `SO_REUSEADDR` or `SO_REUSEPORT`; `0.0.0.0:7741` and dual-stack `[::]:7741` fail too, and a wildcard holder makes a later `127.0.0.1` bind fail.
- With `127.0.0.1:7741` held, `[::1]:7741` and a v6-only `[::]:7741` bind; with `[::1]` held, `127.0.0.1` and `0.0.0.0` bind. The families are independent. `127.0.0.2:7741` binds, but browsers do not use it for `*.localhost`.
- The kernel compares uid only for `SO_REUSEPORT` (man 7 socket), so the rows above should hold for another uid (not run; https://github.com/torvalds/linux/blob/master/net/ipv4/inet_connection_sock.c).
- tokio and mio set `SO_REUSEADDR` on Unix, not on Windows.
- `File::try_lock` is `flock(LOCK_EX|LOCK_NB)` on Unix, works on tmpfs, is advisory, and is not inherited (files open `CLOEXEC`).

## Facts that bear on a contract

1. C-3312: 7741 is IANA-assigned (ScriptView). The record asks T7 to check it; the probe amendment records the decision.
2. C-3322: pin `curve25519-dalek >= 5.1.0`, `crypto-bigint >= 0.7.9`; enable `rand_core`; no `target-cpu=native`.
3. C-3321: JWK to SEC1 by hand; accept high-S.
4. C-3317 step 3: "hardened off" is a feature-unification check on the lock.
5. C-3317 step 4: `persist()` is best effort, never awaited; Firefox is not called.
6. C-3337: arm the known exact names and match server prefixes inside the rule; script-evaluating tools need a host-or-port text check, not a URL check.
7. C-3344: test `127.0.0.1` and `[::1]` separately.

## Not verified

- Other-uid bind rows (no second account usable here).
- Safari on macOS before and from 26; Windows browsers; WSL2 with a Windows browser.
- The real desktop opener and sandboxed snap or flatpak browsers.
