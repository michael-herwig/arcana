//! Text tests of the shipped `hex/` skill text and templates for component
//! set II (`adr_0034` C-3444, C-3480 to C-3484, C-007): they read files and
//! start no server.
//!
//! The slot table is a crate-private const, so the drift test reads its rows
//! from `slots.rs` as text (slug, heading and need of each `slot(…)` call).

use std::fs;
use std::path::{Path, PathBuf};

use jiff::civil::Date;

/// The repository root, two levels above this crate.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A repository file as text.
fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

const SLOTS_SOURCE: &str = "crates/hex/src/console/render/rules/slots.rs";
const ADR_TEMPLATE: &str = "hex/hex-init/assets/templates/adr.md";

/// One row of the slot table: the heading and the need, as the source spells
/// them.
struct Row {
    heading: String,
    need: String,
}

/// The text between the first and the last double quote of `line`.
fn quoted(line: &str) -> Option<&str> {
    let start = line.find('"')? + 1;
    let end = line.rfind('"')?;
    line.get(start..end)
}

/// The rows of `const SLOTS` in `slots.rs`, in table order.
fn table_rows(source: &str) -> Vec<Row> {
    let mut lines = source
        .lines()
        .skip_while(|line| !line.contains("const SLOTS: ["))
        .skip(1)
        .take_while(|line| !line.starts_with("];"))
        .map(str::trim);
    let mut rows = Vec::new();
    while let Some(line) = lines.next() {
        if line != "slot(" {
            continue;
        }
        let _slug = lines.next();
        let heading = lines.next().and_then(quoted);
        let need = lines.next().map(|line| line.trim_end_matches(','));
        if let (Some(heading), Some(need)) = (heading, need) {
            rows.push(Row {
                heading: heading.to_owned(),
                need: need.to_owned(),
            });
        }
    }
    rows
}

/// What the `<!-- slot: … -->` comment of a row must open with.
fn comment_opening(need: &str) -> &'static str {
    match need {
        "Need::Required" => "<!-- slot: required ·",
        "Need::Optional" => "<!-- slot: optional",
        "Need::Deviates" => "<!-- slot: required when Conventions says deviates",
        "Need::Preview" => "<!-- slot: required when any option has a preview",
        "Need::Contracts" => "<!-- slot: required when Contracts exists",
        "Need::Tier(Tier::Medium)" => "<!-- slot: required at tier medium and above",
        "Need::Tier(Tier::High)" => "<!-- slot: required at tier high and above",
        other => panic!("the slot table has a need this test does not know: {other}"),
    }
}

/// The slot headings of the template with their comments: the title, which
/// carries none, and every heading whose next non-blank line opens a
/// `<!-- slot:` comment. Whitespace in a comment is folded to single spaces.
fn template_slots(template: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = template.lines().collect();
    let mut slots = Vec::new();
    let mut fenced = false;
    let mut in_comment = false;
    let mut first_heading = true;
    for (at, line) in lines.iter().enumerate() {
        if in_comment {
            in_comment = !line.contains("-->");
            continue;
        }
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if line.trim_start().starts_with("<!--") {
            in_comment = !line.contains("-->");
            continue;
        }
        if !line.starts_with('#') {
            continue;
        }
        if first_heading {
            first_heading = false;
            slots.push(((*line).to_owned(), String::new()));
            continue;
        }
        let rest = lines
            .iter()
            .skip(at + 1)
            .skip_while(|l| l.trim().is_empty());
        if !rest
            .clone()
            .next()
            .is_some_and(|l| l.starts_with("<!-- slot:"))
        {
            continue;
        }
        let mut comment = Vec::new();
        for next in rest {
            comment.push(next.trim());
            if next.contains("-->") {
                break;
            }
        }
        slots.push(((*line).to_owned(), comment.join(" ")));
    }
    slots
}

/// C-3444: the template's slot headings and slot comments are the slot
/// table's rows, in order, and each comment opens with its row's need.
#[test]
fn slot_table_matches_template() {
    let rows = table_rows(&read(SLOTS_SOURCE));
    assert!(!rows.is_empty(), "no rows read from {SLOTS_SOURCE}");
    let found = template_slots(&read(ADR_TEMPLATE));
    let table: Vec<&str> = rows.iter().map(|row| row.heading.as_str()).collect();
    let template: Vec<&str> = found.iter().map(|(head, _)| head.as_str()).collect();
    let title = rows.first().map_or("", |row| row.heading.as_str());
    assert!(
        template.first().is_some_and(|head| head.starts_with(title)),
        "the template title must open with {title:?}, found {:?}",
        template.first()
    );
    assert_eq!(
        template.get(1..),
        table.get(1..),
        "the template's slot headings (those followed by a `<!-- slot:` comment) \
         must be the slot table's headings, in order"
    );
    for (row, (head, comment)) in rows.iter().zip(&found).skip(1) {
        let opening = comment_opening(&row.need);
        assert!(
            comment.starts_with(opening),
            "the comment under {head:?} must open with {opening:?}, found {comment:?}"
        );
    }
}

