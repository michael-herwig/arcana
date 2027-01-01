//! `hex queue apply`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use clap::Args as ClapArgs;
use serde_json::{Map, Value, json};

use crate::brief;
use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::proc::{self, EnvFilter};
use crate::queue::check::{self, Stamp};
use crate::queue::ledger::{self, Reversal};
use crate::queue::store;
use crate::queue::types::{
    Blocks, Class, Event, EventKind, Folded, Kind, LedgerRow, Question, QuestionOption,
    SCHEMA_VERSION, State,
};
use crate::queue::{fold, session};
use crate::report::Refusal;
use crate::ulid;
use crate::worktree::graph::{self, Graph};
use crate::worktree::names::slug;

const COMMAND: &str = "queue apply";

/// How long one step feedback command may run.
const FEEDBACK_DEADLINE: Duration = Duration::from_mins(30);

/// The most characters of a command or a sha list a question text carries.
const CLIP: usize = 600;

/// Arguments of `hex queue apply`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// The decision id, or its unique last 6 characters.
    pub id: String,
    /// Finish a reversal: check the revert commits and run the step feedback.
    #[arg(long)]
    pub done: bool,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

/// What a successful apply reports.
struct Summary {
    state: State,
    outcome: Option<String>,
    revert: Vec<String>,
    escalate: Vec<String>,
    escalated_to: Option<String>,
    /// `(step, why)` of each step whose feedback did not run.
    skipped: Vec<(String, String)>,
    noop: bool,
}

impl Summary {
    fn new(state: State) -> Self {
        Self {
            state,
            outcome: None,
            revert: Vec::new(),
            escalate: Vec::new(),
            escalated_to: None,
            skipped: Vec::new(),
            noop: false,
        }
    }

    fn into_outcome(self, id: &str) -> Outcome {
        let list = |items: &[String]| Value::from(items.to_vec());
        let mut result = Map::new();
        result.insert("ok".to_owned(), Value::Bool(true));
        result.insert("command".to_owned(), Value::from(COMMAND));
        result.insert("id".to_owned(), Value::from(id));
        result.insert("state".to_owned(), Value::from(self.state.as_str()));
        if let Some(outcome) = &self.outcome {
            result.insert("outcome".to_owned(), Value::from(outcome.as_str()));
        }
        result.insert("revert".to_owned(), list(&self.revert));
        result.insert("escalate".to_owned(), list(&self.escalate));
        if let Some(child) = &self.escalated_to {
            result.insert("escalated_to".to_owned(), Value::from(child.as_str()));
        }
        result.insert("live_workers".to_owned(), Value::Array(Vec::new()));
        if !self.skipped.is_empty() {
            let skipped = self
                .skipped
                .iter()
                .map(|(step, why)| json!({"step": step, "why": why}))
                .collect();
            result.insert("feedback_skipped".to_owned(), Value::Array(skipped));
        }
        result.insert("noop".to_owned(), Value::Bool(self.noop));
        let held = if self.noop { " (no change)" } else { "" };
        let done = self
            .outcome
            .as_ref()
            .map_or_else(String::new, |outcome| format!(" {outcome}"));
        let mut lines = vec![format!("{id} {}{done}{held}", self.state.as_str())];
        let short = |sha: &str| sha.get(..7).unwrap_or(sha).to_owned();
        lines.extend(
            self.revert
                .iter()
                .map(|sha| format!("revert {}", short(sha))),
        );
        lines.extend(
            self.escalate
                .iter()
                .map(|sha| format!("escalate {}", short(sha))),
        );
        lines.extend(
            self.skipped
                .iter()
                .map(|(step, why)| format!("feedback skipped for {step}: {why}")),
        );
        Outcome::envelope(result, lines)
    }
}

