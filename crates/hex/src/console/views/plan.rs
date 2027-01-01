//! The plan view and the legacy work-package view: the graph, the pipeline
//! table with live status, step badges, `Covers` links and contract cards,
//! added to the common view; and the `dag` and `step` pages.
//!
//! Live status comes from the `plan` topic's snapshot and the activity ring,
//! so the page and the socket's `plan.state` events agree. Everything added to
//! a block's text sits in `data-proj="skip"`, so comment anchors keep resolving.

use std::collections::{BTreeMap, BTreeSet};

use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::hub::SnapshotBody;
use crate::console::layout::{self, Dag};
use crate::console::model::{PlanGraph, PlanNode, RecordType, WorkState};
use crate::console::proto::{ActivityEvent, PlanStateData, StepStatus, ToolPhase, Topic};
use crate::console::records::{ViewModel, legacy};
use crate::console::render::{Heading, Spec, TargetKind, Targets};
use crate::state::plans::{PlanStatus, pipeline_table, plan_status};

use super::record::PageBlock;
use super::shell::esc;
use super::typed::{Typed, fact, pill, spec};

/// Events read from the activity ring for badges and tool lines.
const RING: usize = 2_000;

/// Longest node title shown on the graph.
const TITLE_CHARS: usize = 60;

/// The graph legend, as in the gallery fragment.
const LEGEND: &str = "<ul aria-label=\"Legend\">\n\
<li><span class=\"glyph\" data-s=\"merged\">Merged</span></li>\n\
<li><span class=\"glyph\" data-s=\"active\">Active</span></li>\n\
<li><span class=\"glyph\" data-s=\"failed\">Failed</span></li>\n\
<li><span class=\"glyph\" data-s=\"pending\">Pending</span></li>\n\
<li><span class=\"glyph\" data-s=\"parked\">Parked</span></li>\n\
<li><svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 28 10\"><path data-s=\"done\" d=\"M0 5H28\" fill=\"none\"/></svg>Done</li>\n\
<li><svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 28 10\"><path data-s=\"feed\" d=\"M0 5H28\" fill=\"none\"/></svg>Feeds</li>\n\
<li><svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 28 10\"><path data-s=\"wait\" d=\"M0 5H28\" fill=\"none\"/></svg>Waits</li>\n\
<li><svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 28 10\"><path data-s=\"block\" d=\"M0 5H28\" fill=\"none\"/></svg>Blocked</li>\n\
<li><svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 28 10\"><path data-s=\"done\" data-critical d=\"M0 5H28\" fill=\"none\"/></svg>Critical path</li>\n\
</ul>\n";

/// A page of its own: a tab title and the content of `main`.
pub(super) struct Page {
    pub(super) title: String,
    pub(super) main: String,
}

/// A pipeline of the plan table, or a legacy work package.
struct Pipe {
    id: String,
    title: String,
    deps: Vec<String>,
    wave: u32,
}

/// What a plan's live state and the activity ring say now.
struct Live {
    data: Option<PlanStateData>,
    events: Vec<ActivityEvent>,
}

impl Live {
    fn load(state: &ConsoleState, path: &str) -> Self {
        let data = plan_data(state, path)
            .inspect_err(|error| {
                tracing::warn!(%error, path, "the plan state is unavailable; the view shows no live status");
            })
            .ok();
        Self {
            data,
            events: state.activity.ring(RING),
        }
    }

    fn pipeline(&self, id: &str) -> WorkState {
        self.data
            .as_ref()
            .and_then(|data| data.pipelines.get(id))
            .copied()
            .unwrap_or(WorkState::Pending)
    }

    /// The tool call of `step` still running, or the one that failed last.
    fn tool(&self, step: &str) -> Option<String> {
        let mut open: Option<(&str, String)> = None;
        for event in self
            .events
            .iter()
            .filter(|event| event.step.as_deref() == Some(step))
        {
            let text = if event.summary.is_empty() {
                event.tool_name.clone()
            } else {
                event.summary.clone()
            };
            let mine = open
                .as_ref()
                .is_some_and(|(id, _)| *id == event.tool_use_id);
            match event.phase {
                ToolPhase::Started => open = Some((&event.tool_use_id, text)),
                ToolPhase::Finished if mine => open = None,
                ToolPhase::Failed if mine => {
                    open = Some((&event.tool_use_id, format!("{text} (failed)")));
                }
                ToolPhase::Finished | ToolPhase::Failed => {}
            }
        }
        open.map(|(_, text)| text)
    }

