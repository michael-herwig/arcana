# Research: attested human-presence consent from a local browser

## Metadata

**Date:** 2026-12-05
**Domain:** security
**Triggered by:** hex-architect run for adr_0031, attested-browser consent: can a paired local browser prove a human approved an act, against a same-user AI agent and against prompt injection
**Expires:** 2027-03-05
**Status:** current
**Supersedes:** none
**Feeds:** `.agents/adrs/adr_0031_attested_consent.md`
**Method:** one researcher seat at the `standard` class. Web search and page fetch on 2026-12-05 for WebAuthn, browser secure contexts, Chrome and Firefox security notes, Windows, macOS and Wayland input rules, MCP elicitation, OWASP, RFC 8785 and transparency-log specs. Local read of `.claude/skills/ux-agent-interfaces/` and the UX rows it cites. No browser, authenticator or OS prompt was run, so every behaviour claim is documented or reported, never measured. Each claim carries a tag: **[vendor]** vendor or standards text, **[secondary]** blog, forum, news or bug thread, **[inference]** my reading. Prior evidence in `discuss-hex-web-console-vendor.md`, `-priorart.md` and `-council.md` is not repeated.

## Research: attested consent and injection-resistant approval UI

### Direct answer

1. **WebAuthn runs on a loopback name, but never on an IP.** `http://localhost` and any `*.localhost` are secure contexts, and Chromium documents both as valid WebAuthn origins with `localhost` treated as a TLD. An RP ID must be a domain, so `127.0.0.1` cannot be one. Use a hostname such as `gate.localhost`.
2. **`*.localhost` is safe on Chrome and Firefox, doubtful on Safari.** Chrome and Firefox resolve it to loopback internally. Safari on macOS failed to resolve it in reports up to macOS 15.7 and works in one macOS 26 report. Test on the oldest macOS you support.
3. **No zero-setup per-act presence check exists on Linux.** macOS has Touch ID (Safari, Chrome). Windows has Windows Hello (Chrome, Edge, Firefox). Linux has no OS platform authenticator: Firefox accepts a USB security key only, and Chrome offers a Google Password Manager passkey guarded by a PIN, not a presence test. This machine is native Linux.
4. **The challenge can bind a decision.** The assertion signature covers the authenticator data and a hash of the client data, which holds the server-chosen challenge. A challenge of `H(domain tag, decision id, answer, nonce)` is signed. WebAuthn shows the user nothing about it. Secure Payment Confirmation is the only display-what-you-sign path, and it is Chrome-only and payment-scoped.
5. **A same-user process can forge a click in the paired browser on most desktops.** X11 and Windows allow synthetic input between same-user, same-integrity processes with no prompt. macOS needs an Accessibility grant, which developer terminals often hold. Wayland needs a portal consent. Input from the OS or from CDP counts as a trusted click.
6. **A same-user process can usually take the pairing cookie or the gate key.** Chrome's Windows cookie protection has been bypassed by several infostealers since 2024. Linux cookie keys sit in a keyring or in a fixed fallback key, both readable as the same user. A cookie plus a file key therefore proves "a paired browser once existed", not "a human clicked now".
7. **A platform-authenticator prompt does add something, against the click forger only.** The prompt is OS UI and wants a fingerprint or PIN, which a synthetic click cannot supply. It does not stop an agent that asks for a prompt at a moment the user expects one. Pin the enrolled public key so a CDP virtual authenticator cannot sign.
8. **The approval page must be injection-proof by construction.** Use `frame-ancestors 'none'`, render the signed text from structured fields, never from agent prose, escape all agent text, arm the button late and only with focus, and offer an equal Deny. `isTrusted` blocks page script only. A hash-chained signed log is tamper-evident but a same-user attacker can truncate it unless a checkpoint sits outside their reach.

### Key findings

#### Q1. WebAuthn on a loopback origin

