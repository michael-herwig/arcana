//! The relations index: edges between records and the trace view's walk.
//!
//! Edges are read from existing record text on the server and resolved only
//! against the homes index and type detection; a link target is never opened
//! to find an edge. The index is cached per homes revision.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use regex::Regex;

use super::detect::detect;
use super::legacy;
use super::state::sha256_hex;
use crate::console::http::safe;
use crate::console::model::RecordType;
use crate::console::proto::limits;
use crate::console::render::{Spec, TargetKind, Targets};
use crate::proc::{EnvFilter, run};
use crate::py::re;
use crate::state::homes::Homes;
use crate::state::plans::pipeline_table;
use crate::worktree::names::plan_slug;
use crate::worktree::steps::{self, StepCommit};

/// The label of a hop with no recorded edge.
pub(crate) const NO_LINK: &str = "no link recorded";

/// Records indexed; a further one is ignored.
const MAX_RECORDS: usize = 4000;
/// Directory levels walked under a home.
const MAX_DEPTH: usize = 3;
/// Commits whose trailers are read.
const MAX_COMMITS: &str = "20000";
/// How long the trailer read may run.
const GIT_DEADLINE: Duration = Duration::from_secs(10);

static PATH_REF: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9_./-]+\.md"));
static ADR_REF: LazyLock<Regex> = LazyLock::new(|| re(r"\badr_[0-9]{4}\b"));
static CONTRACT: LazyLock<Regex> = LazyLock::new(|| re(r"\bC-[0-9]+\b"));
static DEFINES: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:#{1,6}\s+|\*\*|\|\s*)(C-[0-9]+)\b"));
static CITES: LazyLock<Regex> =
    LazyLock::new(|| re(r"\badr_([0-9]{4})(?:_[A-Za-z0-9_-]*)?\s+(?:§\s*)?C-[0-9]+"));
static STEP_BOX: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*[-*]\s+\[([ xX])\]\s+\*\*Step\s+([A-Za-z0-9]+)\.[A-Za-z0-9]+:"));
static FILE_NAME_ADR: LazyLock<Regex> = LazyLock::new(|| re(r"^plan_adr_([0-9]{4})_"));

/// What an edge says of its source record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Verb {
    /// The record was decided from the target.
    DecidedFrom,
    /// The record is informed by the target.
    InformedBy,
    /// The record supersedes the target.
    Supersedes,
    /// The record amends the target.
    Amends,
    /// The record is implemented by the target.
    ImplementedBy,
    /// The record (a plan) covers contracts the target (an ADR) owns.
    Covers,
    /// The record cites the target.
    Cites,
}

impl Verb {
    /// Every verb, in the order the list view groups them.
    pub(crate) const ALL: [Self; 7] = [
        Self::DecidedFrom,
        Self::InformedBy,
        Self::Supersedes,
        Self::Amends,
        Self::ImplementedBy,
        Self::Covers,
        Self::Cites,
    ];

    /// The words the views show.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::DecidedFrom => "Decided from",
            Self::InformedBy => "Informed by",
            Self::Supersedes => "Supersedes",
            Self::Amends => "Amends",
            Self::ImplementedBy => "Implemented by",
            Self::Covers => "Covers",
            Self::Cites => "Cites",
        }
    }
}

/// One edge: `from` <verb> `to`, both repo-relative record paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edge {
    /// The record the verb is said of.
    pub(crate) from: String,
    /// The record the verb points at.
    pub(crate) to: String,
    /// What the edge says.
    pub(crate) verb: Verb,
    /// True when only a path pattern, a file name or a contract-id prefix
    /// links the pair and no `Related` line names it.
    pub(crate) inferred: bool,
    /// The contract ids of a `Covers` edge.
    pub(crate) ids: Vec<String>,
}

/// A record found in a home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rec {
    /// Repo-relative path.
    pub(crate) path: String,
    /// The detected type.
    pub(crate) kind: RecordType,
    /// The first heading, without its marker.
    pub(crate) title: String,
    /// A plan's `- Feature-branch:` Status line.
    pub(crate) branch: Option<String>,
    /// The first word of the record's state or status, as written.
    pub(crate) state: String,
    /// `[NEEDS CLARIFICATION` markers in the text.
    pub(crate) open: usize,
    /// The day an `**Expires:**` field names.
    pub(crate) expires: Option<String>,
    /// A plan's pipeline table, as the overview strip shows it.
    pub(crate) strip: Strip,
}

/// What the overview shows of a plan's pipeline table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Strip {
    /// The record is no plan, or its text has no pipeline table.
    #[default]
    None,
    /// A work-package table the pipeline parser does not read.
    Legacy,
    /// The pipeline rows, in table order.
    Rows(Vec<StripRow>),
}

/// One row of a plan's pipeline table, cleaned for the strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StripRow {
    /// The `Pipeline` cell, trimmed.
    pub(crate) id: String,
    /// The `Wave` cell; 0 when it is no number.
    pub(crate) wave: u32,
    /// The `Status` cell, trimmed and lower-cased.
    pub(crate) status: String,
}

fn strip_of(text: &str) -> Strip {
    if !legacy::packages(text).is_empty() {
        return Strip::Legacy;
    }
    let Some(table) = pipeline_table(text) else {
        return Strip::None;
    };
    Strip::Rows(
        table
            .rows
            .iter()
            .filter_map(|row| {
                Some(StripRow {
                    id: row.get("Pipeline")?.trim().to_owned(),
                    wave: row
                        .get("Wave")
                        .and_then(|w| w.trim().parse().ok())
                        .unwrap_or(0),
                    status: row
                        .get("Status")
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase(),
                })
            })
            .collect(),
    )
}

/// The first ten characters of a record's `**Expires:**` field, a day.
fn expires_of(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix("**Expires:**")?.trim_start();
        rest.get(..10).map(str::to_owned)
    })
}

impl Rec {
    /// A plan's `Feature-branch:`; the assumed name `hex/plan-<slug>` when it records none.
    // shortcut: the assumed name is the review branch convention only, a plan on another branch needs its Feature-branch line
    pub(crate) fn review_branch(&self) -> String {
        self.branch.clone().unwrap_or_else(|| {
            let stem = self.path.rsplit('/').next().unwrap_or_default();
            let slug = stem
                .strip_suffix(".md")
                .unwrap_or(stem)
                .trim_start_matches("plan_")
                .replace('_', "-");
            format!("hex/plan-{slug}")
        })
    }
}

/// One row of a plan's pipeline table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pipe {
    /// The plan's path.
    pub(crate) plan: String,
    /// The id as written (`Q5`).
    pub(crate) id: String,
    /// The Scope cell.
    pub(crate) scope: String,
    /// Contract ids the Scope cell cites.
    pub(crate) contracts: Vec<String>,
    /// The Status cell.
    pub(crate) status: String,
    /// Step boxes of the pipeline and how many are ticked.
    pub(crate) steps: (usize, usize),
}

/// Every record, edge, pipeline and step commit of one homes revision.
#[derive(Debug, Default)]
pub(crate) struct Index {
    /// The revision the index was built for.
    pub(crate) rev: String,
    /// Records by path.
    pub(crate) records: BTreeMap<String, Rec>,
    /// Every edge, sorted.
    pub(crate) edges: Vec<Edge>,
    /// Pipelines of every plan, in plan then row order.
    pub(crate) pipes: Vec<Pipe>,
    /// Commits with a `Hex-Step:` trailer, newest first.
    pub(crate) commits: Vec<StepCommit>,
}

