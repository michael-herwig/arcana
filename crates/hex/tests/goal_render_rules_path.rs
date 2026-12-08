//! Where the `goal render` paste says the run rules are: the installed
//! `hex-loop` skill's file when one is on disk, so a pasted session reads it
//! without searching the disk; the skill-relative name when none is.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::loopfix::{GOAL, LoopFix};

const RELATIVE: &str = "hex-loop/assets/goal-prompt.md";

/// The installed copy under `base`, one component at a time, so the separators
/// are the platform's whatever `RELATIVE` spells.
fn installed(base: &Path) -> PathBuf {
    RELATIVE
        .split('/')
        .fold(base.join(".claude").join("skills"), |dir, part| {
            dir.join(part)
        })
}

/// The sentence of the paste that names the run rules.
fn rules_clause(fix: &LoopFix) -> String {
    let run = fix.run_json(&["goal", "render", GOAL, "--carrier", "guard"]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let paste = run.json.as_ref().and_then(|d| d["paste"].as_str());
    let paste = paste.unwrap_or_else(|| panic!("a paste in {:?}", run.stdout));
    let first = paste.lines().next().unwrap_or_default();
    let (_, tail) = first
        .split_once("under the run rules in ")
        .unwrap_or_else(|| panic!("the first line names the run rules: {first}"));
    tail.split_once("; both bind")
        .unwrap_or_else(|| panic!("the clause ends at `; both bind`: {tail}"))
        .0
        .to_owned()
}

fn install(base: &Path) {
    let file = installed(base);
    let dir = file.parent().unwrap_or(base);
    fs::create_dir_all(dir).unwrap_or_else(|error| panic!("{} is created: {error}", dir.display()));
    fs::write(&file, "rules\n")
        .unwrap_or_else(|error| panic!("{} is written: {error}", file.display()));
}

#[test]
fn the_paste_names_the_project_copy_by_its_absolute_path() {
    let fix = LoopFix::new();
    install(fix.root());
    let root = dunce::canonicalize(fix.root())
        .unwrap_or_else(|error| panic!("the root resolves: {error}"));
    assert_eq!(rules_clause(&fix), installed(&root).display().to_string());
}

#[test]
fn the_paste_falls_back_to_the_home_copy() {
    let fix = LoopFix::new();
    install(fix.home());
    assert_eq!(
        rules_clause(&fix),
        installed(fix.home()).display().to_string()
    );
}

#[test]
fn the_project_copy_wins_over_the_home_copy() {
    let fix = LoopFix::new();
    install(fix.home());
    install(fix.root());
    let root = dunce::canonicalize(fix.root())
        .unwrap_or_else(|error| panic!("the root resolves: {error}"));
    let clause = rules_clause(&fix);
    assert_eq!(clause, installed(&root).display().to_string());
    assert!(
        !clause.contains(&fix.home().display().to_string()),
        "the home copy is not named: {clause}"
    );
}

#[test]
fn the_paste_keeps_the_skill_relative_name_when_no_copy_is_installed() {
    assert_eq!(rules_clause(&LoopFix::new()), RELATIVE);
}
