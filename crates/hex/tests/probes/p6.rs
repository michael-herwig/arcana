//! P-6: is `SubagentStart` `agent_id` equal to the `Agent` call's
//! `tool_response.agentId`, and do subagent and workflow events carry the ids?

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::live;
use super::live::headless::{HeadlessRun, Transcript};
use super::live::project::{Project, Spec, probe_server_bin, require_tools};
use super::result::{Cost, Method, ProbeResult, SCHEMA_VERSION, write_result};

/// Whether a workflow's agents fired hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkflowHooks {
    Fires,
    Silent,
    /// The client offered no workflow tool.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Observations {
    /// `SubagentStart` `agent_id` equals `tool_response.agentId`, in all 20 agents.
    pub(crate) agent_id_equal: bool,
    pub(crate) subagent_events_carry_agent_id: bool,
    pub(crate) cwd_is_worktree: bool,
    pub(crate) workflow_fires_hooks: WorkflowHooks,
}

/// The attribution the console builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Decision {
    /// `fifo_with_correction` when ids match, else `fifo_only`.
    pub(crate) corrected: bool,
    /// `+workflow_git_derived`: workflow steps come from git, not hooks.
    pub(crate) workflow_git_derived: bool,
}

impl Decision {
    pub(crate) fn label(self) -> String {
        let base = if self.corrected {
            "fifo_with_correction"
        } else {
            "fifo_only"
        };
        let suffix = if self.workflow_git_derived {
            "+workflow_git_derived"
        } else {
            ""
        };
        format!("{base}{suffix}")
    }
}

/// `fifo_with_correction` when `agent_id_equal`, else `fifo_only`; the suffix
/// `+workflow_git_derived` when workflows fire no hooks or are unavailable.
pub(crate) fn decide(observations: Observations) -> Decision {
    Decision {
        corrected: observations.agent_id_equal,
        workflow_git_derived: observations.workflow_fires_hooks != WorkflowHooks::Fires,
    }
}

/// Spend and time caps of the one measured session.
const BUDGET_USD: f64 = 1.0;
const WALL_CAP: Duration = Duration::from_mins(25);

/// The fixed script of the session: 10 foreground and 10 background agents,
/// each in its own worktree, and one workflow when the client has the tool.
const PROMPT: &str = "This is a fixed hook probe script. Do exactly these steps in order and \\
nothing else. Step 1: in ONE message, call the Agent tool 10 times in parallel, in the foreground, \\
each with subagent_type `general-purpose`, isolation `worktree` and the prompt `Call the Bash tool \\
once with the command true, then reply done.` Step 2: in ONE message, call the Agent tool 10 more \\
times in parallel, each with the same arguments plus run_in_background true. Step 3: if, and only if, \\
a tool named Workflow is in your tool list, call it once with a script that runs exactly one agent \\
whose prompt is `Call the Bash tool once with the command true, then reply done.`; otherwise skip \\
this step. Step 4: do not end your turn until all 10 background agents have reported completion; \\
wait for their completion messages. Then reply with the single word finished.";

const ALLOWED_TOOLS: [&str; 3] = ["Bash(true)", "Agent", "Workflow"];

/// The client payload of one `record` log line: grim's envelope may nest it.
fn payload(line: &Value) -> Option<&Value> {
    fn find(value: &Value, depth: usize) -> Option<&Value> {
        let object = value.as_object()?;
        if object.contains_key("hook_event_name") {
            return Some(value);
        }
        if depth == 0 {
            return None;
        }
        object.values().find_map(|inner| find(inner, depth - 1))
    }
    let input = line.get("input")?;
    find(input, 3).or(Some(input))
}

