//! The vendored Mermaid bundle is pinned (C-3582, S-3558): the bytes match the
//! record's SHA-256, the record names the oracle package's version, every
//! inlined package carries a licence `deny.toml` allows, and `elkjs` is absent. The key record is
//! the probe's keys plus `deterministicIDSeed`, a package `deny.toml` does not admit has absence
//! evidence the bundle does not contradict, and the bundle names `SAFE_FOR_TEMPLATES` only as
//! `DOMPurify`'s own read, as many times as the record says (C-3509).
//!
//! `frame_asset_pin` checks the repository, or the tree named by
//! `HEX_T11_PIN_ROOT` (read only here, so a scratch copy can be pointed at).
//! The `pin_refuses_*` tests plant a defect in a temp tree and expect refusal.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use toml::Value;

const BUNDLE: &str = "crates/hex-ui/frame/dist/mermaid.js";
const RECORD: &str = "crates/hex-ui/frame/vendor/VENDOR.toml";
const LICENCES: &str = "crates/hex-ui/frame/vendor/LICENSES.md";
const ORACLE: &str = "crates/hex-ui/oracle/package.json";
const LOCK: &str = "crates/hex-ui/oracle/package-lock.json";
const DENY: &str = "deny.toml";
const PROBE: &str = "crates/hex/tests/fixtures/t11/boot/probe-keys.txt";
/// The key the probe's list missed (cost note § 9); the locked list is the probe's plus this one.
const EXTRA_KEY: &str = "deterministicIDSeed";
const SAFE: &[u8] = b"SAFE_FOR_TEMPLATES";
const PACKAGE: &str = "@mermaid-js/tiny";

fn read(root: &Path, rel: &str) -> Result<Vec<u8>, String> {
    fs::read(root.join(rel)).map_err(|error| format!("{rel}: {error}"))
}

fn read_toml(root: &Path, rel: &str) -> Result<Value, String> {
    let text = String::from_utf8(read(root, rel)?).map_err(|error| format!("{rel}: {error}"))?;
    text.parse::<toml::Table>()
        .map(Value::Table)
        .map_err(|error| format!("{rel}: {error}"))
}

fn text<'a>(table: &'a Value, key: &str) -> Option<&'a str> {
    table.get(key).and_then(Value::as_str)
}

fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn holds(bundle: &[u8], needle: &str) -> bool {
    !needle.is_empty()
        && bundle
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

/// `DOMPurify`'s own read, `cfg.SAFE_FOR_TEMPLATES || false` minified or not, of the key at `at`.
fn own_read(bundle: &[u8], at: usize) -> bool {
    let dotted = bundle
        .get(..at)
        .is_some_and(|before| matches!(before, [.., c, b'.'] if is_ident(*c)));
    let Some(rest) = bundle
        .get(at + SAFE.len()..)
        .and_then(|after| after.trim_ascii_start().strip_prefix(b"||"))
    else {
        return false;
    };
    let rest = rest.trim_ascii_start();
    let tail = rest
        .strip_prefix(b"!1")
        .or_else(|| rest.strip_prefix(b"false"));
    dotted && tail.is_some_and(|tail| tail.first().is_none_or(|b| !is_ident(*b)))
}

/// The own reads of `SAFE_FOR_TEMPLATES` in the bundle, and the offsets of every other occurrence.
fn scan_safe_for_templates(bundle: &[u8]) -> (usize, Vec<usize>) {
    let (mut reads, mut others) = (0, Vec::new());
    for (at, window) in bundle.windows(SAFE.len()).enumerate() {
        if window != SAFE {
            continue;
        }
        if own_read(bundle, at) {
            reads += 1;
        } else {
            others.push(at);
        }
    }
    (reads, others)
}

/// The recorded key list is the probe's keys plus `EXTRA_KEY`, each once.
fn key_record_problems(record: &Value, probe_file: &[u8], problems: &mut Vec<String>) {
    let probe: BTreeSet<String> = String::from_utf8_lossy(probe_file)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .chain([EXTRA_KEY.to_owned()])
        .collect();
    let listed: Vec<&str> = record
        .get("config_keys")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |keys| {
            keys.iter().filter_map(Value::as_str).collect()
        });
    let keys: BTreeSet<String> = listed.iter().map(|key| (*key).to_owned()).collect();
    if keys != probe || listed.len() != keys.len() {
        problems.push(format!(
            "{RECORD}: config_keys ({} entries) differ from {PROBE} plus {EXTRA_KEY} ({}): missing {:?}, unexpected {:?}",
            listed.len(),
            probe.len(),
            probe.difference(&keys).collect::<Vec<_>>(),
            keys.difference(&probe).collect::<Vec<_>>(),
        ));
    }
}