impl Index {
    /// Edges whose subject is `path`.
    pub(crate) fn from<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a Edge> {
        self.edges.iter().filter(move |e| e.from == path)
    }

    /// Edges that point at `path`.
    pub(crate) fn to<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a Edge> {
        self.edges.iter().filter(move |e| e.to == path)
    }

    /// The pipeline `id` (`pipe-q5`, `q5` or `Q5`, any case), in `plan` when given.
    pub(crate) fn pipe(&self, plan: Option<&str>, id: &str) -> Option<&Pipe> {
        let key = pipe_key(id);
        self.pipes
            .iter()
            .find(|p| plan.is_none_or(|plan| p.plan == plan) && pipe_key(&p.id) == key)
    }

    /// Commits whose step belongs to pipeline `id` of `plan`, and those that name no plan.
    pub(crate) fn commits_of(&self, plan: &str, id: &str) -> Vec<&StepCommit> {
        let (slug, key) = (plan_slug(Path::new(plan)), pipe_key(id));
        self.commits
            .iter()
            .filter(|c| c.plan.as_ref().is_none_or(|p| *p == slug))
            .filter(|c| pipe_key(c.step.split('.').next().unwrap_or_default()) == key)
            .collect()
    }

    /// Other pipelines citing a contract id of `pipe`.
    pub(crate) fn also_touches<'a>(&'a self, pipe: &'a Pipe) -> Vec<&'a Pipe> {
        self.pipes
            .iter()
            .filter(|p| {
                !(p.plan == pipe.plan && p.id == pipe.id)
                    && p.contracts.iter().any(|id| pipe.contracts.contains(id))
            })
            .collect()
    }

    /// Builds the index of the records under the homes of `root`, reading the step commits itself.
    #[cfg(test)]
    pub(crate) fn build(root: &Path, homes: &Homes, rev: String) -> Self {
        Self::build_with(root, homes, rev, commits(root))
    }

    /// [`Self::build`] with the step commits already read.
    fn build_with(root: &Path, homes: &Homes, rev: String, commits: Vec<StepCommit>) -> Self {
        let mut texts = BTreeMap::new();
        let mut records = BTreeMap::new();
        // Fail closed: when git cannot say what is ignored, no record is read.
        let allowed = visible(root, homes).unwrap_or_default();
        for rel in list(root, homes).into_iter().map(|(rel, _, _)| rel) {
            if !allowed.contains(&rel) {
                continue;
            }
            let Some(text) = read_text(&root.join(&rel)) else {
                continue;
            };
            let kind = match detect(homes, &rel, &text).record_type {
                // A program plan carries no Status block, so detection leaves it untyped.
                RecordType::Generic if is_program(homes, &rel, &text) => RecordType::Plan,
                kind => kind,
            };
            if kind == RecordType::Generic {
                continue;
            }
            records.insert(
                rel.clone(),
                Rec {
                    path: rel.clone(),
                    kind,
                    title: title_of(&text),
                    branch: (kind == RecordType::Plan)
                        .then(|| branch_of(&text))
                        .flatten(),
                    state: state_of(kind, &text),
                    open: text.matches("[NEEDS CLARIFICATION").count(),
                    expires: expires_of(&text),
                    strip: if kind == RecordType::Plan {
                        strip_of(&text)
                    } else {
                        Strip::None
                    },
                },
            );
            texts.insert(rel, text);
        }
        let names = Names::new(&records);
        let mut found = Found::default();
        for (path, text) in &texts {
            let Some(rec) = records.get(path) else {
                continue;
            };
            read_record_edges(rec, text, &names, &records, &mut found);
        }
        let owners = owners(&records, &texts);
        for (path, text) in &texts {
            if records
                .get(path)
                .is_some_and(|r| r.kind == RecordType::Plan)
            {
                read_plan(path, text, &names, &owners, &mut found);
            }
        }
        found.cites(&texts, &names, &records);
        found.edges.sort_by(|a, b| {
            (&a.from, a.verb, &a.to, a.inferred).cmp(&(&b.from, b.verb, &b.to, b.inferred))
        });
        found.edges.dedup();
        Self {
            rev,
            records,
            edges: found.edges,
            pipes: found.pipes,
            commits,
        }
    }
}

/// True for a `# Program plan:` file in the plans home.
fn is_program(homes: &Homes, rel: &str, text: &str) -> bool {
    let home = homes.plans.path.trim_matches('/');
    rel.strip_prefix(home)
        .is_some_and(|rest| rest.starts_with('/'))
        && title_of(text).starts_with("Program plan")
}

/// The lower-case pipeline id without a `pipe-` prefix.
pub(crate) fn pipe_key(id: &str) -> String {
    let lower = id.trim().to_ascii_lowercase();
    lower.strip_prefix("pipe-").unwrap_or(&lower).to_owned()
}

/// Edges and pipelines read so far.
#[derive(Default)]
struct Found {
    edges: Vec<Edge>,
    pipes: Vec<Pipe>,
}

impl Found {
    fn add(&mut self, from: &str, to: &str, verb: Verb, inferred: bool) {
        if from == to {
            return;
        }
        self.edges.push(Edge {
            from: from.to_owned(),
            to: to.to_owned(),
            verb,
            inferred,
            ids: Vec::new(),
        });
    }

    /// `adr_NNNN C-<n>` citations, for pairs no other edge joins.
    fn cites(
        &mut self,
        texts: &BTreeMap<String, String>,
        names: &Names,
        records: &BTreeMap<String, Rec>,
    ) {
        let joined: BTreeSet<(String, String)> = self
            .edges
            .iter()
            .flat_map(|e| {
                [
                    (e.from.clone(), e.to.clone()),
                    (e.to.clone(), e.from.clone()),
                ]
            })
            .collect();
        let mut added = Vec::new();
        for (path, text) in texts {
            for line in prose(text) {
                for caps in CITES.captures_iter(line) {
                    let Some(adr) = caps.get(1).and_then(|n| names.adr(n.as_str())) else {
                        continue;
                    };
                    if adr != path
                        && !joined.contains(&(path.clone(), adr.clone()))
                        && records.contains_key(adr)
                    {
                        added.push((path.clone(), adr.clone()));
                    }
                }
            }
        }
        for (from, to) in added {
            self.add(&from, &to, Verb::Cites, false);
        }
    }
}

/// Record paths by file stem and by ADR number.
struct Names {
    stems: BTreeMap<String, Vec<String>>,
    adrs: BTreeMap<String, String>,
}

impl Names {
    fn new(records: &BTreeMap<String, Rec>) -> Self {
        let mut stems = BTreeMap::new();
        let mut adrs = BTreeMap::new();
        for rec in records.values() {
            let name = rec.path.rsplit('/').next().unwrap_or_default();
            let stem = name.strip_suffix(".md").unwrap_or(name);
            stems
                .entry(stem.to_owned())
                .or_insert_with(Vec::new)
                .push(rec.path.clone());
            let number = stem.strip_prefix("adr_").and_then(|r| r.get(..4));
            if let (RecordType::Adr, Some(num)) = (rec.kind, number) {
                adrs.entry(num.to_owned())
                    .or_insert_with(|| rec.path.clone());
            }
        }
        Self { stems, adrs }
    }