fn event_name<'a>(line: &'a Value, payload: &'a Value) -> &'a str {
    line.pointer("/input/native_event")
        .or_else(|| payload.get("hook_event_name"))
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// What the `record` log shows of the agents, counted from the client payloads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Measured {
    /// `Agent` calls seen by `PreToolUse`, by `run_in_background`.
    pub(crate) agent_calls_foreground: usize,
    pub(crate) agent_calls_background: usize,
    /// `PostToolUse` of `Agent` that carried a `tool_response.agentId`.
    pub(crate) post_ids: BTreeSet<String>,
    pub(crate) post_without_id: usize,
    pub(crate) start_ids: BTreeSet<String>,
    pub(crate) start_events: usize,
    pub(crate) stop_ids: BTreeSet<String>,
    pub(crate) stop_events: usize,
    /// `PreToolUse` and `PostToolUse` of tools the subagents run.
    pub(crate) sub_tool_events: usize,
    pub(crate) sub_tool_with_agent_id: usize,
    pub(crate) sub_tool_with_known_id: usize,
    /// Of those, the events of agents an `Agent` call returned, and where they ran.
    pub(crate) agent_tool_events: usize,
    pub(crate) agent_tool_cwd_worktree: usize,
    pub(crate) agent_tool_cwd_differs: usize,
    /// The events of agents no `Agent` call returned: the workflow's.
    pub(crate) workflow_tool_events: usize,
    pub(crate) workflow_calls: usize,
}

impl Measured {
    /// Counts the agent and subagent events of a `record` log.
    fn from_logs(record_log: &str) -> Self {
        let lines: Vec<Value> = record_log
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        let events: Vec<(&str, &Value)> = lines
            .iter()
            .filter_map(|line| {
                let payload = payload(line)?;
                Some((event_name(line, payload), payload))
            })
            .collect();
        let main_cwd = events
            .iter()
            .find(|(event, _)| matches!(*event, "SessionStart" | "UserPromptSubmit"))
            .map_or_default(|(_, p)| text(p, "cwd").to_owned());
        let is_agent = |tool: &str| matches!(tool, "Agent" | "Task");
        let mut m = Self::default();
        for (event, p) in &events {
            let tool = text(p, "tool_name");
            match *event {
                "SubagentStart" => {
                    m.start_events += 1;
                    m.start_ids.insert(text(p, "agent_id").to_owned());
                }
                "SubagentStop" => {
                    m.stop_events += 1;
                    m.stop_ids.insert(text(p, "agent_id").to_owned());
                }
                "PreToolUse" if is_agent(tool) => {
                    let background =
                        p.pointer("/tool_input/run_in_background") == Some(&Value::Bool(true));
                    if background {
                        m.agent_calls_background += 1;
                    } else {
                        m.agent_calls_foreground += 1;
                    }
                }
                "PostToolUse" if is_agent(tool) => {
                    let id = p
                        .pointer("/tool_response/agentId")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if id.is_empty() {
                        m.post_without_id += 1;
                    } else {
                        m.post_ids.insert(id.to_owned());
                    }
                }
                "PreToolUse" | "PostToolUse" if tool == "Workflow" => m.workflow_calls += 1,
                "PreToolUse" | "PostToolUse" => {
                    m.sub_tool_events += 1;
                    m.sub_tool_with_agent_id += usize::from(!text(p, "agent_id").is_empty());
                }
                _ => {}
            }
        }
        // A subagent tool event is attributed once all ids are known: an `Agent` call's
        // agent was asked for a worktree, a workflow's agent was not.
        for (event, p) in &events {
            let tool = text(p, "tool_name");
            if matches!(*event, "PreToolUse" | "PostToolUse")
                && !is_agent(tool)
                && tool != "Workflow"
                && m.start_ids.contains(text(p, "agent_id"))
            {
                m.sub_tool_with_known_id += 1;
                let id = text(p, "agent_id");
                if m.post_ids.contains(id) {
                    let cwd = text(p, "cwd");
                    m.agent_tool_events += 1;
                    m.agent_tool_cwd_differs += usize::from(!cwd.is_empty() && cwd != main_cwd);
                    m.agent_tool_cwd_worktree +=
                        usize::from(cwd != main_cwd && cwd.contains("worktree"));
                } else {
                    m.workflow_tool_events += 1;
                }
            }
        }
        m
    }

    /// Every id the `Agent` calls returned is a `SubagentStart` id and the reverse.
    fn agent_id_equal(&self, workflow_agents: usize) -> bool {
        let starts = self.start_ids.len();
        !self.post_ids.is_empty()
            && self.post_ids.is_subset(&self.start_ids)
            && starts <= self.post_ids.len() + workflow_agents
    }

