//! The ADR, plan and research checks of `kb lint`, and `kb index`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::text::{Res, adr_id_scan, block, field, has_standalone, is_md, read_lines};
use crate::py::{py_split, py_strip, re, repr};
use crate::report::{Level, Report};
use crate::state::md_files;

const ADR_STATUS: [&str; 5] = [
    "Proposed",
    "Accepted",
    "Rejected",
    "Deprecated",
    "Superseded",
];
const PLAN_STATES: &str = "planning, plan-approved, executing, review, landing, done";
const RESEARCH_STATUS: [&str; 6] = [
    "current",
    "record",
    "superseded-by",
    "superseded-in-part-by",
    "archived",
    "stale",
];
const RESEARCH_FIELDS: [&str; 5] = ["Date", "Expires", "Status", "Supersedes", "Feeds"];
/// Research dated on or after this carries the full header.
const HEADER_FROM: &str = "2026-11-01";
const SYSTEM_DESIGN: &str = "_system_design.md";

static ISO: LazyLock<Regex> = LazyLock::new(|| re(r"^\d{4}-\d{2}-\d{2}"));
static STATUS_BOLD: LazyLock<Regex> = LazyLock::new(|| re(r"^\*\*Status:\*\*[\s\x1c-\x1f]*(.*)"));
static STATUS_PLAIN: LazyLock<Regex> = LazyLock::new(|| re(r"^Status:[\s\x1c-\x1f]*(.*)"));
static ALPHA: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z]+"));
static ADR_NUM: LazyLock<Regex> = LazyLock::new(|| re(r"adr_(\d{4})"));
static BY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bby\b(.*)"));
static PARENS: LazyLock<Regex> = LazyLock::new(|| re(r"\([^)]*\)"));
static PLAN_STATE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^-[\s\x1c-\x1f]+State:[\s\x1c-\x1f]*(.*)"));
static HTML_COMMENT: LazyLock<Regex> = LazyLock::new(|| re(r"<!--.*"));
static STATUS_WORD: LazyLock<Regex> = LazyLock::new(|| re(r"^[a-z-]+"));
static LINK_CELL: LazyLock<Regex> = LazyLock::new(|| re(r"^\[[^\]]*\]\(([^)]+)\)"));

/// The file name of `path`, or "".
pub(super) fn name_of(path: &Path) -> &str {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
}

/// `path` relative to `root`, POSIX form; the paths here are built from `root`.
pub(super) fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Python's `%s` of a sorted set of ids: `['0001', '0002']`.
fn list_repr(ids: &BTreeSet<String>) -> String {
    let items: Vec<String> = ids.iter().map(|id| repr(id)).collect();
    format!("[{}]", items.join(", "))
}

fn adr_ids(text: &str) -> BTreeSet<String> {
    adr_id_scan(&PARENS.replace_all(text, " "))
        .into_iter()
        .collect()
}

fn adr_status(lines: &[String]) -> Option<(String, usize)> {
    lines.iter().enumerate().find_map(|(i, line)| {
        let caps = STATUS_BOLD
            .captures(line)
            .or_else(|| STATUS_PLAIN.captures(line))?;
        Some((
            py_strip(caps.get(1).map_or("", |m| m.as_str())).to_owned(),
            i + 1,
        ))
    })
}

fn first_alpha(value: &str) -> &str {
    ALPHA.find(value).map_or("", |m| m.as_str())
}

/// `re.search(r"adr_(\d{4})", name).group(1)`; the Python raises on no match.
fn adr_num(name: &str) -> Res<String> {
    ADR_NUM
        .captures(name)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_owned())
        .ok_or_else(|| format!("Error: no adr_NNNN in {name}"))
}

fn has_num(file: &Path, num: &str) -> bool {
    name_of(file).starts_with(&format!("adr_{num}_"))
}

pub(super) fn check_adrs(root: &Path, ahome: &Path, rep: &mut Report) -> Res<()> {
    let files: Vec<PathBuf> = md_files(ahome)
        .into_iter()
        .filter(|f| name_of(f).starts_with("adr_"))
        .collect();
    rep.counts.insert("adrs".to_owned(), json!(files.len()));
    let status_list = ADR_STATUS.join(", ");
    for f in &files {
        check_adr(root, f, &files, &status_list, rep)?;
    }
    Ok(())
}