    fn adr(&self, num: &str) -> Option<&String> {
        self.adrs.get(num)
    }

    /// The one record a written path names: by its trailing directories when
    /// stems collide (a goal and a discussion may share a name), none when it stays ambiguous.
    fn by_path(&self, written: &str) -> Option<&String> {
        let clean = written
            .trim_start_matches("./")
            .trim_start_matches("../")
            .trim_start_matches("./");
        let name = clean.rsplit('/').next().unwrap_or_default();
        let stem = name.strip_suffix(".md").unwrap_or(name);
        let named = self.stems.get(stem)?;
        let mut fits = named
            .iter()
            .filter(|path| *path == clean || path.ends_with(&format!("/{clean}")));
        let first = fits.next()?;
        fits.next().is_none().then_some(first)
    }

    /// Every record `text` names by path or by `adr_NNNN`, in text order.
    fn refs(&self, text: &str) -> Vec<String> {
        let mut hits: Vec<(usize, &String)> = Vec::new();
        for m in PATH_REF.find_iter(text) {
            if let Some(path) = self.by_path(m.as_str()) {
                hits.push((m.start(), path));
            }
        }
        for m in ADR_REF.find_iter(text) {
            if let Some(path) = m.as_str().strip_prefix("adr_").and_then(|n| self.adr(n)) {
                hits.push((m.start(), path));
            }
        }
        hits.sort();
        let mut out: Vec<String> = Vec::new();
        for (_, path) in hits {
            if !out.contains(path) {
                out.push(path.clone());
            }
        }
        out
    }
}

/// Lines outside fenced code.
fn prose(text: &str) -> impl Iterator<Item = &str> {
    let mut fenced = false;
    text.lines().filter(move |line| {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            return false;
        }
        !fenced
    })
}

/// `Label: value` of a field line, label lower-cased: `**Related ADR:** x`,
/// `- Program: x` and `State: x` all read.
fn field(line: &str) -> Option<(String, &str)> {
    let t = line.trim_start();
    let t = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .unwrap_or(t)
        .trim_start()
        .trim_start_matches("**");
    let colon = t.find(':')?;
    let label = t.get(..colon)?.trim_end_matches("**").trim();
    if label.is_empty() || label.len() > 40 || label.contains(['|', '`', '[', '(']) {
        return None;
    }
    let value = t.get(colon + 1..)?.trim_start_matches("**").trim();
    Some((label.to_ascii_lowercase(), value))
}

/// The value of every field line, with the plain lines that continue it.
fn fields(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut open = false;
    for line in prose(text) {
        if let Some((label, value)) = field(line) {
            out.push((label, value.to_owned()));
            open = true;
        } else if open
            && !line.trim().is_empty()
            && !line.trim_start().starts_with(['#', '|', '-', '*'])
        {
            if let Some((_, value)) = out.last_mut() {
                value.push(' ');
                value.push_str(line.trim());
            }
        } else {
            open = false;
        }
    }
    out
}

/// True for the states of work under way: a plan from approval to landing, a discussion still open.
pub(crate) fn is_active(kind: RecordType, state: &str) -> bool {
    match kind {
        RecordType::Plan => matches!(state, "plan-approved" | "executing" | "review" | "landing"),
        RecordType::Discussion => state == "active",
        _ => false,
    }
}

/// The title, state word and open-marker count the overview rows show.
pub(crate) fn meta(kind: RecordType, text: &str) -> (String, String, usize) {
    (
        title_of(text),
        state_of(kind, text),
        text.matches("[NEEDS CLARIFICATION").count(),
    )
}

fn title_of(text: &str) -> String {
    prose(text)
        .find_map(|line| line.strip_prefix("# "))
        .map_or_else(String::new, |t| t.trim().to_owned())
}