/// A refusal envelope carrying extra result keys.
fn refused(refusal: &Refusal, extra: Vec<(&str, Value)>) -> Outcome {
    let mut outcome = refusal.outcome(COMMAND);
    if let Outcome::Envelope { result, .. } = &mut outcome {
        for (key, value) in extra {
            result.insert(key.to_owned(), value);
        }
    }
    outcome
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// `text` cut to [`CLIP`] characters, with an ellipsis when it was longer.
fn clip(text: &str) -> String {
    if text.chars().count() <= CLIP {
        return text.to_owned();
    }
    let head: String = text.chars().take(CLIP).collect();
    format!("{head}...")
}

fn option(key: &str, label: &str, consequence: &str) -> QuestionOption {
    QuestionOption {
        key: key.to_owned(),
        label: label.to_owned(),
        consequence: consequence.to_owned(),
        value: None,
    }
}

/// What the child decision of an escalation told the meta to do.
enum Verdict {
    Revert,
    Keep,
}

/// The first step feedback that failed, and the steps whose feedback did not run.
struct Feedback {
    failed: Option<(String, String, i32)>,
    skipped: Vec<(String, String)>,
}

/// One record being applied, with the queue it was read from.
struct Apply<'a> {
    ctx: &'a Ctx,
    common_dir: PathBuf,
    now: String,
    view: Folded,
    views: Vec<Folded>,
    /// Each blocked plan's graph, read once per call.
    graphs: RefCell<BTreeMap<String, Option<Graph>>>,
    /// Each sha's reversal, looked up once per call: every lookup spawns git.
    reversals: RefCell<BTreeMap<String, Reversal>>,
}

