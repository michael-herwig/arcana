//! The dependency contract of the gate daemon, read from `cargo tree` and the
//! lock: the four advisory floors hold, `webbrowser` keeps `hardened` off, the
//! release `hex` links no test signer, and no profile or cargo config tunes for
//! the build host.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs cargo against the workspace manifest and returns its stdout.
fn cargo(args: &[&str]) -> String {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let out = Command::new(cargo)
        .args(args)
        .arg("--manifest-path")
        .arg(root().join("Cargo.toml"))
        .arg("--locked")
        .output()
        .unwrap_or_else(|error| panic!("cargo starts: {error}"));
    assert!(
        out.status.success(),
        "cargo {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `cargo tree` lines as `name vX.Y.Z [features]`, one per package.
fn tree(args: &[&str]) -> Vec<String> {
    let mut all = vec!["tree", "--prefix", "none", "-f", "{p} [{f}]"];
    all.extend_from_slice(args);
    cargo(&all).lines().map(str::to_owned).collect()
}

fn version_of(text: &str) -> (u64, u64, u64) {
    let core = text.split(['-', '+']).next().unwrap_or_default();
    let mut parts = core.split('.').map(|part| part.parse().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

#[test]
fn the_lock_holds_the_advisory_floors() {
    let lock: toml::Table =
        toml::from_str(&fs::read_to_string(root().join("Cargo.lock")).expect("Cargo.lock"))
            .expect("lock parses");
    let packages = lock["package"].as_array().expect("packages");
    for (name, floor) in [
        ("curve25519-dalek", (5, 1, 0)),
        ("crypto-bigint", (0, 7, 9)),
        ("tokio", (1, 54, 1)),
        ("webbrowser", (1, 2, 2)),
    ] {
        let versions: Vec<&str> = packages
            .iter()
            .filter(|package| package["name"].as_str() == Some(name))
            .filter_map(|package| package["version"].as_str())
            .collect();
        assert!(!versions.is_empty(), "{name} is in the lock");
        for version in versions {
            assert!(
                version_of(version) >= floor,
                "{name} {version} is below the advisory floor {floor:?}"
            );
        }
    }
}

#[test]
fn webbrowser_resolves_without_its_hardened_feature() {
    let lines = tree(&["--workspace", "-e", "features", "-i", "webbrowser"]);
    assert!(
        lines.iter().any(|line| line.starts_with("webbrowser v")),
        "webbrowser is in the resolved set: {lines:?}"
    );
    // The inverted feature tree prints a `feature "name"` line for each enabled feature.
    let enabled: Vec<&String> = lines
        .iter()
        .filter(|line| line.contains("webbrowser feature \"hardened\""))
        .collect();
    assert!(enabled.is_empty(), "hardened is on: {enabled:?}");
}

#[test]
fn the_hex_release_tree_carries_no_test_signer() {
    let lines = tree(&["-p", "hex", "-e", "normal"]);
    assert!(
        lines.iter().any(|line| line.starts_with("ed25519-dalek v")),
        "hex signs and verifies envelopes, so ed25519-dalek is in its tree"
    );
    assert!(
        !lines.iter().any(|line| line.starts_with("hex-testkit v")),
        "the test signer is a dev-dependency"
    );
}

/// Every manifest and cargo config of the workspace.
fn tuning_files() -> Vec<PathBuf> {
    let root = root();
    let mut files = vec![
        root.join("Cargo.toml"),
        root.join(".cargo/config.toml"),
        root.join(".cargo/config"),
    ];
    let crates = fs::read_dir(root.join("crates"))
        .unwrap_or_else(|error| panic!("the crates directory reads: {error}"));
    for entry in crates.flatten() {
        let dir = entry.path();
        files.extend([
            dir.join("Cargo.toml"),
            dir.join(".cargo/config.toml"),
            dir.join(".cargo/config"),
        ]);
    }
    files.retain(|file| file.is_file());
    files
}

#[test]
fn no_profile_or_cargo_config_tunes_for_the_build_host() {
    let files = tuning_files();
    assert!(
        files
            .iter()
            .any(|file| file.ends_with(".cargo/config.toml")),
        "the root cargo config is among the files read: {files:?}"
    );
    for file in files {
        let text = fs::read_to_string(&file).expect("readable");
        let hits: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("target-cpu") && line.contains("native"))
            .collect();
        assert!(
            hits.is_empty(),
            "{} tunes for the host: {hits:?}",
            file.display()
        );
    }
}