- **Secure context.** `localhost`, `*.localhost` and `127.0.0.0/8` are "potentially trustworthy", so they are secure contexts. [vendor] MDN, Secure Contexts, undated, fetched 2026-12-05.
- **Spec rule on origins and IPs.** The WebAuthn spec allows plain HTTP only for `localhost` (its example is `http://localhost:8000`). It accepts only the domain form of a host and names "various issues with using direct IP address identification". [vendor] W3C WebAuthn Level 3 Recommendation, 2026-08-25.
- **Chromium.** HTTP pages on `localhost` or a domain ending `.localhost` may use WebAuthn, and "`localhost` is considered a TLD". An RP ID may therefore be `localhost` or `gate.localhost`. The page does not mention IP addresses. [vendor] Chromium `origins.md`, undated, fetched 2026-12-05.
- **Firefox.** Firefox always resolves `*.localhost` to loopback. [secondary] Mozilla bug 1220810 discussion, closed. A developer reports WebAuthn on `localhost` working. [secondary] FIDO dev list, undated. I found no vendor text on Firefox RP ID rules for `*.localhost`.
- **Safari.** Safari does not resolve `*.localhost` through the system resolver on some macOS versions. A commenter reports failure on macOS 15.7 and success on 26.0. Adding each name to `/etc/hosts` is the workaround. [secondary] WebKit bug 160504, comments to 2023-12 and later, and Microsoft ASP.NET Core docs. WebKit also treated `localhost` as insecure for `upgrade-insecure-requests`. [secondary] WebKit bug 250776. No Apple text on WebAuthn plus `*.localhost` was found.
- **Why a dedicated name.** RP IDs and cookies ignore ports, so bare `localhost` would share credentials and cookies with every other local dev server. `gate.localhost` keeps them apart. [inference]
- **Platform authenticators, by OS.**
  - macOS: Touch ID or the system password. With Touch ID unset and `userVerification: preferred`, Safari skips verification and returns UV false. Use `required`. [vendor] passkeys.dev macOS reference, fetched 2026-12-05. Chrome stores passkeys in the Chrome profile, iCloud Keychain or Google Password Manager. [vendor] Chrome blog on iCloud Keychain and Google passkey environments page, fetched 2026-12-05. Firefox has no Touch ID: Mozilla bug 1536482 is open and a Mozilla employee says Linux has no platform provider. [secondary] Mozilla Connect threads, 2024 to 2026.
  - Windows: Hello is the platform authenticator for Chrome and Firefox. [secondary] Mozilla Connect. Chrome's Google Password Manager passkeys on Windows need a TPM. [vendor] Chrome blog, 2024-09-19.
  - Linux: "Credentials for Linux" aims at a D-Bus portal for passkeys but is not shipped as a standard. [secondary] FOSDEM 2026 talk. Chrome on Linux stores passkeys in Google Password Manager and asks for its PIN on first use. Whether each sign-in asks again is not stated: Chrome "may require additional confirmation". [vendor] Google passkey help page and Chrome blog 2024-09-19. Community add-ons fake a platform authenticator with fprintd or a TPM. [secondary] Arch wiki and GitHub projects, undated. A hardware key or a phone over hybrid transport works. Hybrid works in Chrome and not in Firefox on Linux. [secondary] Mozilla Connect.
- **Challenge binding.** `challenge` is bytes from the server, signed by the authenticator and returned in the assertion signature. [vendor] MDN `PublicKeyCredentialRequestOptions`. By the spec the signature covers authenticator data plus the SHA-256 of client data, and client data holds the challenge, the origin and the type. [inference from spec structure; section text not read in this run] The server then checks that the challenge equals its own stored hash for this decision.
- **Display-what-you-sign.** WebAuthn has no confirmation text. The old transaction extension is absent from the Level 3 extension list I could read (appid, appidExclude, credProps, prf, largeBlob). [vendor] W3C WebAuthn L3, partial read. Secure Payment Confirmation shows transaction details in browser UI. It needs the Payment Request API, a registered payment instrument and a payment method, and is "designed specifically for payment purposes". Chrome supports it on macOS, Windows and Android. Firefox and Safari do not. [vendor] Chrome docs (March 2025 status), caniuse and the W3C SPC Candidate Recommendation Draft of 2026-07-02. Desktop UI changes were slated for Chrome 148. [secondary] W3C payments WG minutes, 2026-03. Reuse for non-payment consent is not documented. [inference]