/// The first word of a record's state: a plan's `State:`, an ADR's or a research note's `Status:`, a discussion's `State:`.
fn state_of(kind: RecordType, text: &str) -> String {
    let label = match kind {
        RecordType::Plan | RecordType::Discussion => "state",
        RecordType::Adr | RecordType::Research => "status",
        _ => return String::new(),
    };
    fields(text)
        .into_iter()
        .find(|(name, _)| name == label)
        .and_then(|(_, value)| {
            value
                .split(|c: char| c.is_whitespace() || c == '(' || c == ';')
                .next()
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

fn branch_of(text: &str) -> Option<String> {
    text.lines().take(40).find_map(|line| {
        let (label, value) = field(line)?;
        (label == "feature-branch" && !value.is_empty()).then(|| value.trim_matches('`').to_owned())
    })
}

/// A `Related…` line names a record without a link: the verb its target's type gives.
fn related_verb(kind: Option<RecordType>) -> Verb {
    match kind {
        Some(RecordType::Discussion) => Verb::DecidedFrom,
        Some(RecordType::Research) => Verb::InformedBy,
        _ => Verb::Cites,
    }
}

fn read_record_edges(
    rec: &Rec,
    text: &str,
    names: &Names,
    records: &BTreeMap<String, Rec>,
    found: &mut Found,
) {
    let kind_of = |path: &str| records.get(path).map(|r| r.kind);
    let me = rec.path.as_str();
    for (label, value) in fields(text) {
        let targets = names.refs(&value);
        match (rec.kind, label.as_str()) {
            (RecordType::Plan, "related adr" | "program") => {
                for to in &targets {
                    found.add(to, me, Verb::ImplementedBy, false);
                }
            }
            (RecordType::Plan, "related prd") | (RecordType::Goal, "source") => {
                for to in &targets {
                    found.add(me, to, Verb::DecidedFrom, false);
                }
            }
            (RecordType::Discussion, "state" | "ratified") => {
                for to in &targets {
                    found.add(to, me, Verb::DecidedFrom, false);
                }
            }
            (RecordType::Research, "feeds") => {
                for to in &targets {
                    found.add(to, me, Verb::InformedBy, false);
                }
            }
            (RecordType::Adr, "research artifacts" | "research") => {
                for to in &targets {
                    found.add(me, to, Verb::InformedBy, false);
                }
            }
            (RecordType::Adr, "supersedes") => {
                let verb = if value.to_ascii_lowercase().contains("amend") {
                    Verb::Amends
                } else {
                    Verb::Supersedes
                };
                for to in &targets {
                    found.add(me, to, verb, false);
                }
            }
            (RecordType::Adr, "superseded by") => {
                for to in &targets {
                    found.add(to, me, Verb::Supersedes, false);
                }
            }
            (_, l) if l.starts_with("related") => {
                for to in &targets {
                    found.add(me, to, related_verb(kind_of(to)), false);
                }
            }
            _ => {}
        }
    }
    if rec.kind == RecordType::Adr {
        for line in prose(text) {
            let lower = line.to_ascii_lowercase();
            if line.starts_with('#') && lower.contains("amendment") {
                for to in names.refs(line) {
                    found.add(me, &to, Verb::Amends, false);
                }
            }
        }
    }
    if rec.kind == RecordType::Plan {
        read_program(me, text, names, found);
        let name = me.rsplit('/').next().unwrap_or_default();
        if let Some(adr) = FILE_NAME_ADR
            .captures(name)
            .and_then(|c| c.get(1))
            .and_then(|n| names.adr(n.as_str()))
        {
            found.add(adr, me, Verb::ImplementedBy, true);
        }
    }
}

/// A program plan's Tracks table and its "Decision records consumed" section.
fn read_program(me: &str, text: &str, names: &Names, found: &mut Found) {
    let mut section = false;
    let mut tracks = false;
    for line in prose(text) {
        if line.starts_with('#') {
            section = line
                .to_ascii_lowercase()
                .contains("decision records consumed");
            tracks = false;
        } else if section {
            for to in names.refs(line) {
                found.add(&to, me, Verb::ImplementedBy, false);
            }
        }
        let t = line.trim_start();
        if t.starts_with('|') {
            let first = t
                .trim_start_matches('|')
                .split('|')
                .next()
                .unwrap_or_default()
                .trim();
            if first == "Track" {
                tracks = true;
            } else if tracks {
                for to in names.refs(line) {
                    found.add(me, &to, Verb::ImplementedBy, false);
                }
            }
        } else {
            tracks = false;
        }
    }
}

/// Contract id to the first ADR (sorted by path) that defines it.
fn owners(
    records: &BTreeMap<String, Rec>,
    texts: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for rec in records.values().filter(|r| r.kind == RecordType::Adr) {
        for line in prose(texts.get(&rec.path).map_or("", String::as_str)) {
            if let Some(id) = DEFINES.captures(line).and_then(|c| c.get(1)) {
                out.entry(id.as_str().to_owned())
                    .or_insert_with(|| rec.path.clone());
            }
        }
    }
    out
}

/// Pipelines and their `Covers` edges.
fn read_plan(
    path: &str,
    text: &str,
    names: &Names,
    owners: &BTreeMap<String, String>,
    found: &mut Found,
) {
    let Some(table) = pipeline_table(text) else {
        return;
    };
    let by_related: BTreeSet<String> = found
        .edges
        .iter()
        .filter(|e| e.to == path && e.verb == Verb::ImplementedBy && !e.inferred)
        .map(|e| e.from.clone())
        .collect();
    let mut boxes: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for caps in prose(text).filter_map(|line| STEP_BOX.captures(line)) {
        let ticked = caps.get(1).is_some_and(|m| m.as_str() != " ");
        let entry = boxes
            .entry(pipe_key(caps.get(2).map_or("", |m| m.as_str())))
            .or_default();
        entry.0 += 1;
        entry.1 += usize::from(ticked);
    }
    let mut covers: BTreeMap<(String, bool), BTreeSet<String>> = BTreeMap::new();
    for row in &table.rows {
        let id = row.get("Pipeline").unwrap_or_default().trim().to_owned();
        if id.is_empty() {
            continue;
        }
        let scope = row.get("Scope").unwrap_or_default().to_owned();
        let head = scope.split('(').next().unwrap_or_default();
        let contracts: Vec<String> = CONTRACT
            .find_iter(head)
            .map(|m| m.as_str().to_owned())
            .collect();
        for contract in &contracts {
            let (adr, by_prefix) = match owners.get(contract) {
                Some(adr) => (adr.clone(), false),
                None => match prefix_owner(contract, names) {
                    Some(adr) => (adr, true),
                    None => continue,
                },
            };
            let inferred = by_prefix && !by_related.contains(&adr);
            covers
                .entry((adr, inferred))
                .or_default()
                .insert(contract.clone());
        }
        let steps = boxes.get(&pipe_key(&id)).copied().unwrap_or_default();
        found.pipes.push(Pipe {
            plan: path.to_owned(),
            id,
            scope,
            contracts,
            status: row.get("Status").unwrap_or_default().trim().to_owned(),
            steps,
        });
    }
    for ((adr, inferred), ids) in covers {
        found.edges.push(Edge {
            from: path.to_owned(),
            to: adr,
            verb: Verb::Covers,
            inferred,
            ids: ids.into_iter().collect(),
        });
    }
}

/// A contract id such as `C-3450` belongs to `adr_0034` when no ADR defines it: the digits before the last two.
fn prefix_owner(contract: &str, names: &Names) -> Option<String> {
    let digits = contract.strip_prefix("C-")?;
    let head = digits.get(..digits.len().checked_sub(2)?)?;
    let num: u32 = head.parse().ok()?;
    names.adr(&format!("{num:04}")).cloned()
}

/// Repo-relative record paths under the homes, with size and mtime in nanoseconds.
fn list(root: &Path, homes: &Homes) -> Vec<(String, u64, u128)> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for home in [
        &homes.plans,
        &homes.adrs,
        &homes.research,
        &homes.discussions,
        &homes.goals,
        &homes.reviews,
    ] {
        let rel = home.path.trim_matches('/');
        if rel.is_empty() || !seen.insert(rel.to_owned()) {
            continue;
        }
        walk(root, rel, 0, &mut out);
    }
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

fn walk(root: &Path, rel: &str, depth: usize, out: &mut Vec<(String, u64, u128)>) {
    let Ok(entries) = fs::read_dir(root.join(rel)) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_RECORDS {
            return;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let child = format!("{rel}/{name}");
        if kind.is_dir() && depth < MAX_DEPTH {
            walk(root, &child, depth + 1, out);
        } else if kind.is_file()
            && Path::new(&name)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            let meta = entry.metadata().ok();
            let size = meta.as_ref().map_or(0, fs::Metadata::len);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            out.push((child, size, mtime));
        }
    }
}

/// The record files under the homes that git tracks or does not ignore: the
/// `/r/` policy of one `git ls-files` call instead of one `check-ignore` per file.
fn visible(root: &Path, homes: &Homes) -> Option<BTreeSet<String>> {
    let mut argv = vec![
        "git",
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
    ];
    let paths: BTreeSet<&str> = [
        &homes.plans,
        &homes.adrs,
        &homes.research,
        &homes.discussions,
        &homes.goals,
        &homes.reviews,
    ]
    .into_iter()
    .map(|home| home.path.trim_matches('/'))
    .filter(|path| !path.is_empty())
    .collect();
    argv.extend(paths);
    let ran = run(&argv, Some(root), EnvFilter::default(), None, GIT_DEADLINE);
    (ran.code == 0).then(|| {
        ran.stdout
            .split('\0')
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

/// The text of a regular file no larger than a record may be; `None` otherwise or for a link.
fn read_text(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    safe::open_regular(path)
        .ok()?
        .take(limits::MAX_RECORD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= limits::MAX_RECORD_BYTES).then(|| String::from_utf8_lossy(&bytes).into_owned())
}

/// Commits with a `Hex-Step:` trailer. Fixed argv, no shell, no `--grep`: the
/// trailer text is only ever matched in Rust.
fn commits(root: &Path) -> Vec<StepCommit> {
    let git = |args: &[&str]| {
        let mut full = vec!["git"];
        full.extend_from_slice(args);
        let ran = run(&full, Some(root), EnvFilter::default(), None, GIT_DEADLINE);
        (ran.code == 0).then_some(ran.stdout)
    };
    let log = |args: &[&str]| {
        let mut full = vec!["log", "-n", MAX_COMMITS];
        full.extend_from_slice(args);
        git(&full)
    };
    let mut found = steps::read(&log, &["HEAD"]).unwrap_or_default();
    found.retain(is_plain);
    if found.iter().any(|c| c.plan.is_none())
        && let Some(head) = git(&["rev-parse", "HEAD"])
    {
        let tips = [(head.trim().to_owned(), None)];
        steps::settle(&log, &mut found, &[], &tips);
    }
    found
}

/// A step value the trace view shows: a step id, not other text someone committed.
fn is_plain(commit: &StepCommit) -> bool {
    let step = &commit.step;
    step.len() <= 40
        && step
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// The index of the latest homes revision, rebuilt when a record file or the
/// worktree's reflog changes.
#[derive(Debug, Default)]
pub(super) struct Cache {
    slot: Mutex<Option<Arc<Index>>>,
    /// Held for a whole rebuild, so concurrent misses build once; `slot` is
    /// only ever locked for a lookup or a store and never across git.
    build: Mutex<()>,
    /// The step commits for one `HEAD` state: a record write rebuilds the
    /// index but leaves the 20,000-commit trailer scan alone.
    commits: Mutex<Option<(String, Arc<Vec<StepCommit>>)>>,
}

impl Cache {
    pub(super) fn get(&self, root: &Path, homes: &Homes, git_dir: &Path) -> Arc<Index> {
        let rev = revision(root, homes, git_dir);
        if let Some(index) = self.hit(&rev) {
            return index;
        }
        let _building = self.build.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(index) = self.hit(&rev) {
            return index;
        }
        let head = head_state(git_dir);
        let known = self
            .commits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|(at, _)| *at == head)
            .map(|(_, list)| Arc::clone(list));
        let list = known.unwrap_or_else(|| {
            let list = Arc::new(commits(root));
            *self.commits.lock().unwrap_or_else(PoisonError::into_inner) =
                Some((head, Arc::clone(&list)));
            list
        });
        let index = Arc::new(Index::build_with(root, homes, rev, list.as_ref().clone()));
        *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&index));
        index
    }

    fn hit(&self, rev: &str) -> Option<Arc<Index>> {
        let slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        slot.as_ref().filter(|i| i.rev == rev).map(Arc::clone)
    }
}

/// The text of `HEAD` and the size and mtime of its reflog: what a trailer commit changes in this worktree.
fn head_state(git_dir: &Path) -> String {
    let mut seed = fs::read_to_string(git_dir.join("HEAD")).unwrap_or_default();
    if let Ok(meta) = fs::metadata(git_dir.join("logs").join("HEAD")) {
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        let _ = write!(seed, "{}\0{mtime}", meta.len());
    }
    seed
}

// shortcut: only this worktree's HEAD and reflog count as the commit state, so a trailer commit made from another worktree shows after the next record change
fn revision(root: &Path, homes: &Homes, git_dir: &Path) -> String {
    let mut seed = String::new();
    for (rel, size, mtime) in list(root, homes) {
        let _ = writeln!(seed, "{rel}\0{size}\0{mtime}");
    }
    seed.push_str(&head_state(git_dir));
    sha256_hex(seed.as_bytes())
}

/// How a `relations` element shows the edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    /// Rows grouped per edge verb.
    List,
    /// The walk from the work back to its reasons.
    Trace,
}

/// The attributes of a `relations` element, bounded: a value outside its
/// range reads as its default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Params {
    of: String,
    depth: usize,
    kinds: Vec<RecordType>,
    view: View,
}

impl Params {
    pub(crate) fn parse(of: &str, depth: &str, kinds: &str, view: &str) -> Self {
        Self {
            of: of.trim().to_owned(),
            depth: depth
                .trim()
                .parse()
                .ok()
                .filter(|d| (1..=2).contains(d))
                .unwrap_or(1),
            kinds: kinds.split(',').filter_map(kind_named).collect(),
            view: if view.trim() == "trace" {
                View::Trace
            } else {
                View::List
            },
        }
    }
}

pub(crate) fn kind_named(name: &str) -> Option<RecordType> {
    Some(match name.trim() {
        "plan" => RecordType::Plan,
        "adr" => RecordType::Adr,
        "discussion" => RecordType::Discussion,
        "research" => RecordType::Research,
        "goal" => RecordType::Goal,
        "spec" => RecordType::Spec,
        "review" => RecordType::Review,
        _ => return None,
    })
}

/// The lower-case word of a record type.
pub(crate) const fn kind_word(kind: RecordType) -> &'static str {
    match kind {
        RecordType::Plan => "plan",
        RecordType::Adr => "adr",
        RecordType::Discussion => "discussion",
        RecordType::Research => "research",
        RecordType::Goal => "goal",
        RecordType::Spec => "spec",
        RecordType::Review => "review",
        RecordType::Generic => "record",
    }
}