/// `SAFE_FOR_TEMPLATES` occurs only as `DOMPurify`'s own read, as often as the record says.
fn scan_problems(record: &Value, bundle: &[u8], problems: &mut Vec<String>) {
    let (reads, others) = scan_safe_for_templates(bundle);
    for at in others {
        problems.push(format!(
            "{BUNDLE}: names SAFE_FOR_TEMPLATES outside DOMPurify's own read at byte {at}"
        ));
    }
    let recorded = record
        .get("safe_for_templates_reads")
        .and_then(Value::as_integer);
    if recorded != i64::try_from(reads).ok() {
        problems.push(format!(
            "{RECORD}: safe_for_templates_reads is {recorded:?}, the bundle holds {reads} own reads"
        ));
    }
}

/// A package `deny.toml` does not admit needs a needle the bundle does not hold.
fn absence_problems(
    absence: &[(&str, &str, &str)],
    name: &str,
    version: Option<&str>,
    bundle: &[u8],
    problems: &mut Vec<String>,
) {
    let version = version.unwrap_or("?");
    let needles: Vec<&str> = absence
        .iter()
        .filter(|(who, at, _)| *who == name && *at == version)
        .map(|(_, _, needle)| *needle)
        .collect();
    if needles.is_empty() {
        problems.push(format!(
            "{RECORD}: {name}@{version} is not admitted by {DENY} and has no absence evidence"
        ));
    }
    for needle in needles {
        if needle.is_empty() || holds(bundle, needle) {
            problems.push(format!(
                "{RECORD}: the absence needle {needle:?} of {name}@{version} is empty or in {BUNDLE}"
            ));
        }
    }
}

type Absence<'a> = Vec<(&'a str, &'a str, &'a str)>;

/// `(name, version, needle)` of every `[[absence_evidence]]` table.
fn absence_of(record: &Value) -> Absence<'_> {
    record
        .get("absence_evidence")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|table| {
            (
                text(table, "name").unwrap_or("?"),
                text(table, "version").unwrap_or("?"),
                text(table, "needle").unwrap_or(""),
            )
        })
        .collect()
}

/// The record's hash, name and version are the bundle's and the oracle's.
fn identity_problems(
    record: &Value,
    bundle: &[u8],
    oracle: &serde_json::Value,
    problems: &mut Vec<String>,
) {
    match text(record, "sha256") {
        None => problems.push(format!("{RECORD}: no sha256")),
        Some(recorded) if recorded != hex_lower(&Sha256::digest(bundle)) => {
            problems.push(format!("{BUNDLE}: SHA-256 differs from {RECORD}"));
        }
        Some(_) => {}
    }
    if text(record, "name") != Some(PACKAGE) {
        problems.push(format!("{RECORD}: name is not {PACKAGE}"));
    }
    let pinned = oracle
        .get("dependencies")
        .and_then(|deps| deps.get(PACKAGE))
        .and_then(serde_json::Value::as_str);
    match (text(record, "version"), pinned) {
        (Some(recorded), Some(pin)) if recorded == pin => {}
        (recorded, pin) => problems.push(format!(
            "{RECORD}: version {recorded:?} is not the oracle pin {pin:?}"
        )),
    }
}

/// Every refusal found under `root`, or an empty list when the pin holds.
fn pin_problems(root: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    if let Err(error) = check(root, &mut problems) {
        problems.push(error);
    }
    problems
}