#### Q2. The same-user attacker

- **Cookies, Windows.** App-bound encryption (Chrome 127, 2024-07) was meant to stop same-user malware. Infostealers bypassed it with COM calls to Chrome's elevation service, with remote debugging and with a policy that disables it. [secondary] Elastic Security Labs, SpyCloud, Zscaler, Kaspersky, 2024 to 2025.
- **Cookies, macOS and Linux.** Chrome keeps its cookie key in the Keychain item "Chrome Safe Storage" on macOS. On Linux it uses libsecret or KWallet, and falls back to a fixed key (`v10`) with no keyring. [vendor] Chromium Linux password storage doc, undated. Whether a same-user read raises a prompt was not found. A same-user process normally reaches the unlocked session keyring. [inference]
- **CDP.** Since Chrome 136 the debug switches are ignored on the default profile and need `--user-data-dir`. Google says the change is "to improve security" after stealers used remote debugging for cookies. The post does not claim to stop a same-user attacker. [vendor] Chrome blog, 2025-03-17. An attacker can start a second Chrome on its own profile. That profile has no pairing cookie, so the gain is for the attacker only if it also steals the cookie. [inference]
- **Virtual authenticators.** CDP `WebAuthn.addVirtualAuthenticator` can create an authenticator that passes presence and verification automatically. [vendor] Chrome DevTools Protocol WebAuthn domain. It signs with its own key, so a verifier that pins the enrolled public key rejects it. [inference]
- **Synthetic input.**
  - X11: any client may send XTEST events with no prompt (xdotool). [inference from the Wayland source below]
  - Wayland: xdotool does not work. Input injection needs the XDG RemoteDesktop portal plus libei, which asks the user once and can store a token. GNOME 46+ and KDE Plasma 6 ship it. [secondary] Semicomplete blog, wdotool README, KDE and OpenJDK mailing list posts, 2025.
  - macOS: posting events needs the Accessibility (PostEvent) TCC grant. A sandboxed app cannot post them. [secondary] Apple Developer Forums, Apple DTS reply, various dates. A terminal that already holds Accessibility passes the grant to its children. [inference]
  - Windows: `SendInput` works between equal-integrity processes. UIPI blocks only lower into higher integrity. [vendor] Microsoft Learn `SendInput`, undated.
- **Trusted events.** `isTrusted` is true for events the browser generates, false for `dispatchEvent` and for `click()`. [vendor] MDN `Event.isTrusted`, fetched 2026-12-05. OS-level input and CDP `Input.dispatch*` arrive through the browser's input pipeline, so they are trusted and carry user activation. [inference; MDN does not discuss automation]
- **What the UV prompt adds.** It moves the decision into OS UI that wants a biometric or a PIN, so a forged page click alone no longer yields a signature. It adds nothing against an agent that triggers the prompt while the user expects one, and nothing where the OS key can be used without UI. Mollema showed in August 2026 that a same-user process can use a TPM-backed Windows Hello for Business key through CNG "without a PIN or biometric", with no admin rights. That covers the enterprise WHfB key used as an Entra passkey. It is not shown for browser passkeys. [vendor/secondary] dirkjanm.io, updated 2026-08-20, and The Hacker News, 2026-08. Whether a native process can call the OS WebAuthn API with the gate's RP ID is unverified. On macOS a native app needs an associated-domains entitlement for that. [inference]
- **Consequence.** No attestation scheme that needs no user act per ratification stops a same-user shell on Linux. It can read the key and cookie, or drive the browser. The scheme still stops two things: page-script injection (Q3) and a remote or cross-origin attacker. [inference]

#### Q3. Clickjacking and synthetic-event defences for the approve button