impl Verb {
    /// What the verb says of the record it points at.
    const fn inverse(self) -> &'static str {
        match self {
            Self::DecidedFrom => "Decision of",
            Self::InformedBy => "Informs",
            Self::Supersedes => "Superseded by",
            Self::Amends => "Amended by",
            Self::ImplementedBy => "Implements",
            Self::Covers => "Covered by",
            Self::Cites => "Cited by",
        }
    }
}

/// `text` escaped for HTML text and attribute values.
pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// The pill state a record's state word reads as.
fn pill_state(word: &str) -> &'static str {
    match word.to_ascii_lowercase().as_str() {
        "accepted" | "done" | "merged" | "complete" | "completed" | "current" | "approved" => {
            "done"
        }
        "executing" | "active" | "review" | "in" => "active",
        "proposed" | "draft" | "pending" | "planned" => "pending",
        "superseded" | "archived" | "parked" | "deprecated" | "expired" | "abandoned" => "parked",
        "failed" | "rejected" => "failed",
        _ => "info",
    }
}

/// A state pill, led by a space; empty for no state.
pub(crate) fn pill(state: &str) -> String {
    if state.is_empty() {
        return String::new();
    }
    let word = pill_state(state);
    format!(
        " <hex-pill state=\"{word}\" data-s=\"{word}\">{}</hex-pill>",
        esc(state)
    )
}

fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

/// The key segment of a record ref: lower-case letters, digits and hyphens.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// `path` as the `/r/` link target: only letters, digits, `/`, `.` and `-` stay as written.
fn href(path: &str) -> String {
    let mut out = String::from("/r/");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// A link to a record with its state pill; a record other than a plan also
/// shows its file stem, which tells ADRs of one title apart.
fn record_link(index: &Index, path: &str) -> String {
    let Some(rec) = index.records.get(path) else {
        return format!("<code>{}</code>", esc(path));
    };
    let title = if rec.title.is_empty() {
        stem(path)
    } else {
        &rec.title
    };
    let name = if rec.kind == RecordType::Plan {
        String::new()
    } else {
        format!(" <code>{}</code>", esc(stem(path)))
    };
    format!(
        "<a href=\"{}\">{}</a>{name}{}",
        esc(&href(path)),
        esc(title),
        pill(&rec.state)
    )
}

const BASIS: &str = " <span class=\"rel-basis\">inferred</span>";

fn none() -> String {
    format!("<span class=\"rel-none\">{NO_LINK}</span>")
}

enum Subject<'a> {
    Record(&'a Rec),
    Pipe(&'a Pipe),
}

/// What `of` names: this record, a record path, `pipe-<id>`, `<record>#pipe-<id>` or a step.
fn subject<'a>(index: &'a Index, here: &str, of: &str) -> Option<Subject<'a>> {
    let of = of.trim_start_matches('/');
    if of.is_empty() {
        return index.records.get(here).map(Subject::Record);
    }
    if let Some((path, anchor)) = of.split_once('#') {
        return index.pipe(Some(path), anchor).map(Subject::Pipe);
    }
    if of.starts_with("pipe-") {
        let here_plan = index.pipe(Some(here), of);
        return here_plan
            .or_else(|| index.pipe(None, of))
            .map(Subject::Pipe);
    }
    if let Some(rec) = index.records.get(of) {
        return Some(Subject::Record(rec));
    }
    let (head, tail) = of.split_once('.')?;
    let step = !tail.is_empty()
        && !tail.contains('.')
        && of.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.');
    if !step {
        return None;
    }
    index
        .pipe(Some(here), head)
        .or_else(|| index.pipe(None, head))
        .map(Subject::Pipe)
}