fn check(root: &Path, problems: &mut Vec<String>) -> Result<(), String> {
    let bundle = read(root, BUNDLE)?;
    let record = read_toml(root, RECORD)?;
    let allow: Vec<String> = read_toml(root, DENY)?
        .get("licenses")
        .and_then(|licenses| licenses.get("allow"))
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{DENY}: no [licenses] allow list"))?
        .iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect();
    let oracle: serde_json::Value = serde_json::from_slice(&read(root, ORACLE)?)
        .map_err(|error| format!("{ORACLE}: {error}"))?;

    identity_problems(&record, &bundle, &oracle, problems);
    if holds(&bundle, "elkjs") {
        problems.push(format!("{BUNDLE}: holds the string elkjs"));
    }

    key_record_problems(&record, &read(root, PROBE)?, problems);
    scan_problems(&record, &bundle, problems);
    let absence = absence_of(&record);

    let packages = record.get("package").and_then(Value::as_array);
    let headings = licence_headings(&String::from_utf8_lossy(&read(root, LICENCES)?));
    let mut recorded = BTreeSet::new();
    for entry in packages.map_or(&[][..], Vec::as_slice) {
        let name = text(entry, "name").unwrap_or("?");
        if let Some(version) = text(entry, "version") {
            recorded.insert(format!("{name}@{version}"));
        }
        let Some(inlined) = entry.get("inlined").and_then(Value::as_bool) else {
            problems.push(format!("{RECORD}: package {name} has no inlined flag"));
            continue;
        };
        let titled =
            headings.contains(&format!("{name} {}", text(entry, "version").unwrap_or("?")));
        if inlined && !titled {
            problems.push(format!("{LICENCES}: no section for inlined package {name}"));
        }
        if !inlined && titled {
            problems.push(format!(
                "{LICENCES}: section for {name}, which is not inlined"
            ));
        }
        if !inlined {
            let admitted = text(entry, "licence").is_some_and(|licence| {
                licence_sides(licence)
                    .iter()
                    .any(|side| allow.iter().any(|allowed| allowed == side))
            });
            if !admitted {
                absence_problems(&absence, name, text(entry, "version"), &bundle, problems);
            }
            continue;
        }
        if name == "elkjs" {
            problems.push(format!("{RECORD}: elkjs is inlined"));
        }
        let Some(licence) = text(entry, "licence") else {
            problems.push(format!("{RECORD}: inlined package {name} has no licence"));
            continue;
        };
        let effective = match text(entry, "option") {
            Some(option) if !licence_sides(licence).contains(&option) => {
                problems.push(format!(
                    "{RECORD}: inlined package {name} option {option} is not a side of {licence}"
                ));
                continue;
            }
            Some(option) => option,
            None => licence,
        };
        if !allow.iter().any(|allowed| allowed == effective) {
            problems.push(format!(
                "{RECORD}: inlined package {name} carries {effective}, which {DENY} does not allow"
            ));
        }
    }

    let lock: serde_json::Value =
        serde_json::from_slice(&read(root, LOCK)?).map_err(|error| format!("{LOCK}: {error}"))?;
    let tree = production_tree(&lock)?;
    if !recorded.iter().any(|key| key.starts_with("mermaid@")) {
        problems.push(format!("{RECORD}: no mermaid entry"));
    }
    for key in tree.difference(&recorded) {
        problems.push(format!(
            "{RECORD}: {key} is in the production tree of mermaid ({LOCK}) but not in the record"
        ));
    }
    for key in recorded.difference(&tree) {
        problems.push(format!(
            "{RECORD}: {key} is not in the production tree of mermaid ({LOCK})"
        ));
    }
    Ok(())
}

/// The alternatives of an SPDX `A OR B` expression, parentheses stripped.
fn licence_sides(licence: &str) -> Vec<&str> {
    licence
        .split(" OR ")
        .map(|side| side.trim_matches(|c: char| c == '(' || c == ')' || c.is_whitespace()))
        .collect()
}