- **Framing.** Use `Content-Security-Policy: frame-ancestors 'none'`. `X-Frame-Options: DENY` is ignored by browsers that support `frame-ancestors`, so send both. `SameSite=Strict` on the pairing cookie is a partial extra. [vendor] MDN Clickjacking, 2026-02-02.
- **Trusted events.** Reject non-trusted click events. This stops injected page script from calling `click()`. It does not stop OS or CDP input (Q2). The server must therefore never treat "a trusted click arrived" as consent. It treats a valid WebAuthn assertion, or a pinned-key signature, as consent. [inference]
- **Delay and input protection.** Chromium's UI guidance asks for a short delay before a permission prompt's button works, and Chrome ignores mouse and touch for a short time after a bubble appears. The exact value was not found. [vendor] Chromium security-considerations doc and commits, undated. Firefox delays security-sensitive dialog buttons (CIS cites a 1000 ms default for `security.dialog_enable_delay`, 2000 ms recommended) and doorhanger prompts (`security.notification_enable_delay`, 500 ms). [secondary] Mozilla bugs 1335985 and 916726, CIS benchmark. Past bypasses: CVE-2024-2609 let the delay expire while the window was unfocused, and CVE-2023-6206 used fullscreen transitions to time a click. [secondary] Mozilla bug trackers, 2023 to 2024. Lessons: count the delay only while the document is focused and visible, and restart it on any layout change. [inference]
- **User activation.** A click on the approve button supplies transient activation, so `navigator.credentials.get()` can follow it in the same task. Whether each browser requires it for `get()` was not verified here.
- **Signed text from structured fields.** Build the confirmation from the server's decision record (kind, target, effect, one-line impact), never from agent prose. Show the same fields that go into the signed hash, and show the hash prefix. Escape every agent string, and render it as a quoted block with its source, never as a control (UX-AI-10, UX-AI-13). [inference, anchored in the UX rules in Q4]
- **Double-click and click-through.** Disable the button after the first activation and until the response returns. Put the Deny control first in focus order and make it equal in size (UX-ACT-07). Never start with the approve control focused. [inference]

#### Q4. Prior art for approval of agent acts

- **Claude Code.** A message from another session "never counts as your consent, so it can't answer a pending permission prompt". A held cross-session message needs a human Approve in a dialog that shows the sender, and the dialog expires after five minutes by default. Permission boundaries stay per session. [vendor] code.claude.com cross-session messaging, fetched 2026-12-05. Auto mode and its classifier are covered in the ux-agent-interfaces record (17% miss rate, vendor data, 2026-03-25).
- **Codex and GitHub.** Codex approval policy and annotation priority, and GitHub's rule that approval of a Copilot pull request does not count, are on file in `discuss-hex-web-console-vendor.md` and `tool-approval.md`.
- **MCP elicitation.** Servers MUST NOT ask for passwords, keys or payment data in form mode and MUST use URL mode. Clients MUST make clear which server is asking and give clear decline and cancel. In URL mode, clients MUST show the full URL and get consent before opening it, and MUST NOT pre-fetch it. The server MUST verify that the user who opens the URL is the user who started the request. [vendor] MCP spec 2025-11-25, fetched 2026-12-05. The console is the URL-mode target, so the last rule maps to "the click must come from the paired browser for this session".
- **OWASP.** ASI09, human-agent trust exploitation, says confident and polished agent explanations mislead operators into approving harmful actions. It asks for human checks before risky acts, tamper-proof logs and risk-scaled oversight. [vendor] OWASP Top 10 for Agentic Applications 2026, published 2025-12-09. LLM06:2025 says to authorise in the downstream system and treat logging as damage limitation. [vendor] OWASP, 2025 edition, on file.
- **Lethal trifecta.** An agent with private data, untrusted content and an outward channel is exploitable. A 95% detector is "a failing grade". [vendor] Willison, 2025-06-16, on file. The console is a fourth channel: it renders untrusted agent text next to a consent control.
- **Rules from `ux-agent-interfaces` and its siblings that apply to an approve button beside agent text.**
  - UX-ACT-22 and UX-ACT-01: scope by tier. A T2 act needs per-call approval with no "always" or session rule, and T3 is never a button.
  - UX-ACT-23: show tool, server and every argument unabridged, with absolute paths, and an equal Deny. Mark arguments the model chose.
  - UX-ACT-26: the approval decision takes no input from agent text. Cancel, timeout and decline each leave the act unrun, and a test calls the decision twice, with and without injected text.
  - UX-ACT-18 and UX-ACT-24: gate in the server and keep a hard boundary beyond the prompt. The console is a prompt, not the gate.
  - UX-ACT-19: never base approval on a tool's hint or description.
  - UX-ACT-09 and UX-ACT-05: a T2 confirmation shows resolved values, offers no "don't ask again", and uses a verb label, never `OK` or `Confirm`.
  - UX-ACT-07 and UX-ACT-04: the approve control is never the initial focus or Enter default. Dismissal means cancel, and the code tests for the confirm label only.
  - UX-ACT-27: log every decision with approver and result. Keep denials.
  - UX-ACT-25: run the trifecta check before an unattended session. UX-ACT-28: no secrets through elicitation.
  - UX-AI-09, 10, 11, 13, 20 (`ux-quality-reference`): no image loads, no raw HTML, no auto-links, labelled data boundary, fixed error text for model output.

