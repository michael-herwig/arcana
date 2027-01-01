//! `hex queue add`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use clap::Args as ClapArgs;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::glob;
use crate::plan::graph::{self, Graph};
use crate::queue::check::{self, Published, Stamp};
use crate::queue::class::{self, Scope};
use crate::queue::store::{self, Queue};
use crate::queue::types::{
    Blocks, Class, Kind, MAX_RECORD_BYTES, Question, QuestionOption, SCHEMA_VERSION, State,
};
use crate::queue::{fold, ledger, session, source};
use crate::report::Refusal;
use crate::ulid;

const COMMAND: &str = "queue add";
const GRAMMAR_FIX: &str = "keep to the record grammar and the queue caps";

/// Arguments of `hex queue add`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// A JSON file holding the decision, written outside `.git`.
    #[arg(long, value_name = "PATH")]
    pub file: PathBuf,
    /// The record file and choice the question is asked from, `<path>#x-<choice id>`.
    #[arg(long, value_name = "PATH#x-CHOICE")]
    pub source: Option<String>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

/// The decision file: the fields a raiser writes. The class, id and times are
/// computed, so a file that names them is refused.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    raised_by: String,
    question: String,
    options: Vec<QuestionOption>,
    recommended: String,
    rationale: String,
    #[serde(default)]
    blocks: Blocks,
    #[serde(default)]
    acts: Vec<String>,
    #[serde(default)]
    supersedes: Option<String>,
}

fn read_input(path: &Path) -> Result<Input, Refusal> {
    let unreadable =
        |why: String| Refusal::new(format!("{}: {why}", path.display()), "name a decision file");
    let meta = fs::metadata(path).map_err(|error| unreadable(error.to_string()))?;
    if !meta.is_file() {
        return Err(unreadable("not a regular file".to_owned()));
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| {
            file.take(MAX_RECORD_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|error| unreadable(error.to_string()))?;
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(unreadable(format!("larger than {MAX_RECORD_BYTES} bytes")));
    }
    serde_json::from_slice(&bytes).map_err(|error| {
        Refusal::new(
            format!("{}: {error}", path.display()),
            "write the decision as JSON with the fields of `hex queue add`",
        )
    })
}

/// Refuses what a raiser may not set: the spine's own author and range, and a
/// glob that would match nothing.
fn vet(input: &Input) -> Result<(), Refusal> {
    if input.raised_by == "spine" {
        return Err(Refusal::new(
            "raised_by spine is the merge check's own",
            "raise the decision as `meta` or `track:<id>`",
        ));
    }
    if input.blocks.range.is_some() {
        return Err(Refusal::new(
            "blocks.range is set by the merge check only",
            "remove it from the decision",
        ));
    }
    match input.blocks.paths.iter().find(|path| !glob::is_valid(path)) {
        Some(path) => Err(Refusal::new(
            format!("blocks.paths holds {path:?}, which is not a valid path glob"),
            "give repository-relative globs with `**` only as a whole segment",
        )),
        None => Ok(()),
    }
}

/// The class a decision gets: the largest over its paths, the files of the plan
/// steps it blocks and each of its acts. The declared scope is a lower bound.
struct Judged {
    class: Class,
    reasons: Vec<String>,
    doors_sha: Option<String>,
}

/// The files of the plan pipelines `steps` (`<plan-slug>/<step>`) name. A plan
/// or step that does not resolve adds nothing: the declared scope still stands.
fn step_files(root: &Path, steps: &[String]) -> Vec<String> {
    let mut graphs: BTreeMap<&str, Option<Graph>> = BTreeMap::new();
    let mut files = Vec::new();
    for blocked in steps {
        let Some((slug, step)) = blocked.split_once('/') else {
            continue;
        };
        let graph = graphs.entry(slug).or_insert_with(|| {
            // A plan that does not parse adds no files; `queue check` still sees the real diff.
            ledger::plan_file(root, slug).and_then(|plan| graph::read_graph(root, &plan).ok())
        });
        let Some(graph) = graph else { continue };
        let Some(own) = graph
            .pipelines
            .iter()
            .find(|p| p.id == step || p.steps.iter().any(|s| s == step))
        else {
            continue;
        };
        files.extend(own.files.iter().cloned());
        files.extend(
            graph
                .steps
                .0
                .iter()
                .filter(|(id, _)| id == step)
                .flat_map(|(_, held)| held.files.iter().cloned()),
        );
    }
    files
}

fn judge(root: &Path, input: &Input) -> Judged {
    let mut found = Vec::new();
    let mut paths = input.blocks.paths.clone();
    paths.extend(step_files(root, &input.blocks.steps));
    if !paths.is_empty() || input.acts.is_empty() {
        found.push(class::classify(root, Scope::Paths(&paths)));
    }
    found.extend(
        input
            .acts
            .iter()
            .map(|act| class::classify(root, Scope::Command(act))),
    );
    let mut judged = Judged {
        class: Class::TwoWay,
        reasons: Vec::new(),
        doors_sha: None,
    };
    for one in found {
        judged.class = judged.class.max(one.class);
        for reason in one.reasons {
            if !judged.reasons.contains(&reason.rule) {
                judged.reasons.push(reason.rule);
            }
        }
        judged.doors_sha = judged.doors_sha.take().or(one.doors_sha);
    }
    judged
}

fn build(input: Input, judged: Judged, stamp: Stamp) -> Question {
    Question {
        schema_version: SCHEMA_VERSION,
        id: ulid::record_id(),
        kind: Kind::Decision,
        artifact: None,
        goal: stamp.goal,
        raised_by: input.raised_by,
        branch: stamp.branch,
        worktree: stamp.worktree,
        created: stamp.created,
        expires_at: stamp.expires_at,
        question: input.question,
        options: input.options,
        recommended: input.recommended,
        rationale: input.rationale,
        blocks: input.blocks,
        acts: input.acts,
        supersedes: input.supersedes,
        caused_by: None,
        class: judged.class,
        class_reasons: judged.reasons,
        doors_sha: judged.doors_sha,
        source: None,
        source_rev: None,
    }
}

/// Refuses to supersede a record that is settled or already has commits resting on it.
fn check_supersedes(
    root: &Path,
    common_dir: &Path,
    queue: &Queue,
    old: &str,
) -> Result<(), Refusal> {
    let (_, view) = queue.resolve(old, &fold::now())?;
    if !matches!(view.state, State::Assumed | State::Parked) {
        return Err(Refusal::new(
            format!(
                "decision {old} is {}, and cannot be superseded",
                view.state.as_str()
            ),
            "raise a new decision that does not supersede it",
        ));
    }
    if !ledger::rows(root, common_dir, old)?.is_empty() {
        return Err(Refusal::new(
            format!("decision {old} has commits resting on it, and cannot be superseded"),
            format!("answer it with `hex queue answer {old}` and apply the answer instead"),
        ));
    }
    Ok(())
}

fn report(question: &Question, published: &Published) -> Outcome {
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from(COMMAND));
    result.insert("id".to_owned(), Value::from(question.id.as_str()));
    result.insert("class".to_owned(), Value::from(question.class.as_str()));
    result.insert(
        "class_reasons".to_owned(),
        Value::from(question.class_reasons.clone()),
    );
    result.insert("state".to_owned(), Value::from(published.state.as_str()));
    result.insert(
        "expires_at".to_owned(),
        Value::from(question.expires_at.as_str()),
    );
    if let Some(degraded) = published.degraded {
        result.insert("degraded".to_owned(), Value::from(degraded));
    }
    let mut lines = vec![format!(
        "{} {} {}",
        question.id,
        question.class.as_str(),
        published.state.as_str()
    )];
    lines.extend(
        question
            .class_reasons
            .iter()
            .map(|reason| format!("  {reason}")),
    );
    Outcome::envelope(result, lines)
}