    /// `SubagentStart` events beyond the `Agent` calls: the workflow's agents.
    fn extra_starts(&self) -> usize {
        self.start_events
            .saturating_sub(self.agent_calls_foreground + self.agent_calls_background)
    }

    fn observations(&self, workflow_offered: bool) -> Observations {
        let workflow_ran = self.workflow_calls > 0;
        let workflow_fires_hooks = match (workflow_offered && workflow_ran, self.extra_starts()) {
            (true, 0) => WorkflowHooks::Silent,
            (true, _) => WorkflowHooks::Fires,
            (false, _) => WorkflowHooks::Unavailable,
        };
        let workflow_agents = if workflow_fires_hooks == WorkflowHooks::Fires {
            self.extra_starts()
        } else {
            0
        };
        Observations {
            agent_id_equal: self.agent_id_equal(workflow_agents),
            subagent_events_carry_agent_id: self.sub_tool_events > 0
                && self.sub_tool_with_agent_id == self.sub_tool_events
                && self.sub_tool_with_known_id == self.sub_tool_events
                && !self.stop_ids.is_empty()
                && !self.stop_ids.contains(""),
            cwd_is_worktree: self.agent_tool_events > 0
                && self.agent_tool_cwd_worktree == self.agent_tool_events,
            workflow_fires_hooks,
        }
    }
}

fn read_or_empty(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn client_version() -> String {
    Command::new("claude")
        .arg("--version")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.split_whitespace().next().map(str::to_owned))
        .unwrap_or_default()
}

/// `git worktree list --porcelain` of a directory, empty when git fails.
fn worktree_list(dir: &Path) -> String {
    Command::new("git")
        .current_dir(dir)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .map_or_default(|out| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Worktree isolation needs a commit to branch from; the project builder only runs `git init`.
fn commit_project(dir: &Path) -> bool {
    Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@localhost",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "--quiet",
            "-m",
            "probe",
        ])
        .status()
        .is_ok_and(|status| status.success())
}

fn keep_evidence(project: &Project, stream: Option<&Path>) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/probes/p6");
    drop(fs::create_dir_all(&dir));
    let mut files = vec![
        project.record_log(),
        project.server_log(),
        project.debug_log(),
    ];
    files.extend(stream.map(Path::to_path_buf));
    for file in files {
        if let Some(name) = file.file_name() {
            drop(fs::copy(&file, dir.join(name)));
        }
    }
    dir
}

