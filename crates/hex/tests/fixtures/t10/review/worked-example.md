# Review: POST /pair admits a null Origin only for a navigation

## Black-box review

- Base: `0641ad8`
- Head: `981bc91`
- Plan: `.agents/plans/plan_hex_web_console_t7_gate.md`

A web page can no longer submit a pairing code with a no-cors
`POST /pair`; only the `file://` pairing page, which navigates, still can.

::::interface-change[POST /pair, null-origin admission]{#ic-pair-null-origin surface=gate-http kind=changed compat=breaking ref=.agents/adrs/adr_0033_hex_gate_daemon.md#c-3314}
| Header | Before | After |
|---|---|---|
| `Sec-Fetch-Mode` | not checked | must be `navigate`; missing or other is refused |

:::example[Session page, no-cors submit]{#ex-pair-before mode=pseudo side=before shape=http}
```http
POST /pair HTTP/1.1
Origin: null
Sec-Fetch-Mode: no-cors
```
Answer: pairing proceeds if the code is right.
:::

:::example[Session page, no-cors submit]{#ex-pair-after mode=pseudo side=after shape=http}
```http
POST /pair HTTP/1.1
Origin: null
Sec-Fetch-Mode: no-cors
```
Answer: 403, error object per adr_0030 C-3073, no code consumed.
:::

:::example[File pairing page, navigation]{#ex-pair-nav mode=executed side=after shape=http exit=0 at=549a7c0 ev=ev-probe-nav}
```text
probe case 2-file-page: POST /pair Origin=null Sec-Fetch-Mode=navigate
[chromium, firefox, webkit] -> arrived, inline script ran
```
:::
::::

:::evidence[Navigation arrives with mode navigate]{#ev-probe-nav level=probe source=ran result=pass covers=ic-pair-null-origin test="p-g1.json 2-file-page" cmd="playwright gate-probe pairing.probe.ts" at=549a7c0}
Measured on a skeleton, Linux only.
:::

:::evidence[Refuse null origin without navigate]{#ev-d3-nav level=black-box source=planned result=not-run covers=ic-pair-null-origin step=D3.1}
Test: origin::pair_null_origin_without_navigate_refused
Step D3.1 writes it in `crates/hex-gate/tests/origin.rs`.
:::

:::not-verified{#nv-1}
- No shipped code runs this rule: the D3.1 test is planned, not written.
- Safari, Windows and real openers were not run.
:::
