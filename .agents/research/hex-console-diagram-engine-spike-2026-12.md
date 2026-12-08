# Research: diagram engine spike gate (T11P1), `mermaid-rs-renderer` 0.3.1 and `merman` 0.11.0

## Metadata

**Date:** 2026-12-06
**Domain:** web | packaging | security
**Triggered by:** `plan_hex_web_console_t11_diagrams.md` § Spike gate (T11P1), `adr_0035` C-3523
**Expires:** 2027-03-05, or when an engine version changes
**Status:** current
**Supersedes:** none (measures the proposal of `hex-console-diagrams-2026-12.md`)
**Feeds:** adr_0035 (C-3523, C-3524 amendment), plan_hex_web_console_t11_diagrams (every later T11 pipeline, blocked by the verdict)

## Direct Answer

**Verdict: FAIL.** Neither candidate engine passes the spike gate, so ladder step 3 applies.

- `mermaid-rs-renderer` 0.3.1 fits the binary (delta 3,414,936 B against a limit of 4,766,254 B), the supply chain, determinism on gnu, fonts, reach and the worker. It fails R7 fidelity: 18 of 20 reviewed diagrams match, and both mismatches are silent parser drops, with at most 147 of 167 corpus diagrams faithful and four sequence message forms dropped without an error. It also fails R12 for flowchart (CPU p95 596.3 ms against 250 ms; all three flowchart synthetics over 2 s).
- `merman` 0.11.0 is faithful where it was checked (162 of 167 give geometry, the 5 misses are explicit `unsupported`, the first engine's two R7 mismatches are correct) but fails R1 (delta +12,797,688 B after the plan's one tune, 2.7 times the limit) and R3 (three MPL-2.0 crates, `cssparser` among them, a non-optional dependency).
- R9 (oracle) is a property of the corpus, not of an engine: PASS for all 167 fixtures, so it holds for `merman` too. The other remaining `merman` rows were not measured: the plan stops at a double fail.

Consequence: every later T11 pipeline is `blocked`, and `adr_0035` C-3524 becomes the path only by a dated amendment (§ Consequence).

## Method

- **Host:** shared, 12 cores, x86_64 Linux (kernel 6.8.0), toolchain from `rust-toolchain.toml`. The load average was 22 to 70 during the first engine's work and 28 to 50 during the second's, so times are inflated and sizes are not affected. **Quiet window: none.** A watch from 2026-12-05T22:17Z to 2026-12-06T00:02Z took 211 samples with a 1-minute load of 20.1 to 145.3 and no quiet stretch; it was stopped at the double fail. Time rows were decided on CPU time (child user plus system), which the plan allows.
- **Spike code:** discarded. The plan measures every row in tree and discards that code, so the spike branches (`spike/t11p1-engine` for the first engine, `spike/t11p1-merman` for the second, both based on `e5f52eb`) were deleted at the end of the pipeline and no spike code is reachable. What T11P4 needs is the API paths and module shapes this note describes: the engine dependency (`mermaid-rs-renderer = { version = "=0.3.1", default-features = false }`), a `console::diagram` module of `engine`, `model`, `preflight` and `worker`, and the hidden subcommand `hex __diagram-worker`. No spike code is in the pipeline branch.
- **Builds:** `cargo build -p hex --profile dist --locked -j 4` under `nice -n 10`, target directory inside the spike worktree, one build at a time. Base binary: `bins/hex-base-x86_64-unknown-linux-gnu` (base `e5f52eb`, strip = symbols, 19m20s, load 32 to 56). Spike binary: `bins/hex-spike-x86_64-unknown-linux-gnu`.
- **Worker flags (spike):** `--mode geometry|svg|ir|empty|column`, `--repeat N`, `--debug-graph`. Source on stdin. A preflight refusal prints `{"wire":1,"error":{"kind":"refused",…}}` and exits 0. `--mode empty` reads stdin and exits 0 (the R13 spawn probe). `--mode svg` prints the engine's own SVG (R7).
- **Corpus (smoke only, not a row):** the 167 `.mmd` files of `repo`, `note` and `docs` in `crates/hex/tests/fixtures/diagrams/` through the spike worker: 161 produce geometry, 6 fail in the engine's parser (see R7). The rows R7 and R8 own the real pass rate.

## Spike gate

First engine, `mermaid-rs-renderer` 0.3.1. Value, command, UTC time and `cat /proc/loadavg` at the time of each measurement. The second engine's rows follow in § Ladder step 2.