#[test]
#[ignore = "live probe: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn run() {
    let scratch = live::require_opt_in();
    if let Err(missing) = require_tools(&["claude", "grim", "docker", "git"]) {
        panic!("{missing}");
    }
    let probe_bin = probe_server_bin().unwrap_or_else(|message| panic!("{message}"));
    let started = Instant::now();
    let mut spec = Spec::new(scratch, probe_bin);
    spec.idle_s = 1;
    let project = Project::build(&spec).expect("the probe project builds");
    assert!(
        project.report().install_ok(),
        "the probe project did not install"
    );
    assert!(
        commit_project(&project.dir()),
        "the project needs one commit"
    );

    let mut headless = HeadlessRun::new(PROMPT, &ALLOWED_TOOLS, BUDGET_USD, WALL_CAP);
    headless.model = Some("sonnet".to_owned());
    let output = headless.start(&project).expect("claude ran");
    let evidence = keep_evidence(&project, Some(&output.stream_path));
    let project_worktrees = worktree_list(&project.dir()).matches("worktree ").count();

    let transcript: &Transcript = &output.transcript;
    let measured = Measured::from_logs(&read_or_empty(&project.record_log()));
    let workflow_offered = transcript
        .init()
        .is_some_and(|init| init.tools.iter().any(|tool| tool == "Workflow"));
    let observations = measured.observations(workflow_offered);
    let decision = decide(observations);
    let outcome = transcript.outcome();
    let result = ProbeResult {
        schema_version: SCHEMA_VERSION,
        probe: "P-6".to_owned(),
        question: "Is SubagentStart agent_id equal to the Agent call's tool_response.agentId, do subagent events carry agent_id and a worktree cwd, and do workflows fire hooks?".to_owned(),
        client: "claude-code".to_owned(),
        client_version: client_version(),
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        run_at: super::p7::now_rfc3339(),
        method: Method::Headless,
        runs: 1,
        observations: json!({
            "agent_id_equal": observations.agent_id_equal,
            "subagent_events_carry_agent_id": observations.subagent_events_carry_agent_id,
            "cwd_is_worktree": observations.cwd_is_worktree,
            "workflow_fires_hooks": match observations.workflow_fires_hooks {
                WorkflowHooks::Fires => "fires",
                WorkflowHooks::Silent => "silent",
                WorkflowHooks::Unavailable => "unavailable",
            },
            "workflow_tool_offered": workflow_offered,
            "workflow_calls_seen": measured.workflow_calls,
            "agent_calls_foreground": measured.agent_calls_foreground,
            "agent_calls_background": measured.agent_calls_background,
            "post_tool_use_agent_ids": measured.post_ids.len(),
            "post_tool_use_agent_without_id": measured.post_without_id,
            "subagent_start_events": measured.start_events,
            "subagent_start_ids": measured.start_ids.len(),
            "subagent_stop_events": measured.stop_events,
            "subagent_stop_ids": measured.stop_ids.len(),
            "subagent_tool_events": measured.sub_tool_events,
            "subagent_tool_events_with_agent_id": measured.sub_tool_with_agent_id,
            "subagent_tool_events_with_known_agent_id": measured.sub_tool_with_known_id,
            "agent_tool_events": measured.agent_tool_events,
            "agent_tool_events_cwd_differs": measured.agent_tool_cwd_differs,
            "agent_tool_events_cwd_worktree": measured.agent_tool_cwd_worktree,
            "workflow_tool_events": measured.workflow_tool_events,
            "project_worktrees_after_run": project_worktrees,
            "session_exit": json!({"code": output.exit.code, "timed_out": output.exit.timed_out}),
            "session_result": outcome.map(|o| json!({"subtype": o.subtype, "is_error": o.is_error, "num_turns": o.num_turns})),
        }),
        pass: observations.agent_id_equal,
        decision: decision.label(),
        estimate: false,
        unverified_platforms: Vec::new(),
        cost: Cost {
            sessions: 1,
            usd_cap: BUDGET_USD,
            wall_s: started.elapsed().as_secs(),
        },
        notes: format!(
            "1 headless session, cap {BUDGET_USD} USD, model sonnet, subagents inherit; ids and cwd are measured from the record log's client payloads."
        ),
    };
    let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes/results");
    fs::create_dir_all(&results).expect("the results directory");
    let written = write_result(&results, &result).expect("the result is written");
    eprintln!(
        "P-6: decision {}, usd {:?}, wrote {}, evidence {}",
        result.decision,
        outcome.and_then(|o| o.cost_usd),
        written.display(),
        evidence.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(event: &str, payload: &Value) -> String {
        json!({"input": {"native_event": event, "payload": payload}}).to_string()
    }

    fn log(lines: &[String]) -> String {
        lines.join("\n")
    }

    fn base(event: &str) -> Value {
        json!({"hook_event_name": event, "cwd": "/p"})
    }

    fn agent_pre(background: bool) -> String {
        let mut p = base("PreToolUse");
        p["tool_name"] = json!("Agent");
        p["tool_input"] = json!({"run_in_background": background});
        line("PreToolUse", &p)
    }

    fn agent_post(id: &str) -> String {
        let mut p = base("PostToolUse");
        p["tool_name"] = json!("Agent");
        p["tool_response"] = json!({"agentId": id});
        line("PostToolUse", &p)
    }

    fn sub(event: &str, agent: &str, cwd: &str) -> String {
        let p =
            json!({"hook_event_name": event, "tool_name": "Bash", "agent_id": agent, "cwd": cwd});
        line(event, &p)
    }

    fn start(id: &str) -> String {
        line(
            "SubagentStart",
            &json!({"hook_event_name": "SubagentStart", "agent_id": id}),
        )
    }

    fn stop(id: &str) -> String {
        line(
            "SubagentStop",
            &json!({"hook_event_name": "SubagentStop", "agent_id": id}),
        )
    }

    fn session() -> Vec<String> {
        vec![line("SessionStart", &base("SessionStart"))]
    }

    #[test]
    fn matching_ids_worktree_cwd_and_agent_ids_read_as_all_true_and_unavailable_workflow() {
        let mut lines = session();
        lines.extend([
            agent_pre(false),
            agent_pre(true),
            agent_post("a1"),
            agent_post("a2"),
            start("a1"),
            start("a2"),
            sub("PreToolUse", "a1", "/p/.claude/worktrees/agent-a1"),
            sub("PostToolUse", "a1", "/p/.claude/worktrees/agent-a1"),
            stop("a1"),
            stop("a2"),
        ]);
        let m = Measured::from_logs(&log(&lines));
        assert_eq!((m.agent_calls_foreground, m.agent_calls_background), (1, 1));
        let o = m.observations(false);
        assert!(o.agent_id_equal && o.subagent_events_carry_agent_id && o.cwd_is_worktree);
        assert_eq!(o.workflow_fires_hooks, WorkflowHooks::Unavailable);
        assert_eq!(
            decide(o).label(),
            "fifo_with_correction+workflow_git_derived"
        );
    }

    #[test]
    fn a_start_id_that_no_agent_call_returned_breaks_equality() {
        let mut lines = session();
        lines.extend([agent_pre(false), agent_post("a1"), start("zz")]);
        let m = Measured::from_logs(&log(&lines));
        assert!(!m.observations(false).agent_id_equal);
    }

    #[test]
    fn a_subagent_event_without_agent_id_or_in_the_main_cwd_fails_those_observations() {
        let mut lines = session();
        lines.extend([
            agent_post("a1"),
            start("a1"),
            sub("PreToolUse", "", "/p"),
            stop("a1"),
        ]);
        let o = Measured::from_logs(&log(&lines)).observations(false);
        assert!(!o.subagent_events_carry_agent_id);
        assert!(!o.cwd_is_worktree);
    }

    #[test]
    fn extra_starts_with_a_workflow_call_mean_the_workflow_fires_hooks() {
        let mut lines = session();
        let workflow =
            json!({"hook_event_name": "PreToolUse", "tool_name": "Workflow", "cwd": "/p"});
        lines.extend([
            agent_pre(false),
            agent_post("a1"),
            start("a1"),
            line("PreToolUse", &workflow),
            start("w1"),
        ]);
        let m = Measured::from_logs(&log(&lines));
        assert_eq!(
            m.observations(true).workflow_fires_hooks,
            WorkflowHooks::Fires
        );
        assert!(m.observations(true).agent_id_equal);
        let silent = Measured::from_logs(&log(&lines[..5]));
        assert_eq!(
            silent.observations(true).workflow_fires_hooks,
            WorkflowHooks::Silent
        );
    }

    #[test]
    fn a_workflow_agent_in_the_main_cwd_does_not_count_against_the_worktree_agents() {
        let mut lines = session();
        lines.extend([
            agent_pre(false),
            agent_post("a1"),
            start("a1"),
            start("w1"),
            sub("PreToolUse", "a1", "/p/.claude/worktrees/agent-a1"),
            sub("PreToolUse", "w1", "/p"),
        ]);
        let m = Measured::from_logs(&log(&lines));
        assert_eq!((m.agent_tool_events, m.workflow_tool_events), (1, 1));
        assert!(m.observations(false).cwd_is_worktree);
    }

    #[test]
    fn a_payload_outside_the_envelope_is_read_and_garbage_is_skipped() {
        let flat = json!({"input": {"hook_event_name": "SubagentStart", "native_event": "SubagentStart", "agent_id": "a1"}}).to_string();
        let m = Measured::from_logs(&format!("not json\n{flat}\n"));
        assert_eq!(m.start_ids.len(), 1);
    }
}