/// `name version` of every `## name version (licence)` section heading.
fn licence_headings(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("## "))
        .map(|rest| {
            rest.split_once(" (")
                .map_or(rest, |(title, _)| title)
                .to_owned()
        })
        .collect()
}

/// `name@version` of `mermaid` and everything it reaches through `dependencies`, resolved the way
/// Node does: the package's own `node_modules`, then each parent's.
fn production_tree(lock: &serde_json::Value) -> Result<BTreeSet<String>, String> {
    let packages = lock
        .get("packages")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| format!("{LOCK}: no packages table"))?;
    let start = "node_modules/mermaid";
    if !packages.contains_key(start) {
        return Err(format!("{LOCK}: no {start}"));
    }
    let mut seen = BTreeSet::new();
    let mut pending = vec![start.to_owned()];
    while let Some(key) = pending.pop() {
        if !seen.insert(key.clone()) {
            continue;
        }
        let entry = packages.get(&key);
        for (field, optional) in [("dependencies", false), ("optionalDependencies", true)] {
            let deps = entry
                .and_then(|entry| entry.get(field))
                .and_then(serde_json::Value::as_object);
            for dep in deps.into_iter().flat_map(serde_json::Map::keys) {
                let mut base = key.clone();
                loop {
                    let candidate = if base.is_empty() {
                        format!("node_modules/{dep}")
                    } else {
                        format!("{base}/node_modules/{dep}")
                    };
                    if packages.contains_key(&candidate) {
                        pending.push(candidate);
                        break;
                    }
                    if base.is_empty() {
                        // An optional dependency a platform did not need is not in the lock.
                        if optional {
                            break;
                        }
                        return Err(format!("{LOCK}: {key} needs {dep}, which is not installed"));
                    }
                    base = base
                        .rsplit_once("/node_modules/")
                        .map_or_else(String::new, |(parent, _)| parent.to_owned());
                }
            }
        }
    }
    let mut tree = BTreeSet::new();
    for key in seen {
        let name = key
            .rsplit_once("node_modules/")
            .map_or(key.as_str(), |(_, name)| name);
        let version = packages
            .get(&key)
            .and_then(|entry| entry.get("version"))
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("{LOCK}: {key} has no version"))?;
        tree.insert(format!("{name}@{version}"));
    }
    Ok(tree)
}

fn repo_root() -> PathBuf {
    std::env::var_os("HEX_T11_PIN_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        PathBuf::from,
    )
}

#[test]
fn frame_asset_pin() {
    let problems = pin_problems(&repo_root());
    assert!(problems.is_empty(), "pin broken: {problems:#?}");
}

const BUNDLE_BYTES: &[u8] = b"/*! tiny-pkg MIT */ export const a = 1;\n";

const PROBE_KEYS: &str = "secure\nsecurityLevel\n";
const GOOD_KEYS: &str = r#"config_keys = ["deterministicIDSeed", "secure", "securityLevel"]"#;

/// Evidence for the one fixture package `deny.toml` (MIT, Apache-2.0) does not admit.
const GOOD_ABSENCE: &str = r#"
[[absence_evidence]]
name = "robust-predicates"
version = "3.0.3"
needle = "134217729"
reason = "the splitter constant, kept as a literal by minification"
"#;

fn record_with(bundle: &[u8], keys: &str, reads: usize, tables: &str) -> String {
    format!(
        "name = \"{PACKAGE}\"\nversion = \"1.2.3\"\nsha256 = \"{}\"\n{keys}\nsafe_for_templates_reads = {reads}\n{tables}",
        hex_lower(&Sha256::digest(bundle))
    )
}

fn record(bundle: &[u8], packages: &str) -> String {
    record_with(bundle, GOOD_KEYS, 0, &format!("{packages}{GOOD_ABSENCE}"))
}

const GOOD_PACKAGES: &str = r#"
[[package]]
name = "khroma"
version = "2.1.0"
licence = "MIT"
inlined = true

[[package]]
name = "dompurify"
version = "3.0.0"
licence = "(MPL-2.0 OR Apache-2.0)"
option = "Apache-2.0"
inlined = true