/// One ADR file: its status word, system-design mirror and supersession rules.
fn check_adr(
    root: &Path,
    f: &Path,
    files: &[PathBuf],
    status_list: &str,
    rep: &mut Report,
) -> Res<()> {
    let p = rel(root, f);
    let lines = read_lines(f)?;
    let Some((value, ln)) = adr_status(&lines) else {
        rep.add(Level::Error, "adr-status", &p, None, "no Status line");
        return Ok(());
    };
    let word = first_alpha(&value);
    if !ADR_STATUS.contains(&word) {
        let msg = format!("Status {} is not one of {status_list}", repr(word));
        rep.add(Level::Error, "adr-status", &p, Some(ln), &msg);
        return Ok(());
    }
    if name_of(f).ends_with(SYSTEM_DESIGN) {
        let num = adr_num(name_of(f))?;
        let comp = files
            .iter()
            .find(|c| has_num(c, &num) && !name_of(c).ends_with(SYSTEM_DESIGN));
        if let Some(comp) = comp
            && let Some((cst, _)) = adr_status(&read_lines(comp)?)
        {
            let cword = ALPHA.find(&cst).map(|m| m.as_str());
            if let Some(cword) = cword.filter(|w| *w != word) {
                let msg = format!("Status {word} does not mirror {} ({cword})", name_of(comp));
                rep.add(Level::Error, "adr-status", &p, Some(ln), &msg);
            }
        }
        return Ok(());
    }
    let sb = field(&lines, "Superseded By");
    let sb_text = sb
        .as_ref()
        .map_or_else(String::new, |s| block(&lines, s.idx, &s.value));
    let sb_ids = adr_ids(&sb_text);
    if word != "Superseded" {
        if !sb_ids.is_empty() && !sb_text.to_lowercase().contains("in part") {
            let names = sb_ids.iter().cloned().collect::<Vec<_>>().join(", ");
            let msg = format!(
                "Superseded By names {names} but Status is {word} and the field lacks 'in part'"
            );
            let at = sb.as_ref().map(|s| s.line);
            rep.add(Level::Error, "adr-supersession", &p, at, &msg);
        }
        return Ok(());
    }
    let ids = BY.captures(&value).map_or_else(BTreeSet::new, |c| {
        adr_ids(c.get(1).map_or("", |m| m.as_str()))
    });
    if ids.is_empty() {
        let msg = "Superseded status names no successor";
        rep.add(Level::Error, "adr-supersession", &p, Some(ln), msg);
        return Ok(());
    }
    match &sb {
        None => rep.add(
            Level::Error,
            "adr-supersession",
            &p,
            None,
            "Superseded By field is missing or N/A",
        ),
        Some(s) if s.value.to_uppercase().starts_with("N/A") => rep.add(
            Level::Error,
            "adr-supersession",
            &p,
            Some(s.line),
            "Superseded By field is missing or N/A",
        ),
        Some(s) if sb_ids != ids => {
            let msg = format!(
                "Superseded By names {} but Status names {}",
                list_repr(&sb_ids),
                list_repr(&ids)
            );
            rep.add(Level::Error, "adr-supersession", &p, Some(s.line), &msg);
        }
        Some(_) => {}
    }
    check_successors(f, &p, &ids, ln, files, rep)
}

/// Each named successor exists and carries a `Supersedes` line naming this ADR.
fn check_successors(
    f: &Path,
    p: &str,
    ids: &BTreeSet<String>,
    ln: usize,
    files: &[PathBuf],
    rep: &mut Report,
) -> Res<()> {
    let me = adr_num(name_of(f))?;
    for sid in ids {
        let mut cands: Vec<&PathBuf> = files.iter().filter(|c| has_num(c, sid)).collect();
        cands.sort_by_key(|c| name_of(c).ends_with(SYSTEM_DESIGN));
        let Some(cand) = cands.first() else {
            let msg = format!("successor adr_{sid} has no file");
            rep.add(Level::Error, "adr-supersession", p, Some(ln), &msg);
            continue;
        };
        let slines = read_lines(cand)?;
        let text = field(&slines, "Supersedes")
            .map_or_else(String::new, |s| block(&slines, s.idx, &s.value));
        if !has_standalone(&text, &me) {
            let msg = format!(
                "successor {} has no Supersedes line naming adr_{me}",
                name_of(cand)
            );
            rep.add(Level::Error, "adr-supersession", p, Some(ln), &msg);
        }
    }
    Ok(())
}

