//! The instruction budgets of `kb lint`: skills, descriptions, bare "never"
//! sentences, the state rule, contract-id readers and the constitution size.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, json};

use super::records::{name_of, rel};
use super::text::{
    Res, bare_never_lines, contract_ids, decode_ignore, front, front_description, is_md, listed,
    read, read_lines,
};
use crate::py::{py_split, py_strip, splitlines};
use crate::report::{Level, Report};
use crate::state::md_files;

const CONSTITUTION_MAX_WORDS: usize = 5000;
const SKILL_MAX_LINES: usize = 500;
const SKILL_MAX_TOKENS: usize = 5000;
const DESCRIPTION_MAX: usize = 1024;
const LOOP_DESCRIPTION_MAX: usize = 300;
const RULE_MAX_LINES: usize = 10;

/// Every entry under `dir`, directory symlinks not followed.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        out.push(path.clone());
        if is_dir {
            walk(&path, out);
        }
    }
}

/// Contract ids that a test or an eval mentions; run records are left out.
fn id_readers(hexdir: &Path) -> Res<HashSet<String>> {
    let mut seen = HashSet::new();
    for d in ["tests", "evals"] {
        let dir = hexdir.join(d);
        let mut all = Vec::new();
        walk(&dir, &mut all);
        for f in all {
            let skipped = f.strip_prefix(hexdir).is_ok_and(|r| {
                r.components()
                    .any(|c| matches!(c.as_os_str().to_str(), Some("__pycache__" | "records")))
            });
            if !f.is_file() || name_of(&f) == "test_kb.py" || skipped {
                continue;
            }
            let bytes = std::fs::read(&f)
                .map_err(|e| format!("Error: cannot read {}: {e}", f.display()))?;
            seen.extend(contract_ids(&decode_ignore(&bytes)));
        }
    }
    Ok(seen)
}

/// The markdown a model reads: `hex-*/**/*.md`, `agents/*.md`, `hex-state.md`.
fn shipped_markdown(hexdir: &Path) -> Vec<PathBuf> {
    let mut files = BTreeSet::new();
    if let Ok(entries) = std::fs::read_dir(hexdir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if name_of(&path).starts_with("hex-") && path.is_dir() {
                let mut all = Vec::new();
                walk(&path, &mut all);
                files.extend(all.into_iter().filter(|f| is_md(name_of(f))));
            }
        }
    }
    files.extend(md_files(&hexdir.join("agents")));
    let state_md = hexdir.join("hex-state.md");
    if state_md.is_file() {
        files.insert(state_md);
    }
    files.into_iter().collect()
}

fn check_description(
    rep: &mut Report,
    level: Level,
    p: &str,
    lines: &[String],
    cap: usize,
) -> usize {
    let found = front_description(lines);
    if let Some((text, line)) = &found {
        let chars = text.chars().count();
        if chars > cap {
            let msg = format!("description is {chars} characters, cap {cap}");
            rep.add(level, "budget-description", p, Some(*line), &msg);
        }
    }
    found.map_or(0, |(text, _)| text.chars().count())
}

fn check_never(rep: &mut Report, level: Level, p: &str, text: &str) -> usize {
    let hits = bare_never_lines(text);
    if !hits.is_empty() {
        let numbers: Vec<String> = hits.iter().map(|(n, _)| n.to_string()).collect();
        let msg = format!(
            "{} bare 'never' sentences, cap 0 (give scope and reason); lines {}",
            hits.len(),
            listed(&numbers)
        );
        rep.add(level, "budget-never", p, None, &msg);
    }
    hits.len()
}

pub(super) fn check_budgets(root: &Path, rep: &mut Report, strict: bool) -> Res<()> {
    let hexdir = root.join("hex");
    if !hexdir.is_dir() {
        return Ok(());
    }
    let level = if strict { Level::Error } else { Level::Warning };
    check_skills(root, &hexdir, rep, level)?;
    for f in md_files(&hexdir.join("agents")) {
        check_description(
            rep,
            level,
            &rel(root, &f),
            &read_lines(&f)?,
            DESCRIPTION_MAX,
        );
    }
    check_rule_body(root, &hexdir, rep, level)?;
    check_contract_ids(root, &hexdir, rep, level)?;
    check_constitution(root, &hexdir, rep)
}