[[package]]
name = "robust-predicates"
version = "3.0.3"
licence = "Unlicense"
inlined = false

[[package]]
name = "@types/trusted-types"
version = "2.0.7"
licence = "MIT"
inlined = false

[[package]]
name = "mermaid"
version = "1.2.3"
licence = "MIT"
inlined = true
"#;

const GOOD_LICENCES: &str = "# Licences\n\n## mermaid 1.2.3 (MIT)\n\ntext\n\n## khroma 2.1.0 (MIT)\n\ntext\n\n## dompurify 3.0.0 ((MPL-2.0 OR Apache-2.0), used under Apache-2.0)\n\ntext\n";

/// mermaid reaches khroma and dompurify; khroma reaches its own nested robust-predicates 3.0.3 (the
/// hoisted 9.9.9 is the decoy a wrong lookup would pick); `devonly` is reachable from nowhere.
const GOOD_LOCK: &str = r#"{"packages":{
"":{"name":"oracle"},
"node_modules/mermaid":{"version":"1.2.3","dependencies":{"khroma":"^2","dompurify":"^3"}},
"node_modules/khroma":{"version":"2.1.0","dependencies":{"robust-predicates":"^3"}},
"node_modules/khroma/node_modules/robust-predicates":{"version":"3.0.3"},
"node_modules/robust-predicates":{"version":"9.9.9"},
"node_modules/dompurify":{"version":"3.0.0","dependencies":{"khroma":"^2"},"optionalDependencies":{"@types/trusted-types":"^2","fsevents":"^2"}},
"node_modules/@types/trusted-types":{"version":"2.0.7"},
"node_modules/devonly":{"version":"1.0.0","dev":true}
}}"#;

/// A temp tree that passes, with the bundle and record texts replaceable.
fn tree(bundle: &[u8], record_text: &str) -> io::Result<tempfile::TempDir> {
    tree_with(bundle, record_text, GOOD_LICENCES)
}

fn tree_with(bundle: &[u8], record_text: &str, licences: &str) -> io::Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    let files: [(&str, Vec<u8>); 7] = [
        (PROBE, PROBE_KEYS.as_bytes().to_vec()),
        (BUNDLE, bundle.to_vec()),
        (RECORD, record_text.as_bytes().to_vec()),
        (LICENCES, licences.as_bytes().to_vec()),
        (LOCK, GOOD_LOCK.as_bytes().to_vec()),
        (
            ORACLE,
            br#"{"dependencies":{"@mermaid-js/tiny":"1.2.3"}}"#.to_vec(),
        ),
        (
            DENY,
            b"[licenses]\nallow = [\"Apache-2.0\", \"MIT\"]\n".to_vec(),
        ),
    ];
    for (rel, bytes) in files {
        let path = dir.path().join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, bytes)?;
    }
    Ok(dir)
}

fn refusal(bundle: &[u8], record_text: &str) -> String {
    match tree(bundle, record_text) {
        Ok(dir) => format!("{:?}", pin_problems(dir.path())),
        Err(error) => format!("setup failed: {error}"),
    }
}

fn refusal_with_licences(record_text: &str, licences: &str) -> String {
    match tree_with(BUNDLE_BYTES, record_text, licences) {
        Ok(dir) => format!("{:?}", pin_problems(dir.path())),
        Err(error) => format!("setup failed: {error}"),
    }
}

fn without_block(packages: &str, name: &str) -> String {
    packages
        .split("\n[[package]]")
        .filter(|block| !block.contains(&format!("name = \"{name}\"")))
        .collect::<Vec<_>>()
        .join("\n[[package]]")
}

#[test]
fn pin_accepts_a_consistent_tree() {
    let dir = tree(BUNDLE_BYTES, &record(BUNDLE_BYTES, GOOD_PACKAGES)).expect("temp tree");
    assert_eq!(pin_problems(dir.path()), Vec::<String>::new());
}

#[test]
fn pin_refuses_an_empty_tree() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert!(pin_problems(dir.path()).iter().any(|p| p.contains(BUNDLE)));
}