| Row | Measure | Value | Command | UTC and load | Verdict |
|---|---|---|---|---|---|
| R1 Binary | stripped `dist` size, x86_64 gnu, base against base plus engine | base 16,689,920 B, spike 20,104,856 B, delta 3,414,936 B (delta × 1.1 = 3,756,430 B ≤ 5,242,880 B) | `stat -c %s` on `target/dist/hex` after `cargo build -p hex --profile dist --locked -j 4`; limit 4,766,254 B | final build 2026-12-05T22:57:17Z to 23:04:18Z (7m01s), load 39.67 at start, 23.56 at end; first build of the same code (before one spike fix) 20,102,104 B, 3m34s, 33.59 at start. Measured 23:04:26Z, load 22.63 | PASS, no tune needed (the `opt-level = "s"` tune of the row was not applied) |
| R1 (crates) | crates the engine adds to `Cargo.lock` | 12: `anyhow` 1.0.105, `core_maths` 0.1.1, `fontconfig-parser` 0.5.8, `fontdb` 0.23.0, `json5` 1.3.8, `libm` 0.2.16, `memmap2` 0.9.12, `mermaid-rs-renderer` 0.3.1, `roxmltree` 0.20.0, `slotmap` 1.1.1, `ttf-parser` 0.25.1, `ucd-trie` 0.1.8; `cargo tree -p hex -e normal --prefix none \| sort -u` lists 297 lines | `git diff Cargo.lock` in the spike worktree | 2026-12-05T22:40Z, load about 55 | recorded |
| R2 Targets | 8 targets build; `dist plan` | `dist plan` lists 8 archives (aarch64 and x86_64 for apple-darwin, pc-windows-msvc, unknown-linux-gnu, unknown-linux-musl); no new `-sys` crate: `cargo tree -p hex -e normal \| grep -- -sys` shows `inotify-sys` and `zstd-sys`, both already in the base. Cross builds: pending | `dist plan` and the `cargo tree` line in the spike worktree | 2026-12-05T22:47Z, load 33.6 | `dist plan` half PASS; cross builds not measured: stopped when R7 failed, so the 8 targets were never built |
| R3 Supply chain | deny; publish dates | `advisories ok, bans ok, licenses ok, sources ok`: 0 errors. Warnings: 13 `duplicate` entries (`base64`, `block-buffer`, `cpufeatures`, `crypto-common`, `digest`, `getrandom`, `hashbrown`, `r-efi`, `rand`, `rand_core`, `syn`, `windows-link`, `windows-sys`), none from a crate the engine adds (the lockfile diff adds 12 packages and bumps none). Publish dates: `anyhow` 2026-11-23, `core_maths` 2025-02-01, `fontconfig-parser` 2025-05-12, `fontdb` 2024-10-09, `json5` 2026-11-21, `libm` 2026-01-24, `memmap2` 2026-10-21, `mermaid-rs-renderer` 2026-07-06, `roxmltree` 2024-05-23, `slotmap` 2025-12-06, `ttf-parser` 2024-11-29, `ucd-trie` 2026-11-18; the youngest is 12 days before 2026-12-05. Licences: MIT, MIT OR Apache-2.0, Zlib (`slotmap`); all pass the current `deny.toml`, so nothing to allow in T11P2 | `cargo deny check advisories bans licenses sources`; `curl -A cargo-spike-check/1.0 https://crates.io/api/v1/crates/<name>/<version>` | 2026-12-05T22:46Z to 22:48Z, load 33.6 to 55 | PASS |
| R4 Determinism | geometry bytes, two processes; gnu against musl | gnu: 167 A ∪ B ∪ C files, each run twice in separate processes, whole stdout (IR line plus geometry line, or the error line) compared: 0 files differ. musl: not measured (needs the musl binary of R2, which was not built) | `python3 -I corpus_run.py <spike bin> <fixtures dir> <out>` (`worker --mode geometry`, two spawns per file) | 2026-12-05T23:08:45Z to 23:09:01Z, load 61.30 to 63.45 | gnu half PASS; musl half not measured |
| R5 No system fonts | `strace` of fixtures with non-ASCII labels | 5 fixtures (one per family, labels with umlauts, CJK, Cyrillic, Arabic, emoji), `--mode geometry` and `--mode ir`, `FONTCONFIG_FILE`, `FONTCONFIG_PATH`, `XDG_CACHE_HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_DATA_DIRS` and `HOME` pointing at a scratch tree holding a real TTF (`fontawesome-webfont.ttf`, twice): 0 font opens in 10 runs (each run touched 11 paths, all the binary and the loader); no `mmdr/` directory and no file created under the XDG, cache or working directories; stdout byte-identical to a run under `env -i` in all 10 pairs. The spike shadows labels to ASCII before layout (C-3515), so the geometry runs never hand non-ASCII text to the engine. Positive control: `--mode svg` (real labels, fast metrics) under the same trap opens `fonts.conf`, `trap.ttf`, `fontawesome-webfont.ttf` and `xdg/cache/mmdr/font-cache/<hash>.font` in all 5 families; a Python open of the TTF shows as 1 hit under the same filter | `strace -f -e trace=%file -o <log> <bin> __diagram-worker --mode geometry` (and `ir`) with the trap environment, then `env -i <bin> …`; `python3 -I r5.py`, `r5_ctl.py` | 2026-12-05T23:14:07Z, load 24.38 | PASS |
| R6 Reach | grep of the engine and its dependencies | 12 crates (the engine plus the 11 others it adds to `Cargo.lock`): 73 hits outside tests, none reachable from `parse_mermaid_strict` or `compute_layout` for the five release 1 kinds with `fast_text_metrics = true` and ASCII text. The only live path is the font path (`text_metrics` into `fontdb`, `fontconfig-parser`, `memmap2`), gated by `!(fast_text_metrics && text.is_ascii())`: with fast metrics alone, non-ASCII text still reaches it (R5 control), so the ASCII shadow is the real gate. Every hit and its evidence: appendix R6 | `python3 -I r6_grep.py` over `~/.cargo/registry/src/*/<crate>-<version>/` for the 12 crates, then reading the call graph | 2026-12-05T23:17Z, load about 24 | PASS |
| R7 Fidelity | A, B, C through the chain; 20 screenshots | render half: 161 of 167 produce geometry through preflight, parse, IR, layout and the reply checks = 96.41% (≥ 95%); 0 refused. The 6 failures are engine parse errors: `note/class-01`, `docs/class-01`, `docs/class-21`, `docs/class-22` (`<<interface>>` annotation, inside or outside a class body), `docs/sequence-07` (`()John` participant), `docs/sequence-14` (an undeclared participant while others are declared). Flag: the chain does not see silent mis-parses; a lower bound of 14 of the 161 are wrong (flowchart 3, sequence 2, class 5, er 4; appendix R10), so the faithful rate is at most 147 of 167 = 88.02%. Screenshots: 20 diagrams, 18 match and 2 mismatch (§ R7 screenshot review, first engine). | `python3 -I corpus_run.py` (the R4 run), plus `flow_count.py`, `odd_ids.py`, `r10.py` for the flag | 2026-12-05T23:08:45Z to 23:20Z, load 61 to 24 | **FAIL**: render half 96.41% (pass) but the screenshot review is 18 of 20 (two silent parser drops), the faithful rate is at most 88.02%, and the chain misses four sequence forms |
| R8 Repository | every diagram of A | 37 of 37 `repo` files produce geometry (100%). One of them is wrong without an error: `repo/agents-adrs-adr-0009-system-design-351.mmd` loses 3 edges (`V2 --> G`, `RR --> W`, `FL --> WF`, each chained after a labelled edge) and gets two nodes with ids `V2[Re-verify` and `RR[Rerun`. Mermaid accepts it (R9), so it is an engine fault, not a T11P6 fix item | `python3 -I corpus_run.py`; `flow_count.py` | 2026-12-05T23:08:45Z to 23:19Z, load 61 to 24 | PASS as worded (no file without geometry); the wrong file is an open finding that the row's chain does not catch |
| R9 Oracle | `mermaid.parse` 12.4.1 | all 167 A ∪ B ∪ C fixtures parsed in `mermaid.parse` 12.4.1 (jsdom 31.0.1, node v26.13.1) in a scratch npm directory outside the repository (step T11P1.1, commit `bc9a017`): 0 dropped. A negative control of two broken sources was rejected, so the pass is real. Load at the time was not recorded. The result belongs to the corpus, not to an engine, so it holds for `merman` too | `npm install --save-exact mermaid@12.4.1 jsdom`, then `node scripts/oracle.mjs candidates.json <fixtures dir> oracle.json` (shapes in `MANIFEST.toml`) | step T11P1.1; load not recorded | PASS (corpus; engine-independent) |
| R10 Geometry | per-family items | every item has a definite answer for all 5 families (appendix R10). Short form: ordinals dense in all 161 laid-out files, geometry equals IR in counts and endpoints; `PathKind::Polyline` for all five (waypoints, 2 to 18 points); heads from the IR edge (layout bool equals IR bool on every edge, layout kind fields are `None` for `-->`); groups matched by member list, depth derived; class and ER rows derivable from `label.lines` (the `---` line is a row); sequence lifelines 56 of 56, activations 5 of 5, frames 11 of 11 with dividers equal to sections minus 1; `fa:` is plain label text, `icon` false; `Graph: Debug` exists, second line should not be `{:?}`. **Edge order equals source does not hold unconditionally:** sequence drops `-x`, `--x`, `-)`, `--)` messages silently (IR edge list shorter than the source; `docs/sequence-01` and `docs/sequence-06` use them), flowchart drops edges chained after a labelled or dotted or `--x`/`--o` edge and the invisible `~~~` link (3 of 79 files). State and ER: equal in 19 of 19 each; class: equal where the relation parses (5 of 21 files carry a mis-parsed node) | `python3 -I r10.py`, `r10b.py`, `r10_debug.py`, `seq_forms.py`, `seq_forms2.py`, `flow_forms.py`, `flow_count.py`, `odd_ids.py`; source reading of `parser.rs` and `render.rs` | 2026-12-05T23:10Z to 23:21Z, load 63 to 120 | **partial** (first engine): every item has a definite answer, but "edge order equals source" is unsettled as worded for sequence (`-x`, `--x`, `-)`, `--)` dropped silently) and conditional for flowchart (edges chained after a labelled edge are dropped); it needs an own count check (appendix R10) |
| R11 Column mapping | width of `0` in layout units; `1ch` at 13 px mono | engine: one `0` is 8.582 layout units (font size 15.325 times 0.56). Chromium 159.0.8154.6 in the pinned Playwright image v1.65.2-noble (digest `sha256:d25b33f3…71d2e5`): `1ch` of the 13 px mono font is 7.796875 CSS px (`getBoundingClientRect` of a `width:1ch` element; 7.8015625 from a 40-`0` run); resolved font Liberation Mono. Scale about 0.909 CSS px per layout unit. The scale is a measured number, not yet a mapping rule; Firefox and WebKit not measured | `hex __diagram-worker --mode column`; a Playwright page measuring a `width:1ch` element and a 40-`0` run | 2026-12-05T22:50Z (engine), 2026-12-06 (Chromium) | partial: both halves measured, the mapping rule not derived (stopped at double fail) |
| R12 Time | CPU p95 per family and at the caps | **Corpus** (20 runs per diagram, one process per run; CPU = child user+system; pooled p95 over the runs of the family's diagrams; limit 250 ms): flowchart 79 diagrams, p50 13.9 ms, **p95 596.3 ms** (worst `repo/agents-plans-plan-hex-web-console-t7-gate-487.mmd`, p95 944.3 ms), FAIL; state 19, p50 5.3, p95 40.6 (worst `repo/agents-adrs-adr-0013-system-design-793.mmd` 60.5), PASS; class 21 laid out (4 more fail to parse, see R7), p50 4.8, p95 7.9 (worst `docs/class-10.mmd` 8.7), PASS; ER 19, p50 6.5, p95 11.4 (worst `docs/er-17.mmd` 12.7), PASS; sequence 23 laid out (2 more fail to parse, see R7), p50 4.0, p95 5.5 (worst `docs/sequence-10.mmd` 5.8), PASS. **Synthetic at the caps** (20 runs, CPU p95, limit 2,000 ms): flowchart flat 100 nodes 200 edges **4,614.6 ms** FAIL; flowchart 3 levels 30 groups **2,479.8 ms** FAIL; flowchart long labels (about 150 B node labels, 70 B edge labels) **3,216.4 ms** FAIL; sequence 20 participants 150 messages with 5 loop and 5 nested alt frames 85.9 ms PASS; state 100 nodes (incl. 4 synthetic start/end) 200 transitions 1 composite 1,077.8 ms PASS; class 100 classes 200 relations (50 members in one) 589.7 ms PASS; ER 100 entities 200 relations (50 attributes in one) 1,684.9 ms PASS. Every synthetic parsed whole: IR and geometry counts equal the generated counts (nodes, edges, groups), the engine dropped nothing. Flowchart tune: not tried, engine already failed R7 (silent parser drops) and this binary has no `FlowchartLayoutConfig` flag, so no rebuild. Wall clock beside CPU (not the decision): flowchart p50 56.7 ms, p95 787.6 ms; synthetic flowchart wall p95 2,809.6 to 8,572.2 ms; other families wall p95 14.8 to 41.0 ms; synthetic non-flowchart wall p95 86.1 to 2,093.2 ms. Load during the run 31.7 to 68.3 (no quiet window; CPU is not affected by load the way wall is, though cache sharing still inflates it somewhat) | `python3 -I r12_gen.py <syn-dir>` then `python3 -I r12_run.py <spike bin> <fixtures dir> <syn-dir> <out.json> 20` (`__diagram-worker --mode geometry`, one job per process; scripts in the orchestrator scratchpad `t11p1/r12/`, binary-agnostic) | 2026-12-05T23:26:24Z to 23:35:37Z (553 s), `/proc/loadavg` 33.73 at start, 37.15 at end | FAIL for flowchart (corpus p95 596.3 ms over 250 ms; all three synthetics over 2 s, so the cap-lowering clause also applies: the largest flowchart size that passes is not measured here); PASS for sequence, state, class, ER. Decision per the row: flowchart route E (T11P11) and the engine keeps the other four, unless the tune of this row is tried. An R12 flowchart fail alone selects route E (T11P11) and is not a ladder trigger; R7 was the first engine's only step-2 trigger |
| R13 Worker | spawn p95 of an empty job; largest reply | spawn of `__diagram-worker --mode empty`, empty stdin, environment empty, 100 runs, no quiet window: child CPU (user plus system, `getrusage(RUSAGE_CHILDREN)` delta per spawn) p50 3.03 ms, **p95 3.58 ms**, max 4.17 ms; second pass p95 3.34 ms; `/bin/true` control p95 0.89 ms. Wall clock beside it (not the decision): p95 25.58 ms and 8.60 ms (two passes), max 45.16 ms, load 24. Mode: one process per job (p95 ≤ 20 ms). Reply size: largest `--mode geometry` output of A ∪ B ∪ C is 34,859 B (IR line plus geometry line, `repo/agents-plans-plan-hex-web-console-t7-gate-487.mmd`), 0.83% of 4,194,304 B | `python3 -I r13.py <spike bin> 100`; sizes from `corpus_run.py` | 2026-12-05T23:15:52Z to 23:15:54Z, load 24.19 (`/proc/loadavg` first field, updated every 5 s) | PASS |

**Verdict, first engine:** R7 FAIL (fidelity), R12 FAIL for flowchart (route E, not a ladder trigger); R1, R3, R5, R6, R8, R9, R13 PASS, R4 passes on gnu, R10 **partial** (edge order equals source is unsettled for sequence and conditional for flowchart); R2 (cross builds) and R4 (musl) not measured. R7 is the only trigger of ladder step 2.

### R7 screenshot review, first engine (`mermaid-rs-renderer` 0.3.1)

20 diagrams: 5 `repo`, 4 `note` and 11 `docs` (by family: 6 flowchart, 4 sequence, 4 state, 3 class, 3 ER). Selection rule: at least 3 per family, every non-flowchart family represented, at least 4 from the `repo` set (which holds only flowchart and one state diagram), the rest from `note` and `docs`, preferring varied features (subgraphs, decisions, labelled edges, sequence frames, notes and activations, composite states, class multiplicity, ER cardinalities), and only files that render. One `standard`-class reviewer, independent of the measuring worker, compared every IR row with screenshots of the engine's own SVG taken at device scale 1 in the pinned Playwright image `mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5` (v1.65.2-noble): nodes or participants, edges or messages, groups, frames, notes and activations. 342 IR rows checked. **18 match, 2 mismatch: FAIL.**

| Diagram | Family | Rows | Result |
|---|---|---|---|
| `repo/agents-adrs-adr-0009-system-design-351` | flowchart | 68 | mismatch: `A -->\|yes\| B[Re verify] --> C` gives a node `B[Re` and loses the chained edge; 3 edges lost (`V2 --> G`, `RR --> W`, `FL --> WF`), 3 nodes mislabelled (`V2[Re-verify`, `RR[Rerun`, `FL`), 2 edges point at the wrong node |
| `docs/er-10` | er | 6 | mismatch: the relation written in cardinality words (`MANUFACTURER only one to zero or more CAR : makes`) becomes a junk entity; entity `MANUFACTURER` and the edge are missing |
| the other 18 (`repo` flowchart 437, hex-loop 638, adr0011 535, state adr0013 793; `note` flowchart, sequence, state, er; `docs` flowchart-04, sequence-02, -16, -24, state-02, -13, class-09, -19, -23, er-01) | all five | 5 to 43 | match; cosmetic faults only (label clipping and overlap, small crow's foot glyphs, attribute types not drawn) |

Both mismatches are silent parser drops, not layout faults. One more observation, not counted as a mismatch: in `repo/agents-adrs-adr-0013-system-design-793` the IR is complete but the picture is unreadable (nodes stacked in one column, labels overlapping), and one edge label is cut at its `;`. Together with the corpus findings in the R7 row (faithful rate at most 147 of 167, sequence `-x`, `--x`, `-)`, `--)` dropped silently) R7 is FAIL for this engine, which is ladder step 2.

## Ladder step 2: `merman` 0.11.0

Same plan rows, repeated on the second engine. The spike code (branch `spike/t11p1-merman`) is discarded, like the first engine's. Dependency: `merman = { version = "=0.11.0", default-features = false, features = ["diagram-flowchart", "diagram-sequence", "diagram-state", "diagram-class", "diagram-er", "svg"] }`. The `svg` feature is required because layout lives only in the non-optional `merman-render` crate; there is no `layout-cytoscape` or `layout-elk`, and no font crate is enabled (font crates live in `merman-export`, which is off). The lockfile gains 58 packages; `cargo tree -p hex -e normal --target all` goes from 288 to 366 crates (78 added, 0 removed).

Engine input is source text only (all typed layout functions are `pub(crate)`), so the spike builds a shadow Mermaid source from the IR (ordinal ids, ASCII labels) and calls `Renderer::render(RenderRequest::layout_json(…))` with `SvgEnvironment::deterministic()` (a pure table text measurer, no system fonts). Edge `points` in the layout JSON are dagre waypoints that merman draws as a basis B-spline.

Host load 28 to 50 during the runs, same shared host as above.

| Row | Value | Command | UTC and load | Verdict |
|---|---|---|---|---|
| R1 Binary | base 16,689,920 B. Default profile: 32,557,832 B, delta +15,867,912 B. After the plan's one tune (`opt-level = "s"` on 38 merman and dependency crates): 29,487,608 B, delta +12,797,688 B. Limit 4,766,254 B | `stat -c %s` on `target/dist/hex` after `cargo build -p hex --profile dist --locked` | untuned 2026-12-05T23:56Z, load 28; tuned 2026-12-06T00:01Z, load 34 | **FAIL** (tuned delta is 2.7 times the limit) |
| R2 Targets | not measured: stopped at double fail. `dist plan` lists 8 targets and the added list holds no new `-sys` crate | `dist plan`; `cargo tree -p hex -e normal \| grep -- -sys` | | not measured (cross builds) |
| R3 Supply chain | `cargo deny check advisories bans licenses sources` exits 4: advisories, bans, sources ok; **licences: 3 errors, all MPL-2.0**: `cssparser` 0.38.0, `cssparser-macros` 0.7.1, `dtoa-short` 0.3.5. MPL-2.0 is not in the plan's permissive list (MIT, Apache-2.0, Zlib, ISC, BSD, Unicode), so it falls under "otherwise ladder step 2". `cssparser` is a non-optional dependency of both `merman-core` and `merman-render` 0.11.0 (crates.io dependency lists), so no feature choice removes it. Licences of the 78 added crates: 36 MIT OR Apache-2.0, 18 Unicode-3.0, 12 MIT, 6 Apache-2.0 OR MIT, 3 MPL-2.0, 1 MIT/Apache-2.0, 1 Apache-2.0, 1 Apache-2.0 OR BSL-1.0; no EPL-2.0 crate. Youngest added crate `ryu-js` 1.0.4, 2026-11-22; the `merman` family 2026-11-21 | `cargo deny check advisories bans licenses sources`; `cargo tree`; `curl -A cargo-spike-check/1.0 https://crates.io/api/v1/crates/<name>/<version>` | 2026-12-05T23:49Z, load 29 | **FAIL** (licence) |
| R4 Determinism | not measured: stopped at double fail | | | not measured |
| R5 No system fonts | not measured: stopped at double fail. Incidental: text measurement is a deterministic table measurer and the font crates are not in the build | | | not measured |
| R6 Reach | not measured: stopped at double fail | | | not measured |
| R7 Fidelity | not measured as a row: stopped at double fail. Correctness pass (not the row): 162 of 167 fixtures give IR and geometry; the 5 misses are explicit `unsupported` errors, none silent: `docs/class-13` and `class-14` (lollipop interface `bar ()-- foo`), `docs/er-17` and `er-18` (ER relation to a subgraph), `docs/state-15` (concurrent state regions `--`). Geometry per family: class 23 of 25, er 17 of 19, flowchart 79 of 79, sequence 25 of 25, state 18 of 19. Hand checks all correct: the `adr_0009` chain (29 nodes, 41 edges, equal to the source), `docs/er-10` (4 entities, 3 relations, word-form cardinality kept), `<<interface>>` (5 files, annotation kept), `-x` and `--x` messages (kept, cross head), implicit participants (`docs/sequence-14`); `docs/sequence-07` keeps its 3 messages but drops the `()` decoration. Screenshot review: not run | debug spike worker, `--mode ir` and `--mode geometry` over the 167 files (`sweep.py`) | 2026-12-05 to 2026-12-06, load 28 to 50 | not measured |
| R8 Repository | not measured: stopped at double fail (the `adr_0009` fence is correct in the correctness pass) | | | not measured |
| R9 Oracle | the corpus result of the first engine's row applies unchanged: all 167 fixtures parse in `mermaid.parse` 12.4.1, 0 dropped (engine-independent) | see the first engine's R9 row | step T11P1.1 | PASS (corpus) |
| R10 Geometry | not measured: stopped at double fail. Incidental: edge `points` are basis B-spline control points, so `PathKind` would be a cubic basis, not a polyline; sequence edges are straight 2-point lines; node `x`, `y` are centres | layout JSON `/layout/<Family>/edges[].points` | | not measured |
| R11 Column mapping | engine side only, incidental: slope 7.84 px per `0` column (node width 152.0 for 1 and 10 zeros because of the minimum width, 188.8 for 20, 267.2 for 30, 345.6 for 40); flowchart and state labels wrap at 200 px unless the shadow source prepends a `wrappingWidth` init directive | `__diagram-worker --mode column` | | not measured as a row |
| R12 Time | not measured: stopped at double fail | | | not measured |
| R13 Worker | not measured: stopped at double fail | | | not measured |

Ladder state after both engines: the first fails R7 (and R12 for flowchart), the second fails R1 and R3. That is a double fail, ladder step 3.

## Verdict

**Verdict: FAIL.** The plan's rule (`PASS` when R1 to R10 pass and R12 passes for sequence, state, class and ER) is not met by either engine, and the ladder has no step after `merman`.

| Engine | R1 | R3 | R7 | R10 | R12 | Outcome |
|---|---|---|---|---|---|---|
| `mermaid-rs-renderer` 0.3.1 | PASS (+3,414,936 B) | PASS | FAIL (18 of 20, at most 147 of 167 faithful) | partial (edge order equals source unsettled for sequence, conditional for flowchart) | FAIL for flowchart (p95 596.3 ms; synthetics over 2 s; route E on its own, not a ladder trigger), PASS for the other four | ladder step 2 (R7 is the only trigger) |
| `merman` 0.11.0 | FAIL (+12,797,688 B tuned, +15,867,912 B untuned) | FAIL (3 MPL-2.0 crates) | not measured | not measured | not measured | double fail, ladder step 3 |

R9 (oracle) is PASS for the corpus (167 of 167 accepted by `mermaid.parse` 12.4.1) and holds for both engines.

### C-001 verdict table

The table `plan_hex_web_console_t11_diagrams.md` C-001 names. A value that was not measured says so; no row reads as a pass.

| Item | Value |
|---|---|
| Verdict | **FAIL** |
| Engine crate and version | none. Tried: `mermaid-rs-renderer` 0.3.1, `merman` 0.11.0 |
| In-tree delta | first engine +3,414,936 B (limit 4,766,254 B, within it, but the engine failed R7 and R12); `merman` +12,797,688 B tuned, +15,867,912 B untuned (over the limit) |
| R9 oracle | PASS: 167 of 167 A ∪ B ∪ C fixtures accepted by `mermaid.parse` 12.4.1, 0 dropped, negative control rejected; engine-independent |
| Allowance | none granted (the first engine's delta × 1.1 is 3,756,430 B, under the 5,242,880 B ceiling, but no allowance applies to an engine that fails) |
| R1 profile tune | first engine: none applied, none needed. `merman`: `opt-level = "s"` on 38 crates, applied and not enough |
| `PathKind` | first engine: `Polyline` (edge `points` are waypoints, 2 to 18 points). `merman`: would be cubic-basis controls (dagre waypoints drawn as a basis B-spline, not through-points); not built |
| Arrowhead source | first engine: the parsed arrow on the IR edge (`arrow_start`, `arrow_end`, `*_kind`, `*_decoration`), not the layout. `merman`: not measured |
| Serialisation for the ASCII second line | first engine: `Graph` derives `Debug`, not `Serialize`; `{:?}` is a partial ASCII check (misses U+0301 and U+200D) and is not stable across processes (`HashMap` fields), so never a cache or determinism input; walk the built graph's string slots and call `str::is_ascii`. `merman`: not applicable, the engine input is a source string, so the ASCII check runs on the shadow source |
| Flowchart route | first engine: would be route E by R12 (flowchart CPU p95 596.3 ms against 250 ms). `merman`: not measured |
| Worker mode | first engine: one process per job (child CPU p95 3.58 ms, limit 20 ms). `merman`: not measured |
| Lowered caps | none. The first engine's largest reply is 34,859 B of 4,194,304 B; its flowchart synthetics at the caps took 2.5 to 4.6 s CPU, the largest passing flowchart size was not measured |

### Upstream issues to file

Nothing is filed by this step; each item is for the owner or a later step to file with a minimal reproduction.

`mermaid-rs-renderer` 0.3.1:

1. Flowchart: an edge chained after a labelled edge loses the chain and mis-tokenises a bracket label that contains a space: `A -->|yes| B[Re verify] --> C` gives a node `B[Re` and drops the second edge (repository fence `adr_0009`, line 351; also `A -- t --> B --> C`).
2. ER: a relation written in cardinality words (`MANUFACTURER only one to zero or more CAR : makes`) becomes a junk entity and no edge (`docs/er-10`).
3. Sequence: `-x`, `--x`, `-)` and `--)` messages are silently dropped, with no error and no edge (`docs/sequence-01`, `docs/sequence-06`).
4. Class: a standalone `<<interface>>` statement is rejected with a parse error, inside or outside a class body (`note/class-01`, `docs/class-01`, `-21`, `-22`).
5. Sequence: an undeclared participant after declared ones is a parse error (`docs/sequence-14`); Mermaid accepts it.
6. Flowchart layout time: CPU p95 596.3 ms on the corpus and 2.5 to 4.6 s at 100 nodes and 200 edges.

`merman` 0.11.0:

1. Binary size: `merman-render` and its dependencies add 12.8 to 15.9 MB to a stripped release binary with only the five diagram features and `svg` on; layout lives only in non-optional `merman-render`, so no feature removes it.
2. Licence: `cssparser` (MPL-2.0) is a non-optional dependency of `merman-core` and `merman-render`, and brings `cssparser-macros` and `dtoa-short` (also MPL-2.0).

### Consequence

- **Ladder step 3.** The note records `FAIL`; the T11 plan's Execution Log records the double fail.
- **`adr_0035` C-3524** (a decision without a layout engine) becomes the path only by a dated amendment, written through `/hex-architect`; T11 is re-planned from it.
- **Every later T11 pipeline is `blocked`:** C-001 forbids starting one before the verdict reads `PASS`, and the table above is the only carrier of the engine values.
- `hex-diagram` ships in the release after T8's (plan § Order).
- Not tested, for the amendment to weigh: whether MPL-2.0 would be admitted to `deny.toml`, and whether the first engine's silent drops are fixed upstream.

### Commands to re-run

The scripts live in scratch directories (the session scratchpad `t11p1/` and `.git/hex/scratch/plan-hex-web-console-t11-diagrams/T11P1.3/`), which are not durable. Each job is one line so it can be re-written.

- **Builds:** `cargo build -p hex --profile dist --locked -j 4` under `nice -n 10`, one at a time, then `stat -c %s target/dist/hex` (R1); base is commit `e5f52eb`. `merman` tune: `[profile.dist.package.<crate>] opt-level = "s"` for the merman and dependency crates.
- **`corpus_run.py <bin> <fixtures dir> <out>`:** runs `__diagram-worker --mode geometry` twice per fixture in separate processes, compares the whole stdout (R4) and counts files that lay out (R7, R8).
- **`flow_count.py`, `flow_forms.py`, `odd_ids.py`, `r10.py`, `r10b.py`, `r10_debug.py`, `seq_forms.py`, `seq_forms2.py`:** count source edges and messages against IR edges, probe single constructs, and list node ids that look like parse debris (R7, R10).
- **`r5.py`, `r5_ctl.py`:** run the worker under `strace -f -e trace=%file` with a trap environment holding a real TTF and compare against `env -i`; the control runs `--mode svg` to prove the trap sees opens (R5).
- **`r6_grep.py`:** greps `env::`, `fs::`, `Command`, `TcpStream`, `UdpSocket`, `net::` in the engine and dependency sources under `~/.cargo/registry/src` (R6).
- **`r12_gen.py`, `r12_run.py <bin> <fixtures> <syn dir> <out.json> 20`:** generate the synthetic diagrams at the caps and time 20 one-process runs of each, reporting child CPU p95 per family (R12).
- **`r13.py <bin> 100`:** spawns `__diagram-worker --mode empty` 100 times and reports child CPU and wall p50, p95 and max (R13).
- **R7 review:** `build.py` writes the engine SVG, IR and geometry for 20 picked diagrams and a review table; `shots.mjs` screenshots each SVG at device scale 1 inside the pinned Playwright image; `probe.py`, `probe2.py`, `list.py` choose the 20 from the corpus.
- **R11 Chromium:** `r11.mjs` with `r11.html` in the pinned Playwright image (v1.65.2-noble) reads `getBoundingClientRect` of a `width:1ch` element and a 40-`0` run in the 13 px mono font; engine side `__diagram-worker --mode column`.
- **`merman` rows:** `r3.py <worktree> <base worktree> <out>` lists added crates, licences and publish dates from `cargo tree -p hex -e normal --prefix none --format '{p}' --target all`; `sweep.py <bin> <out>` runs `--mode ir` and `--mode geometry` over the 167 fixtures; supply chain is `cargo deny check advisories bans licenses sources`.
- **Quiet-window watch:** a loop sampling `/proc/loadavg` once a minute and logging the 1-minute value.

## Engine API used (first engine; for the T11P2 re-plan and the later rows)

For `merman` the API is in § Ladder step 2. All paths are in crate `mermaid_rs_renderer` (re-exported at the root unless noted).

- **Parse:** `parse_mermaid_strict(&str) -> Result<ParseOutput, ParseError>`; `ParseOutput { graph: ir::Graph, init_config: Option<serde_json::Value> }`. `ParseError` is `#[non_exhaustive]` with `line` for `UnexpectedToken`, `InvalidDirective`, `UnknownParticipant` and `UnclosedSubgraph { opened_at }` (used for the worker's `line`).
- **Layout:** `compute_layout(&Graph, &Theme, &LayoutConfig) -> Layout` (`Theme::modern()`); `Layout { kind, nodes: BTreeMap<String, NodeLayout>, edges: Vec<EdgeLayout>, subgraphs: Vec<SubgraphLayout>, width, height, diagram: layout::DiagramData }`.
- **Config:** `LayoutConfig` with `pub fast_text_metrics: bool` (default `false`); `max_label_width_chars: usize` (default 22, the spike sets 40).
- **Geometry sources:** `NodeLayout { id, x, y, width, height, label: TextBlock { lines, width, height }, shape: ir::NodeShape, hidden, anchor_subgraph }`; `EdgeLayout { from, to, points: Vec<(f32, f32)>, label_anchor, arrow_start, arrow_end, arrow_start_kind, arrow_end_kind, start_decoration, end_decoration, style }`; `SubgraphLayout { label, nodes: Vec<String>, x, y, width, height }` (no id); sequence data in `DiagramData::Sequence(SequenceData { lifelines, footboxes, boxes, frames, notes, activations, numbers })`, state notes in `DiagramData::Graph { state_notes }`.
- **Own SVG:** `render_svg(&Layout, &Theme, &LayoutConfig) -> String`.
- **Input graph:** `ir::Graph::new()` plus `ensure_node(id, Option<label>, Option<NodeShape>)`; `Graph.edges` is a plain `Vec<ir::Edge>` with public fields, so the choke point can build it from scratch. `Graph` derives `Debug` (and `Clone`), not `Serialize`.
- **Preflight behaviour seen:** `click` after a flowchart header is refused (`{"kind":"refused","line":2,…}`); `<br>` is rewritten in IR labels because the engine knows only the lowercase `<br>` and `<br/>` forms. Layout nodes are a string-sorted `BTreeMap`, so ordinals are parsed from the id; `SubgraphLayout` has no id, so groups are matched by member list.

## Not measured

R2 cross builds (all 8 targets), R4 musl half and R12 outside a quiet window were not measured on the first engine, and every `merman` row except R1, R3, R9 (corpus, engine-independent) and the correctness pass was not measured: the gate stopped at the double fail. The spike code is discarded; the spike binaries and the scripts were in scratch directories that are not durable.

## Appendix R6: reach, every hit

Engine features with `default-features = false`: `cli` (`clap`) and `png` (`resvg`, `usvg`) are off. Searched: `env::`, `fs::`, `Command`, `TcpStream`, `UdpSocket`, `net::`, outside `tests/`, `benches/`, `examples/` and `mod tests` blocks. No hit for `TcpStream`, `UdpSocket` or `net::` in any of the 12 crates; `Command` only in `anyhow`'s `build.rs`.

| Crate and hit | Evidence of unreachability from `parse_mermaid_strict` and `compute_layout` (fast metrics, ASCII shadow) |
|---|---|
| engine `src/cli.rs:324` `read_input` (`fs::read_to_string`) | `lib.rs:91-92` `#[cfg(feature = "cli")] pub mod cli`; the feature is off, the module is not compiled |
| engine `src/config.rs:1525` `load_config_with_theme` | public; callers: `load_config` (`config.rs:1497`), `cli.rs:149`. Neither `parse_mermaid_strict` nor `compute_layout` calls a loader; the console builds its `LayoutConfig` in code |
| engine `src/layout_dump.rs:4` `File`, `:154` `File::create` | `write_layout_dump`: callers `cli.rs:209` and `:293` only |
| engine `src/render.rs:5805` `write_output_svg` (`fs::write`) | callers `cli.rs:225` and `:299` only; the worker never calls `render_svg` (spike `--mode svg` does, for review) |
| engine `src/text_metrics.rs:136-139` (cache write), `:276-278` (`XDG_CACHE_HOME`, `HOME`), `:293-294` (cache read) | the font path: `load_face` (line 66, also `db.load_system_fonts()` at line 72) from `TextMeasurer::measure` from `measure_text_width` and `average_char_width`. Callers: `layout/text.rs:421` (`text_width`, skipped when `fast_metrics && text.is_ascii()`), `layout/text.rs:448` (`average_char_width`, skipped when `fast_metrics`), `layout/c4.rs:736` (same ASCII guard, C4 only), `layout/pie.rs:194` (no guard, Pie only), `render.rs:3099, 3212, 3656, 5307, 5546, 5655` (`render_svg` only). Every `text.rs` entry reads `config.fast_text_metrics`. The console reaches layout for flowchart, class, state, sequence and ER only (spike `kind_name`, `input::build`) with ASCII text, so no caller runs. Proven by R5 (0 opens) and its control (the same engine opens the TTF and `mmdr/font-cache` when real labels reach it) |
| `fontdb` 0.23.0 `src/lib.rs:268, 289, 312-346, 361, 404-447, 490-512, 756, 907, 913` (`fs`, `env`: `HOME`, `FONTCONFIG_FILE`, `XDG_CONFIG_HOME`, `SYSTEMROOT`, `USERPROFILE`) | the engine's only use is `Database::load_system_fonts`, `query` and `with_face_data` inside `text_metrics.rs` (rows above); nothing else calls `fontdb` |
| `fontconfig-parser` 0.5.8 `types/dir.rs:71-76, 146`, `types/document.rs:38, 47, 98, 105` | called only by `fontdb::load_fontconfig` (`lib.rs:507-512`) from `load_system_fonts` |
| `memmap2` 0.9.12 `lib.rs:72`, `stub.rs:1`, `unix.rs:1`, `windows.rs:4` (`use std::fs::File`) | a type import; the map call is made only by `fontdb` `load_font_file_impl` and `with_data` (`lib.rs:268, 913`), same path. `test/map.rs` hits are test code |
| `anyhow` 1.0.105 `build.rs:9-187` (`Command`, `env`, `fs`) | build script: runs at compile time on the build host, absent from the binary |
| `libm` 0.2.16 `build.rs:13`, `configure.rs:27-55` | build script, same reason. `src/math/support/mod.rs:18` `pub use env::{…}` is libm's own floating-point `env` module, not `std::env` |
| `core_maths`, `json5`, `roxmltree`, `slotmap`, `ttf-parser`, `ucd-trie` | 0 hits |

Not grepped: the engine's other dependencies (`regex`, `once_cell`, `serde`, `serde_json`, `thiserror`) already in the base lockfile, outside the row's scope ("every crate it adds").

## Appendix R10: geometry items by family

All counts over the 161 A ∪ B ∪ C files that lay out (flowchart 79, sequence 23, state 19, class 21, ER 19).

| Item | flowchart | sequence | state | class | ER |
|---|---|---|---|---|---|
| Node ordinals | `Graph.node_order` (first appearance); layout ids `n<k>`, dense 0..n-1 in every file; `Layout.nodes` is a string-sorted `BTreeMap`, so ordinals are parsed from the id | participants, ids `p<k>`, dense, order of declaration or first message | same as flowchart; start and end nodes `__start_<scope>__`, `__end_<scope>__` (23 and 13), typed by prefix | same as flowchart; one node per class | same as flowchart; one node per entity |
| Edge ordinals | `layout.edges` has the length and order of `graph.edges` (0 mismatches) | same | same | same | same |
| Edge order equals source | holds for 76 of 79; fails in 3: `repo/…adr-0009-…-351` (3 edges lost), `docs/flowchart-28` (`~~~`, 0 edges), `docs/flowchart-29` (chain with text labels, 1 of 2) | **does not hold**: `-x`, `--x`, `-)`, `--)` messages vanish (below) | holds, 96 of 96 edges, 19 of 19 files | holds where the relation parses; 5 files carry a mis-parsed node (`class-03` label syntax, `class-12` `<\|--\|>`, `class-13` and `class-14` lollipop `--()`, `class-20` inline `<<interface>>`) | holds, 30 of 30 edges, 19 of 19 files |
| `PathKind` | Polyline: `render_svg` draws `M … L …` over `edge.points`, rounded corners (`rounded_polyline_path`, radius 10) are presentation; 2 to 18 points | Polyline, 2 to 4 points | Polyline, 2 to 9 | Polyline, 2 to 4 | Polyline, 2 points |
| Arrowhead source | IR edge: `arrow_start`, `arrow_end`, `arrow_*_kind`, `*_decoration` (`Circle`, `Cross` present); layout `arrow_end` bool equals IR on 461 of 461 edges, layout kinds are `None` for `-->` | IR: all recognised forms are `arrow_end` true, kind `None`; dotted by `style` | IR: `arrow_end` true on 96 of 96 | IR: `ClassDependency`, `OpenTriangle` as kinds; `Diamond`, `DiamondFilled` as decorations; `..` is `style` Dotted | IR: decorations `CrowsFootOne`, `CrowsFootZeroOne`, `CrowsFootMany`, `CrowsFootZeroMany` on each end; `..` is `style` Dotted; no arrow bool |
| Subgraph membership | `Subgraph { id: Option, label, nodes }` in the IR (id `None` for title-only groups: 4 groups in 2 files); layout `SubgraphLayout` has `nodes` but no id, in a different order, matched by member list; nesting is not stored, depth is derived from member-set inclusion (max 2, 5 nested groups); no two groups share a member set in the corpus; a node claimed by two groups stays in the first, the second group is empty in the IR and absent from the layout; an edge that names a group id creates a plain node with the same id | none | composite states are groups (14), ids set | none | none (`er-15`, `er-16` carry `subgraph`, which the engine reads as an entity named `subgraph …`) |
| Class and ER rows | n/a | n/a | n/a | node label lines: name, `---`, members; `NodeLayout.label.lines.len()` is the row count including the rule row; node `h` is not rows times a line height (class: 4 lines in 95.4, 1 line in 91), so row height is the emitter's uniform split | label lines: name, `---`, attributes (`type name KEYS`); row count 4 for a 2 attribute entity, `h` 124.4 |
| Sequence lifelines, frames, activations | n/a | `DiagramData::Sequence`: lifelines 56 of 56 (one per participant); frames 11 of 11, same order and kind as the IR, `label_box` and `dividers` (count equals sections minus 1 in 11 of 11); activations: IR entries carry the edge index, geometry holds one rectangle per Activate/Deactivate pair with `depth` (5 of 5); notes 5 of 5 (rectangle only, text from the IR by index); `boxes` not exercised by the corpus | n/a | n/a | n/a |
| State notes | n/a | n/a | `DiagramData::Graph { state_notes }`, 1 of 1 | n/a | n/a |
| `fa:` | arrives as plain label text (`a["fa:fa-user Bob"]` gives the label `fa:fa-user Bob`, `icon` false), also in a group title | same (text) | same | same | same |

`Graph: Debug`: exists (`Graph` derives `Debug`, not `Serialize`). `{:?}` is a partial ASCII check: it printed `real_is_ascii: true` for a real label holding `e` plus U+0301 and for one holding U+200D, because `Debug` escapes grapheme-extend and format characters as `\u{…}`; precomposed umlauts, CJK and emoji print as themselves (false, as wanted). Its text is also not stable across processes (`HashMap` fields: 3 runs of one 14-node diagram gave 3 byte strings that were not all equal), so it must never be a cache or determinism input. Recommended second line: walk the built `Graph`'s string slots (node labels, edge labels, subgraph titles, sequence and state notes) and call `str::is_ascii`; the `Ascii` newtype of C-3515 already covers the first line.

### The dropped sequence messages

- **Dropped forms.** `parse_sequence_message` (`parser.rs:1183`) recognises `->`, `-->`, `->>`, `-->>` (with a `+` or `-` activation suffix) and the `<-`, `<--` forms; a line that matches none is skipped with no error (`parser.rs:5229` has no `else`). Tested one message per source, participants declared, with and without spaces around the arrow, with and without a label: `A-xB`, `A--xB`, `A -x B`, `A --x B`, `A-)B`, `A--)B`, `A -) B`, `A --) B` all give 0 edges and no error. `A<<->>B` and `A<<-->>B` give a parse error (`unknown participant 'A<<'`), so they are visible.
- **Wrong, not dropped.** `A-xB: a->b` (a message with an ordinary arrow in its label) creates two phantom participants `A-xB: a` and `b` and one edge, with no error. `A->>B: a-xb` is correct (1 edge).
- **The IR loses the message.** A sequence with 3 messages, one of them `B--xA`, gives 2 IR edges. Frame, note and activation indices count kept edges, so they stay internally consistent but point at different messages than the source; autonumber would renumber.
- **Corpus use.** Two files of C: `docs/sequence-06` (`Alice-xCarl: We are too many`, source 6 messages, IR 5) and `docs/sequence-01` (`Alice-)John: See you later!`, source 3, IR 2). None in A, B or D.
- **Own detection.** A preflight count of message statements (every Mermaid arrow form, `<<->>`, `<<-->>`, `-x`, `--x`, `-)`, `--)` before a participant and a `:`, skipping `participant`, `actor`, `Note`, frame keywords and `%%`) against the IR edge count flagged exactly these 2 of 23 sequence files and no other (`r10.py`). It does not catch the phantom-participant case, which needs a second rule (no IR node id with `:`, a space or an arrow). A token refusal of `-x`, `--x`, `-)` and `--)` outside the label gives the same result without the count. Either turns the result into `diagram-parse` before layout.
- **Verdict on "edge order equals source" for sequence: unsettled as worded.** The messages the engine keeps stay in line order (the parser appends as it reads), but the list as a whole is shorter than the source; it is settled only if the count check or the token refusal lands in C-3513 or C-3514, and then the 2 corpus diagrams leave the pass count: 159 of 167 = 95.21% (still ≥ 95%). Adding the 3 flowchart files whose edges are lost (a count check for flowcharts needs a statement tokenizer; `flow_count.py` is a first cut that also gives 3 false positives) gives 156 of 167 = 93.41%, under 95%.

### Other engine defects seen (silent unless stated)

| Construct | Result | Files |
|---|---|---|
| flowchart `A -->\|x\| B --> C`, `A -- t --> B --> C`, `A == t ==> B == u ==> C` | the second edge is lost | `repo/…adr-0009-…-351`, `docs/flowchart-29` |
| flowchart `A -.-> B -.-> C`, `A --x B --o C` | one edge `A` to `C`, node `B` lost | none in the corpus (`flow_forms.py`) |
| flowchart `A ~~~ B` | no edge, no error | `docs/flowchart-28` |
| flowchart `A -->\|x\| B[a b] --> C` | node id `B[a` | `repo/…adr-0009-…-351` |
| class `class X["label"]`, `<\|--\|>`, `--()`, `()--`, inline `<<interface>>` | node ids `X["label"]`, `\|> Zebra`, `() bar`, `foo ()`, `Shape <<interface>>` | `docs/class-03`, `-12`, `-13`, `-14`, `-20` |
| class `<<interface>>` on its own line (also inside a class body) | parse error, although C-3513 keeps it legal | `note/class-01`, `docs/class-01`, `-21`, `-22` |
| ER alias `p[Person]`, cardinality text, `subgraph` | entity ids `p[Person]`, a long text, `subgraph "…"` | `docs/er-09`, `er-06`, `er-15`, `er-16` |
| sequence: any `participant` declared, then an undeclared one in a message | parse error `unknown participant` (Mermaid accepts it); also `A->>+B` with declared participants (`unknown participant '+B'`) | `docs/sequence-14`; `docs/sequence-07` fails on `()John` |

## Sources

| Source | Type | Date | Relevance |
|--------|------|------|-----------|
| `.agents/adrs/adr_0035_console_diagrams.md` C-3510 to C-3517, C-3523 | ADR | 2026-12-05 | the contract the spike implements |
| `.agents/plans/plan_hex_web_console_t11_diagrams.md` § Spike gate | Plan | 2026-12-05 | the rows |
| `mermaid-rs-renderer` 0.3.1 source (`src/lib.rs`, `src/layout/`, `src/render.rs`) | Repo | 2026-07-06 | API and path construction |
| `https://crates.io/api/v1/crates/<name>/<version>` | API | 2026-12-05 | publish dates |
| `merman` 0.11.0 and `merman-core`, `merman-render` 0.11.0 (crates.io dependency lists) | Repo | 2026-11-21 | features, the non-optional `cssparser` dependency, the layout API |
