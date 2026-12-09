//! Text tests of the shipped `hex/hex-diagram/` skill (`adr_0035` C-3560 to
//! C-3565, C-3569, C-3596): they read files, lint every example with the
//! crate's own `lint`, and run the examples through the Mermaid oracle
//! package when `node` and its modules are present. They start no server.
//!
//! An example is a ```` ```mermaid ```` fence without `render=false`. A fence
//! with `render=false` is a pitfall or a teaching source; `pitfalls.md` holds
//! those, in three sections, and the oracle confirms each section's claim.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use hex::console::diagram::types::TABLE;
use hex::console::model::Severity;
use hex::console::render::lint;

const SKILL: &str = "hex/hex-diagram/SKILL.md";
const REFERENCES: [&str; 9] = [
    "flow-activity",
    "sequence",
    "state",
    "class",
    "er",
    "c4",
    "schedule",
    "pitfalls",
    "text-alternatives",
];

/// C-3561's description, one line.
const DESCRIPTION: &str = "Use when a record, plan, ADR, discussion, review or answer explains flow, order, lifecycle, structure, a data model or an architecture in prose or ASCII art; when the user asks to draw, sketch or diagram something (flowchart, activity, sequence, state, class, UML, ER, data model, C4, architecture, gantt, timeline); or when a Mermaid block fails `hex lint`.";

/// The repository root, two levels above this crate.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A repository file as text.
fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn reference(stem: &str) -> String {
    format!("hex/hex-diagram/references/{stem}.md")
}

/// Every file of the skill: the entry file, then the nine references.
fn skill_files() -> Vec<String> {
    let mut files = vec![SKILL.to_owned()];
    files.extend(REFERENCES.iter().map(|stem| reference(stem)));
    files
}

/// A ```` ```mermaid ```` fence of a skill file.
struct Fence {
    file: String,
    /// 1-based line of the opening fence.
    line: usize,
    info: String,
    body: String,
    /// The `##` heading the fence sits under, if any.
    section: String,
}

impl Fence {
    fn rendered(&self) -> bool {
        !self.info.contains("render=false")
    }

    fn at(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }
}

/// The `mermaid` fences of `text`, in order.
fn fences_of(file: &str, text: &str) -> Vec<Fence> {
    let mut found = Vec::new();
    let mut section = String::new();
    let mut open: Option<Fence> = None;
    for (index, line) in text.lines().enumerate() {
        if let Some(fence) = open.as_mut() {
            if line.trim_end() == "```" {
                found.extend(open.take());
            } else {
                fence.body.push_str(line);
                fence.body.push('\n');
            }
        } else if let Some(info) = line.strip_prefix("```mermaid") {
            open = Some(Fence {
                file: file.to_owned(),
                line: index + 1,
                info: info.trim().to_owned(),
                body: String::new(),
                section: section.clone(),
            });
        } else if let Some(heading) = line.strip_prefix("## ") {
            heading.trim().clone_into(&mut section);
        }
    }
    assert!(open.is_none(), "{file}: a mermaid fence never closes");
    found
}

fn all_fences() -> Vec<Fence> {
    skill_files()
        .iter()
        .flat_map(|file| fences_of(file, &read(file)))
        .collect()
}

/// The value of the front matter key `key`, on one line.
fn front_matter(text: &str, key: &str) -> Option<String> {
    let body = text.strip_prefix("---\n")?;
    let head = body.get(..body.find("\n---")?)?;
    let prefix = format!("{key}: ");
    head.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .map(str::to_owned)
}

/// Cells of one table row, trimmed.
fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

/// The body rows of the table whose header row starts with `first`.
fn table(text: &str, first: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let mut lines = text
        .lines()
        .skip_while(|line| !line.trim_start_matches('|').trim().starts_with(first));
    let header = cells(
        lines
            .next()
            .unwrap_or_else(|| panic!("no table with {first:?}")),
    );
    let rows = lines
        .skip(1)
        .take_while(|line| line.starts_with('|'))
        .map(cells)
        .collect();
    (header, rows)
}

/// The type table of C-3562, as the skill writes it.
fn type_table() -> (Vec<String>, Vec<Vec<String>>) {
    table(&read(SKILL), "The question the reader has")
}