#[test]
fn pin_refuses_a_planted_wrong_byte() {
    let recorded = record(BUNDLE_BYTES, GOOD_PACKAGES);
    let mut planted = BUNDLE_BYTES.to_vec();
    planted[0] ^= 1;
    assert!(refusal(&planted, &recorded).contains("SHA-256 differs"));
}

#[test]
fn pin_refuses_a_removed_entry() {
    let full = record(BUNDLE_BYTES, GOOD_PACKAGES);
    let without_hash: String = full
        .lines()
        .filter(|l| !l.starts_with("sha256"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(refusal(BUNDLE_BYTES, &without_hash).contains("no sha256"));
    let without_licence = full.replacen("licence = \"MIT\"\n", "", 1);
    assert!(refusal(BUNDLE_BYTES, &without_licence).contains("khroma has no licence"));
}

#[test]
fn pin_refuses_an_mpl_only_licence() {
    let mpl = GOOD_PACKAGES.replacen("licence = \"MIT\"", "licence = \"MPL-2.0\"", 1);
    assert!(refusal(BUNDLE_BYTES, &record(BUNDLE_BYTES, &mpl)).contains("MPL-2.0"));
    let dual_without_option = GOOD_PACKAGES.replacen("option = \"Apache-2.0\"\n", "", 1);
    assert!(
        refusal(BUNDLE_BYTES, &record(BUNDLE_BYTES, &dual_without_option)).contains("dompurify")
    );
}

#[test]
fn pin_refuses_a_version_other_than_the_oracle_pin() {
    let moved = record(BUNDLE_BYTES, GOOD_PACKAGES).replacen("1.2.3", "1.2.4", 1);
    assert!(refusal(BUNDLE_BYTES, &moved).contains("oracle pin"));
}

#[test]
fn pin_refuses_elkjs() {
    let elk = b"/*! tiny-pkg MIT */ import 'elkjs';\n";
    assert!(refusal(elk, &record(elk, GOOD_PACKAGES)).contains("elkjs"));
    let inlined = format!(
        "{GOOD_PACKAGES}\n[[package]]\nname = \"elkjs\"\nversion = \"0.9.0\"\nlicence = \"MIT\"\ninlined = true\n"
    );
    assert!(refusal(BUNDLE_BYTES, &record(BUNDLE_BYTES, &inlined)).contains("elkjs is inlined"));
}

#[test]
fn pin_refuses_a_dropped_package_block() {
    let dropped = without_block(GOOD_PACKAGES, "robust-predicates");
    let refused = refusal(BUNDLE_BYTES, &record(BUNDLE_BYTES, &dropped));
    assert!(refused.contains("robust-predicates@3.0.3 is in the production tree"));
}

#[test]
fn pin_refuses_a_package_outside_the_tree() {
    let extra = format!(
        "{GOOD_PACKAGES}\n[[package]]\nname = \"devonly\"\nversion = \"1.0.0\"\nlicence = \"MIT\"\ninlined = false\n"
    );
    let refused = refusal(BUNDLE_BYTES, &record(BUNDLE_BYTES, &extra));
    assert!(refused.contains("devonly@1.0.0 is not in the production tree"));
}

#[test]
fn pin_refuses_a_missing_mermaid_entry() {
    let dropped = without_block(GOOD_PACKAGES, "mermaid");
    let refused = refusal(BUNDLE_BYTES, &record(BUNDLE_BYTES, &dropped));
    assert!(refused.contains("no mermaid entry"));
}

#[test]
fn pin_refuses_a_flipped_inlined_flag() {
    let now_inlined = GOOD_PACKAGES.replacen("inlined = false", "inlined = true", 1);
    let refused = refusal(BUNDLE_BYTES, &record(BUNDLE_BYTES, &now_inlined));
    assert!(refused.contains("no section for inlined package robust-predicates"));
    let now_outside = GOOD_PACKAGES.replacen("inlined = true", "inlined = false", 1);
    let refused = refusal(BUNDLE_BYTES, &record(BUNDLE_BYTES, &now_outside));
    assert!(refused.contains("section for khroma, which is not inlined"));
}

#[test]
fn pin_refuses_a_missing_licence_section() {
    let licences = GOOD_LICENCES.replace("## khroma 2.1.0 (MIT)", "## khroma 2.0.0 (MIT)");
    let refused = refusal_with_licences(&record(BUNDLE_BYTES, GOOD_PACKAGES), &licences);
    assert!(refused.contains("no section for inlined package khroma"));
}

#[test]
fn pin_refuses_an_option_that_is_not_a_side_of_the_licence() {
    let other = GOOD_PACKAGES.replacen("option = \"Apache-2.0\"", "option = \"MIT\"", 1);
    let refused = refusal(BUNDLE_BYTES, &record(BUNDLE_BYTES, &other));
    assert!(refused.contains("option MIT is not a side of"));
}

#[test]
fn pin_refuses_a_key_record_that_differs_from_the_probe_and_the_extra_key() {
    let bundle = BUNDLE_BYTES;
    let tables = format!("{GOOD_PACKAGES}{GOOD_ABSENCE}");
    let probe_only = r#"config_keys = ["secure", "securityLevel"]"#;
    let refused = refusal(bundle, &record_with(bundle, probe_only, 0, &tables));
    assert!(
        refused.contains("config_keys")
            && refused.contains("missing [\\\"deterministicIDSeed\\\"]")
    );
    let added = r#"config_keys = ["deterministicIDSeed", "secure", "securityLevel", "newKey"]"#;
    let refused = refusal(bundle, &record_with(bundle, added, 0, &tables));
    assert!(refused.contains("unexpected [\\\"newKey\\\"]"));
    let twice = r#"config_keys = ["deterministicIDSeed", "secure", "secure", "securityLevel"]"#;
    assert!(refusal(bundle, &record_with(bundle, twice, 0, &tables)).contains("config_keys"));
    let none = record_with(bundle, "", 0, &tables);
    assert!(refusal(bundle, &none).contains("config_keys (0 entries)"));
}

#[test]
fn pin_refuses_a_package_deny_does_not_admit_without_absence_evidence() {
    let bundle = BUNDLE_BYTES;
    let bare = record_with(bundle, GOOD_KEYS, 0, GOOD_PACKAGES);
    assert!(refusal(bundle, &bare).contains("robust-predicates@3.0.3 is not admitted"));
}

#[test]
fn pin_refuses_an_absence_needle_the_bundle_holds() {
    let bundle = b"/*! tiny-pkg MIT */ export const splitter = 134217729;\n";
    let refused = refusal(bundle, &record(bundle, GOOD_PACKAGES));
    assert!(refused.contains("absence needle \\\"134217729\\\" of robust-predicates@3.0.3"));
}

#[test]
fn pin_checks_the_sanitiser_scan() {
    let own = b"/*! tiny-pkg MIT */ var ne=_e.SAFE_FOR_TEMPLATES||!1;\n";
    let tables = format!("{GOOD_PACKAGES}{GOOD_ABSENCE}");
    let counted = record_with(own, GOOD_KEYS, 1, &tables);
    assert_eq!(refusal(own, &counted), "[]");
    let uncounted = record_with(own, GOOD_KEYS, 0, &tables);
    assert!(refusal(own, &uncounted).contains("safe_for_templates_reads is Some(0)"));
    for passed in [
        &b"/*! tiny-pkg MIT */ sanitize(h,{SAFE_FOR_TEMPLATES:!0});\n"[..],
        b"/*! tiny-pkg MIT */ o.SAFE_FOR_TEMPLATES=!0;\n",
        b"/*! tiny-pkg MIT */ SAFE_FOR_TEMPLATES||!1;\n",
        b"/*! tiny-pkg MIT */ a.SAFE_FOR_TEMPLATES||!10;\n",
    ] {
        let refused = refusal(passed, &record(passed, GOOD_PACKAGES));
        assert!(
            refused.contains("outside DOMPurify's own read"),
            "{refused}"
        );
    }
}