/// The inner HTML of a `relations` element on the record `here`. `host` is the
/// id of the element: with it each row of a list is a `relation` comment target
/// under it, without it the rows are no targets.
pub(crate) fn render(index: &Index, here: &str, params: &Params, host: Option<&str>) -> String {
    match subject(index, here, &params.of) {
        None => format!(
            "<p class=\"rel-none\">{NO_LINK}: <code>{}</code> is not a record or pipeline of this project.</p>",
            esc(&params.of)
        ),
        Some(found) => match params.view {
            View::List => {
                let path = match found {
                    Subject::Record(rec) => rec.path.as_str(),
                    Subject::Pipe(pipe) => pipe.plan.as_str(),
                };
                let mut out = String::new();
                let mut list = List {
                    host,
                    targets: Targets::default(),
                    seen: BTreeSet::from([path.to_owned()]),
                    used: BTreeSet::new(),
                };
                groups(index, path, params, params.depth, &mut list, &mut out);
                if out.is_empty() {
                    out = none();
                }
                format!("<div class=\"rel-list\">{out}</div>")
            }
            View::Trace => trace(index, &found),
        },
    }
}

/// One list being written: its host element and the keys, records and slugs taken.
struct List<'a> {
    host: Option<&'a str>,
    targets: Targets,
    seen: BTreeSet<String>,
    used: BTreeSet<String>,
}

impl List<'_> {
    /// The `data-c` attribute of the row `key` of `other`, empty when the list has no host.
    fn row(&mut self, key: &str, label: &str) -> String {
        let Some(base) = self.host else {
            return String::new();
        };
        let spec = Spec {
            base,
            id: None,
            path: key,
            kind: TargetKind::Relation,
            label,
            lines: None,
            span: None,
        };
        self.targets.target(&spec).unwrap_or_default()
    }
}

/// The rows of `path` grouped per verb: its own verbs first, then what points at it.
fn groups(
    index: &Index,
    path: &str,
    params: &Params,
    depth: usize,
    list: &mut List<'_>,
    out: &mut String,
) {
    let wanted = |other: &str| {
        params.kinds.is_empty()
            || index
                .records
                .get(other)
                .is_some_and(|rec| params.kinds.contains(&rec.kind))
    };
    for verb in Verb::ALL {
        for incoming in [false, true] {
            let rows: Vec<(&Edge, &str)> = if incoming {
                index.to(path).map(|e| (e, e.from.as_str())).collect()
            } else {
                index.from(path).map(|e| (e, e.to.as_str())).collect()
            };
            let rows: Vec<_> = rows
                .into_iter()
                .filter(|(e, other)| e.verb == verb && wanted(other))
                .collect();
            if rows.is_empty() {
                continue;
            }
            let label = if incoming {
                verb.inverse()
            } else {
                verb.label()
            };
            put(out, format_args!("<h4>{label}</h4><ul>"));
            for (edge, other) in rows {
                let key = unique_slug(&mut list.used, stem(other));
                let target = list.row(&key, stem(other));
                put(
                    out,
                    format_args!("<li{target}>{}", record_link(index, other)),
                );
                if edge.inferred {
                    out.push_str(BASIS);
                }
                if !edge.ids.is_empty() {
                    put(
                        out,
                        format_args!(
                            " <span class=\"rel-ids\">{}</span>",
                            esc(&edge.ids.join(", "))
                        ),
                    );
                }
                if depth > 1 && list.seen.insert(other.to_owned()) {
                    let mut inner = String::new();
                    groups(index, other, params, depth - 1, list, &mut inner);
                    out.push_str(&inner);
                }
                out.push_str("</li>");
            }
            out.push_str("</ul>");
        }
    }
}

fn put(out: &mut String, args: std::fmt::Arguments<'_>) {
    let _ = out.write_fmt(args);
}

fn unique_slug(used: &mut BTreeSet<String>, base: &str) -> String {
    let base = slug(base);
    let mut candidate = base.clone();
    let mut n = 1_u32;
    while !used.insert(candidate.clone()) {
        n += 1;
        candidate = format!("{base}-{n}");
    }
    candidate
}

/// One hop of the trace: its heading, then its rows or "no link recorded".
fn hop(out: &mut String, name: &str, rows: &[String]) {
    put(out, format_args!("<li class=\"rel-hop\"><h4>{name}</h4>"));
    if rows.is_empty() {
        out.push_str(&none());
    } else {
        out.push_str("<ul>");
        for row in rows {
            put(out, format_args!("<li>{row}</li>"));
        }
        out.push_str("</ul>");
    }
    out.push_str("</li>");
}

/// Paths of `kind` that `edges` reach, with whether every edge to them is inferred.
fn reached(index: &Index, edges: &[&Edge], kind: RecordType, away: bool) -> BTreeMap<String, bool> {
    let mut out: BTreeMap<String, bool> = BTreeMap::new();
    for edge in edges {
        let other = if away { &edge.to } else { &edge.from };
        if index.records.get(other).is_some_and(|r| r.kind == kind) {
            let all = out.entry(other.clone()).or_insert(true);
            *all &= edge.inferred;
        }
    }
    out
}

fn rows_of(index: &Index, found: &BTreeMap<String, bool>) -> Vec<String> {
    found
        .iter()
        .map(|(path, inferred)| {
            format!(
                "{}{}",
                record_link(index, path),
                if *inferred { BASIS } else { "" }
            )
        })
        .collect()
}

fn commit_row(commit: &StepCommit) -> String {
    let short = commit.sha.get(..8).unwrap_or(&commit.sha);
    let basis = if commit.plan.is_none() {
        " <span class=\"rel-basis\">names no plan</span>"
    } else {
        ""
    };
    format!("<code>{}</code> {}{basis}", esc(short), esc(&commit.step))
}

