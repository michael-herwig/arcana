//! The one OCX package `arcana/hex`, which carries the gate daemon as `hex
//! gate`: its row in the release workflow's matrix, the refusal of a published
//! version, and the cargo-dist archives the row repackages.
//!
//! The workflow is read as text: its matrix is the one place the package
//! name, the physical repository, the binary and the metadata path meet, so
//! the tests read the rows from there and compare them with the files and the
//! compiled invocation the rows must agree with.
//!
//! `dist_plan_lists_the_hex_archives_for_every_target` runs the `dist`
//! binary, which `task rust:verify` already needs.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

/// The release matrix row keys, read in file order.
type Row = BTreeMap<String, String>;

/// The eight targets `dist-workspace.toml` builds, each with the archive
/// extension cargo-dist gives it.
const TARGETS: [(&str, &str); 8] = [
    ("aarch64-apple-darwin", "tar.gz"),
    ("x86_64-apple-darwin", "tar.gz"),
    ("aarch64-unknown-linux-gnu", "tar.gz"),
    ("x86_64-unknown-linux-gnu", "tar.gz"),
    ("aarch64-unknown-linux-musl", "tar.gz"),
    ("x86_64-unknown-linux-musl", "tar.gz"),
    ("aarch64-pc-windows-msvc", "zip"),
    ("x86_64-pc-windows-msvc", "zip"),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn json_file(relative: &str) -> Value {
    serde_json::from_str(&read(relative))
        .unwrap_or_else(|error| panic!("parse {relative}: {error}"))
}

fn workflow() -> String {
    read(".github/workflows/release-ocx.yml")
}

/// The rows of `strategy.matrix.include`: a `- key: value` line opens a row
/// and a deeper `key: value` line adds to it. Quotes around a value go.
fn rows(workflow: &str) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut inside = false;
    for line in workflow.lines() {
        let trimmed = line.trim_start();
        if trimmed == "include:" {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        let entry = trimmed.strip_prefix("- ");
        let Some((key, value)) = entry.unwrap_or(trimmed).split_once(':') else {
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            break;
        };
        if entry.is_some() {
            rows.push(Row::new());
        } else if !line.starts_with("        ") {
            break;
        }
        let Some(row) = rows.last_mut() else { break };
        row.insert(
            key.trim().to_owned(),
            value.trim().trim_matches('"').to_owned(),
        );
    }
    rows
}

fn row<'a>(rows: &'a [Row], package: &str) -> &'a Row {
    rows.iter()
        .find(|row| row.get("package").map(String::as_str) == Some(package))
        .unwrap_or_else(|| panic!("the matrix has no row for {package}"))
}

#[test]
fn the_matrix_has_one_row_per_package() {
    let rows = rows(&workflow());
    let packages: Vec<&str> = rows.iter().map(|row| row["package"].as_str()).collect();
    assert_eq!(packages, ["arcana/hex"]);

    let core = row(&rows, "arcana/hex");
    assert_eq!(core["repository"], "hex-cli");
    assert_eq!(core["binary"], "hex");
    assert_eq!(core["archive"], "hex");
    assert_eq!(core["metadata"], "packaging/hex/metadata.json");
    assert_eq!(core["crate"], "crates/hex");
    assert_eq!(core["lifecycle"], "true");
    assert!(
        !root().join("packaging/hex-gate").exists(),
        "the gate ships in the hex package, not its own"
    );
}

#[test]
fn every_row_names_files_and_binaries_that_exist() {
    for row in rows(&workflow()) {
        let metadata = json_file(&row["metadata"]);
        assert_eq!(
            metadata["binaries"],
            json!([row["binary"]]),
            "{}",
            row["package"]
        );
        assert!(
            root().join(&row["crate"]).join("Cargo.toml").is_file(),
            "{}: no manifest in {}",
            row["package"],
            row["crate"]
        );
    }
    let built = Path::new(env!("CARGO_BIN_EXE_hex"));
    let stem = built.file_stem().and_then(|stem| stem.to_str());
    assert_eq!(stem, Some("hex"));
}