impl Apply<'_> {
    fn id(&self) -> &str {
        &self.view.question.id
    }

    fn event(&self, kind: EventKind, data: Value) -> Result<(), Refusal> {
        let event = Event {
            schema_version: SCHEMA_VERSION,
            decision: self.id().to_owned(),
            kind,
            at: self.now.clone(),
            by: "meta".to_owned(),
            data,
        };
        store::append_event(&self.common_dir, &event)?;
        Ok(())
    }

    /// The option of the last `proceeded` event: what the run assumed.
    fn proceeded_option(&self) -> Option<&str> {
        self.view
            .events
            .iter()
            .rev()
            .find(|event| event.kind == EventKind::Proceeded)
            .and_then(|event| event.data.get("option"))
            .and_then(Value::as_str)
    }

    fn event_list(&self, kind: EventKind, key: &str) -> Vec<String> {
        self.view
            .events
            .iter()
            .rev()
            .find(|event| event.kind == kind)
            .and_then(|event| event.data.get(key))
            .and_then(Value::as_array)
            .map_or_default(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
    }

    fn applied_outcome(&self) -> Option<String> {
        self.view
            .events
            .iter()
            .rev()
            .find(|event| event.kind == EventKind::Applied)
            .and_then(|event| event.data.get("outcome"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    fn escalated_child(&self) -> Option<String> {
        self.view
            .events
            .iter()
            .rev()
            .find(|event| event.kind == EventKind::Escalated)
            .and_then(|event| event.data.get("child"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    /// Raises a `one_way` record caused by this one, with options `a` and
    /// `b`; an open record already raised with the same question is reused.
    fn raise(
        &self,
        text: String,
        rationale: String,
        a: QuestionOption,
        b: QuestionOption,
    ) -> Result<String, Refusal> {
        let own = self.id();
        let open = self.views.iter().find(|view| {
            view.question.caused_by.as_deref() == Some(own)
                && view.question.question == text
                && !view.state.is_terminal()
        });
        if let Some(view) = open {
            return Ok(view.question.id.clone());
        }
        // The child is the parent's loop's, whichever loop runs `apply`. With no single
        // session of that goal it keeps the goal and has no deadline but the one-week cap:
        // the record is frozen by now, so a refusal would leave it without its child.
        let session =
            session::of_goal(&self.common_dir, &self.view.question.goal).unwrap_or_else(|| {
                let mut none = session::Session::default();
                none.goal_file = Some(self.view.question.goal.clone());
                none
            });
        let stamp = Stamp::new(self.ctx.root(), &session)?;
        let head = check::commit_sha(self.ctx.root(), "HEAD").ok_or_else(|| {
            Refusal::new(
                "cannot read HEAD for the base of the first event",
                "commit once in this repository",
            )
        })?;
        let id = ulid::record_id();
        // The child belongs to the parent's goal, branch and worktree; only the clock fields are new.
        let parent = &self.view.question;
        let question = Question {
            schema_version: SCHEMA_VERSION,
            id: id.clone(),
            kind: Kind::Decision,
            artifact: None,
            goal: parent.goal.clone(),
            raised_by: "meta".to_owned(),
            branch: parent.branch.clone(),
            worktree: parent.worktree.clone(),
            created: stamp.created,
            expires_at: stamp.expires_at,
            question: text,
            options: vec![a, b],
            recommended: "a".to_owned(),
            rationale,
            blocks: Blocks::default(),
            acts: Vec::new(),
            supersedes: None,
            caused_by: Some(own.to_owned()),
            class: Class::OneWay,
            class_reasons: Vec::new(),
            doors_sha: None,
            source: None,
            source_rev: None,
        };
        check::publish_new(&self.common_dir, &question, &head)?;
        Ok(id)
    }

    /// The child decision that asks about the commits a human must decide on:
    /// the one an `escalated` event names, else a new one.
    fn child_of(&self, escalate: &[String]) -> Result<Option<String>, Refusal> {
        if let Some(child) = self.escalated_child() {
            return Ok(Some(child));
        }
        if escalate.is_empty() {
            return Ok(None);
        }
        let shas: Vec<&str> = escalate.iter().map(|sha| short(sha)).collect();
        let text = format!(
            "Revert pushed, merged or flagged commits {}?",
            clip(&shas.join(", "))
        );
        let child = self.raise(
            text,
            format!(
                "Decision {} was answered against what the run assumed; these commits are pushed, merged or touch what it blocks.",
                self.id()
            ),
            option(
                "a",
                "Revert",
                "The meta reverts them with new commits on the goal branch.",
            ),
            option("b", "Keep", "The commits stay as they are."),
        )?;
        self.event(EventKind::Escalated, json!({"child": child}))?;
        Ok(Some(child))
    }

    /// The refusal that stops an apply while a worker is live on a frozen step.
    fn drain(&self, rows: &[LedgerRow]) -> Result<Option<Outcome>, Refusal> {
        let live = ledger::live_workers(&self.common_dir, &self.view, rows)?;
        if live.is_empty() {
            return Ok(None);
        }
        let refusal = Refusal::new(
            format!(
                "workers are still live on the frozen steps: {}",
                live.join("; ")
            ),
            format!(
                "stop them or wait for their reports, then run `hex queue apply {}` again",
                self.id()
            ),
        );
        Ok(Some(refused(
            &refusal,
            vec![
                ("state", Value::from(State::Frozen.as_str())),
                ("live_workers", Value::from(live)),
            ],
        )))
    }

    fn finish(&self, outcome: &'static str) -> Result<Outcome, Refusal> {
        self.event(EventKind::Applied, json!({"outcome": outcome}))?;
        let mut summary = Summary::new(State::Applied);
        summary.outcome = Some(outcome.to_owned());
        Ok(summary.into_outcome(self.id()))
    }

    /// An answer on a record that is not frozen: confirm, take as chosen, or
    /// freeze the record when the run assumed a different option.
    fn answered(&self) -> Result<Outcome, Refusal> {
        let Some(answer) = &self.view.answer else {
            return Err(self.not_due());
        };
        match self.proceeded_option() {
            None => self.finish("chosen"),
            Some(option) if option == answer.option => self.finish("confirmed"),
            Some(_) => self.freeze(),
        }
    }

    fn not_due(&self) -> Refusal {
        Refusal::new(
            format!(
                "decision {} is {} and has no answer to apply",
                self.id(),
                self.view.state.as_str()
            ),
            format!("answer it with `hex queue answer {}`", self.id()),
        )
    }

    /// A late "no": freeze, partition the ledger, escalate, then drain.
    fn freeze(&self) -> Result<Outcome, Refusal> {
        let id = self.id();
        let rows = ledger::rows(self.ctx.root(), &self.common_dir, id)?;
        let split = ledger::partition(&rows);
        self.event(
            EventKind::Frozen,
            json!({
                "steps": self.view.question.blocks.steps,
                "commits": split.revert,
                "escalate": split.escalate,
            }),
        )?;
        let child = self.child_of(&split.escalate)?;
        if let Some(stop) = self.drain(&rows)? {
            return Ok(stop);
        }
        let mut summary = Summary::new(State::Frozen);
        summary.revert = split.revert;
        summary.escalate = split.escalate;
        summary.escalated_to = child;
        Ok(summary.into_outcome(id))
    }

    /// How `sha` stands once undone, looked up once per call.
    fn reversal(&self, sha: &str) -> Reversal {
        self.reversals
            .borrow_mut()
            .entry(sha.to_owned())
            .or_insert_with(|| ledger::reversal(self.ctx.root(), sha))
            .clone()
    }

    /// The commits `shas` names that the meta has not yet undone. A commit
    /// only counts as undone for a pushed or merged sha when a revert commit
    /// exists; a removed branch is enough for a local one.
    fn pending(&self, shas: &[String], flagged: bool) -> Vec<String> {
        shas.iter()
            .filter(|sha| match self.reversal(sha) {
                Reversal::By(_) => false,
                Reversal::Removed => flagged,
                Reversal::Open => true,
            })
            .cloned()
            .collect()
    }

    /// `apply` on a frozen record: lists what is left to revert.
    fn resume(&self) -> Result<Outcome, Refusal> {
        let id = self.id();
        let rows = ledger::rows(self.ctx.root(), &self.common_dir, id)?;
        let escalate = self.event_list(EventKind::Frozen, "escalate");
        let child = self.child_of(&escalate)?;
        if let Some(stop) = self.drain(&rows)? {
            return Ok(stop);
        }
        let mut summary = Summary::new(State::Frozen);
        summary.revert = self.pending(&self.event_list(EventKind::Frozen, "commits"), false);
        summary.escalate = self.pending(&escalate, true);
        summary.escalated_to = child;
        summary.noop = true;
        Ok(summary.into_outcome(id))
    }

    fn verdict(&self, child: &str) -> Result<Verdict, Refusal> {
        let view = self.views.iter().find(|view| view.question.id == child);
        let Some(view) = view.filter(|view| view.state == State::Applied) else {
            return Err(Refusal::new(
                format!("decision {child} is not applied yet, and the reversal waits for it"),
                format!(
                    "answer it with `hex queue answer {child}` and apply it with `hex queue apply {child}`"
                ),
            ));
        };
        Ok(
            match view.answer.as_ref().map(|answer| answer.option.as_str()) {
                Some("a") => Verdict::Revert,
                _ => Verdict::Keep,
            },
        )
    }

    /// The feedback command of `step` in the one blocked plan that holds it. A
    /// committed step still has one: a reversal re-runs the feedback of committed
    /// work. `named` is the plan its commit names. `Err` names the plans when the
    /// commit names none and the step id is in more than one.
    fn feedback_command(&self, step: &str, named: Option<&str>) -> Result<Option<String>, String> {
        let root = self.ctx.root();
        let slugs: BTreeSet<&str> = self
            .view
            .question
            .blocks
            .steps
            .iter()
            .filter_map(|blocked| blocked.split_once('/').map(|(slug, _)| slug))
            // A record may name the plan by its file stem; the slug is the key.
            .filter(|blocked| named.is_none_or(|plan| slug(blocked) == plan))
            .collect();
        let mut graphs = self.graphs.borrow_mut();
        let mut holders = Vec::new();
        for slug in slugs {
            let graph = graphs.entry(slug.to_owned()).or_insert_with(|| {
                // A plan that does not parse holds no step, so it has no feedback to run.
                let plan = ledger::plan_file(root, slug)?;
                graph::graph(root, &plan).ok()
            });
            if let Some(graph) = graph.as_ref().filter(|graph| graph.step(step).is_some()) {
                holders.push((slug, brief::step::feedback_command(root, graph, step)));
            }
        }
        match holders.as_slice() {
            [] => Ok(None),
            [(_, command)] => Ok(command.clone()),
            many => {
                let slugs: Vec<&str> = many.iter().map(|(slug, _)| *slug).collect();
                Err(format!(
                    "the step is in more than one blocked plan: {}",
                    slugs.join(", ")
                ))
            }
        }
    }

    /// Runs the feedback command of every step the `shas` belong to, stopping
    /// at the first one that fails.
    fn run_feedback(&self, shas: &[String]) -> Feedback {
        let root = self.ctx.root();
        let steps: BTreeSet<(String, Option<String>)> = shas
            .iter()
            .filter_map(|sha| ledger::step_of(root, sha))
            .collect();
        let mut done = Feedback {
            failed: None,
            skipped: Vec::new(),
        };
        for (step, plan) in steps {
            let command = match self.feedback_command(&step, plan.as_deref()) {
                Ok(Some(command)) => command,
                Ok(None) => {
                    done.skipped.push((step, "no feedback command".to_owned()));
                    continue;
                }
                Err(why) => {
                    done.skipped.push((step, why));
                    continue;
                }
            };
            let ran = proc::run(
                &["sh", "-c", &command],
                Some(root),
                EnvFilter::default(),
                None,
                FEEDBACK_DEADLINE,
            );
            if ran.code != 0 {
                done.failed = Some((step, command, ran.code));
                break;
            }
        }
        done
    }

    fn feedback_failed(&self, step: &str, command: &str, code: i32) -> Result<Outcome, Refusal> {
        let text = format!(
            "Feedback `{}` exited {code} after reverting step {step}. Repair the reversal?",
            clip(command)
        );
        let child = self.raise(
            text,
            format!(
                "The reversal of decision {} left the step feedback red.",
                self.id()
            ),
            option(
                "a",
                "Repair",
                "The meta repairs the reversal and applies again.",
            ),
            option("b", "Abandon", "The reversal is given up as it stands."),
        )?;
        let refusal = Refusal::new(
            format!(
                "the feedback of step {step} is red after the reversal: `{command}` exited {code}"
            ),
            format!(
                "repair it, then run `hex queue apply {} --done` again; decision {child} asks the human",
                self.id()
            ),
        );
        Ok(refused(&refusal, vec![("raised", Value::from(child))]))
    }

    /// `apply --done`: checks the reverts, runs the feedback, then applies.
    fn done(&self) -> Result<Outcome, Refusal> {
        let id = self.id();
        let revert = self.event_list(EventKind::Frozen, "commits");
        let escalate = self.event_list(EventKind::Frozen, "escalate");
        let child = self.child_of(&escalate)?;
        let (targets, outcome) = match child.as_deref().map(|child| self.verdict(child)) {
            None => (revert.clone(), "reversed"),
            Some(Err(refusal)) => return Err(refusal),
            Some(Ok(Verdict::Revert)) => ([revert.clone(), escalate.clone()].concat(), "reversed"),
            Some(Ok(Verdict::Keep)) => (revert.clone(), "kept"),
        };
        let mut open = self.pending(&revert, false);
        open.extend(
            self.pending(&escalate, true)
                .into_iter()
                .filter(|sha| targets.contains(sha)),
        );
        if !open.is_empty() {
            let refusal = Refusal::new(
                format!("these commits are not reverted yet: {}", open.join(", ")),
                format!(
                    "revert them with `git revert --no-edit` on their branch, newest first, or remove the branch, then run `hex queue apply {id} --done` again"
                ),
            );
            return Ok(refused(&refusal, vec![("revert", Value::from(open))]));
        }
        let feedback = self.run_feedback(&targets);
        if let Some((step, command, code)) = &feedback.failed {
            return self.feedback_failed(step, command, *code);
        }
        if outcome == "reversed" || !targets.is_empty() {
            let reverts: Vec<String> = targets
                .iter()
                .filter_map(|sha| match self.reversal(sha) {
                    Reversal::By(commit) => Some(commit),
                    Reversal::Removed | Reversal::Open => None,
                })
                .collect();
            self.event(
                EventKind::Reverted,
                json!({"commits": targets, "revert_commits": reverts}),
            )?;
        }
        self.event(EventKind::Applied, json!({"outcome": outcome}))?;
        let mut summary = Summary::new(State::Applied);
        summary.outcome = Some(outcome.to_owned());
        summary.escalated_to = child;
        summary.skipped = feedback.skipped;
        Ok(summary.into_outcome(id))
    }
}

fn apply(ctx: &Ctx, args: &Args) -> Result<Outcome, Refusal> {
    let (common_dir, queue) = store::load(ctx.root())?;
    let now = fold::now();
    let (_, view) = queue.resolve(&args.id, &now)?;
    let views = fold::fold_all(&queue.records, &now)?;
    let me = Apply {
        ctx,
        common_dir,
        now,
        view,
        views,
        graphs: RefCell::default(),
        reversals: RefCell::default(),
    };
    match me.view.state {
        State::Applied => {
            let mut summary = Summary::new(State::Applied);
            summary.noop = true;
            summary.outcome = me.applied_outcome();
            Ok(summary.into_outcome(me.id()))
        }
        State::Frozen if args.done => me.done(),
        State::Frozen => me.resume(),
        State::Answered if args.done => Err(Refusal::new(
            format!(
                "decision {} is not frozen, so there is no reversal to finish",
                me.id()
            ),
            format!("run `hex queue apply {}` first", me.id()),
        )),
        State::Answered => me.answered(),
        State::Parked | State::Assumed => Err(me.not_due()),
        State::Withdrawn | State::Superseded => Err(Refusal::new(
            format!(
                "decision {} is {}, and no run verb moves it",
                me.id(),
                me.view.state.as_str()
            ),
            "raise a new decision instead",
        )),
    }
}

/// Applies the due answer of the decision `args.id` names.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    apply(ctx, args).unwrap_or_else(|refusal| refusal.outcome(COMMAND))
}