/// The walk from the work back to its reasons.
fn trace(index: &Index, found: &Subject<'_>) -> String {
    let mut out = String::from("<ol class=\"rel-trace\">");
    let (plan_path, pipe) = match found {
        Subject::Pipe(pipe) => (pipe.plan.as_str(), Some(pipe)),
        Subject::Record(rec) => (rec.path.as_str(), None),
    };
    if let Some(pipe) = pipe {
        let steps = match pipe.steps {
            (0, 0) => String::new(),
            (_, 0) if pipe.status.eq_ignore_ascii_case("merged") => {
                " · step boxes not ticked".to_owned()
            }
            (n, t) => format!(" · {t} of {n} steps ticked"),
        };
        hop(
            &mut out,
            "Pipeline",
            &[format!(
                "<code>{}</code> {}{}{}",
                esc(&pipe.id),
                esc(&pipe.scope),
                pill(&pipe.status),
                esc(&steps)
            )],
        );
    }
    let record_hop = if pipe.is_some() { "Plan" } else { "Record" };
    hop(&mut out, record_hop, &[record_link(index, plan_path)]);
    let edges: Vec<&Edge> = index.from(plan_path).chain(index.to(plan_path)).collect();
    let mut adrs = reached(index, &edges, RecordType::Adr, true);
    for (path, inferred) in reached(index, &edges, RecordType::Adr, false) {
        let all = adrs.entry(path).or_insert(true);
        *all &= inferred;
    }
    if let Some(pipe) = pipe {
        let rows: Vec<String> = pipe
            .contracts
            .iter()
            .map(|id| format!("<code>{}</code>", esc(id)))
            .collect();
        hop(&mut out, "Contracts", &rows);
    }
    hop(&mut out, "ADRs", &rows_of(index, &adrs));
    let mut reasons: Vec<&Edge> = edges.clone();
    for path in adrs.keys() {
        reasons.extend(index.from(path));
    }
    let mut discussions = reached(index, &reasons, RecordType::Discussion, true);
    discussions.extend(reached(index, &reasons, RecordType::Discussion, false));
    hop(&mut out, "Discussion", &rows_of(index, &discussions));
    let mut research = reached(index, &reasons, RecordType::Research, true);
    for path in discussions.keys() {
        let more: Vec<&Edge> = index.from(path).chain(index.to(path)).collect();
        research.extend(reached(index, &more, RecordType::Research, true));
        research.extend(reached(index, &more, RecordType::Research, false));
    }
    hop(&mut out, "Research", &rows_of(index, &research));
    let mut goals: BTreeMap<String, bool> = BTreeMap::new();
    for edge in index.edges.iter().filter(|e| {
        index
            .records
            .get(&e.from)
            .is_some_and(|r| r.kind == RecordType::Goal)
            && (e.to == plan_path || discussions.contains_key(&e.to))
    }) {
        let all = goals.entry(edge.from.clone()).or_insert(true);
        *all &= edge.inferred;
    }
    hop(&mut out, "Goal", &rows_of(index, &goals));
    if let (Some(pipe), Some(plan)) = (pipe, index.records.get(plan_path)) {
        let mut rows = vec![format!(
            "branch <code>{}</code>",
            esc(&plan.review_branch())
        )];
        for commit in index.commits_of(&pipe.plan, &pipe.id) {
            rows.push(commit_row(commit));
        }
        hop(&mut out, "Branches and commits", &rows);
        let also: Vec<String> = index
            .also_touches(pipe)
            .iter()
            .map(|other| {
                format!(
                    "{} <code>{}</code>",
                    record_link(index, &other.plan),
                    esc(&other.id)
                )
            })
            .collect();
        hop(&mut out, "Also touches", &also);
    }
    out.push_str("</ol>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::homes::homes;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap_or(root)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        fs::write(path, text).unwrap_or_else(|e| panic!("{rel}: {e}"));
    }

    fn copy(src: &Path, dst: &Path) {
        fs::create_dir_all(dst).unwrap_or_else(|e| panic!("{}: {e}", dst.display()));
        for entry in fs::read_dir(src)
            .unwrap_or_else(|e| panic!("{}: {e}", src.display()))
            .flatten()
        {
            let to = dst.join(entry.file_name());
            if entry.file_type().is_ok_and(|k| k.is_dir()) {
                copy(&entry.path(), &to);
            } else {
                fs::copy(entry.path(), &to).unwrap_or_else(|e| panic!("{}: {e}", to.display()));
            }
        }
    }

    fn git(dir: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .status()
            .unwrap_or_else(|e| panic!("git: {e}"));
        assert!(status.success(), "git {args:?}");
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        git(dir.path(), &["init", "-q"]);
        dir
    }

    fn probes() -> (tempfile::TempDir, Index) {
        let dir = repo();
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/t10/records/probes-plan"),
            dir.path(),
        );
        let index = Index::build(dir.path(), &homes(None), String::new());
        (dir, index)
    }

    const PLAN: &str = ".agents/plans/plan_adr_0102_probe_runner.md";
    const ADR1: &str = ".agents/adrs/adr_0101_probe_contracts.md";
    const ADR2: &str = ".agents/adrs/adr_0102_probe_runner.md";
    const DISCUSSION: &str = ".agents/discussions/probes.md";
    const GOAL: &str = ".agents/goals/probes.md";

    fn has(index: &Index, from: &str, verb: Verb, to: &str) -> Option<bool> {
        index
            .edges
            .iter()
            .find(|e| e.from == from && e.verb == verb && e.to == to)
            .map(|e| e.inferred)
    }

    /// The probes fixture gives every hop its edge; the file-name edge is inferred.
    #[test]
    fn the_probes_fixture_yields_its_edges() {
        let (_dir, index) = probes();
        assert_eq!(has(&index, ADR1, Verb::ImplementedBy, PLAN), Some(false));
        assert_eq!(has(&index, ADR2, Verb::ImplementedBy, PLAN), Some(true));
        assert_eq!(has(&index, PLAN, Verb::Covers, ADR1), Some(false));
        assert_eq!(
            has(&index, ADR1, Verb::DecidedFrom, DISCUSSION),
            Some(false)
        );
        assert_eq!(
            has(&index, GOAL, Verb::DecidedFrom, DISCUSSION),
            Some(false)
        );
        assert_eq!(has(&index, GOAL, Verb::ImplementedBy, PLAN), Some(false));
        assert!(
            index.edges.iter().all(|e| e.verb != Verb::InformedBy),
            "no research is linked"
        );
        let covers = index.from(PLAN).find(|e| e.verb == Verb::Covers);
        assert_eq!(
            covers.map(|e| e.ids.clone()),
            Some(vec!["C-1011".to_owned(), "C-1012".to_owned()])
        );
        let pipe = index.pipe(None, "pipe-q5");
        assert_eq!(pipe.map(|p| p.contracts.len()), Some(2));
        assert_eq!(
            index
                .also_touches(pipe.unwrap_or_else(|| panic!("Q5")))
                .len(),
            2
        );
    }

    fn trace_of_q5() -> String {
        let (_dir, index) = probes();
        let params = Params::parse("pipe-q5", "", "", "trace");
        render(&index, "docs/trace.md", &params, None)
    }

    /// The hops come in order, research has no link and only the file-name edge is inferred.
    #[test]
    fn the_trace_walks_the_hops_in_order() {
        let html = trace_of_q5();
        let mut from = 0;
        for hop in [
            "Pipeline",
            "Plan",
            "Contracts",
            "ADRs",
            "Discussion",
            "Research",
            "Goal",
            "Branches and commits",
            "Also touches",
        ] {
            let found = html
                .get(from..)
                .and_then(|rest| rest.find(&format!("<h4>{hop}</h4>")));
            from += found.unwrap_or_else(|| panic!("`{hop}` is missing or out of order: {html}"))
                + hop.len();
        }
        assert!(html.contains("no link recorded"), "{html}");
        assert!(html.contains("step boxes not ticked"), "{html}");
        assert!(!html.contains("0 of"), "{html}");
        assert_eq!(html.matches("inferred").count(), 1, "{html}");
        let at = |needle: &str| {
            html.find(needle)
                .unwrap_or_else(|| panic!("{needle}: {html}"))
        };
        let adrs = at("<h4>ADRs</h4>");
        assert!(at("inferred") > at("adr_0102_probe_runner"));
        assert!(at("adr_0102_probe_runner") > adrs && at("inferred") < at("<h4>Discussion</h4>"));
        assert!(html.contains("probes"), "{html}");
    }

    #[test]
    fn the_list_groups_rows_per_verb_and_a_bad_value_reads_as_its_default() {
        let (_dir, index) = probes();
        let params = Params::parse(
            ".agents/plans/plan_adr_0102_probe_runner.md",
            "9",
            "adr,wiki",
            "bogus",
        );
        assert_eq!((params.depth, params.view), (1, View::List));
        assert_eq!(params.kinds, [RecordType::Adr]);
        let html = render(&index, "", &params, None);
        for verb in ["Implements", "Covers"] {
            assert!(html.contains(&format!("<h4>{verb}</h4>")), "{html}");
        }
        assert!(!html.contains("probes.md"), "kinds drops the goal: {html}");
        let missing = render(&index, "", &Params::parse("nope.md", "", "", ""), None);
        assert!(missing.contains("no link recorded"), "{missing}");
        let deep = render(
            &index,
            "",
            &Params::parse(".agents/goals/probes.md", "2", "", ""),
            Some("rel"),
        );
        assert!(
            deep.matches("<li data-c=").count()
                > render(
                    &index,
                    "",
                    &Params::parse(".agents/goals/probes.md", "1", "", ""),
                    Some("rel"),
                )
                .matches("<li data-c=")
                .count()
        );
        assert_eq!(
            render(
                &index,
                "",
                &Params::parse(".agents/goals/probes.md", "1", "", ""),
                None,
            )
            .matches("<li data-c=")
            .count(),
            0
        );
    }

    #[test]
    fn a_contract_prefix_alone_is_inferred_and_a_related_line_clears_it() {
        let dir = repo();
        let adr = "# ADR: x\n\n## Metadata\n\n**Status:** Accepted\n";
        write(dir.path(), ".agents/adrs/adr_0034_x.md", adr);
        let plan = |related: &str| {
            format!(
                "# Plan: p\n\n## Status\n\n- State:   draft\n\n## Overview\n\n{related}\n\n\
                 | Pipeline | Scope | Status |\n|---|---|---|\n| P1 | Covers C-3450 (x) | pending |\n"
            )
        };
        write(
            dir.path(),
            ".agents/plans/plan_a.md",
            &plan("**Related ADR:** adr_0034"),
        );
        write(
            dir.path(),
            ".agents/plans/plan_b.md",
            &plan("**Related ADR:** none"),
        );
        let index = Index::build(dir.path(), &homes(None), String::new());
        let adr = ".agents/adrs/adr_0034_x.md";
        assert_eq!(
            has(&index, ".agents/plans/plan_a.md", Verb::Covers, adr),
            Some(false)
        );
        assert_eq!(
            has(&index, ".agents/plans/plan_b.md", Verb::Covers, adr),
            Some(true)
        );
    }

    #[test]
    fn a_step_value_that_is_no_step_id_is_dropped() {
        let commit = |step: &str| StepCommit {
            sha: "aaaaaaa1".to_owned(),
            step: step.to_owned(),
            plan: None,
            landed: false,
        };
        assert!(is_plain(&commit("Q5.1")));
        assert!(!is_plain(&commit("$(rm -rf .)")));
        assert!(!is_plain(&commit(&"a".repeat(41))));
    }

    #[test]
    fn commits_come_from_trailers_and_an_ignored_record_is_not_indexed() {
        let (dir, _) = probes();
        write(dir.path(), ".gitignore", ".agents/goals/\n");
        git(dir.path(), &["add", "-A"]);
        git(
            dir.path(),
            &["commit", "-q", "-m", "x\n\nHex-Step: Q5.1\nHex-Step: Q5.2"],
        );
        let named = |plan: &str| format!("x\n\nHex-Step: Q5.3\nHex-Plan: {plan}");
        for plan in [PLAN, ".agents/plans/plan_other.md"] {
            git(
                dir.path(),
                &["commit", "-q", "--allow-empty", "-m", &named(plan)],
            );
        }
        let index = Index::build(dir.path(), &homes(None), String::new());
        let steps: Vec<(&str, bool)> = index
            .commits_of(PLAN, "pipe-q5")
            .iter()
            .map(|c| (c.step.as_str(), c.plan.is_some()))
            .collect();
        assert_eq!(steps, [("Q5.3", true), ("Q5.1", false), ("Q5.2", false)]);
        assert_eq!(index.commits_of(PLAN, "q4").len(), 0);
        assert!(
            !index.records.contains_key(GOAL),
            "an ignored record is not read"
        );
    }

    #[test]
    fn the_cache_follows_the_record_files() {
        let (dir, _) = probes();
        let cache = Cache::default();
        let git = dir.path().join(".git");
        let first = cache.get(dir.path(), &homes(None), &git);
        let again = cache.get(dir.path(), &homes(None), &git);
        assert!(Arc::ptr_eq(&first, &again));
        write(
            dir.path(),
            ".agents/discussions/new.md",
            "# Discussion: new\n\nState: active\n",
        );
        let next = cache.get(dir.path(), &homes(None), &git);
        assert!(!Arc::ptr_eq(&first, &next));
    }

    #[test]
    fn a_record_write_rebuilds_the_index_but_not_the_trailer_scan() {
        let (dir, _) = probes();
        let cache = Cache::default();
        let git_dir = dir.path().join(".git");
        let held = |cache: &Cache| {
            cache
                .commits
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .map(|(_, list)| Arc::clone(list))
                .expect("the scan is remembered")
        };
        cache.get(dir.path(), &homes(None), &git_dir);
        let scan = held(&cache);
        write(
            dir.path(),
            ".agents/discussions/new.md",
            "# Discussion: new\n\nState: active\n",
        );
        let next = cache.get(dir.path(), &homes(None), &git_dir);
        assert!(
            Arc::ptr_eq(&scan, &held(&cache)),
            "a record write leaves HEAD alone"
        );
        assert_eq!(next.commits_of(PLAN, "q5").len(), 0);
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-q", "-m", "x\n\nHex-Step: Q5.1"]);
        let after = cache.get(dir.path(), &homes(None), &git_dir);
        assert!(!Arc::ptr_eq(&scan, &held(&cache)), "a commit moves HEAD");
        assert_eq!(after.commits_of(PLAN, "q5").len(), 1);
    }

    #[test]
    fn the_branch_is_read_from_the_status_line_with_a_slug_fallback() {
        let (_dir, index) = probes();
        let plan = index.records.get(PLAN).unwrap_or_else(|| panic!("plan"));
        assert_eq!(plan.review_branch(), "hex/plan-adr-0102-probe-runner");
        let mut with = plan.clone();
        with.branch = Some("hex/my-feature".to_owned());
        assert_eq!(with.review_branch(), "hex/my-feature");
        assert_eq!(
            branch_of("## Status\n\n- Feature-branch: hex/x\n"),
            Some("hex/x".to_owned())
        );
    }
}
