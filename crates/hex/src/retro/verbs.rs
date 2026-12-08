//! The `where`, `read` and `capture` verbs.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::Die;
use super::entry::{self, MAX_ENTRY};
use super::paths::{self, Paths};
use super::store::{self, dump, emit};
use crate::git;

/// What `hex retro capture` was given.
#[derive(Debug)]
pub(super) struct Capture<'a> {
    pub(super) kind: &'a str,
    pub(super) scope: &'a str,
    pub(super) artifact: &'a str,
    pub(super) what: &'a str,
    pub(super) tell: &'a str,
    pub(super) severity: Option<&'a str>,
    pub(super) proposed_change: Option<&'a str>,
    pub(super) evidence: Option<&'a str>,
}

/// True when the inbox is ignored: `check-ignore` says so, or git answers 128 on a bare `<main>`.
fn ignored(paths: &Paths) -> bool {
    let probe = paths.inbox.join("x.json");
    let probe = probe.to_string_lossy();
    let check = git::run(&paths.main, &["check-ignore", "-q", probe.as_ref()]);
    check.code == 0
        || check.code == 128
            && git::run(&paths.main, &["rev-parse", "--is-bare-repository"])
                .stdout
                .trim()
                == "true"
}

fn text(path: &Path) -> Value {
    Value::String(path.to_string_lossy().into_owned())
}

/// `where`: the resolved paths; creates the inbox directories.
pub(super) fn where_(cwd: &Path) -> Result<String, Die> {
    let paths = paths::resolve(cwd)?;
    store::ensure_inbox(&paths)?;
    let ignored = ignored(&paths);
    if !ignored {
        return Err(Die::env(format!(
            "retro inbox {} is not gitignored: restore its .gitignore to `*` and untrack it (git rm -r --cached)",
            paths.inbox.display()
        )));
    }
    Ok(emit(&json!({
        "main": text(&paths.main),
        "toplevel": text(&paths.toplevel),
        "home": paths.home,
        "inbox": text(&paths.inbox),
        "ledger": text(&paths.ledger),
        "reports": text(&paths.reports),
        "ignored": ignored,
    })))
}

/// `read`: the valid entries and the skipped files.
pub(super) fn read(cwd: &Path) -> Result<String, Die> {
    let found = store::read_inbox(&paths::resolve(cwd)?)?;
    let entries: Vec<Value> = found
        .entries
        .into_iter()
        .map(|(file, entry)| json!({"file": file, "entry": entry}))
        .collect();
    let skipped: Vec<Value> = found
        .skipped
        .into_iter()
        .map(|s| json!({"file": s.file, "reason": s.reason}))
        .collect();
    Ok(emit(&json!({"entries": entries, "skipped": skipped})))
}

/// `capture`: validates one self entry and publishes it into the main inbox.
pub(super) fn capture(cwd: &Path, args: &Capture<'_>) -> Result<String, Die> {
    let paths = paths::resolve(cwd)?;
    let now = jiff::Timestamp::now();
    let mut map = Map::new();
    map.insert("v".to_owned(), json!(1));
    map.insert(
        "ts".to_owned(),
        json!(now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()),
    );
    for (key, value) in [
        ("kind", args.kind),
        ("scope", args.scope),
        ("artifact", args.artifact),
        ("what", args.what),
        ("tell", args.tell),
    ] {
        map.insert(key.to_owned(), json!(value));
    }
    for (key, value) in [
        ("severity", args.severity),
        ("proposed_change", args.proposed_change),
        ("evidence", args.evidence),
    ] {
        if let Some(value) = value {
            map.insert(key.to_owned(), json!(value));
        }
    }
    let entry = Value::Object(map);
    let data = dump(&entry);
    let problem = entry::problem(&entry)
        .or_else(|| (data.len() > MAX_ENTRY).then(|| "over 16 KiB".to_owned()));
    if let Some(problem) = problem {
        return Err(Die::invalid(format!("capture: {problem}")));
    }
    store::ensure_inbox(&paths)?;
    let stamp = now.strftime("%Y%m%dT%H%M%SZ").to_string();
    loop {
        // A name clash is 1 in 2^32: draw again.
        let suffix = rand::random::<[u8; 4]>()
            .map(|b| format!("{b:02x}"))
            .concat();
        let name = format!("{stamp}-{suffix}.json");
        if store::publish(&paths.inbox, &name, &data)
            .map_err(|e| Die::env(format!("{:?}: {e}", e.kind())))?
        {
            return Ok(emit(&json!({"file": name})));
        }
    }
}