#[test]
fn the_compiled_invocation_names_the_matrix_row() {
    let rows = rows(&workflow());
    let hex = row(&rows, "arcana/hex");
    assert_eq!(
        hex::gate::invocation::COMPILED,
        format!(
            "ocx package exec ocx.sh/{}:{} -- {} gate",
            hex["package"],
            env!("CARGO_PKG_VERSION"),
            hex["binary"]
        )
    );
}

#[test]
fn the_package_pushes_the_train_version_under_the_one_identity() {
    let workflow = workflow();
    assert!(
        workflow
            .contains("PUSH_REPOSITORY: ghcr.io/michael-herwig/arcana/${{ matrix.repository }}")
    );
    assert!(workflow.contains("PACKAGE: ${{ matrix.package }}"));
    assert!(workflow.contains(
        "SIGNING_IDENTITY: https://github.com/michael-herwig/arcana/.github/workflows/release-ocx.yml@refs/heads/main"
    ));
    assert!(workflow.contains("fail-fast: false"));
}

#[test]
fn the_push_is_refused_when_the_version_exists() {
    let workflow = workflow();
    let refuse = workflow
        .find("- name: Refuse or resume a version that is already published")
        .expect("the refusal step");
    let push = workflow
        .find("- name: Repackage, smoke-test, sign, publish and verify all platforms")
        .expect("the publish step");
    assert!(refuse < push, "the refusal must run before any push");
    let step = workflow.get(refuse..push).expect("the steps are in order");
    assert!(step.contains("/manifests/${VERSION}"));
    assert!(step.contains("already published"));
    assert!(
        step.contains("refusing to overwrite"),
        "an existing version that is not this workflow's signed release is refused"
    );
}

#[test]
fn every_sbom_argument_is_built_from_the_rows_crate_and_binary() {
    let workflow = workflow();
    let arguments: Vec<&str> = workflow
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("--sbom "))
        .collect();
    assert!(!arguments.is_empty(), "the push passes no --sbom");
    for argument in arguments {
        assert!(
            argument.contains("${CRATE}") && argument.contains("${BINARY}"),
            "--sbom {argument} is not built from the row's crate and binary"
        );
    }
}

#[test]
fn every_archive_is_attested_before_it_is_repackaged() {
    let workflow = workflow();
    let create = workflow
        .find("ocx package create")
        .expect("the repackage step");
    let verify = workflow
        .find("gh attestation verify")
        .expect("no `gh attestation verify` step");
    assert!(
        verify < create,
        "attestation must be verified before create"
    );
    let line = workflow
        .lines()
        .find(|line| line.contains("gh attestation verify"))
        .expect("the verify line");
    assert!(line.contains("\"$archive\""), "not run over every archive");
    let command = workflow
        .get(verify..create)
        .expect("the steps are in order");
    assert!(
        command.contains("--signer-workflow") && command.contains("/.github/workflows/release.yml"),
        "the signer workflow must name release.yml"
    );
    assert!(command.contains("--repo"), "the repository is not pinned");
}

#[test]
fn the_github_release_waits_for_both_release_gates() {
    let release = read(".github/workflows/release.yml");
    let host: Vec<&str> = release
        .lines()
        .skip_while(|line| *line != "  host:")
        .skip(1)
        .take_while(|line| !line.starts_with("  ") || line.starts_with("   "))
        .collect();
    assert!(!host.is_empty(), "no host job in release.yml");
    let condition = host
        .iter()
        .find(|line| line.trim_start().starts_with("if:"))
        .expect("the host job has no if: line");
    for gate in ["release-gate-web", "release-gate-gate"] {
        assert!(
            host.contains(&format!("      - {gate}").as_str()),
            "host.needs lacks {gate}"
        );
        assert!(
            condition.contains(&format!("needs.{gate}.result == 'success'")),
            "host.if does not require {gate} to succeed"
        );
    }
}

