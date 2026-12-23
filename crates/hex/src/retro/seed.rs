//! `import`: model-written seed entries from an entries file, all or nothing, or a sibling checkout's
//! harness entries.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::Die;
use super::entry::{self, MAX_ENTRY};
use super::inputs::load_json;
use super::mine::{load_lock, stamp_version};
use super::paths::{self, Paths};
use super::store::{self, dump, emit, publish};
use crate::py::endswith;

/// `.json` names, extended by the `entries` of ledger rows.
const SUFFIX: usize = 14;

/// The last 14 characters: `-<sha8(key)>.json`.
fn tail(name: &str) -> String {
    let count = name.chars().count();
    name.chars().skip(count.saturating_sub(SUFFIX)).collect()
}

pub(super) fn sha8(key: &str) -> String {
    let digest = Sha256::digest(key.as_bytes());
    let head = digest.first_chunk::<4>().copied().unwrap_or_default();
    format!("{:08x}", u32::from_be_bytes(head))
}

/// Python's `doc.get("v") == 1`: `True` and `1.0` count.
fn is_one(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64() == Some(1) || n.as_f64() == Some(1.0),
        _ => false,
    }
}

/// The validated `(file name, bytes)` of every item; the first bad item refuses the file.
fn publications(file: &str, doc: &Value) -> Result<Vec<(String, Vec<u8>)>, Die> {
    let items = doc
        .get("entries")
        .filter(|_| is_one(doc.get("v")))
        .and_then(Value::as_array)
        .filter(|items| !items.is_empty());
    let Some(items) = items else {
        return Err(Die::invalid(format!("{file} holds no entries to import")));
    };
    let mut pubs = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let key = item
            .get("key")
            .and_then(Value::as_str)
            .filter(|k| !k.is_empty());
        let body = item.get("entry");
        let problem = match (key, body) {
            (None, _) => Some("key must be a non-empty string".to_owned()),
            (Some(_), None) => Some("not a JSON object".to_owned()),
            (Some(_), Some(e)) => entry::problem(e).or_else(|| {
                (e.get("source").and_then(Value::as_str) != Some("seed"))
                    .then(|| "source must be seed".to_owned())
            }),
        };
        let data = match (&problem, body) {
            (None, Some(e)) => dump(e),
            _ => Vec::new(),
        };
        if problem.is_some() || data.len() > MAX_ENTRY {
            let why = problem.unwrap_or_else(|| "over 16 KiB".to_owned());
            return Err(Die::invalid(format!("entries[{i}]: {why}")));
        }
        let stamp = body
            .and_then(|e| e.get("ts"))
            .and_then(entry::stamp)
            .unwrap_or_default();
        pubs.push((
            format!("{stamp}-{}.json", sha8(key.unwrap_or_default())),
            data,
        ));
    }
    Ok(pubs)
}

fn names_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned()))
        .collect()
}

/// File names the inbox, `consumed/` and the ledger rows already hold.
fn known_names(paths: &Paths) -> Vec<String> {
    let mut names = names_in(&paths.inbox);
    names.extend(names_in(&paths.inbox.join("consumed")));
    for name in names_in(&paths.ledger)
        .iter()
        .filter(|n| endswith(n, ".json"))
    {
        let row = std::fs::read(paths.ledger.join(name))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let entries = row.as_ref().and_then(|r| r.get("entries"));
        match entries {
            Some(Value::Array(items)) => {
                names.extend(items.iter().filter_map(|v| v.as_str().map(str::to_owned)));
            }
            Some(Value::Object(keys)) => names.extend(keys.keys().cloned()),
            _ => {}
        }
    }
    names
}