pub(super) fn check_plans(root: &Path, phome: &Path, rep: &mut Report) -> Res<()> {
    let files = md_files(phome);
    let mut skipped = 0;
    for f in &files {
        let lines = read_lines(f)?;
        let found = lines
            .iter()
            .take(40)
            .enumerate()
            .find_map(|(i, l)| PLAN_STATE.captures(l).map(|c| (i, c)));
        let Some((i, caps)) = found else {
            skipped += 1;
            continue;
        };
        let value = HTML_COMMENT.replace(caps.get(1).map_or("", |m| m.as_str()), "");
        let first = py_split(&value).next();
        if !first.is_some_and(|t| PLAN_STATES.split(", ").any(|s| s == t)) {
            let msg = format!(
                "State {} is not one of {PLAN_STATES}",
                repr(first.unwrap_or_default())
            );
            rep.add(Level::Error, "plan-state", &rel(root, f), Some(i + 1), &msg);
        }
    }
    rep.counts.insert("plans".to_owned(), json!(files.len()));
    rep.counts
        .insert("plans_without_state".to_owned(), json!(skipped));
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Date,
    Na,
    Trigger,
}

/// A leading ISO date (trailing text is a note), `N/A`, or any other trigger text.
fn parse_expires(value: &str) -> (Option<jiff::civil::Date>, Kind) {
    let v = py_strip(value);
    if let Some(m) = ISO.find(v) {
        let part =
            |range: std::ops::Range<usize>| -> Option<i16> { m.as_str().get(range)?.parse().ok() };
        let date = match (part(0..4), part(5..7), part(8..10)) {
            (Some(y), Some(mo), Some(d)) if y > 0 => i8::try_from(mo)
                .ok()
                .zip(i8::try_from(d).ok())
                .and_then(|(mo, d)| jiff::civil::Date::new(y, mo, d).ok()),
            _ => None,
        };
        return date.map_or((None, Kind::Trigger), |d| (Some(d), Kind::Date));
    }
    if v.to_uppercase().starts_with("N/A") {
        return (None, Kind::Na);
    }
    (None, Kind::Trigger)
}

/// `(?<!\\)\|` split of a table row; cells stripped.
fn row_cells(line: &str) -> Vec<String> {
    let inner = py_strip(line).trim_matches('|');
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut prev = None;
    for c in inner.chars() {
        if c == '|' && prev != Some('\\') {
            cells.push(py_strip(&cell).to_owned());
            cell.clear();
        } else {
            cell.push(c);
        }
        prev = Some(c);
    }
    cells.push(py_strip(&cell).to_owned());
    cells
}

struct Row {
    name: String,
    cells: Vec<String>,
    line: usize,
}

/// INDEX.md table rows keyed by the first cell, in first-seen order.
fn index_rows(path: &Path) -> Res<Vec<Row>> {
    let mut rows: Vec<Row> = Vec::new();
    for (i, line) in read_lines(path)?.iter().enumerate() {
        if !line.starts_with('|') {
            continue;
        }
        let cells = row_cells(line);
        let first = cells.first().map_or("", String::as_str);
        let name = LINK_CELL
            .captures(first)
            .and_then(|c| c.get(1))
            .map_or_else(|| first.trim_matches('`'), |m| m.as_str())
            .to_owned();
        if !is_md(&name) {
            continue;
        }
        let row = Row {
            name,
            cells,
            line: i + 1,
        };
        match rows.iter_mut().find(|r| r.name == row.name) {
            Some(old) => *old = row,
            None => rows.push(row),
        }
    }
    Ok(rows)
}

fn research_files(rhome: &Path) -> Vec<PathBuf> {
    md_files(rhome)
        .into_iter()
        .filter(|f| name_of(f) != "INDEX.md")
        .collect()
}