/// The target of the first markdown link in `cell`.
fn link_target(cell: &str) -> Option<&str> {
    let start = cell.find("](")? + 2;
    let end = start + cell.get(start..)?.find(')')?;
    cell.get(start..end)
}

/// Rough token count, 4 characters to a token: the bound is a budget, and
/// the estimate errs high for English text with code.
fn tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// The oracle package, when `node` and its modules exist. With
/// `HEX_T11_ORACLE_REQUIRED=1`, as in `diagram-ci.yml`, a missing oracle
/// fails instead of skipping.
fn oracle_dir(test: &str) -> Option<PathBuf> {
    let dir = repo_root().join("crates/hex-ui/oracle");
    let required = std::env::var("HEX_T11_ORACLE_REQUIRED").is_ok_and(|value| value == "1");
    let skip = |why: String| {
        assert!(!required, "HEX_T11_ORACLE_REQUIRED=1, but {why}");
        eprintln!("{test}: oracle half skipped: {why}");
        None
    };
    if !dir.join("node_modules/mermaid").is_dir() {
        return skip(format!(
            "{} has no node_modules: run `npm ci` there",
            dir.display()
        ));
    }
    if Command::new("node").arg("--version").output().is_err() {
        return skip("`node` does not start".to_owned());
    }
    Some(dir)
}

/// Mermaid's verdict on each source, in order: whether `mermaid.parse`
/// accepts it and carries no config, and the error text otherwise.
fn oracle_verdicts(dir: &Path, sources: &[String]) -> Vec<(bool, String)> {
    let scratch = tempfile::tempdir().unwrap_or_else(|error| panic!("scratch dir: {error}"));
    let paths: Vec<PathBuf> = sources
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let path = scratch.path().join(format!("d{index:03}.mmd"));
            fs::write(&path, source).unwrap_or_else(|error| panic!("write source: {error}"));
            path
        })
        .collect();
    let output = Command::new("node")
        .arg(dir.join("parse.mjs"))
        .args(&paths)
        .output()
        .unwrap_or_else(|error| panic!("node starts: {error}"));
    assert!(
        output.status.success(),
        "parse.mjs: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let rows: Vec<serde_json::Value> =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("parse.mjs: {error}"));
    assert_eq!(rows.len(), sources.len(), "one row per source");
    rows.iter()
        .map(|row| {
            let accepted = row["accepted"].as_bool().unwrap_or(false);
            let config = row["has_config"].as_bool().unwrap_or(false);
            let error = row["error"].as_str().unwrap_or_default().to_owned();
            (accepted && !config, error)
        })
        .collect()
}

/// S-3545: the rows marked release 1 name exactly the keys of `TABLE`.
#[test]
fn diagram_types_equal_the_skill_table() {
    let (header, rows) = type_table();
    let key = header
        .iter()
        .position(|name| name == "Key")
        .expect("Key column");
    let renders = header
        .iter()
        .position(|name| name == "Console renders")
        .expect("Console renders column");
    let skill: BTreeSet<String> = rows
        .iter()
        .filter(|row| row[renders].starts_with("release 1"))
        .map(|row| row[key].trim_matches('`').to_owned())
        .collect();
    let engine: BTreeSet<String> = TABLE
        .iter()
        .map(|row| row.key.as_str().to_owned())
        .collect();
    assert_eq!(
        skill, engine,
        "release 1 keys of the skill table against TABLE"
    );
    for row in rows
        .iter()
        .filter(|row| !row[renders].starts_with("release 1"))
    {
        let cell = row[key].trim_matches('`');
        assert!(
            cell == "\u{2014}" || engine.contains(cell),
            "{:?}: a key outside TABLE must be an em dash, not {cell:?}",
            row[0]
        );
    }
}