/// `import`: writes the seed entries not yet known; nothing at all when one is bad.
pub(super) fn import(cwd: &Path, file: &str) -> Result<String, Die> {
    let paths = paths::resolve(cwd)?;
    let doc = load_json(file)?;
    let pubs = publications(file, &doc)?;
    store::ensure_inbox(&paths)?;
    // A moved `ts` fallback never re-imports: dedupe on the key suffix alone.
    let mut taken: BTreeSet<String> = known_names(&paths).iter().map(|n| tail(n)).collect();
    let mut written = 0;
    for (name, data) in &pubs {
        let fresh = !taken.contains(&tail(name))
            && publish(&paths.inbox, name, data)
                .map_err(|e| Die::env(format!("{:?}: {e}", e.kind())))?;
        written += usize::from(fresh);
        taken.insert(tail(name));
    }
    Ok(emit(
        &json!({"written": written, "skipped": pubs.len() - written}),
    ))
}

/// `import --from`: copies the harness entries of the sibling `checkout` under their own names, those
/// its own retro consumed included. The name is the memory: one this repository holds is not copied again.
///
/// Each copy names its `origin` and carries the version the sibling pins, so `fold` never stamps
/// this repository's. The sibling is only read.
pub(super) fn import_from(cwd: &Path, checkout: &str) -> Result<String, Die> {
    let paths = paths::resolve(cwd)?;
    let sibling = paths::resolve(&cwd.join(checkout)).map_err(|die| Die {
        msg: format!("--from {checkout}: {}", die.msg),
        ..die
    })?;
    let origin = sibling
        .main
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let lock = load_lock(&sibling.main);
    let mut found = store::read_inbox(&sibling)?;
    let consumed = store::read_dir(&sibling, &sibling.inbox.join("consumed"))?;
    found.entries.extend(consumed.entries);
    found.skipped.extend(consumed.skipped);
    let mut unreadable: Vec<Value> = found
        .skipped
        .iter()
        .map(|s| json!({"file": s.file, "reason": s.reason}))
        .collect();
    store::ensure_inbox(&paths)?;
    let known: BTreeSet<String> = known_names(&paths).into_iter().collect();
    let (mut written, mut skipped) = (0, 0);
    for (name, mut entry) in found.entries {
        if entry.get("scope").and_then(Value::as_str) != Some("harness") {
            continue;
        }
        let version = stamp_version(&entry, &lock);
        let Some(fields) = entry.as_object_mut() else {
            continue;
        };
        if let Some(version) = version {
            fields.insert("version".to_owned(), json!(version));
        }
        // An entry the sibling copied from elsewhere keeps its first origin.
        if !fields.get("origin").is_some_and(Value::is_string) {
            fields.insert("origin".to_owned(), json!(origin));
        }
        let data = dump(&entry);
        // The name is foreign too: one `fold` refuses could be neither assigned nor ignored here.
        if name.len() > 200 || name.contains("..") || name.contains('\\') {
            unreadable.push(json!({"file": name, "reason": "not an entry file name"}));
        } else if data.len() > MAX_ENTRY {
            unreadable.push(json!({"file": name, "reason": "over 16 KiB"}));
        } else if !known.contains(&name)
            && publish(&paths.inbox, &name, &data).map_err(|e| store::io_die(&e))?
        {
            written += 1;
        } else {
            skipped += 1;
        }
    }
    Ok(emit(
        &json!({"written": written, "skipped": skipped, "unreadable": unreadable}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha8_is_the_first_eight_hex_digits() {
        assert_eq!(sha8("abc"), "ba7816bf");
    }

    #[test]
    fn tail_keeps_the_last_fourteen_characters() {
        assert_eq!(tail("20260101T000000Z-ba7816bf.json"), "-ba7816bf.json");
        assert_eq!(tail("x"), "x");
    }

    #[test]
    fn version_one_accepts_true_and_a_float() {
        assert!(is_one(Some(&json!(1))) && is_one(Some(&json!(true))) && is_one(Some(&json!(1.0))));
        assert!(!is_one(Some(&json!(2))) && !is_one(Some(&json!("1"))) && !is_one(None));
    }
}