    /// The agent of a step and the tool it runs.
    fn agent(&self, key: &str, status: &StepStatus) -> Option<String> {
        let agent = status.agent.as_ref()?;
        Some(match self.tool(key) {
            Some(tool) => format!("{agent} \u{b7} {tool}"),
            None => agent.clone(),
        })
    }

    /// Per pipeline, the agents of its steps with their tools.
    fn badges(&self, text: &str) -> BTreeMap<String, String> {
        let Some(data) = &self.data else {
            return BTreeMap::new();
        };
        let owners = legacy::steps(text);
        let mut badges: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (key, status) in &data.steps {
            let Some(agent) = self.agent(key, status) else {
                continue;
            };
            let owner = owners
                .iter()
                .find(|step| step.id == *key)
                .map_or_else(
                    || key.split_once('.').map_or(key.as_str(), |(pipe, _)| pipe),
                    |step| step.wp.as_str(),
                )
                .to_owned();
            badges.entry(owner).or_default().push(agent);
        }
        badges
            .into_iter()
            .map(|(owner, agents)| (owner, agents.join(", ")))
            .collect()
    }
}

/// The snapshot the `plan` topic serves.
fn plan_data(state: &ConsoleState, path: &str) -> Result<PlanStateData, Error> {
    match state.hub.snapshot(Topic::Plan, path, None)?.body {
        SnapshotBody::Full(value) => serde_json::from_value(value)
            .map_err(|error| Error::internal(format!("the plan state is unreadable: {error}"))),
        SnapshotBody::Unchanged | SnapshotBody::Refetch => {
            Err(Error::internal("the plan state came without its body"))
        }
    }
}

// --- the table of pipelines -------------------------------------------------------------

fn pipes(text: &str) -> Vec<Pipe> {
    let packages = legacy::packages(text);
    if !packages.is_empty() {
        return packages
            .into_iter()
            .map(|package| Pipe {
                title: if package.title == package.id {
                    String::new()
                } else {
                    short(&package.title)
                },
                id: package.id,
                deps: package.depends_on,
                wave: package.wave,
            })
            .collect();
    }
    let Some(table) = pipeline_table(text) else {
        return Vec::new();
    };
    table
        .rows
        .iter()
        .filter_map(|row| {
            let id = row.get("Pipeline")?.trim_matches('`').trim();
            (!id.is_empty()).then(|| Pipe {
                id: id.to_owned(),
                title: short(row.get("Scope").unwrap_or_default()),
                deps: row.get("Depends on").map_or_default(deps),
                wave: row
                    .get("Wave")
                    .and_then(|wave| wave.trim().parse().ok())
                    .unwrap_or(0),
            })
        })
        .collect()
}

/// The ids a `Depends on` cell names in this plan; `<plan-slug>/<id>` is no node of its graph.
pub(super) fn deps(cell: &str) -> Vec<String> {
    cell.split(',')
        .filter_map(|dep| {
            dep.trim()
                .split(|c: char| c.is_whitespace() || c == '(')
                .next()
                .map(|id| id.trim_matches('`').to_owned())
        })
        .filter(|dep| !dep.contains('/'))
        .filter(|dep| !dep.is_empty() && !matches!(dep.as_str(), "\u{2014}" | "\u{2013}" | "-"))
        .collect()
}

fn short(text: &str) -> String {
    let plain: String = text.chars().filter(|c| *c != '`').collect();
    let mut shown: String = plain.trim().chars().take(TITLE_CHARS).collect();
    if plain.trim().chars().count() > TITLE_CHARS {
        shown.push('\u{2026}');
    }
    shown
}

/// Whether the plan page draws its graph panel for the plan text `source`: it
/// has pipelines, and few enough to draw.
pub(crate) fn has_graph(source: &str) -> bool {
    let pipes = pipes(source);
    // One graph node per pipeline: the layout is not run to learn whether it draws.
    !pipes.is_empty() && layout::draws(pipes.len())
}