#### Q5. Signed consent records and audit logs

- **Signature scheme.** Ed25519 per RFC 8032 signs raw bytes. [vendor, from memory of RFC 8032, 2017; not re-fetched] Put a fixed ASCII domain tag first in the signed bytes, for example `hex-consent-v1\0`, so a signature for one record kind cannot be replayed as another. [inference]
- **Encoding.** JCS (RFC 8785, June 2020, Informational) sorts keys by UTF-16 code units, uses ES6 number serialisation and requires I-JSON input: no duplicate keys and no integers above 2^53, which belong in strings. Verifiers strip the signature field and re-canonicalise. [vendor] RFC 8785. A fixed byte layout (length-prefixed fields) avoids number and Unicode edge cases. JCS suits human-readable records. [inference]
- **Record contents.** Decision id, session id, kind, structured fields, the answer, nonce, issue and expiry time, `prev` hash, key id. A one-use nonce plus expiry stops replay across decisions. [inference]
- **Hash chain.** Each entry holds the SHA-256 of the previous entry. Sigstore Rekor and Certificate Transparency use Merkle trees with signed checkpoints, and independent witnesses cosign checkpoints to prevent split views, with a quorum before trust. [secondary] C2SP tlog-checkpoint and tlog-cosignature, `transparency-dev/witness`, Rekor v2 docs, 2025 to 2026. A plain `prev` chain gives tamper evidence for edits in the middle.
- **What a same-user attacker can do.** They can delete the tail, or delete everything and rebuild a new valid chain if they can sign. If the chain is signed by a key they can read, they can also forge entries. The chain alone proves order and integrity of what remains, not completeness. [inference]
- **Anchoring options, ranked by cost.**
  1. Record the head hash in git commit trailers on each hex commit, so truncation shows against history that already left the machine. A same-user attacker can rewrite unpushed commits, so the anchor holds only after a push. [inference]
  2. Periodic signed checkpoint (size, head hash, time) written to a second location the agent's sandbox cannot reach, such as a file owned by another user or a remote.
  3. A witness or transparency log (Rekor-style). Highest cost, strongest against truncation. Probably over-built for a local console. [inference]
- **Key placement matters more than the format.** If the signing key lives where the agent can read it, the log is evidence of what the agent chose to record. A key held in a platform authenticator or a separate-user daemon makes forged entries visible. [inference]

## negative:

- No browser, authenticator or OS prompt was run. Touch ID, Windows Hello, Linux Chrome, Firefox and Safari behaviour on `gate.localhost` is documented or reported, never tested.
- No vendor text confirms Safari or Firefox accept an RP ID of `*.localhost`. Only Chromium states it.
- The W3C WebAuthn Level 3 text on RP ID validation, challenge length and signed-data layout was not read: the fetch was cut off. Those points rest on the Chromium page, MDN and my knowledge of the spec structure.
- Whether Chrome on Linux asks for the Google Password Manager PIN on every assertion is not stated anywhere I found. I do not know if that PIN is a usable per-act check.
- Whether a native same-user process can call the Windows or macOS WebAuthn API with the gate's RP ID is unverified.
- The exact Chromium input-protection delay and the Firefox defaults for each prompt type are unverified. CIS pages are secondary.
- Whether a same-user process silently reads the "Chrome Safe Storage" Keychain item, and the Linux keyring, was not found in any source.
- Mollema's finding covers Windows Hello for Business keys. Its reach to browser passkeys is not shown.
- The Hacker News pages returned 403, so Mollema's work was read on his own site and through search summaries only.
- RFC 8032 was cited from memory and not re-fetched this run.