/// C-3444: the first comment line of `adr.md` is `slot-errors-from:
/// YYYY-MM-DD`, a real date; the console reads it for the slot severity.
#[test]
fn template_first_comment_line_is_slot_errors_from_date() {
    let template = read(ADR_TEMPLATE);
    let comment = template
        .split_once("<!--")
        .unwrap_or_else(|| panic!("{ADR_TEMPLATE} has no comment"))
        .1;
    let first = comment
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let value = first
        .strip_prefix("slot-errors-from:")
        .unwrap_or_else(|| panic!("the first comment line is {first:?}, not `slot-errors-from:`"))
        .trim();
    let shaped = value.len() == 10
        && value.char_indices().all(|(at, c)| {
            if matches!(at, 4 | 7) {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        });
    assert!(
        shaped,
        "slot-errors-from must be YYYY-MM-DD, found {value:?}"
    );
    assert!(
        value.parse::<Date>().is_ok(),
        "slot-errors-from {value:?} is no calendar date"
    );
}

const RECORD_BLOCKS: &str = "references/record-blocks.md";

/// C-3481: each skill that writes a design question, an option or an
/// interface change links `record-blocks.md` once and copies none of it.
#[test]
fn each_named_skill_links_record_blocks_once() {
    for skill in [
        "hex-discuss",
        "hex-architect",
        "hex-plan",
        "hex-execute",
        "hex-review",
        "hex-finalize",
    ] {
        let text = read(&format!("hex/{skill}/SKILL.md"));
        let links = text.matches(RECORD_BLOCKS).count();
        assert_eq!(
            links, 1,
            "hex/{skill}/SKILL.md must link {RECORD_BLOCKS} exactly once, found {links}"
        );
    }
}

/// C-3483: the templates keep the sections the console and the lint read.
#[test]
fn templates_carry_their_blocks() {
    let templates = "hex/hex-init/assets/templates";
    for name in ["adr.md", "plan.md"] {
        let text = read(&format!("{templates}/{name}"));
        assert!(
            text.lines().any(|line| line == "## Interface changes"),
            "{name} lacks `## Interface changes`"
        );
    }
    let discussion = read(&format!("{templates}/discussion.md"));
    assert!(
        discussion.contains("::::choice["),
        "discussion.md lacks a `choice` example"
    );
    let review = read(&format!("{templates}/review.md"));
    for needle in [
        "## Black-box review",
        ":::not-verified",
        "- Base:",
        "- Head:",
    ] {
        assert!(review.contains(needle), "review.md lacks `{needle}`");
    }
}

/// The text files under `dir`, sorted, skipping build and vendor directories.
fn text_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if !matches!(name, "node_modules" | "target" | ".git" | "__pycache__") {
                text_files(&path, out);
            }
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("md" | "py" | "toml" | "json" | "sh" | "txt")
        ) {
            out.push(path);
        }
    }
}

/// The owner's link sentence has one owning place, `record-blocks.md`;
/// `goal-prompt.md` points at it.
#[test]
fn console_link_sentence_has_one_owner() {
    let sentence = "When a console runs, write each reference to a record, a step, a contract or an option as its console link.";
    let mut files = Vec::new();
    text_files(&repo_root().join("hex"), &mut files);
    let owners: Vec<String> = files
        .iter()
        .filter(|path| fs::read_to_string(path).is_ok_and(|text| text.contains(sentence)))
        .map(|path| path.display().to_string().replace('\\', "/"))
        .collect();
    assert_eq!(
        owners.len(),
        1,
        "the sentence must occur in exactly one shipped file, found {owners:?}"
    );
    assert!(
        owners
            .iter()
            .all(|owner| owner.ends_with("hex-core/references/record-blocks.md")),
        "the sentence must live in {RECORD_BLOCKS}, found {owners:?}"
    );
    let occurrences = read(&format!("hex/hex-core/{RECORD_BLOCKS}"))
        .matches(sentence)
        .count();
    assert_eq!(
        occurrences, 1,
        "{RECORD_BLOCKS} must hold the sentence once"
    );
    let prompt = read("hex/hex-loop/assets/goal-prompt.md");
    assert!(
        prompt.contains("record-blocks.md"),
        "goal-prompt.md must point at record-blocks.md"
    );
}

/// C-3484: the four plugin-eval cases exist, each with its own scaffold and
/// a name equal to its directory.
#[test]
fn eval_cases_exist_with_scaffolds() {
    for case in [
        "architect-option-previews",
        "discuss-choice-preview",
        "plan-interface-changes",
        "review-record-honest",
    ] {
        let dir = format!("hex/evals/plugin-eval/evals/{case}");
        let yaml = read(&format!("{dir}/case.yaml"));
        assert!(
            yaml.contains(&format!("name: {case}\n")),
            "{dir}/case.yaml must be named {case}"
        );
        assert!(
            yaml.contains("scaffold_script: scaffold.sh"),
            "{dir}/case.yaml must use its own scaffold.sh"
        );
        let scaffold = read(&format!("{dir}/scaffold.sh"));
        assert!(
            scaffold.starts_with("#!/usr/bin/env bash"),
            "{dir}/scaffold.sh needs a shebang"
        );
    }
}

/// C-3484: `task hex:verify` lints the four templates and the examples of
/// `record-blocks.md` with `hex lint`.
#[test]
fn taskfile_lints_templates_and_examples() {
    let taskfile = read("taskfiles/hex.taskfile.yml");
    assert!(
        taskfile.contains("- task: lint-records"),
        "`verify` must run the lint-records task"
    );
    for needle in [
        "templates/adr.md",
        "templates/plan.md",
        "templates/discussion.md",
        "templates/review.md",
        "references/record-blocks.md",
        "-- lint ",
    ] {
        assert!(
            taskfile.contains(needle),
            "taskfiles/hex.taskfile.yml lacks `{needle}`"
        );
    }
}