/// The anchor id the renderer gives the table row of pipeline `id`.
fn row_id(id: &str) -> String {
    let mut slug = String::new();
    for c in id.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    format!("pipe-{}", slug.trim_matches('-'))
}

fn graph(pipes: &[Pipe], live: &Live) -> PlanGraph {
    PlanGraph {
        nodes: pipes
            .iter()
            .map(|pipe| PlanNode {
                id: pipe.id.clone(),
                title: pipe.title.clone(),
                state: live.pipeline(&pipe.id),
                wave: pipe.wave,
            })
            .collect(),
        edges: pipes
            .iter()
            .flat_map(|pipe| pipe.deps.iter().map(|dep| [dep.clone(), pipe.id.clone()]))
            .collect(),
        critical_path: live
            .data
            .as_ref()
            .map_or_default(|data| data.critical_path.clone()),
    }
}

const fn word(state: WorkState) -> &'static str {
    match state {
        WorkState::Pending => "pending",
        WorkState::Active => "active",
        WorkState::Done => "done",
        WorkState::Failed => "failed",
        WorkState::Blocked => "blocked",
        WorkState::Parked => "parked",
        WorkState::Info => "info",
        WorkState::Merged => "merged",
    }
}

/// The pill vocabulary has no `merged`: it shows as `done`.
const fn pill_word(state: WorkState) -> &'static str {
    match state {
        WorkState::Merged => "done",
        other => word(other),
    }
}

/// A pill the socket keeps current: `plan.state` finds it by `data-step`.
fn live_pill(id: &str, state: WorkState) -> String {
    format!(
        "<hex-pill state=\"{}\" data-s=\"{}\" data-step=\"{}\">{}</hex-pill>",
        pill_word(state),
        word(state),
        esc(id),
        pill_word(state)
    )
}

// --- the graph -------------------------------------------------------------------------

/// The node the graph opens on: the one `wanted` names when it exists, else
/// the active node, the first critical one, or the first.
fn focus_of<'a>(dag: &'a Dag, wanted: Option<&str>) -> &'a str {
    wanted
        .and_then(|id| dag.nodes.iter().find(|node| node.id == id))
        .or_else(|| {
            dag.nodes
                .iter()
                .find(|node| node.state == WorkState::Active)
        })
        .or_else(|| dag.nodes.iter().find(|node| node.critical))
        .or_else(|| dag.nodes.first())
        .map_or_default(|node| node.id.as_str())
}

/// `hex-dag`: nodes in topological order and the edge layer; `None` over 200 nodes.
fn dag_element(
    path: &str,
    dag: &Dag,
    live: &Live,
    text: &str,
    wanted: Option<&str>,
) -> Option<String> {
    let svg = dag.svg.as_ref()?;
    let badges = live.badges(text);
    let focus = focus_of(dag, wanted);
    let mut out = format!(
        "<hex-dag id=\"plan-graph\" plan=\"{}\" focus=\"{}\">\n<ol aria-label=\"Pipelines in topological order\">\n",
        esc(path),
        esc(focus)
    );
    for node in &dag.nodes {
        let current = if node.id == focus {
            " aria-current=\"true\""
        } else {
            ""
        };
        let (critical, hidden) = if node.critical {
            (" data-critical", "")
        } else {
            ("", " hidden")
        };
        let badge = badges.get(&node.id).map_or_else(String::new, |agents| {
            format!(
                " <span class=\"agent\" data-proj=\"skip\">{}</span>",
                esc(agents)
            )
        });
        put!(
            out,
            "<li><a href=\"#{}\" data-id=\"{}\" data-col=\"{}\" data-row=\"{}\" data-s=\"{}\"{critical}{current}>\
             <span class=\"id\">{id}</span> <span class=\"nh\">{}</span><span class=\"sr-only\">, </span> \
             <span class=\"glyph\" data-s=\"{}\"></span> <span class=\"tag\"{hidden}>critical path</span>{badge}</a></li>\n",
            row_id(&node.id),
            esc(&node.id),
            node.col,
            node.row,
            word(node.state),
            esc(&node.title),
            word(node.state),
            id = esc(&node.id),
        );
    }
    out.push_str("</ol>\n");
    out.push_str(svg);
    out.push('\n');
    out.push_str(LEGEND);
    out.push_str("</hex-dag>\n");
    Some(out)
}