fn add(ctx: &Ctx, args: &Args) -> Result<Outcome, Refusal> {
    let root = ctx.root();
    let mut input = read_input(&args.file)?;
    vet(&input)?;
    let source = match &args.source {
        Some(spec) => {
            let source = source::resolve(root, spec)?;
            source.fill(&mut input.options)?;
            Some(source)
        }
        None => None,
    };
    let (common_dir, queue) = store::load(root)?;
    let session = session::current(root, session::client_id().as_deref())
        .map_err(|error| Refusal::new(error.to_string(), "repair or remove the goal session file"))?
        .unwrap_or_default();
    let stamp = Stamp::new(root, &session)?;
    let judged = judge(root, &input);
    let mut question = build(input, judged, stamp);
    if let Some(source) = source {
        question.source = Some(source.spec);
        question.source_rev = source.rev;
    }
    question
        .validate()
        .map_err(|error| Refusal::new(error.0, GRAMMAR_FIX))?;
    if let Some(old) = &question.supersedes {
        check_supersedes(root, &common_dir, &queue, old)?;
    }
    let head = check::commit_sha(root, "HEAD").ok_or_else(|| {
        Refusal::new(
            "cannot read HEAD for the base of the first event",
            "commit once in this repository",
        )
    })?;
    let published = check::publish_new(&common_dir, &question, &head)?;
    Ok(report(&question, &published))
}

/// Raises the decision `args.file` holds.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    add(ctx, args).unwrap_or_else(|refusal| refusal.outcome(COMMAND))
}