## leads:

- Run a 30-minute spike on `gate.localhost` in Chrome and Firefox on this Linux machine with a security key and with the Google Password Manager passkey, and record whether a presence test occurs on each assertion.
- Test Safari on the oldest supported macOS with `gate.localhost` and `/etc/hosts`.
- Read WebAuthn L3 sections 5.1.10 (RP ID validation), 6.3.3 (assertion signature) and 13.4.3 (challenges), and the Chromium `webauthn` source for the `.localhost` special case.
- Check the Windows WebAuthn plugin API and macOS `ASAuthorization` for native callers claiming a web RP ID.
- Decide scope with the owner: tier the acts. Per-act UV (security key or phone) only for T2 acts, and a pairing cookie with a server-side hash check for T0 and T1. This is a design choice, not a finding.
- Look at Wayland portal handling for `RemoteDesktop` tokens on the owner's compositor, and whether the agent sandbox blocks the D-Bus session bus.
- Check `git` trailer anchoring against rewrite protection (push-then-anchor) and C2SP `tlog-checkpoint` as a ready-made checkpoint format.

## Sources

- https://chromium.googlesource.com/chromium/src/+/main/content/browser/webauth/origins.md — Chromium: HTTP `localhost` and `.localhost` origins valid for WebAuthn, `localhost` as TLD. Vendor, undated, fetched 2026-12-05.
- https://www.w3.org/TR/webauthn-3/ — WebAuthn Level 3 Recommendation 2026-08-25. RP ID domain-only rule, `localhost` HTTP exception, extension list. Vendor, partial read.
- https://developer.mozilla.org/en-US/docs/Web/Security/Secure_Contexts — `localhost`, `*.localhost`, `127.0.0.0/8` are potentially trustworthy. Vendor, fetched 2026-12-05.
- https://developer.mozilla.org/en-US/docs/Web/API/PublicKeyCredentialRequestOptions — challenge is signed, `rpId` domain-suffix rule, `userVerification` values. Vendor, fetched 2026-12-05.
- https://passkeys.dev/docs/reference/macos/ — macOS Touch ID and UV flag behaviour with Safari 14 and Chrome 120. Vendor community reference, fetched 2026-12-05.
- https://developer.chrome.com/blog/passkeys-on-icloud-keychain — Chrome on macOS: iCloud Keychain and Chrome-profile passkeys. Vendor.
- https://developer.chrome.com/blog/passkeys-gpm-desktop — Google Password Manager passkeys on desktop incl. Linux, PIN. Vendor, 2024-09-19.
- https://developers.google.com/identity/passkeys/supported-environments — passkey storage per OS in Chrome. Vendor, fetched 2026-12-05.
- https://support.google.com/chrome/answer/13168025 — Chrome passkey help: Linux listed, "may require additional confirmation". Vendor, fetched 2026-12-05.
- https://connect.mozilla.org/t5/ideas/support-webauthn-passkeys/idc-p/80517 — Firefox: Windows Hello yes, no Touch ID, Linux security keys only. Secondary forum, 2024 to 2026.
- https://bugzilla.mozilla.org/show_bug.cgi?id=1220810 — Firefox resolves `*.localhost` to loopback. Secondary bug thread.
- https://bugs.webkit.org/show_bug.cgi?id=160504 — Safari `*.localhost` does not resolve on some macOS versions. Secondary bug thread, comments to 2023 and later.
- https://bugs.webkit.org/show_bug.cgi?id=250776 — WebKit treats `localhost` as insecure for upgrade-insecure-requests. Secondary bug thread.
- https://learn.microsoft.com/aspnet/core/test/localhost-tld — evergreen browsers resolve `*.localhost`, Safari does not. Vendor docs, undated.
- https://developer.chrome.com/docs/payments/secure-payment-confirmation — SPC scope and platform support, March 2025 status. Vendor.
- https://www.w3.org/TR/2026/CRD-secure-payment-confirmation-20260702/ — SPC draft, 2026-07-02. Vendor. Caniuse `wf-secure-payment-confirmation` for browser support, fetched 2026-12-05 via search.
- https://developer.chrome.com/blog/remote-debugging-port — Chrome 136 remote-debugging restriction. Vendor, 2025-03-17.
- https://www.elastic.co/security-labs/katz-and-mouse-game — infostealers bypass Chrome app-bound encryption. Secondary, 2025.
- https://spycloud.com/blog/infostealers-bypass-new-chrome-security-feature/ and https://www.zscaler.com/blogs/cybersecurity-best-practices/google-chrome-app-bound-encryption — further bypass reports. Secondary, 2024 to 2025.
- https://chromium.googlesource.com/chromium/src/+/main/docs/linux/password_storage.md — Linux cookie key storage and fallback. Vendor, undated.
- https://dirkjanm.io/borrowing-windows-hello-keys/ — same-user use of Windows Hello for Business keys without prompt. Researcher blog, updated 2026-08-20.
- https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-sendinput — SendInput and UIPI integrity rule. Vendor, undated.
- https://developer.apple.com/forums/thread/720840 — CGEventPost needs Accessibility (PostEvent) grant. Secondary, Apple DTS reply, undated.
- https://semicomplete.com/blog/xdotool-and-exploring-wayland-fragmentation/ — xdotool fails on Wayland, portal plus libei path. Secondary, undated.
- https://chromium.googlesource.com/devtools/devtools-frontend.git/+/HEAD/node_modules/devtools-protocol/pdl/domains/WebAuthn.pdl — CDP virtual authenticator options. Vendor, via search 2026-12-05.
- https://developer.mozilla.org/en-US/docs/Web/Security/Attacks/Clickjacking — `frame-ancestors`, X-Frame-Options, SameSite. Vendor, last modified 2026-02-02.
- https://developer.mozilla.org/en-US/docs/Web/API/Event/isTrusted — `isTrusted` semantics, `click()` is untrusted. Vendor, fetched 2026-12-05.
- https://chromium.googlesource.com/chromium/src/+/main/docs/security/security-considerations-for-browser-ui.md — delay before a permission button works. Vendor, undated.
- https://bugzilla.mozilla.org/show_bug.cgi?id=1335985 and https://bugzilla.mozilla.org/show_bug.cgi?id=1857430 — Firefox prompt delays and CVE-2023-6206. Secondary bug threads.
- https://nvd.nist.gov/vuln/detail/cve-2024-2609 — Firefox permission-prompt delay expiring while unfocused. Vendor advisory record, 2024.
- https://code.claude.com/docs/en/cross-session-messaging — a message from another session never counts as consent; held-message approval dialog. Vendor, fetched 2026-12-05.
- https://modelcontextprotocol.io/specification/2025-11-25/client/elicitation — elicitation security rules. Vendor, revision 2025-11-25.
- https://genai.owasp.org/agentic-applications-2026/asi09-human-agent-trust-exploitation/ — OWASP ASI09. Vendor, 2025-12-09.
- https://www.rfc-editor.org/rfc/rfc8785 — JSON Canonicalization Scheme. Standard, June 2020.
- https://github.com/C2SP/C2SP/blob/main/tlog-cosignature.md and https://pkg.go.dev/github.com/transparency-dev/witness — witnesses, checkpoints, split-view defence. Secondary, 2025 to 2026.
- `/home/mherwig/dev/michael-herwig/arcana/.claude/skills/ux-agent-interfaces/references/tool-approval.md` — UX-ACT-18 to 28, UX-AGENT-25. Local, read 2026-12-05.
- `/home/mherwig/dev/michael-herwig/arcana/.claude/skills/ux-quality-reference/actions.md` and `ai-features.md` — UX-ACT-01 to 11, UX-AI-09 to 13, 20. Local, read 2026-12-05.
