# Research: crates for code highlighting, YAML and diffs in the hex console binary

## Metadata

**Date:** 2026-12-05
**Domain:** rust | supply chain
**Triggered by:** `/hex-architect` run for `adr_0034` (console component set II): verify the highlighter, YAML and diff crates that `hex-console-components-ii-2026-12.md` proposes against `deny.toml`, the 3-day publish-age rule and the release targets
**Expires:** 2027-03-05, or when `Cargo.lock` gains any crate named here
**Status:** current
**Supersedes:** none (checks the crate claims of `hex-console-components-ii-2026-12.md`, § Budget and components 1, 10, 11)
**Feeds:** adr_0034

Sources: the crates.io API (`https://crates.io/api/v1/crates/<name>` and its dependency lists), the RustSec advisory database (`https://github.com/rustsec/advisory-db`), docs.rs pages named below, and the repository files named below. Nothing was built or measured in this pass; size figures are the earlier note's measurements.

## Direct Answer

syntect 5.3.0 with two-face 0.5.3, built on fancy-regex with no C code, passes `deny.toml` and the publish-age rule on 2026-12-05. It needs `two-face = { default-features = false, features = ["syntect-fancy"] }` and syntect with `default-features = false` plus `html` and `regex-fancy`, because both crates' defaults pull Oniguruma (C) and syntect's `default-*` sets pull the unmaintained `yaml-rust`. `yaml_serde` 0.10.7 is the YAML crate: maintained, no C build, no advisory. `serde_yml` fails the advisory gate. `similar` 3.2.1 passes.

## Findings

| Crate | Latest, published | Licence | Advisories and status | Publish age (cutoff 2026-12-02) |
|---|---|---|---|---|
| syntect | 5.3.0, 2025-09-27 | MIT | none; its dependency `bincode` 1.3.3 is unmaintained (RUSTSEC-2025-0141), transitive only | pass |
| two-face | 0.5.3+bat-0.27.0, 2026-11-28 | MIT OR Apache-2.0 | none | pass |
| similar | 3.2.1, 2026-10-24 | Apache-2.0 | none | pass |
| yaml_serde | 0.10.7, 2026-08-18 | MIT OR Apache-2.0 | none; a maintained fork of serde-yaml on `libyaml-rs` 0.3 (MIT), a c2rust translation, so no C build | pass |
| serde_yaml | 0.9.34+deprecated, 2024-03-25 | MIT OR Apache-2.0 | deprecated by its author; pulls the archived `unsafe-libyaml` (RUSTSEC-2024-0449) | pass, deprecated |
| serde_yml | 0.0.13, 2026-05-27 | MIT OR Apache-2.0 | RUSTSEC-2025-0068 unsound and unmaintained, no patch | fails `unsound` (default `workspace`) |
| serde_norway | 0.9.42, 2024-12-21 | MIT OR Apache-2.0 | none; stale | pass |
| serde-saphyr | 2.2.0, 2026-11-18 | MIT OR Apache-2.0 | none; safe Rust, rust-version 1.89, young | pass |
| fancy-regex | 0.21.0, 2026-12-03 | MIT | none | 0.21.0 blocked; syntect asks `^0.16.2`, which passes |

Repository gates read: `deny.toml` allows Apache-2.0, MIT, Unicode-3.0, Unicode-DFS-2016, Zlib, BSD-2-Clause, BSD-3-Clause, ISC, CC0-1.0 and BSL-1.0, sets `unmaintained = "workspace"` (direct dependencies only) and `multiple-versions = "warn"`. `.cargo/config.toml:2` sets `global-min-publish-age = "3 days"`. The toolchain is 1.100.1.

Already in `Cargo.lock`: `toml` 1.2.3, `serde_json` 1.0.154 with `preserve_order` (`Cargo.toml:45`), `indexmap`, `regex`. New: `similar` (1 crate), `yaml_serde` and `libyaml-rs` (2), syntect with two-face (about 10 to 14 with `fancy-regex`, `bit-set`, `bit-vec`, `bincode`, `flate2` and its backend, `fnv`; unconfirmed until `cargo tree` runs).

Features and output:

- fancy-regex is pure Rust, so it builds on all 8 release targets of `dist-workspace.toml` (`{aarch64,x86_64}-{apple-darwin, unknown-linux-gnu, unknown-linux-musl, pc-windows-msvc}`) with no C toolchain. `onig_sys` needs `cc` (and optional `bindgen`), which is untested here on musl and aarch64-msvc.
- two-face depends on syntect with `dump-load,parsing` only, so it does not pull `yaml-rust`. It offers no grammar subset: `extra_newlines()` is about 937 KiB (fancy), themes about 61 KiB (docs.rs two_face).
- syntect unpacks contexts lazily per syntax (read on master, not confirmed for 5.3.0), so a grammar costs only when used. The earlier note measured about 0.3 s first use for TypeScript and +3.36 MB stripped binary (2.15 MB on Oniguruma).
- Class output: `ClassedHTMLGenerator::new_with_class_style` with `ClassStyle::SpacedPrefixed { prefix: "t-" }` (docs.rs syntect 5.3.0 `html::ClassStyle`).
- two-face bundles grammars from the bat project under Sublime, MIT, BSD-2-Clause, BSD-3-Clause, Unlicense, Apache-2.0 and WTFPL texts; `acknowledgement::listing()` supplies them. cargo-deny checks only the crate-level SPDX, so an attribution file is likely owed. Whether one is legally required is unconfirmed.

Alternatives (not measured): arborium 2.18.2 (tree-sitter, MIT OR Apache-2.0, builds C grammars), inkjet 0.11.1 (stale, vendored C), autumnus/lumis 0.9.0 (MIT, tree-sitter), tree-sitter-highlight 0.27.2 (MIT, one C crate per grammar). Every tree-sitter route needs a C toolchain on all 8 targets.

## Not confirmed

- The licence text of every bundled grammar and whether a NOTICE is legally required.
- Real binary size and first-use cost on this tree; the exact transitive crate count.
- Lazy contexts in 5.3.0; Oniguruma on musl and aarch64-msvc.