/// The tiers: a release runs the light browser suites, the costly ones are weekly, and nox's
/// harness probe never runs unattended.
#[test]
fn the_release_runs_the_light_tier_and_no_harness_integration() {
    let release = read(".github/workflows/release.yml");
    assert!(
        !release.contains("full: true"),
        "the release gate asks for the weekly tier"
    );
    for path in [
        ".github/workflows/release.yml",
        ".github/workflows/publish.yml",
    ] {
        let text = read(path);
        for harness in [
            "nox doctor",
            "nox:doctor",
            "nox:test:contract",
            "@anthropic-ai/claude-code",
        ] {
            assert!(
                !text.contains(harness),
                "{path} runs a real harness: {harness}"
            );
        }
    }
    let weekly = read(".github/workflows/weekly.yml");
    assert!(weekly.contains("schedule:") && weekly.contains("workflow_dispatch"));
    for called in ["web-ci", "console-ci", "gate-ci"] {
        assert!(
            weekly.contains(&format!("{called}.yml")),
            "weekly.yml lacks {called}"
        );
    }
    let nox = read(".github/workflows/nox-ci.yml");
    assert!(!nox.contains("schedule:"), "nox-ci.yml is scheduled");
    let doctor: Vec<&str> = nox
        .lines()
        .skip_while(|line| *line != "  doctor:")
        .skip(1)
        .take(1)
        .collect();
    assert_eq!(
        doctor,
        ["    if: github.event_name == 'workflow_dispatch'"],
        "the doctor job is not dispatch only"
    );
}

#[test]
fn the_smoke_runs_the_gate_lifecycle_and_always_stops() {
    let workflow = workflow();
    assert!(workflow.contains("\"${BINARY}\" version --json"));
    for command in ["start", "status", "stop"] {
        assert!(
            workflow.contains(&format!("\"${{BINARY}}\" gate {command}")),
            "no smoke for {command}"
        );
    }
}

/// A failing `start` aborts the step under `set -e`: `stop` must already be armed in a trap, or the
/// daemon stays up on the runner.
#[test]
fn the_smoke_arms_the_stop_trap_before_it_starts_the_daemon() {
    let workflow = workflow();
    let trap = workflow
        .find("trap 'smoke \"${BINARY}\" gate stop'")
        .expect("no trap that stops the daemon");
    let start = workflow
        .find("smoke \"${BINARY}\" gate start")
        .expect("the smoke start");
    assert!(trap < start, "the trap is armed after start");
    let disarm = workflow
        .find("trap - EXIT")
        .expect("the trap is never disarmed after the checked stop");
    let stop = workflow
        .rfind("smoke \"${BINARY}\" gate stop")
        .expect("the checked stop");
    assert!(
        start < disarm && disarm < stop,
        "disarm precedes the checked stop"
    );
}

#[test]
fn dist_plan_lists_the_hex_archives_for_every_target() {
    let output = Command::new("dist")
        .args(["plan", "--output-format=json"])
        .current_dir(root())
        .output()
        .expect("run `dist plan` (cargo-dist must be installed)");
    assert!(
        output.status.success(),
        "dist plan failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let plan: Value = serde_json::from_slice(&output.stdout).expect("dist plan prints JSON");
    let artifacts = plan["artifacts"].as_object().expect("an artifacts map");
    for (target, extension) in TARGETS {
        assert!(
            !artifacts.contains_key(&format!("hex-gate-{target}.{extension}")),
            "dist plan still lists a gate archive for {target}"
        );
        let name = format!("hex-{target}.{extension}");
        let artifact = artifacts
            .get(&name)
            .unwrap_or_else(|| panic!("dist plan lists no {name}"));
        assert_eq!(artifact["kind"], "executable-zip", "{name}");
        assert_eq!(artifact["target_triples"], json!([target]), "{name}");
    }
}