/// The graph as a block of the plan page: subscribed to the `plan` topic, and
/// kept out of the text projection.
fn dag_panel(path: &str, element: &str, rev: &str) -> String {
    let path = esc(path);
    let spec = Spec {
        base: "",
        id: Some("plan-dag"),
        path: "",
        kind: TargetKind::Dag,
        label: "Plan graph",
        lines: None,
        span: None,
    };
    let mark = Targets::default().target(&spec).unwrap_or_default();
    format!(
        "<div class=\"panel\" id=\"plan-dag\"{mark} data-block=\"plan-dag\" data-path=\"{path}\" \
         data-topic=\"plan\" data-key=\"{path}\" data-rev=\"{}\">\n<div data-proj=\"skip\">\n\
         <div class=\"panel-head\"><h3>Plan graph</h3></div>\n{element}\
         <span data-topic=\"activity\" hidden></span>\n\
         <p><a href=\"/r/{path}/dag\">Open the graph on its own page</a></p>\n</div>\n</div>",
        esc(rev)
    )
}

// --- blocks of the record -----------------------------------------------------------------

/// Adds the live column to the pipeline table in `html`.
fn live_column(
    html: &str,
    rows: &BTreeMap<String, &Pipe>,
    live: &Live,
    badges: &BTreeMap<String, String>,
) -> String {
    const ROW: &str = "<tr id=\"pipe-";
    let html = html.replacen(
        "</tr></thead>",
        "<th scope=\"col\" data-proj=\"skip\">Live</th></tr></thead>",
        1,
    );
    let mut out = String::with_capacity(html.len() + 256);
    let mut rest = html.as_str();
    while let Some(at) = rest.find(ROW) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let (Some(open), Some(end)) = (from.find('>'), from.find("</tr>")) else {
            break;
        };
        let id = from
            .get(ROW.len() - 5..open)
            .and_then(|tag| tag.split('"').next())
            .unwrap_or_default();
        let head = from.get(..open).unwrap_or_default();
        let body = from.get(open + 1..end).unwrap_or_default();
        out.push_str(head);
        let cell = if let Some(pipe) = rows.get(id) {
            let state = live.pipeline(&pipe.id);
            let badge = badges.get(&pipe.id).map_or_else(String::new, |agents| {
                format!(" <span class=\"agent\">{}</span>", esc(agents))
            });
            put!(out, " data-s=\"{}\"", word(state));
            format!(
                "<td data-proj=\"skip\">{}{badge}</td>",
                live_pill(&pipe.id, state)
            )
        } else {
            "<td data-proj=\"skip\"></td>".to_owned()
        };
        out.push('>');
        // The id cell is the row header, as in the gallery; the palette reads it as the label.
        match body
            .strip_prefix("<td>")
            .and_then(|rest| rest.split_once("</td>"))
        {
            Some((id_cell, rest)) => put!(out, "<th scope=\"row\">{id_cell}</th>{rest}"),
            None => out.push_str(body),
        }
        out.push_str(&cell);
        out.push_str("</tr>");
        rest = from.get(end + "</tr>".len()..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// Marks each step item with its live state and puts its pill and agent after its title.
fn badge_steps(html: &str, data: &PlanStateData, live: &Live) -> String {
    const ITEM: &str = "<li id=\"step-";
    let index: BTreeMap<String, (&String, &StepStatus)> = data
        .steps
        .iter()
        .map(|(key, status)| {
            (
                format!("step-{}", key.to_ascii_lowercase().replace('.', "-")),
                (key, status),
            )
        })
        .collect();
    let mut out = String::with_capacity(html.len() + 512);
    let mut rest = html;
    while let Some(at) = rest.find(ITEM) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let Some(open) = from.find('>') else { break };
        let id = from
            .get(ITEM.len() - 5..open)
            .and_then(|tag| tag.split('"').next())
            .unwrap_or_default();
        let (head, body) = (
            from.get(..open).unwrap_or_default(),
            from.get(open + 1..).unwrap_or_default(),
        );
        let Some((key, status)) = index.get(id) else {
            out.push_str(from.get(..=open).unwrap_or_default());
            rest = body;
            continue;
        };
        let end = [body.find("<ul>"), body.find("</li>")]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(body.len());
        let agent = live.agent(key, status).map_or_else(String::new, |text| {
            format!(" <span class=\"agent\">{}</span>", esc(&text))
        });
        out.push_str(head);
        put!(out, " data-s=\"{}\">", word(status.state));
        out.push_str(body.get(..end).unwrap_or_default());
        put!(
            out,
            "<span data-proj=\"skip\"> {}{agent}</span>",
            live_pill(key, status.state)
        );
        rest = body.get(end..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// Turns each contract or scenario id of a `Covers:` item into a link to its card.
fn link_covers(html: &str, ids: &BTreeSet<&str>) -> String {
    // An `li` carries attributes (`data-c`), so the match starts after its tag.
    const OPEN: &str = ">Covers: ";
    let mut out = String::with_capacity(html.len() + 256);
    let mut rest = html;
    while let Some(at) = rest.find(OPEN) {
        let (before, from) = rest.split_at(at + OPEN.len());
        out.push_str(before);
        let tag = before
            .get(..at)
            .and_then(|head| head.rfind('<').and_then(|open| head.get(open..)));
        if !tag.is_some_and(|tag| tag.starts_with("<li")) {
            rest = from;
            continue;
        }
        let end = from.find("</li>").unwrap_or(from.len());
        let list = from.get(..end).unwrap_or_default();
        if list.contains('<') {
            out.push_str(list);
        } else {
            let linked: Vec<String> = list
                .split(", ")
                .map(|token| link(token, "", Some(ids)))
                .collect();
            out.push_str(&linked.join(", "));
        }
        rest = from.get(end..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// `token` as a link to `base#id` when it starts with a contract or scenario id
/// that has a card: one of `ids`, or any id when `ids` is `None`.
fn link(token: &str, base: &str, ids: Option<&BTreeSet<&str>>) -> String {
    let digits: String = token
        .get(2..)
        .unwrap_or_default()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let id = match token.get(..2) {
        Some("C-") => format!("c-{digits}"),
        Some("S-") => format!("s-{digits}"),
        _ => String::new(),
    };
    if digits.is_empty() || ids.is_some_and(|ids| !ids.contains(id.as_str())) {
        return token.to_owned();
    }
    let (name, tail) = token.split_at(2 + digits.len());
    format!("<a href=\"{base}#{id}\">{name}</a>{tail}")
}

/// A paragraph that opens with a clarification marker, as an important callout.
fn callout(block: &mut PageBlock) {
    let marked = block.html.split_once('>').is_some_and(|(open, text)| {
        open.starts_with("<p ") && text.starts_with("[NEEDS CLARIFICATION")
    });
    if marked {
        let key = format!(" data-block=\"{}\"", esc(&block.key));
        let inner = block.html.replacen(&key, "", 1);
        block.html = format!("<hex-callout kind=\"important\"{key}>{inner}</hex-callout>");
    }
}

// --- header -------------------------------------------------------------------------------

fn state_pill(word: &str) -> String {
    let state = match word {
        "done" => "done",
        "executing" | "reviewing" | "in-progress" => "active",
        "parked" | "abandoned" => "parked",
        "failed" => "failed",
        "draft" | "planning" | "planned" | "approved" | "ready" => "pending",
        _ => "info",
    };
    pill(state, &esc(word))
}

pub(super) fn feature_branch(text: &str) -> Option<String> {
    text.lines().take(40).find_map(|line| {
        let value = line
            .trim_start_matches(['-', '*', ' '])
            .strip_prefix("Feature-branch:")?;
        let value = value.split("<!--").next().unwrap_or_default().trim();
        (!value.is_empty()).then(|| value.to_owned())
    })
}

fn header_facts(text: &str, status: &PlanStatus) -> String {
    let mut out = String::new();
    for (term, value) in [("Tier", &status.tier), ("Updated", &status.updated)] {
        if let Some(value) = value.as_deref().filter(|value| !value.is_empty()) {
            out.push_str(&fact(term, &esc(value)));
        }
    }
    if let Some(next) = status.next.as_deref().filter(|next| !next.is_empty()) {
        out.push_str(&fact("Next", &format!("<code>{}</code>", esc(next))));
    }
    if let Some(branch) = feature_branch(text) {
        out.push_str(&fact(
            "Feature-branch",
            &format!("<code>{}</code>", esc(&branch)),
        ));
    }
    out
}

/// What the plan view adds to `blocks`, and to the header.
pub(super) fn apply(
    state: &ConsoleState,
    model: &ViewModel,
    headings: &[Heading],
    blocks: &mut Vec<PageBlock>,
) -> Typed {
    let text = model.source.as_str();
    let cards = spec(headings, blocks);
    let status = plan_status(text);
    let mut typed = Typed::default();
    if let Some(word) = status.state.as_deref().filter(|word| !word.is_empty()) {
        typed.pills = format!(" {}", state_pill(word));
    }
    typed.facts = header_facts(text, &status) + &cards.facts;
    let pipes = pipes(text);
    if pipes.is_empty() {
        typed.pills.push(' ');
        typed.pills.push_str(&pill("info", "no pipeline table"));
        blocks.iter_mut().for_each(callout);
        return typed;
    }
    let live = Live::load(state, &model.path);
    let rows: BTreeMap<String, &Pipe> = pipes.iter().map(|pipe| (row_id(&pipe.id), pipe)).collect();
    let ids: BTreeSet<&str> = headings.iter().map(|heading| heading.id.as_str()).collect();
    let badges = live.badges(text);
    let mut table = None;
    for (at, block) in blocks.iter_mut().enumerate() {
        if table.is_none() && block.html.contains("<tr id=\"pipe-") {
            table = Some(at);
            block.html = live_column(&block.html, &rows, &live, &badges);
        }
        if let Some(data) = &live.data
            && block.html.contains("<li id=\"step-")
        {
            block.html = badge_steps(&block.html, data, &live);
        }
        if block.html.contains(">Covers: ") {
            block.html = link_covers(&block.html, &ids);
        }
        callout(block);
    }
    let rev = live.data.as_ref().map_or("", |data| data.rev.as_str());
    let graph = graph(&pipes, &live);
    if let Some(at) = table
        && let Some(element) = dag_element(&model.path, &layout::dag(&graph), &live, text, None)
    {
        blocks.insert(
            at,
            PageBlock {
                key: "plan-dag".to_owned(),
                html: dag_panel(&model.path, &element, rev),
            },
        );
    }
    typed
}

// --- pages --------------------------------------------------------------------------------

/// The title of the plan: its first heading, else its path.
fn plan_title(model: &ViewModel) -> String {
    model
        .source
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map_or_else(|| model.path.clone(), |title| title.trim().to_owned())
}

fn plan_model(state: &ConsoleState, path: &str) -> Result<ViewModel, Error> {
    let model = state.records.view_model(path)?;
    if model.detected.record_type == RecordType::Plan {
        Ok(model)
    } else {
        Err(Error::not_found(format!("{path} is not a plan")))
    }
}

/// `/r/<plan>/dag`: the graph alone, with its nodes and edges as text.
///
/// # Errors
/// `not_found` for a record that is not a plan or has no pipeline table, and
/// the plan state's own error.
pub(super) fn dag_page(
    state: &ConsoleState,
    path: &str,
    focus: Option<&str>,
) -> Result<Page, Error> {
    let model = plan_model(state, path)?;
    let pipes = pipes(&model.source);
    if pipes.is_empty() {
        return Err(Error::not_found(format!("{path} has no pipeline table")));
    }
    let live = Live {
        data: Some(plan_data(state, path)?),
        events: state.activity.ring(RING),
    };
    let graph = graph(&pipes, &live);
    let dag = layout::dag(&graph);
    let title = plan_title(&model);
    let rev = live.data.as_ref().map_or("", |data| data.rev.as_str());
    let panel = match dag_element(path, &dag, &live, &model.source, focus) {
        Some(element) => {
            let (path, rev) = (esc(path), esc(rev));
            format!(
                "<div class=\"panel\" id=\"plan-dag\" data-path=\"{path}\" data-topic=\"plan\" \
                 data-key=\"{path}\" data-rev=\"{rev}\">\n<div class=\"panel-head\"><h3>Plan graph</h3></div>\n\
                 {element}<span data-topic=\"activity\" hidden></span>\n</div>\n"
            )
        }
        None => "<p>This plan has over 200 pipelines. Only its table shows them.</p>\n".to_owned(),
    };
    let mut main = format!(
        "<h1>Graph of {}</h1>\n<p><a href=\"/r/{}\">Back to the plan</a></p>\n{panel}\
         <h2>Pipelines as text</h2>\n<ul>\n",
        esc(&title),
        esc(path)
    );
    for node in &dag.nodes {
        let critical = if node.critical { ", critical path" } else { "" };
        put!(
            main,
            "<li>{} {}, {}{critical}</li>\n",
            esc(&node.id),
            esc(&node.title),
            word(node.state)
        );
    }
    main.push_str("</ul>\n<h2>Dependencies as text</h2>\n<ul>\n");
    let known: BTreeSet<&str> = pipes.iter().map(|pipe| pipe.id.as_str()).collect();
    for [from, to] in graph
        .edges
        .iter()
        .filter(|[from, _]| known.contains(from.as_str()))
    {
        put!(main, "<li>{} to {}</li>\n", esc(from), esc(to));
    }
    main.push_str("</ul>\n");
    Ok(Page {
        title: format!("Graph of {title}"),
        main,
    })
}

/// A step as the plan text writes it.
struct StepInfo {
    title: String,
    covers: Vec<String>,
    files: Vec<String>,
}

/// The title of the step line `line` when it is step `key`, in either plan form.
pub(super) fn step_title(line: &str, key: &str) -> Option<String> {
    let rest = line.trim_start();
    let rest = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .unwrap_or(rest)
        .trim_start();
    let rest = match rest.strip_prefix('[') {
        Some(boxed) => boxed.split_once(']')?.1.trim_start(),
        None => rest,
    };
    let (label, tail) = rest.strip_prefix("**")?.split_once("**")?;
    let label = label.trim_end_matches(':').to_ascii_lowercase();
    let key = key.to_ascii_lowercase();
    let hit = label == format!("step {key}")
        || label
            .strip_prefix(&key)
            .is_some_and(|after| after.starts_with(" (wp"));
    hit.then(|| tail.trim().trim_start_matches(':').trim().to_owned())
}

fn step_info(source: &str, key: &str) -> Option<StepInfo> {
    let lines: Vec<&str> = source.lines().collect();
    let at = lines
        .iter()
        .position(|line| step_title(line, key).is_some())?;
    let indent = |line: &str| line.len() - line.trim_start().len();
    let head = lines.get(at).copied().unwrap_or_default();
    let mut info = StepInfo {
        title: step_title(head, key).unwrap_or_default(),
        covers: Vec::new(),
        files: Vec::new(),
    };
    let list = |value: &str| -> Vec<String> {
        value
            .split(',')
            .map(|item| item.trim().trim_matches('`').to_owned())
            .filter(|item| !item.is_empty())
            .collect()
    };
    for line in lines
        .iter()
        .skip(at + 1)
        .filter(|line| !line.trim().is_empty())
    {
        if indent(line) <= indent(head) {
            break;
        }
        let item = line.trim().trim_start_matches(['-', '*']).trim();
        if let Some(value) = item.strip_prefix("Covers:") {
            info.covers = list(value);
        } else if let Some(value) = item.strip_prefix("Files:") {
            info.files = list(value);
        }
    }
    Some(info)
}

/// `/r/<plan>/step/<id>`: one step card and its tool events.
///
/// # Errors
/// `not_found` for a record that is not a plan or a step the plan does not have,
/// and the plan state's own error.
pub(super) fn step_page(state: &ConsoleState, path: &str, step: &str) -> Result<Page, Error> {
    let model = plan_model(state, path)?;
    let data = plan_data(state, path)?;
    let Some((key, status)) = data
        .steps
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(step))
    else {
        return Err(Error::not_found(format!("{path} has no step {step}")));
    };
    let live = Live {
        events: state.activity.ring(RING),
        data: None,
    };
    let info = step_info(&model.source, key).unwrap_or(StepInfo {
        title: String::new(),
        covers: Vec::new(),
        files: Vec::new(),
    });
    let tool = live.tool(key).unwrap_or_default();
    let agent = status.agent.as_deref().unwrap_or_default();
    let hidden = |text: &str| if text.is_empty() { " hidden" } else { "" };
    let link_id = format!("step-{}", key.to_ascii_lowercase().replace('.', "-"));
    let mut rows = String::new();
    put!(
        rows,
        "<div data-row=\"agent\"{}><dt>Agent</dt><dd data-field=\"agent\">{}</dd></div>\n\
         <div data-row=\"tool\"{}><dt>Tool</dt><dd data-field=\"tool\">{}</dd></div>\n",
        hidden(agent),
        esc(agent),
        hidden(&tool),
        esc(&tool)
    );
    if !info.covers.is_empty() {
        let base = format!("/r/{}", esc(path));
        let covers: Vec<String> = info
            .covers
            .iter()
            .map(|cover| link(&esc(cover), &base, None))
            .collect();
        put!(
            rows,
            "<div><dt>Covers</dt><dd>{}</dd></div>\n",
            covers.join(", ")
        );
    }
    if !info.files.is_empty() {
        let files: Vec<String> = info
            .files
            .iter()
            .map(|file| format!("<code>{}</code>", esc(file)))
            .collect();
        put!(
            rows,
            "<div><dt>Files</dt><dd>{}</dd></div>\n",
            files.join(", ")
        );
    }
    let (path_e, key_e) = (esc(path), esc(key));
    let mut main = format!(
        "<h1>Step {key_e}</h1>\n<p><a href=\"/r/{path_e}#{link_id}\">Back to the plan</a></p>\n\
         <div id=\"step-view\" data-path=\"{path_e}\" data-topic=\"plan\" data-key=\"{path_e}\" data-rev=\"{}\">\n\
         <hex-step id=\"step-card\" ref=\"{key_e}\" data-s=\"{}\">\n<h4><span class=\"id\">{key_e}</span> {}</h4>\n\
         {}\n<dl>\n{rows}</dl>\n</hex-step>\n<span data-topic=\"activity\" hidden></span>\n</div>\n\
         <h2>Tool events</h2>\n<ul aria-label=\"Tool events\">\n",
        esc(&data.rev),
        word(status.state),
        esc(&info.title),
        live_pill(key, status.state),
    );
    let events: Vec<&ActivityEvent> = live
        .events
        .iter()
        .filter(|event| event.step.as_deref() == Some(key.as_str()))
        .collect();
    for event in events.iter().rev().take(20).rev() {
        let phase = match event.phase {
            ToolPhase::Started => "running",
            ToolPhase::Finished => "finished",
            ToolPhase::Failed => "failed",
        };
        put!(
            main,
            "<li>{} {}, {phase}</li>\n",
            esc(&event.tool_name),
            esc(&event.summary)
        );
    }
    if events.is_empty() {
        main.push_str("<li>No tool events yet.</li>\n");
    }
    main.push_str("</ul>\n");
    Ok(Page {
        title: format!("Step {key} of {}", plan_title(&model)),
        main,
    })
}

#[cfg(test)]
mod focus_tests {
    use super::*;
    use crate::console::layout::DagNode;

    fn node(id: &str, state: WorkState, critical: bool) -> DagNode {
        DagNode {
            id: id.to_owned(),
            title: id.to_owned(),
            state,
            col: 0,
            row: 0,
            critical,
        }
    }

    /// A named node wins over the active one; an unknown name falls back to it.
    #[test]
    fn dag_focus_honours_the_named_node() {
        let dag = Dag {
            svg: None,
            nodes: vec![
                node("a", WorkState::Merged, false),
                node("b", WorkState::Active, true),
                node("c", WorkState::Pending, false),
            ],
        };
        assert_eq!(focus_of(&dag, Some("c")), "c");
        assert_eq!(focus_of(&dag, Some("zz")), "b");
        assert_eq!(focus_of(&dag, None), "b");
    }

    #[test]
    fn a_dependency_on_another_plan_is_no_node() {
        assert_eq!(deps("P1, plan_up-and-down/P2, `P3` (x)"), ["P1", "P3"]);
    }
}