pub(super) fn check_research(
    root: &Path,
    rhome: &Path,
    rep: &mut Report,
    today: jiff::civil::Date,
) -> Res<()> {
    let idx = rhome.join("INDEX.md");
    let has_idx = idx.is_file();
    let files = research_files(rhome);
    let rows = if has_idx {
        index_rows(&idx)?
    } else {
        Vec::new()
    };
    if has_idx {
        for f in &files {
            if !rows.iter().any(|r| r.name == name_of(f)) {
                let msg = "not listed in INDEX.md";
                rep.add(Level::Error, "research-index", &rel(root, f), None, msg);
            }
        }
        for row in &rows {
            if !rhome.join(&row.name).is_file() {
                let msg = format!("INDEX.md links missing file {}", row.name);
                rep.add(
                    Level::Error,
                    "research-index",
                    &rel(root, &idx),
                    Some(row.line),
                    &msg,
                );
            }
        }
    }
    let mut kinds = [0_usize; 3];
    let status_list = RESEARCH_STATUS.join(", ");
    let all = files.iter().chain(has_idx.then_some(&idx));
    for f in all {
        let p = rel(root, f);
        let lines = read_lines(f)?;
        let date = field(&lines, "Date");
        let exp = field(&lines, "Expires");
        let status = field(&lines, "Status");
        let (d, kind) = exp.as_ref().map_or((None, None), |e| {
            let (d, k) = parse_expires(&e.value);
            (d, Some(k))
        });
        match kind {
            Some(Kind::Date) => kinds[0] += 1,
            Some(Kind::Na) => kinds[1] += 1,
            Some(Kind::Trigger) => kinds[2] += 1,
            None => {}
        }
        let full = date.as_ref().is_some_and(|dt| {
            ISO.is_match(&dt.value)
                && dt.value.chars().take(10).collect::<String>().as_str() >= HEADER_FROM
        });
        if !full {
            continue;
        }
        for name in RESEARCH_FIELDS {
            if field(&lines, name).is_none() {
                let msg = format!("missing header field {name}");
                rep.add(Level::Error, "research-header", &p, None, &msg);
            }
        }
        let word = status
            .as_ref()
            .and_then(|s| STATUS_WORD.find(&s.value))
            .map_or("", |m| m.as_str());
        if let Some(s) = &status
            && !RESEARCH_STATUS.contains(&word)
        {
            let msg = format!("Status {} is not one of {status_list}", repr(word));
            rep.add(Level::Error, "research-header", &p, Some(s.line), &msg);
        }
        if let (Some(Kind::Date), Some(d), Some(e)) = (kind, d, &exp)
            && d < today
            && word == "current"
        {
            let msg = format!("Status is current but Expires {d} has passed");
            rep.add(Level::Warning, "research-expires", &p, Some(e.line), &msg);
        }
    }
    rep.counts.insert("research".to_owned(), json!(files.len()));
    rep.counts.insert(
        "expires".to_owned(),
        json!({"date": kinds[0], "na": kinds[1], "trigger": kinds[2]}),
    );
    Ok(())
}

/// A header's date and status cells; an ISO date is cut to its 10 characters.
fn header_cells(path: &Path) -> Res<(Option<String>, Option<String>)> {
    let lines = read_lines(path)?;
    let date = field(&lines, "Date").map(|f| {
        ISO.find(&f.value)
            .map_or_else(|| f.value.clone(), |m| m.as_str().to_owned())
    });
    Ok((date, field(&lines, "Status").map(|f| f.value)))
}

/// The `kb index` result and its text lines.
pub(super) fn index(
    root: &Path,
    rhome: &Path,
    check: bool,
) -> Res<(serde_json::Map<String, Value>, Vec<String>)> {
    let idx = rhome.join("INDEX.md");
    let table = if idx.is_file() {
        index_rows(&idx)?
    } else {
        Vec::new()
    };
    let mut rows = Vec::new();
    let mut errors: Vec<Value> = Vec::new();
    let finding = |line: Option<usize>, message: String| json!({"check": "index-row", "path": rel(root, &idx), "line": line, "message": message});
    for f in research_files(rhome) {
        let (date, status) = header_cells(&f)?;
        let shown = |v: &Option<String>| match v.as_deref() {
            None | Some("") => "(no header)".to_owned(),
            Some(text) => text.to_owned(),
        };
        rows.push(json!({"file": name_of(&f), "date": shown(&date), "status": shown(&status)}));
        if !check || status.as_deref().is_none_or(str::is_empty) {
            continue;
        }
        let Some(row) = table.iter().find(|r| r.name == name_of(&f)) else {
            errors.push(finding(None, format!("no row for {}", name_of(&f))));
            continue;
        };
        let cell = |n: usize| row.cells.get(n).map_or("", String::as_str);
        for (label, want, got) in [("Date", &date, cell(1)), ("Status", &status, cell(2))] {
            if want.as_deref() != Some(got) {
                let shown = want.as_deref().map_or_else(|| "None".to_owned(), repr);
                let msg = format!(
                    "{}: {label} has {}, header says {shown}",
                    name_of(&f),
                    repr(got)
                );
                errors.push(finding(Some(row.line), msg));
            }
        }
    }
    let mut lines: Vec<String> = rows
        .iter()
        .map(|r| {
            let get = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default();
            format!(
                "| [{0}]({0}) | {1} | {2} |",
                get("file"),
                get("date"),
                get("status")
            )
        })
        .collect();
    for e in &errors {
        lines.push(super::format_finding("ERROR", e, true));
    }
    let mut result = serde_json::Map::new();
    result.insert("ok".to_owned(), Value::Bool(errors.is_empty()));
    result.insert("command".to_owned(), json!("kb index"));
    result.insert("rows".to_owned(), Value::Array(rows));
    result.insert("errors".to_owned(), Value::Array(errors));
    Ok((result, lines))
}