/// C-3561: the nine references exist, the entry file is within budget and its
/// description is the record's; every reference is 40 to 80 lines. No file
/// names a model (DESIGN: capability classes only).
#[test]
fn skill_files_and_description() {
    let skill = read(SKILL);
    assert_eq!(
        front_matter(&skill, "name").as_deref(),
        Some("hex-diagram"),
        "name"
    );
    assert_eq!(
        front_matter(&skill, "description").as_deref(),
        Some(DESCRIPTION),
        "description is C-3561's, verbatim"
    );
    let lines = skill.lines().count();
    assert!(lines <= 500, "{SKILL}: {lines} lines, limit 500");
    assert!(
        tokens(&skill) <= 5_000,
        "{SKILL}: about {} tokens, limit 5,000",
        tokens(&skill)
    );
    let mut problems = Vec::new();
    for stem in REFERENCES {
        let path = reference(stem);
        let count = read(&path).lines().count();
        if !(40..=80).contains(&count) {
            problems.push(format!("{path}: {count} lines, wanted 40 to 80"));
        }
    }
    let names = [
        "opus", "sonnet", "haiku", "fable", "gpt", "gemini", "claude-",
    ];
    for file in skill_files() {
        let text = read(&file).to_lowercase();
        for word in text.split(|c: char| !(c.is_alphanumeric() || c == '-')) {
            if names.iter().any(|name| word.starts_with(name)) && word != "claude-code" {
                problems.push(format!("{file}: names a model: {word:?}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// C-3562: eleven rows in the record's order, each with its question, a
/// "Not when" cell and an "Open" pointer to a reference that exists; the
/// release 2 rows name their interim; every reference is linked from the
/// entry file.
#[test]
fn type_table_rows_and_pointers() {
    let (header, rows) = type_table();
    assert_eq!(
        header[..5],
        [
            "The question the reader has",
            "Diagram type",
            "Key",
            "Console renders",
            "Not when"
        ],
        "the record's five columns come first"
    );
    assert_eq!(
        header.get(5).map(String::as_str),
        Some("Open"),
        "pointer column"
    );
    let questions = [
        "What steps, branches or parallel work happen?",
        "Who calls whom, in what order?",
        "What states does one thing pass through, on which events?",
        "What entities, keys and cardinalities? (data model, \"DMR\")",
        "What types, interfaces and relations in code? (UML)",
        "What systems and containers exist, and who uses them?",
        "How do options differ structurally?",
        "What is the schedule?",
        "What happened when?",
        "What is the plan's dependency graph?",
        "Exact values, a comparison, fewer than 4 items",
    ];
    let asked: Vec<&str> = rows.iter().map(|row| row[0].as_str()).collect();
    assert_eq!(asked, questions, "the eleven questions, in order");
    let mut linked = BTreeSet::new();
    for row in &rows {
        assert_eq!(row.len(), 6, "{:?}: six cells", row[0]);
        assert!(!row[4].is_empty(), "{:?}: Not when is empty", row[0]);
        match link_target(&row[5]) {
            Some(target) => {
                let relative = format!("hex/hex-diagram/{target}");
                assert!(
                    repo_root().join(&relative).is_file(),
                    "{relative} is missing"
                );
                linked.insert(target.to_owned());
            }
            None => assert_eq!(
                row[5], "\u{2014}",
                "{:?}: Open is a link or an em dash",
                row[0]
            ),
        }
    }
    let gantt = &rows[7][3];
    assert!(
        gantt.starts_with("release 2")
            && gantt.contains("plan `dag` directive")
            && gantt.contains("table"),
        "gantt names its interim: {gantt:?}"
    );
    let timeline = &rows[8][3];
    assert!(
        timeline.starts_with("release 2") && timeline.contains("table"),
        "timeline names its interim: {timeline:?}"
    );
    let skill = read(SKILL);
    for stem in REFERENCES {
        let target = format!("references/{stem}.md");
        assert!(
            linked.contains(&target) || skill.contains(&format!("]({target})")),
            "{SKILL} never links {target}"
        );
    }
}

/// C-3563 and the owner direction: the limits, the per-type rules, the one
/// sentence on `__`, and the persuasion sections (when a diagram beats prose,
/// when none is drawn).
#[test]
fn skill_states_limits_and_type_rules() {
    let skill = read(SKILL);
    for needle in [
        "One idea per diagram",
        "12 nodes",
        "over 20",
        "`diagram-size`",
        "40 columns",
        "6 participants",
        "15 messages",
        "10 states",
        "8 classes",
        "8 entities",
        "5 members",
        "one subgraph level",
        "`accTitle`",
        "`accDescr`",
        "`end`",
        "`fork<n>`",
        "`join<n>`",
        "`->>`",
        "`-->>`",
        "`autonumber`",
        "`alt`",
        "`[*]`",
        "`PK`",
        "`FK`",
        "name [type: technology]",
        ":::human",
        ":::agent",
        "A one-file change gets no diagram",
    ] {
        assert!(skill.contains(needle), "{SKILL} lacks {needle:?}");
    }
    // One sentence on `__`, with the id rules, in every form.
    let underscore: Vec<&str> = skill
        .lines()
        .filter(|line| line.contains("#lowbar;"))
        .collect();
    assert_eq!(
        underscore.len(),
        1,
        "one line names the `__` forms: {underscore:?}"
    );
    let line = underscore[0];
    for needle in ["`__`", "#95;", "refused"] {
        assert!(
            line.contains(needle),
            "the `__` sentence lacks {needle:?}: {line}"
        );
    }
    let rules = skill
        .lines()
        .position(|l| l.starts_with("## ") && l.contains("Limits"))
        .expect("a Limits section");
    let at = skill
        .lines()
        .position(|l| l.contains("#lowbar;"))
        .unwrap_or(0);
    let next = skill
        .lines()
        .enumerate()
        .skip(rules + 1)
        .find(|(_, l)| l.starts_with("## "))
        .map_or(usize::MAX, |(index, _)| index);
    assert!(
        (rules..next).contains(&at),
        "the `__` sentence sits in the Limits section"
    );
    // The reader is persuaded to draw, and told when not to.
    let headings: Vec<&str> = skill.lines().filter(|l| l.starts_with("## ")).collect();
    for needle in ["When a diagram beats prose", "When no diagram"] {
        assert!(
            headings.iter().any(|heading| heading.contains(needle)),
            "{SKILL} has no section {needle:?}: {headings:?}"
        );
    }
    // The console link sentence and the record-block rules are linked, not copied.
    assert!(
        skill.contains("](../hex-core/references/record-blocks.md"),
        "{SKILL} links record-blocks.md"
    );
    assert!(
        !skill.contains("hex_console_link"),
        "the console link sentence is record-blocks.md's, not copied"
    );
}

/// C-3565 as C-3596 changes it, and the mode hooks of C-3566.
#[test]
fn skill_lint_loop_and_fallback_text() {
    let skill = read(SKILL);
    for needle in [
        "`hex lint <file>`",
        "`hex_record_check`",
        "`diagram-*`",
        "Mermaid oracle",
        "no Mermaid parser checked the diagram",
        "console shows a parse error",
    ] {
        assert!(skill.contains(needle), "{SKILL} lacks {needle:?}");
    }
    for mode in [
        "/hex-discuss",
        "/hex-architect",
        "/hex-plan",
        "/hex-review",
        "/hex-execute",
    ] {
        assert!(
            skill.contains(&format!("`{mode}`")),
            "{SKILL} has no hook row for {mode}"
        );
    }
    for file in skill_files() {
        let text = read(&file);
        for stale in ["broken in the engine", "mmdr"] {
            assert!(
                !text.contains(stale),
                "{file} holds {stale:?}, which C-3596 drops"
            );
        }
    }
}

/// S-3546: every example lints clean, carries both text alternatives, and
/// Mermaid's own parser accepts it (skipped without `node`).
#[test]
fn skill_examples_lint_and_oracle() {
    let examples: Vec<Fence> = all_fences().into_iter().filter(Fence::rendered).collect();
    assert!(
        examples.len() >= 15,
        "{} examples; every type has one",
        examples.len()
    );
    let mut problems = Vec::new();
    for fence in &examples {
        let at = fence.at();
        for line in ["accTitle:", "accDescr:"] {
            if !fence.body.contains(line) {
                problems.push(format!("{at}: no `{line}` line"));
            }
        }
        let record = format!("```mermaid\n{}```\n", fence.body);
        for finding in lint(&record) {
            problems.push(format!(
                "{at}: {} ({:?}): {}",
                finding.rule.as_deref().unwrap_or("-"),
                finding.severity,
                finding.message
            ));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    let Some(dir) = oracle_dir("skill_examples_lint_and_oracle") else {
        return;
    };
    let sources: Vec<String> = examples.iter().map(|fence| fence.body.clone()).collect();
    let rejected: Vec<String> = oracle_verdicts(&dir, &sources)
        .into_iter()
        .zip(&examples)
        .filter(|((accepted, _), _)| !accepted)
        .map(|((_, error), fence)| format!("{}: {error}", fence.at()))
        .collect();
    assert!(rejected.is_empty(), "Mermaid rejects: {rejected:#?}");
}

/// C-3564 as C-3596 amends it: `pitfalls.md` lists each of Mermaid's own
/// pitfalls and each console refusal, without the dropped engine sentence,
/// and the oracle confirms each section's claim.
#[test]
fn pitfalls_complete_and_confirmed() {
    let path = reference("pitfalls");
    let text = read(&path);
    assert!(
        !text.contains("broken in the engine"),
        "{path}: C-3596 drops that sentence"
    );
    let fences = fences_of(&path, &text);
    assert!(
        fences.iter().all(|fence| !fence.rendered()),
        "{path}: a pitfall fence is render=false"
    );
    let section = |name: &str| -> Vec<&Fence> {
        fences
            .iter()
            .filter(|fence| fence.section.contains(name))
            .collect()
    };
    let rejected = section("Rejected by Mermaid");
    let wrong = section("Accepted by Mermaid");
    let refused = section("Refused by the console");
    let wanted: [(&str, &[&Fence], &[&str]); 3] = [
        (
            "rejected",
            &rejected,
            &[
                "--> end",
                "A[Run (fast)]",
                "A -> B",
                "participant end",
                "erDiagram",
            ],
        ),
        ("wrong", &wrong, &["---oB", "after nowhere", "<img"]),
        (
            "refused",
            &refused,
            &[
                "click ",
                "style ",
                "classDef ",
                "%%{init",
                "---\n",
                "@{ shape",
            ],
        ),
    ];
    let mut problems = Vec::new();
    for (name, group, needles) in wanted {
        for needle in needles {
            if !group.iter().any(|fence| fence.body.contains(needle)) {
                problems.push(format!(
                    "{path}: section {name} has no example with {needle:?}"
                ));
            }
        }
    }
    // The console refuses every example of its section, as a gate error.
    for fence in &refused {
        let record = format!("```mermaid\n{}```\n", fence.body);
        let gate = lint(&record)
            .iter()
            .any(|finding| finding.rule.as_deref() == Some("diagram-gate"));
        if !gate {
            problems.push(format!(
                "{}: lint reports no diagram-gate error",
                fence.at()
            ));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    let Some(dir) = oracle_dir("pitfalls_complete_and_confirmed") else {
        return;
    };
    let all: Vec<&Fence> = rejected
        .iter()
        .chain(&wrong)
        .chain(&refused)
        .copied()
        .collect();
    let sources: Vec<String> = all.iter().map(|fence| fence.body.clone()).collect();
    let verdicts = oracle_verdicts(&dir, &sources);
    for (fence, (accepted, error)) in all.iter().zip(verdicts) {
        let in_rejected = rejected.iter().any(|other| other.line == fence.line);
        if in_rejected && accepted {
            problems.push(format!(
                "{}: Mermaid accepts a pitfall listed as rejected",
                fence.at()
            ));
        }
        if !in_rejected
            && !accepted
            && !fence.body.contains("%%{init")
            && !fence.body.starts_with("---")
        {
            problems.push(format!("{}: Mermaid rejects it: {error}", fence.at()));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// C-3567, S-3549: the ADR template holds one C4-style `flowchart TB` fence
/// with `acc` lines, the plan template's wave graph carries its own, the
/// discussion template holds no diagram, `hex lint` reports no error over
/// the templates, and the task runs it over them.
#[test]
fn templates_diagram_slots() {
    let dir = "hex/hex-init/assets/templates";
    let mut problems = Vec::new();
    let adr = fences_of("adr.md", &read(&format!("{dir}/adr.md")));
    match adr.as_slice() {
        [fence] => {
            let lines: Vec<&str> = fence.body.lines().collect();
            if lines.first() != Some(&"flowchart TB") {
                problems.push(format!(
                    "adr.md: fence opens {:?}, wanted flowchart TB",
                    lines.first()
                ));
            }
            for prefix in ["accTitle: ", "accDescr: "] {
                if !lines
                    .iter()
                    .any(|line| line.trim_start().starts_with(prefix))
                {
                    problems.push(format!("adr.md: fence has no {prefix:?} line"));
                }
            }
            if fence.body.matches("[type:").count() < 2 {
                problems.push("adr.md: the placeholder is not two C4-style nodes".to_owned());
            }
        }
        other => problems.push(format!("adr.md: {} mermaid fences, wanted 1", other.len())),
    }
    let plan = fences_of("plan.md", &read(&format!("{dir}/plan.md")));
    match plan.as_slice() {
        [fence] => {
            let head: Vec<&str> = fence.body.lines().take(3).map(str::trim).collect();
            let want = [
                "graph TD",
                "accTitle: Pipeline waves",
                "accDescr: [Which pipelines run in parallel and which wait]",
            ];
            if head != want {
                problems.push(format!(
                    "plan.md: wave graph opens {head:?}, wanted {want:?}"
                ));
            }
        }
        other => problems.push(format!("plan.md: {} mermaid fences, wanted 1", other.len())),
    }
    if read(&format!("{dir}/discussion.md")).contains("mermaid") {
        problems.push("discussion.md holds a mermaid fence (C-3567)".to_owned());
    }
    for name in ["adr", "plan", "discussion", "review"] {
        let path = format!("{dir}/{name}.md");
        for finding in lint(&read(&path)) {
            if finding.severity == Severity::Error {
                problems.push(format!(
                    "{path}:{} {:?} {}",
                    finding.line, finding.rule, finding.message
                ));
            }
        }
    }
    let task = read("taskfiles/hex.taskfile.yml");
    for name in ["adr", "plan", "discussion"] {
        if !task.contains(&format!("{dir}/{name}.md")) {
            problems.push(format!("hex.taskfile.yml: lint-records skips {name}.md"));
        }
    }
    let rows = read("crates/hex/tests/fixtures/t11/backfill-files.txt");
    if !rows
        .lines()
        .any(|row| row.starts_with(&format!("{dir}/plan.md ")) && row.ends_with(" done"))
    {
        problems.push("backfill-files.txt: plan.md row is not done".to_owned());
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The lines of the `[header]` table of a TOML file, up to the next table.
fn toml_table(text: &str, header: &str) -> Vec<String> {
    text.lines()
        .skip_while(|line| line.trim() != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .map(str::to_owned)
        .collect()
}

/// C-3560, S-3544: both manifests list the eleventh skill, DESIGN says
/// eleven within its 5,000 words, and the READMEs and the changelog follow.
#[test]
fn hex_diagram_member() {
    let mut problems = Vec::new();
    let skills = toml_table(&read("hex/hex.toml"), "[skills]");
    let members = skills.iter().filter(|line| line.starts_with('"')).count();
    if !skills
        .iter()
        .any(|line| line == "\"hex-diagram\" = \"./hex-diagram:latest\"")
    {
        problems.push("hex.toml [skills] lacks hex-diagram".to_owned());
    }
    if members != 11 {
        problems.push(format!("hex.toml [skills] lists {members}, wanted 11"));
    }
    let publish = read("hex/publish.toml");
    let entry = toml_table(&publish, "[skills.\"hex-diagram\"]");
    if !entry.iter().any(|line| line == "path = \"hex-diagram\"") {
        problems.push(
            "publish.toml lacks [skills.\"hex-diagram\"] with path = \"hex-diagram\"".to_owned(),
        );
    }
    if publish.matches("\n[skills.\"").count() != 11 {
        problems.push("publish.toml: wanted 11 [skills.*] entries".to_owned());
    }
    if entry.iter().any(|line| line.starts_with("version")) {
        problems.push(
            "publish.toml: hex-diagram carries its own version, siblings ride the lockstep one"
                .to_owned(),
        );
    }
    let design = read("hex/DESIGN.md");
    let words = design.split_whitespace().count();
    if !design.contains("ships eleven `hex-*` skills") || design.contains("ships ten") {
        problems.push("DESIGN.md: Members does not say \"ships eleven\"".to_owned());
    }
    if words > 5_000 {
        problems.push(format!("DESIGN.md: {words} words, limit 5,000"));
    }
    if !read("hex/README.md").contains("holds the eleven skills") {
        problems.push("hex/README.md does not say eleven skills".to_owned());
    }
    if !read("README.md").contains("eleven skills") {
        problems.push("README.md does not say eleven skills".to_owned());
    }
    let changelog = read("hex/CHANGELOG.md");
    let introduced = changelog
        .split("\n## [")
        .find(|entry| entry.starts_with("0.7.0]"))
        .unwrap_or_default();
    if !introduced.contains("hex-diagram") {
        problems.push("CHANGELOG.md: the 0.7.0 entry does not mention hex-diagram".to_owned());
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

const MODES: [&str; 5] = [
    "hex/hex-discuss/SKILL.md",
    "hex/hex-architect/SKILL.md",
    "hex/hex-plan/SKILL.md",
    "hex/hex-review/SKILL.md",
    "hex/hex-execute/SKILL.md",
];

/// The lines of `text` that link the skill.
fn diagram_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.contains("hex-diagram"))
        .collect()
}

/// A model name in `text`, if any (DESIGN: capability classes only).
fn model_name(text: &str) -> Option<String> {
    let names = [
        "opus", "sonnet", "haiku", "fable", "gpt", "gemini", "claude-",
    ];
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .find(|word| names.iter().any(|name| word.starts_with(name)) && *word != "claude-code")
        .map(str::to_owned)
}

/// C-3560: `hex-core` indexes the skill, the `protocol.md` load map gains
/// one row for it and `record-blocks.md` one link line; the three lines name
/// no model and copy nothing of the skill.
#[test]
fn hex_diagram_indexed_linked_no_model() {
    let core = read("hex/hex-core/SKILL.md");
    assert!(
        core.lines()
            .any(|line| line.starts_with('|') && line.contains("](../hex-diagram/SKILL.md)")),
        "hex-core/SKILL.md indexes ../hex-diagram/SKILL.md in a table row"
    );
    let protocol = read("hex/hex-core/references/protocol.md");
    let rows: Vec<&str> = diagram_lines(&protocol);
    assert_eq!(
        rows.len(),
        1,
        "protocol.md: one load-map row, got {rows:#?}"
    );
    assert!(
        rows[0].starts_with('|') && rows[0].contains("](../../hex-diagram/SKILL.md)"),
        "{}",
        rows[0]
    );
    assert!(
        rows[0].contains("record") && rows[0].contains("structure"),
        "the row names its trigger: a phase that writes a record holding structure, flow or a data model"
    );
    let blocks = read("hex/hex-core/references/record-blocks.md");
    let links = diagram_lines(&blocks);
    assert_eq!(
        links.len(),
        1,
        "record-blocks.md: one link line, got {links:#?}"
    );
    assert!(
        links[0].contains("](../../hex-diagram/SKILL.md)"),
        "{}",
        links[0]
    );
    for (file, text) in [
        ("hex-core/SKILL.md", &core),
        ("protocol.md", &rows[0].to_owned()),
        ("record-blocks.md", &links[0].to_owned()),
    ] {
        assert_eq!(model_name(text), None, "{file} names a model");
    }
}

/// C-3566: each of the five modes links the skill in one or two lines that
/// state its row, stays within 500 lines, and no other mode links it.
#[test]
fn mode_hooks_text() {
    let wanted: [(&str, &[&str]); 5] = [
        ("hex/hex-discuss/SKILL.md", &["lifecycle", "flow"]),
        ("hex/hex-architect/SKILL.md", &["c4", "container"]),
        ("hex/hex-plan/SKILL.md", &["sequence", "acc"]),
        ("hex/hex-review/SKILL.md", &["sequence"]),
        ("hex/hex-execute/SKILL.md", &["contradict"]),
    ];
    let mut problems = Vec::new();
    for (file, words) in wanted {
        let text = read(file);
        let lines = diagram_lines(&text);
        if !(1..=2).contains(&lines.len()) {
            problems.push(format!(
                "{file}: {} lines link hex-diagram, wanted 1 or 2",
                lines.len()
            ));
            continue;
        }
        let joined = lines.join(" ").to_lowercase();
        if !joined.contains("](../hex-diagram/skill.md)") {
            problems.push(format!("{file}: no link to ../hex-diagram/SKILL.md"));
        }
        for word in words {
            if !joined.contains(word) {
                problems.push(format!("{file}: hook does not state {word:?}"));
            }
        }
        if model_name(&joined).is_some() {
            problems.push(format!("{file}: hook names a model"));
        }
        if text.lines().count() > 500 {
            problems.push(format!("{file}: over 500 lines"));
        }
    }
    for file in ["hex-finalize", "hex-loop", "hex-retro", "hex-init"] {
        let path = format!("hex/{file}/SKILL.md");
        if read(&path).contains("hex-diagram") {
            problems.push(format!(
                "{path}: draws nothing on its own, no hook (C-3566)"
            ));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    assert_eq!(MODES.len(), wanted.len());
}

/// The fence attribute form, the record-blocks pointer, the options-versus-one-file
/// rule, the fork ids, accTitle length, and the README, manifest and eval-case lines
/// that must agree with the skill.
#[test]
fn diagram_text_and_cross_file_references_agree() {
    let skill = read(SKILL);
    let mut problems = Vec::new();
    if skill.matches("```mermaid {render=false}").count() != 1 {
        problems.push(format!(
            "{SKILL}: the render=false attribute form is not shown exactly once"
        ));
    }
    let fork_rule = "a yes or no question stays a `{ }` node ending in `?`";
    let squash = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !squash(&skill).contains(fork_rule) {
        problems.push(format!("{SKILL} lacks the fork rule {fork_rule:?}"));
    }
    if !squash(&read(&reference("flow-activity"))).contains(fork_rule) {
        problems.push(format!(
            "flow-activity.md lacks the fork rule {fork_rule:?}"
        ));
    }
    for needle in [
        "```mermaid {#path title=\"…\" desc=\"…\"}",
        "```mermaid {render=false}",
        "unless its options differ in structure",
        "Block syntax lives in",
    ] {
        if !skill.contains(needle) {
            problems.push(format!("{SKILL} lacks {needle:?}"));
        }
    }
    for fence in all_fences().iter().filter(|fence| fence.rendered()) {
        let title = fence
            .body
            .lines()
            .find_map(|line| line.trim().strip_prefix("accTitle:"))
            .unwrap_or("");
        let words = title.split_whitespace().count();
        if !(2..=6).contains(&words) {
            problems.push(format!(
                "{}: accTitle {title:?} has {words} words, wanted 2 to 6",
                fence.at()
            ));
        }
    }
    let alt = read(&reference("text-alternatives"));
    if !alt.contains("`Pairing handshake`") {
        problems
            .push("text-alternatives.md: the good accTitle example is not 2 to 6 words".to_owned());
    }
    let flow = read(&reference("flow-activity"));
    for id in ["`fork1`", "`join1`"] {
        if !flow.contains(id) {
            problems.push(format!("flow-activity.md lacks {id}"));
        }
    }
    let discuss = read("hex/hex-discuss/SKILL.md");
    if !diagram_lines(&discuss)
        .iter()
        .any(|line| line.contains("`fork1`"))
    {
        problems.push("hex-discuss hook does not name the `fork1` id".to_owned());
    }
    if !read(&reference("schedule")).contains("syntax only") {
        problems.push("schedule.md: the gantt example is not marked syntax only".to_owned());
    }
    if !read("hex/README.md").contains("Loaded by the modes, or on a request to draw.") {
        problems.push("hex/README.md: the hex-diagram row".to_owned());
    }
    let grimoire = read("grimoire.toml");
    if !grimoire.contains("hex-diagram = \"./hex/hex-diagram\"") {
        problems.push("grimoire.toml: no hex-diagram entry in [skills]".to_owned());
    }
    let case = read("hex/evals/plugin-eval/evals/diagram-trigger/case.yaml");
    let scaffold = read("hex/evals/plugin-eval/evals/diagram-trigger/scaffold.sh");
    if !(case.contains("docs/pairing-notes.md") && scaffold.contains("docs/pairing-notes.md")) {
        problems
            .push("diagram-trigger: the prompt and the scaffold name different files".to_owned());
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