/// Every `hex/*/SKILL.md`: size, description and bare-never budgets, plus the `skills` counts.
fn check_skills(root: &Path, hexdir: &Path, rep: &mut Report, level: Level) -> Res<()> {
    let mut per = Map::new();
    let mut skill_dirs: Vec<PathBuf> = std::fs::read_dir(hexdir)
        .into_iter()
        .flat_map(|rd| rd.flatten().map(|e| e.path()))
        .collect();
    skill_dirs.sort();
    for dir in skill_dirs {
        let f = dir.join("SKILL.md");
        if !f.is_file() {
            continue;
        }
        let text = read(&f)?;
        let lines: Vec<String> = splitlines(&text).into_iter().map(str::to_owned).collect();
        let n_lines = lines.len();
        let tokens = text.chars().count().div_ceil(4);
        let p = rel(root, &f);
        let mut over = Vec::new();
        if n_lines > SKILL_MAX_LINES {
            over.push(format!("{n_lines} lines, budget {SKILL_MAX_LINES}"));
        }
        if tokens > SKILL_MAX_TOKENS {
            over.push(format!("about {tokens} tokens, budget {SKILL_MAX_TOKENS}"));
        }
        if !over.is_empty() {
            rep.add(level, "budget-skill", &p, None, &over.join("; "));
        }
        let cap = if name_of(&dir) == "hex-loop" {
            LOOP_DESCRIPTION_MAX
        } else {
            DESCRIPTION_MAX
        };
        let description_chars = check_description(rep, level, &p, &lines, cap);
        let bare_never = check_never(rep, level, &p, &text);
        per.insert(
            name_of(&dir).to_owned(),
            json!({"lines": n_lines, "tokens": tokens,
                   "description_chars": description_chars, "bare_never": bare_never}),
        );
    }
    rep.counts.insert("skills".to_owned(), per.into());
    Ok(())
}

/// `hex/hex-state.md`: bare-never count and the rule-body line cap.
fn check_rule_body(root: &Path, hexdir: &Path, rep: &mut Report, level: Level) -> Res<()> {
    let state_md = hexdir.join("hex-state.md");
    if state_md.is_file() {
        let text = read(&state_md)?;
        let lines: Vec<String> = splitlines(&text).into_iter().map(str::to_owned).collect();
        let p = rel(root, &state_md);
        check_never(rep, level, &p, &text);
        let first = front(&lines).1;
        let body: Vec<usize> = lines
            .iter()
            .enumerate()
            .skip(first)
            .filter(|(_, l)| !py_strip(l).is_empty() && !l.starts_with('#'))
            .map(|(i, _)| i + 1)
            .collect();
        rep.counts
            .insert("rule_lines".to_owned(), json!(body.len()));
        if body.len() > RULE_MAX_LINES {
            let over: Vec<String> = body
                .iter()
                .skip(RULE_MAX_LINES)
                .map(ToString::to_string)
                .collect();
            let msg = format!(
                "rule body is {} lines, cap {RULE_MAX_LINES}; over the cap at lines {}",
                body.len(),
                listed(&over)
            );
            rep.add(level, "budget-rule", &p, None, &msg);
        }
    }
    Ok(())
}

/// Contract ids mentioned in shipped markdown that no test or eval reads.
fn check_contract_ids(root: &Path, hexdir: &Path, rep: &mut Report, level: Level) -> Res<()> {
    let read_ids = id_readers(hexdir)?;
    let mut unread_total = 0;
    for f in shipped_markdown(hexdir) {
        let hits: Vec<(String, usize)> = read_lines(&f)?
            .iter()
            .enumerate()
            .flat_map(|(n, line)| {
                contract_ids(line)
                    .into_iter()
                    .filter(|id| !read_ids.contains(id))
                    .map(move |id| (id, n + 1))
            })
            .collect();
        unread_total += hits.len();
        if !hits.is_empty() {
            let shown: Vec<String> = hits
                .iter()
                .map(|(id, n)| format!("{id} (line {n})"))
                .collect();
            let msg = format!(
                "{} contract id mentions that no test or eval reads, cap 0: {}",
                hits.len(),
                listed(&shown)
            );
            rep.add(level, "budget-contract-id", &rel(root, &f), None, &msg);
        }
    }
    rep.counts
        .insert("contract_ids".to_owned(), json!(unread_total));
    Ok(())
}

/// `hex/DESIGN.md` word cap.
fn check_constitution(root: &Path, hexdir: &Path, rep: &mut Report) -> Res<()> {
    let design = hexdir.join("DESIGN.md");
    if design.is_file() {
        let words = py_split(&read(&design)?).count();
        rep.counts
            .insert("constitution_words".to_owned(), json!(words));
        if words > CONSTITUTION_MAX_WORDS {
            let msg = format!("{words} words, cap {CONSTITUTION_MAX_WORDS}");
            rep.add(
                Level::Error,
                "constitution-words",
                &rel(root, &design),
                None,
                &msg,
            );
        }
    }
    Ok(())
}
