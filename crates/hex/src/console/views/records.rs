//! The records overview at `/records` and the `records` and `relations`
//! parts a record page embeds.
//!
//! The query string is a trust boundary: every parameter is bounded and a
//! value outside its range reads as its default, which the page names. Filters
//! are links that carry the query; the page holds no `form` element.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::model::{ActiveAgents, RecordType, WorkState};
use crate::console::records::relations::{
    self, Index, Params, Rec, Strip, Verb, esc, kind_named, kind_word, pill,
};
use crate::console::render::{Spec, TargetKind, Targets};
use crate::worktree::names::WAVE;

use super::Html;
use super::shell::{Frame, document, needs_you, overview_seed, unread_seed};

/// Longest query string read; a longer one reads as no filter at all.
const MAX_QUERY_BYTES: usize = 2048;
/// Pairs read from a query string.
const MAX_PAIRS: usize = 32;
/// Longest value read for a filter other than `q`.
const MAX_VALUE_CHARS: usize = 64;
/// Longest text filter, in characters.
const MAX_Q_CHARS: usize = 200;
/// Rows per group when `limit` is absent or invalid.
const DEFAULT_LIMIT: usize = 50;
/// Largest `limit`.
const MAX_LIMIT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Open,
    All,
    NeedsYou,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Program,
    Kind,
    None,
}

/// The bounded query of one overview.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Query {
    kinds: Vec<RecordType>,
    status: Status,
    group: Group,
    q: String,
    limit: usize,
    /// One sentence per parameter that fell back to its default.
    notes: Vec<String>,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            kinds: Vec::new(),
            status: Status::Open,
            group: Group::Program,
            q: String::new(),
            limit: DEFAULT_LIMIT,
            notes: Vec::new(),
        }
    }
}

fn unescape(raw: &str) -> Option<String> {
    let hex = |b: u8| {
        char::from(b)
            .to_digit(16)
            .and_then(|d| u8::try_from(d).ok())
    };
    let mut bytes = Vec::with_capacity(raw.len());
    let mut rest = raw.bytes();
    while let Some(b) = rest.next() {
        match b {
            b'+' => bytes.push(b' '),
            b'%' => {
                let high = rest.next().and_then(hex)?;
                let low = rest.next().and_then(hex)?;
                bytes.push(high * 16 + low);
            }
            _ => bytes.push(b),
        }
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|text| !text.chars().any(char::is_control))
}

fn escape_q(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

impl Query {
    /// The query of `raw`, one value per known name, the first of a repeat winning.
    fn parse(raw: &str) -> Self {
        let mut query = Self::default();
        if raw.len() > MAX_QUERY_BYTES {
            query.notes.push(format!(
                "The query is over {MAX_QUERY_BYTES} bytes, so every filter is at its default."
            ));
            return query;
        }
        let mut seen = BTreeSet::new();
        for pair in raw.split('&').take(MAX_PAIRS) {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            if !seen.insert(name) {
                continue;
            }
            let value = unescape(value);
            match name {
                "kinds" => query.set_kinds(value.as_deref()),
                "status" => query.set_status(value.as_deref()),
                "group" => query.set_group(value.as_deref()),
                "q" => query.set_q(value),
                "limit" => query.set_limit(value.as_deref()),
                _ => {}
            }
        }
        query
    }

    fn bounded(value: Option<&str>) -> Option<&str> {
        value.filter(|v| v.chars().count() <= MAX_VALUE_CHARS)
    }

    fn set_kinds(&mut self, value: Option<&str>) {
        let text = Self::bounded(value).unwrap_or("-");
        let kinds: Option<Vec<RecordType>> = text.split(',').map(kind_named).collect();
        match kinds {
            Some(kinds) => self.kinds = kinds,
            None => self.notes.push(
                "`kinds` is not a list of plan, adr, discussion, research, goal, spec or review, so every kind shows."
                    .to_owned(),
            ),
        }
    }

    fn set_status(&mut self, value: Option<&str>) {
        match Self::bounded(value) {
            Some("open") => {}
            Some("all") => self.status = Status::All,
            Some("needs-you") => self.status = Status::NeedsYou,
            _ => self
                .notes
                .push("`status` is not open, all or needs-you, so it is open.".to_owned()),
        }
    }

    fn set_group(&mut self, value: Option<&str>) {
        match Self::bounded(value) {
            Some("program") => {}
            Some("kind") => self.group = Group::Kind,
            Some("none") => self.group = Group::None,
            _ => self
                .notes
                .push("`group` is not program, kind or none, so it is program.".to_owned()),
        }
    }

    fn set_q(&mut self, value: Option<String>) {
        match value {
            Some(text) if text.chars().count() <= MAX_Q_CHARS => text.trim().clone_into(&mut self.q),
            _ => self.notes.push(format!(
                "`q` is longer than {MAX_Q_CHARS} characters or not text, so there is no text filter."
            )),
        }
    }

    fn set_limit(&mut self, value: Option<&str>) {
        let limit = Self::bounded(value)
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|n| (1..=MAX_LIMIT).contains(n));
        match limit {
            Some(limit) => self.limit = limit,
            None => self.notes.push(format!(
                "`limit` is not a whole number from 1 to {MAX_LIMIT}, so each group shows {DEFAULT_LIMIT} rows."
            )),
        }
    }

    /// The link of this query: only what differs from the defaults.
    fn url(&self) -> String {
        let mut parts = Vec::new();
        if !self.kinds.is_empty() {
            let names: Vec<&str> = self.kinds.iter().map(|k| kind_word(*k)).collect();
            parts.push(format!("kinds={}", names.join(",")));
        }
        match self.status {
            Status::Open => {}
            Status::All => parts.push("status=all".to_owned()),
            Status::NeedsYou => parts.push("status=needs-you".to_owned()),
        }
        match self.group {
            Group::Program => {}
            Group::Kind => parts.push("group=kind".to_owned()),
            Group::None => parts.push("group=none".to_owned()),
        }
        if !self.q.is_empty() {
            parts.push(format!("q={}", escape_q(&self.q)));
        }
        if self.limit != DEFAULT_LIMIT {
            parts.push(format!("limit={}", self.limit));
        }
        if parts.is_empty() {
            "/records".to_owned()
        } else {
            format!("/records?{}", parts.join("&"))
        }
    }

    fn with(&self, change: impl FnOnce(&mut Self)) -> String {
        let mut next = self.clone();
        next.notes.clear();
        change(&mut next);
        next.url()
    }

    fn wants(&self, kind: RecordType) -> bool {
        self.kinds.is_empty() || self.kinds.contains(&kind)
    }

    fn matches_text(&self, rec: &Rec) -> bool {
        let needle = self.q.to_lowercase();
        needle.is_empty()
            || rec.title.to_lowercase().contains(&needle)
            || rec.path.to_lowercase().contains(&needle)
    }
}

/// Where a record stands in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Life {
    Live,
    /// Finished work: hidden by `status=open`.
    Done,
    /// Superseded or archived: in the closed details.
    Retired,
}

fn life(rec: &Rec) -> Life {
    let state = rec.state.to_ascii_lowercase();
    if matches!(
        state.as_str(),
        "superseded" | "archived" | "deprecated" | "rejected"
    ) || rec.path.contains("/archive/")
    {
        Life::Retired
    } else if matches!(
        state.as_str(),
        "done" | "merged" | "abandoned" | "closed" | "expired" | "parked"
    ) {
        Life::Done
    } else {
        Life::Live
    }
}

/// One record of the overview.
struct Item<'a> {
    rec: &'a Rec,
    key: String,
    life: Life,
    needs: bool,
}

/// The `rec-<kind>-<file slug>` anchor of a record.
fn row_key(rec: &Rec) -> String {
    let stem = rec.path.rsplit('/').next().unwrap_or_default();
    let stem = stem.strip_suffix(".md").unwrap_or(stem);
    format!("rec-{}-{}", kind_word(rec.kind), slug(stem))
}

/// Lower-case letters, digits and single hyphens.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// What waits for the human, counted over the live records.
#[derive(Debug, Default)]
struct Needs {
    decisions: usize,
    adrs: usize,
    plans: usize,
    discussions: usize,
    research: usize,
    clarifications: usize,
}

fn today() -> String {
    jiff::tz::TimeZone::UTC
        .to_datetime(jiff::Timestamp::now())
        .date()
        .to_string()
}

/// Every record of the index with what needs the human.
fn items<'a>(index: &'a Index, needs: &mut Needs) -> Vec<Item<'a>> {
    let day = today();
    index
        .records
        .values()
        .map(|rec| {
            let state = rec.state.to_ascii_lowercase();
            let life = life(rec);
            let mut wants = match (rec.kind, state.as_str()) {
                (RecordType::Adr, "proposed") => {
                    needs.adrs += 1;
                    true
                }
                (RecordType::Plan, "plan-approved") => {
                    needs.plans += 1;
                    true
                }
                (RecordType::Discussion, "active") => {
                    needs.discussions += 1;
                    true
                }
                _ => false,
            };
            let readable = life == Life::Live
                && matches!(
                    rec.kind,
                    RecordType::Plan
                        | RecordType::Adr
                        | RecordType::Discussion
                        | RecordType::Research
                );
            if readable {
                needs.clarifications += rec.open;
                wants |= rec.open > 0;
                if rec.kind == RecordType::Research
                    && rec.expires.as_ref().is_some_and(|date| *date < day)
                {
                    needs.research += 1;
                    wants = true;
                }
            }
            Item {
                rec,
                key: row_key(rec),
                life,
                needs: wants,
            }
        })
        .collect()
}

/// Facts a row shows, rebuilt from the key alone (the comment envelope of a view that is no record).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the comment envelope of a view that is no record reads it"
    )
)]
pub(crate) struct RowFacts {
    /// The `rec-<kind>-<file slug>` key.
    pub(crate) key: String,
    /// The record's path.
    pub(crate) path: String,
    /// The record's type.
    pub(crate) kind: RecordType,
    /// The record's title.
    pub(crate) title: String,
    /// The record's state word, empty when it has none.
    pub(crate) state: String,
}

/// The facts of the row `key`, from the current homes index; `None` for a key no row has.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the comment envelope of a view that is no record reads it"
    )
)]
pub(crate) fn row_facts(state: &ConsoleState, key: &str) -> Option<RowFacts> {
    let index = state.records.index();
    index
        .records
        .values()
        .find(|rec| row_key(rec) == key)
        .map(|rec| RowFacts {
            key: key.to_owned(),
            path: rec.path.clone(),
            kind: rec.kind,
            title: rec.title.clone(),
            state: rec.state.clone(),
        })
}

/// `/records`: the overview for the query string `query`.
///
/// # Errors
/// `internal` when the page frame cannot be built.
pub(super) fn page(state: &ConsoleState, query: &str) -> Result<Html, Error> {
    // The bare page and `type=` are the table; the grouped overview answers its own parameters.
    let grouped = ["kinds", "status", "group", "limit", "q"]
        .iter()
        .any(|name| query.split('&').any(|p| p.split('=').next() == Some(name)));
    if !grouped {
        return super::session::records_page(state, query);
    }
    let query = Query::parse(query);
    let needs = needs_you(state);
    let shown = overview(state, &query, None);
    let main = format!(
        "<h1>Records</h1>\n<p><a href=\"/records\">All records in one table</a></p>\n<hex-records data-count=\"{}\">\n{}</hex-records>\n",
        esc(&shown.count),
        shown.html
    );
    document(&Frame {
        title: "Records",
        current: Some("records"),
        needs,
        unread: &unread_seed(state),
        overview: &overview_seed(state),
        main: &main,
    })
    .map(Html)
}

/// [`embed`] on the record `here`, which a `relations` element without `of` shows.
pub(super) fn embed_at(state: &ConsoleState, here: &str, name: &str, open: &str) -> Option<String> {
    match name {
        "records" => {
            let attr = |key: &str| attribute(open, key);
            let raw: Vec<String> = ["kinds", "status", "group", "limit"]
                .iter()
                .filter_map(|key| attr(key).map(|v| format!("{key}={}", escape_q(&v))))
                .collect();
            let host = attr("id");
            let shown = overview(state, &Query::parse(&raw.join("&")), host.as_deref());
            let open = open.replacen(
                " data-embed=",
                &format!(" data-count=\"{}\" data-embed=", esc(&shown.count)),
                1,
            );
            Some(format!(
                "{open}<div data-proj=\"skip\">\n{}</div></hex-records>",
                shown.html
            ))
        }
        "relations" => {
            let attr = |key: &str| attribute(open, key).unwrap_or_default();
            let params = Params::parse(&attr("of"), &attr("depth"), &attr("kinds"), &attr("view"));
            let index = state.records.index();
            let host = attribute(open, "id");
            let body = relations::render(&index, here, &params, host.as_deref());
            Some(format!(
                "{open}<div data-proj=\"skip\">{body}</div></hex-relations>"
            ))
        }
        _ => None,
    }
}

/// The value of attribute `name` in the opening tag `open`, unescaped.
fn attribute(open: &str, name: &str) -> Option<String> {
    let needle = format!(" {name}=\"");
    let from = open.find(&needle)? + needle.len();
    let value = open.get(from..)?.split('"').next()?;
    Some(
        value
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&#39;", "'")
            .replace("&amp;", "&"),
    )
}

/// The rendered overview and its count text.
struct Overview {
    html: String,
    count: String,
}

/// What a group shows: its rows, how many matched and how many are shown.
#[derive(Default)]
struct Tally {
    shown: usize,
}

/// `host` is the id of the embedding element: with it the rows are targets under it.
fn overview(state: &ConsoleState, query: &Query, host: Option<&str>) -> Overview {
    let index = state.records.index();
    let mut needs = Needs {
        decisions: needs_you(state),
        ..Needs::default()
    };
    let all = items(&index, &mut needs);
    let keep = |item: &&Item<'_>| {
        query.wants(item.rec.kind)
            && query.matches_text(item.rec)
            && match query.status {
                Status::All => true,
                Status::Open => item.life != Life::Done,
                Status::NeedsYou => item.needs,
            }
    };
    let kept: Vec<&Item<'_>> = all.iter().filter(keep).collect();
    let ctx = Ctx {
        state,
        index: &index,
        query,
        by_path: all.iter().map(|i| (i.rec.path.as_str(), i)).collect(),
        host,
        marks: RefCell::new(Targets::default()),
    };
    let mut html = String::new();
    html.push_str(&notes(query));
    html.push_str(&strip(&needs, query));
    html.push_str(&filters(query));
    let mut tally = Tally::default();
    let live: Vec<&Item<'_>> = kept
        .iter()
        .copied()
        .filter(|i| i.life != Life::Retired)
        .collect();
    let retired: Vec<&Item<'_>> = kept
        .iter()
        .copied()
        .filter(|i| i.life == Life::Retired)
        .collect();
    match query.group {
        Group::Program => ctx.programs(&live, &mut tally, &mut html),
        Group::Kind => ctx.by_kind(&live, &mut tally, &mut html),
        Group::None => ctx.section("Records", &live, &mut tally, &mut html),
    }
    if !retired.is_empty() {
        let mut inner = String::new();
        ctx.section("Superseded and archived", &retired, &mut tally, &mut inner);
        put!(
            html,
            "<details class=\"rec-closed\"><summary>Superseded and archived ({})</summary>\n{inner}</details>\n",
            retired.len()
        );
    }
    if kept.is_empty() {
        html.push_str("<p class=\"rec-empty\">No record matches these filters.</p>\n");
    }
    Overview {
        count: format!("Showing {} of {}", tally.shown, kept.len()),
        html,
    }
}

fn notes(query: &Query) -> String {
    if query.notes.is_empty() {
        return String::new();
    }
    let mut items = String::new();
    for note in &query.notes {
        put!(items, "<li>{}</li>", esc(note));
    }
    format!("<ul class=\"rec-notes\" role=\"note\" aria-label=\"Filters reset\">{items}</ul>\n")
}

/// The "Needs you" strip: every count shows, zero too.
fn strip(needs: &Needs, query: &Query) -> String {
    let link = |count: usize, label: &str, href: String| {
        format!(
            "<li><a href=\"{}\"><strong>{count}</strong> {label}</a></li>",
            esc(&href)
        )
    };
    let only = |kind: RecordType| {
        query.with(|q| {
            q.kinds = vec![kind];
            q.status = Status::NeedsYou;
        })
    };
    let any = query.with(|q| q.status = Status::NeedsYou);
    format!(
        "<section class=\"rec-needs\" aria-labelledby=\"rec-needs-h\"><h2 id=\"rec-needs-h\">Needs you</h2><ul>{}{}{}{}{}{}</ul></section>\n",
        link(needs.decisions, "decisions to answer", "/inbox".to_owned()),
        link(needs.adrs, "ADRs to review", only(RecordType::Adr)),
        link(needs.plans, "plans to approve", only(RecordType::Plan)),
        link(
            needs.discussions,
            "discussions to settle",
            only(RecordType::Discussion)
        ),
        link(
            needs.research,
            "research to refresh",
            only(RecordType::Research)
        ),
        link(needs.clarifications, "clarifications to answer", any),
    )
}

/// The filter links; the one that matches the query carries `aria-current`.
fn filters(query: &Query) -> String {
    let link = |label: &str, href: String, current: bool| {
        let mark = if current {
            " aria-current=\"true\""
        } else {
            ""
        };
        format!("<a href=\"{}\"{mark}>{label}</a>", esc(&href))
    };
    let kinds: [(&str, Option<RecordType>); 8] = [
        ("All", None),
        ("Plans", Some(RecordType::Plan)),
        ("ADRs", Some(RecordType::Adr)),
        ("Discussions", Some(RecordType::Discussion)),
        ("Research", Some(RecordType::Research)),
        ("Goals", Some(RecordType::Goal)),
        ("Specs", Some(RecordType::Spec)),
        ("Reviews", Some(RecordType::Review)),
    ];
    let mut out = String::from("<nav class=\"rec-filters\" aria-label=\"Filter records\">");
    out.push_str("<span class=\"rec-filter\">Kind ");
    for (label, kind) in kinds {
        let wanted: Vec<RecordType> = kind.into_iter().collect();
        let current = query.kinds == wanted;
        out.push_str(&link(
            label,
            query.with(|q| q.kinds.clone_from(&wanted)),
            current,
        ));
        out.push(' ');
    }
    out.push_str("</span><span class=\"rec-filter\">Status ");
    for (label, status) in [
        ("Open", Status::Open),
        ("All", Status::All),
        ("Needs you", Status::NeedsYou),
    ] {
        out.push_str(&link(
            label,
            query.with(|q| q.status = status),
            query.status == status,
        ));
        out.push(' ');
    }
    out.push_str("</span><span class=\"rec-filter\">Group ");
    for (label, group) in [
        ("Program", Group::Program),
        ("Kind", Group::Kind),
        ("None", Group::None),
    ] {
        out.push_str(&link(
            label,
            query.with(|q| q.group = group),
            query.group == group,
        ));
        out.push(' ');
    }
    put!(
        out,
        "</span><input type=\"search\" class=\"rec-q\" data-act=\"records.filter\" data-records-filter aria-label=\"Filter by title or path\" aria-keyshortcuts=\"/\" placeholder=\"Filter by title or path\" value=\"{}\" maxlength=\"{MAX_Q_CHARS}\"></nav>\n",
        esc(&query.q)
    );
    out
}

/// What the sections of one overview read.
struct Ctx<'a> {
    state: &'a ConsoleState,
    index: &'a Index,
    query: &'a Query,
    by_path: BTreeMap<&'a str, &'a Item<'a>>,
    /// The embedding element's id; `None` on the `/records` page itself.
    host: Option<&'a str>,
    marks: RefCell<Targets>,
}

impl Ctx<'_> {
    /// The `data-c` attribute of the row or cell `key`: its own id as the key on
    /// the page, a path under the embedding element inside a record.
    fn mark(&self, key: &str, kind: TargetKind, label: &str) -> String {
        let spec = match self.host {
            None => Spec {
                base: "",
                id: Some(key),
                path: "",
                kind,
                label,
                lines: None,
                span: None,
            },
            Some(base) => Spec {
                base,
                id: None,
                path: key,
                kind,
                label,
                lines: None,
                span: None,
            },
        };
        self.marks.borrow_mut().target(&spec).unwrap_or_default()
    }

    /// Program groups, then the records outside any program.
    fn programs(&self, live: &[&Item<'_>], tally: &mut Tally, out: &mut String) {
        let mut inside = BTreeSet::new();
        let mut groups = String::new();
        for program in live.iter().filter(|i| is_program(i.rec)) {
            let children: Vec<&Item<'_>> = self
                .index
                .from(&program.rec.path)
                .filter(|e| e.verb == Verb::ImplementedBy)
                .filter_map(|e| self.by_path.get(e.to.as_str()).copied())
                .filter(|child| live.iter().any(|l| l.rec.path == child.rec.path))
                .collect();
            inside.extend(children.iter().map(|c| c.rec.path.clone()));
            inside.insert(program.rec.path.clone());
            groups.push_str(&self.program(program, &children, tally));
        }
        out.push_str(&groups);
        let rest: Vec<&Item<'_>> = live
            .iter()
            .copied()
            .filter(|i| !inside.contains(&i.rec.path))
            .collect();
        if groups.is_empty() || !rest.is_empty() {
            let title = if groups.is_empty() {
                "Records"
            } else {
                "Records outside programs"
            };
            self.by_kind_titled(title, &rest, tally, out);
        }
    }

    fn program(&self, program: &Item<'_>, children: &[&Item<'_>], tally: &mut Tally) -> String {
        let plans: Vec<&Rec> = self
            .index
            .from(&program.rec.path)
            .filter(|e| e.verb == Verb::ImplementedBy)
            .filter_map(|e| self.index.records.get(&e.to))
            .collect();
        let total = plans.len();
        let done = plans.iter().filter(|r| life(r) == Life::Done).count();
        let mut chips = String::new();
        let consumed = self.index.to(&program.rec.path).filter(|e| {
            e.verb == Verb::ImplementedBy
                && self
                    .index
                    .records
                    .get(&e.from)
                    .is_some_and(|r| r.kind == RecordType::Adr)
        });
        for e in consumed {
            let stem = e.from.rsplit('/').next().unwrap_or_default();
            put!(
                chips,
                "<a class=\"rec-chip\" href=\"/r/{}\">{}</a> ",
                esc(&e.from),
                esc(stem.strip_suffix(".md").unwrap_or(stem))
            );
        }
        let critical = self
            .state
            .records
            .view_model(&program.rec.path)
            .ok()
            .and_then(|m| critical_path(&m.source))
            .map_or_else(String::new, |text| {
                format!(
                    "<p class=\"rec-critical\">Critical path: {}</p>",
                    esc(&text)
                )
            });
        let mut rows = String::new();
        for child in children.iter().take(self.query.limit) {
            rows.push_str(&self.row(child));
            tally.shown += 1;
        }
        tally.shown += 1;
        let head = self.head(program.rec, "program");
        let mark = self.mark(&program.key, TargetKind::RecordsRow, &program.rec.title);
        format!(
            "<section class=\"rec-group\" aria-label=\"{}\"><div class=\"rec-group-head\"><ul class=\"rec-rows\"><li id=\"{}\"{mark} class=\"rec-row\">{head}</li></ul><span class=\"rec-progress\">{done} of {total} plans done</span></div>{critical}<p class=\"rec-chips\">Consumes {chips}</p><ul class=\"rec-rows\">{rows}</ul></section>\n",
            esc(&program.rec.title),
            esc(&program.key),
        )
    }

    fn by_kind(&self, live: &[&Item<'_>], tally: &mut Tally, out: &mut String) {
        self.by_kind_titled("", live, tally, out);
    }

    /// One section per kind; with a `title`, a heading above them.
    fn by_kind_titled(&self, title: &str, live: &[&Item<'_>], tally: &mut Tally, out: &mut String) {
        if !title.is_empty() {
            put!(out, "<h2 class=\"rec-title\">{}</h2>\n", esc(title));
        }
        for kind in [
            RecordType::Plan,
            RecordType::Adr,
            RecordType::Discussion,
            RecordType::Research,
            RecordType::Goal,
            RecordType::Spec,
            RecordType::Review,
        ] {
            let of: Vec<&Item<'_>> = live
                .iter()
                .copied()
                .filter(|i| i.rec.kind == kind)
                .collect();
            if !of.is_empty() {
                self.section(&format!("{}s", kind_word(kind)), &of, tally, out);
            }
        }
    }

    fn section(&self, title: &str, items: &[&Item<'_>], tally: &mut Tally, out: &mut String) {
        if items.is_empty() {
            return;
        }
        let mut rows = String::new();
        for item in items.iter().take(self.query.limit) {
            rows.push_str(&self.row(item));
            tally.shown += 1;
        }
        let more = items.len().saturating_sub(self.query.limit);
        let more = if more == 0 {
            String::new()
        } else {
            format!("<p class=\"rec-more\">{more} more; raise `limit`.</p>")
        };
        put!(
            out,
            "<section class=\"rec-group\" aria-label=\"{0}\"><h3>{0} ({1})</h3><ul class=\"rec-rows\">{rows}</ul>{more}</section>\n",
            esc(title),
            items.len()
        );
    }

    /// The link, state and chips of a record.
    fn head(&self, rec: &Rec, label: &str) -> String {
        let title = if rec.title.is_empty() {
            &rec.path
        } else {
            &rec.title
        };
        let mut out = format!(
            "<a href=\"/r/{}\">{}</a> <span class=\"rec-kind\">{label}</span>{}",
            esc(&rec.path),
            esc(title),
            pill(&rec.state)
        );
        if rec.kind == RecordType::Plan && self.lacks_review(rec) {
            out.push_str(" <span class=\"rec-chip rec-warn\">no review record</span>");
        }
        out
    }

    /// True for a plan at review or later whose feature branch has no review record.
    fn lacks_review(&self, plan: &Rec) -> bool {
        if !matches!(
            plan.state.to_ascii_lowercase().as_str(),
            "review" | "landing" | "done"
        ) {
            return false;
        }
        let prefix = format!("review_{}-", plan.review_branch().replace('/', "-"));
        !self.index.records.values().any(|r| {
            r.kind == RecordType::Review
                && r.path
                    .rsplit('/')
                    .next()
                    .is_some_and(|name| name.starts_with(&prefix))
        })
    }

    /// A row of the overview: the record, then a plan's pipeline strip.
    fn row(&self, item: &Item<'_>) -> String {
        let rec = item.rec;
        let label = if is_program(rec) {
            "program"
        } else {
            kind_word(rec.kind)
        };
        let mark = self.mark(&item.key, TargetKind::RecordsRow, &rec.title);
        let mut out = format!(
            "<li id=\"{}\"{mark} class=\"rec-row\" data-path=\"{}\">{}",
            esc(&item.key),
            esc(&rec.path),
            self.head(rec, label)
        );
        if rec.kind == RecordType::Plan && !is_program(rec) {
            out.push_str(&self.strip_of(rec));
        }
        out.push_str("</li>");
        out
    }

    /// A plan's pipelines in wave order, each cell with the trace partial the `l` key opens.
    fn strip_of(&self, plan: &Rec) -> String {
        let rows = match &plan.strip {
            Strip::None => return String::new(),
            Strip::Legacy => {
                return " <span class=\"rec-legacy\">legacy table, pipelines not parsed</span>"
                    .to_owned();
            }
            Strip::Rows(rows) => rows,
        };
        let live = pipeline_states(self.state, &plan.path, &self.index.rev);
        let mut cells: Vec<(u32, String, String)> = rows
            .iter()
            .map(|row| {
                let word = live
                    .as_ref()
                    .and_then(|states| states.get(&row.id).copied())
                    .map_or_else(|| row.status.clone(), |state| work_word(state).to_owned());
                (row.wave, row.id.clone(), word)
            })
            .filter(|(_, id, _)| !id.is_empty() && !id.eq_ignore_ascii_case(WAVE))
            .collect();
        cells.sort_by_key(|(wave, _, _)| *wave);
        let base = row_key(plan);
        let plan_slug = base.splitn(3, '-').nth(2).unwrap_or_default();
        let mut out =
            String::from(" <ol class=\"rec-pipes\" aria-label=\"Pipelines in wave order\">");
        for (wave, id, word) in cells {
            let cell = format!("rec-{plan_slug}--pipe-{}", slug(&id));
            let ready = word == "pending";
            let shown = if ready { "ready" } else { word.as_str() };
            let trace = Params::parse(
                &format!("{}#pipe-{}", plan.path, slug(&id)),
                "",
                "",
                "trace",
            );
            let mark = self.mark(&cell, TargetKind::RecordsCell, &id);
            put!(
                out,
                "<li id=\"{cell}\"{mark} class=\"rec-cell{}\" data-wave=\"{wave}\"><a href=\"#trace-{cell}\" data-trace>{}</a> <span class=\"rec-state\">{}</span><aside id=\"trace-{cell}\" class=\"rec-trace\" aria-label=\"Trace of {}\">{}</aside></li>",
                if ready { " rec-ready" } else { "" },
                esc(&id),
                esc(shown),
                esc(&id),
                relations::render(self.index, &plan.path, &trace, None),
            );
        }
        out.push_str("</ol>");
        out
    }
}

/// How long the pipeline states of a plan are reused: reading them runs git
/// per pipeline, and the overview asks for every plan on every request.
/// The key carries the index revision, so a record write, a `HEAD` move or a
/// reflog write in this worktree reads fresh; a branch another worktree
/// merges shows within this age.
const STATE_TTL: Duration = Duration::from_secs(5);

type StateKey = (PathBuf, String, String);
type StateMemo = HashMap<StateKey, (Instant, BTreeMap<String, WorkState>)>;

static STATES: LazyLock<Mutex<StateMemo>> = LazyLock::new(Mutex::default);

/// The state of each pipeline of the plan `path` at index revision `rev`, from
/// the last read of the same key within [`STATE_TTL`], else a fresh one.
fn pipeline_states(
    state: &ConsoleState,
    path: &str,
    rev: &str,
) -> Option<BTreeMap<String, WorkState>> {
    let key = (
        state.config.worktree.clone(),
        path.to_owned(),
        rev.to_owned(),
    );
    remembered(&STATES, key, Instant::now(), || {
        state
            .records
            .plan_state(path, &ActiveAgents::default())
            .ok()
            .map(|data| data.pipelines)
    })
}

/// The entry of `memo` under `key` when it is younger than [`STATE_TTL`] at
/// `now`, else the result of `load`, stored when it is a state: a failed read
/// is asked again. The lock is not held while `load` runs.
fn remembered(
    memo: &Mutex<StateMemo>,
    key: StateKey,
    now: Instant,
    load: impl FnOnce() -> Option<BTreeMap<String, WorkState>>,
) -> Option<BTreeMap<String, WorkState>> {
    {
        let known = memo.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, value)) = known.get(&key)
            && now.saturating_duration_since(*at) < STATE_TTL
        {
            return Some(value.clone());
        }
    }
    let value = load()?;
    let mut known = memo.lock().unwrap_or_else(PoisonError::into_inner);
    // Plans change rarely; a store this size means keys of removed plans pile up.
    if known.len() >= 512 {
        known.clear();
    }
    known.insert(key, (now, value.clone()));
    Some(value)
}

const fn work_word(state: WorkState) -> &'static str {
    match state {
        WorkState::Pending => "pending",
        WorkState::Active => "active",
        WorkState::Done => "done",
        WorkState::Merged => "merged",
        WorkState::Failed => "failed",
        WorkState::Blocked => "blocked",
        WorkState::Parked => "parked",
        WorkState::Info => "info",
    }
}

fn is_program(rec: &Rec) -> bool {
    rec.kind == RecordType::Plan && rec.title.starts_with("Program plan")
}

/// The text after `**Critical path:**` in a program plan.
fn critical_path(source: &str) -> Option<String> {
    source.lines().find_map(|line| {
        let text = line.trim_start().strip_prefix("**Critical path:**")?.trim();
        Some(text.chars().take(200).collect())
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::sync::Arc;

    use super::*;
    use crate::console::Config;

    fn worktree(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<ConsoleState>) {
        let dir = tempfile::tempdir().expect("a temporary directory");
        assert_eq!(crate::git::run(dir.path(), &["init", "-q"]).code, 0);
        for (rel, text) in files {
            let path = dir.path().join(rel);
            fs::create_dir_all(path.parent().expect("a parent")).expect("dirs");
            fs::write(path, text).expect("the record");
        }
        let state = ConsoleState::new(Config::new(dir.path(), dir.path().join(".git")));
        (dir, Arc::new(state))
    }

    const ADR: &str = "# ADR: first\n\n## Metadata\n\n**Status:** Proposed\n";
    const PLAN: &str = "# Plan: shipped\n\n## Status\n\n- State:   executing\n\n## Overview\n\n**Status:** Draft\n\n\
        | Pipeline | Scope | Wave | Depends on | Status |\n|---|---|---|---|---|\n\
        | B | Covers C-1 | 2 | A | pending |\n| A | Covers C-1 | 1 | | pending |\n";

    fn html(state: &ConsoleState, query: &str) -> String {
        page(state, query).expect("the page").0
    }

    #[test]
    fn a_query_value_outside_its_range_reads_as_its_default_and_is_named() {
        let query = Query::parse("limit=999&kinds=adr,wiki&status=zzz&group=%FF&q=ok&limit=3");
        assert_eq!(query.limit, DEFAULT_LIMIT, "the first limit wins");
        assert_eq!(query.status, Status::Open);
        assert_eq!(query.group, Group::Program);
        assert_eq!(query.kinds, []);
        assert_eq!(query.q, "ok");
        assert_eq!(query.notes.len(), 4, "{:?}", query.notes);
        assert!(
            query
                .notes
                .iter()
                .any(|n| n.contains("limit") && n.contains("50"))
        );
        let fine = Query::parse("limit=7&kinds=adr,plan&status=all&group=kind");
        assert_eq!(
            (
                fine.limit,
                fine.kinds.len(),
                fine.status,
                fine.group,
                fine.notes.len()
            ),
            (7, 2, Status::All, Group::Kind, 0)
        );
        let long = format!("q={}", "a".repeat(MAX_Q_CHARS + 1));
        assert_eq!(Query::parse(&long).q, "");
        assert_eq!(Query::parse(&long).notes.len(), 1);
        let huge = format!("limit=5&{}", "x=1&".repeat(MAX_QUERY_BYTES));
        assert_eq!(Query::parse(&huge).limit, DEFAULT_LIMIT);
        assert_eq!(Query::parse("q=%00").q, "");
    }

    /// The filtered list renders with its count, `limit` falls back and the page says so, no `form`.
    #[test]
    fn the_filtered_page_has_its_count_a_named_fallback_and_no_form() {
        let (_dir, state) = worktree(&[
            (".agents/adrs/adr_0001_first.md", ADR),
            (".agents/plans/plan_shipped.md", PLAN),
        ]);
        let page = html(&state, "kinds=adr&status=open&limit=999");
        assert!(page.contains("data-count=\"Showing 1 of 1\""), "{page}");
        assert!(
            page.contains("`limit` is not a whole number from 1 to 200"),
            "{page}"
        );
        assert!(page.contains("id=\"rec-adr-adr-0001-first\""), "{page}");
        assert!(!page.contains("rec-plan-plan-shipped"), "{page}");
        assert!(!page.to_ascii_lowercase().contains("<form"), "{page}");
        assert!(page.contains("aria-current=\"true\">ADRs</a>"), "{page}");
        assert!(page.contains("<strong>1</strong> ADRs to review"), "{page}");
        assert!(
            page.contains("<strong>0</strong> plans to approve"),
            "{page}"
        );
        assert!(
            page.contains("<strong>0</strong> decisions to answer"),
            "{page}"
        );
        let empty = html(&state, "q=nothing-like-this");
        assert!(empty.contains("data-count=\"Showing 0 of 0\""), "{empty}");
    }

    #[test]
    fn a_plan_row_shows_its_pipelines_in_wave_order_and_a_ready_cell_says_so() {
        let (_dir, state) = worktree(&[(".agents/plans/plan_shipped.md", PLAN)]);
        let page = html(&state, "status=open");
        let a = page
            .find("id=\"rec-plan-shipped--pipe-a\"")
            .expect("cell A");
        let b = page
            .find("id=\"rec-plan-shipped--pipe-b\"")
            .expect("cell B");
        assert!(a < b, "wave 1 first: {page}");
        assert!(page.contains("rec-ready"), "{page}");
        assert!(page.contains(">ready</span>"), "{page}");
        assert!(
            page.contains("id=\"trace-rec-plan-shipped--pipe-a\""),
            "{page}"
        );
    }

    #[test]
    fn a_program_groups_its_plans_and_retired_records_sit_in_a_closed_details() {
        let program = "# Program plan: big\n\n## Decision records consumed\n\n| Record | Decides |\n|---|---|\n| `adr_0001` | x |\n\n## Tracks\n\n| Track | Plan |\n|---|---|\n| T1 | `plan_shipped.md` |\n\n**Critical path:** T1 then T2\n";
        let old = "# ADR: old\n\n## Metadata\n\n**Status:** Superseded\n";
        let (_dir, state) = worktree(&[
            (".agents/plans/plan_big.md", program),
            (".agents/plans/plan_shipped.md", PLAN),
            (".agents/adrs/adr_0001_first.md", ADR),
            (".agents/adrs/adr_0002_old.md", old),
        ]);
        let page = html(&state, "status=open");
        assert!(page.contains("rec-group-head"), "{page}");
        assert!(page.contains("0 of 1 plans done"), "{page}");
        assert!(page.contains("Critical path: T1 then T2"), "{page}");
        assert!(
            page.contains("rec-chip\" href=\"/r/.agents/adrs/adr_0001_first.md"),
            "{page}"
        );
        let details = page
            .find("<details class=\"rec-closed\">")
            .expect("closed details");
        assert!(
            page.find("id=\"rec-adr-adr-0002-old\"").expect("old row") > details,
            "{page}"
        );
        assert!(
            !page
                .get(..details)
                .unwrap_or_default()
                .contains("adr-0002-old")
        );
    }

    #[test]
    fn row_facts_rebuild_a_row_from_its_key() {
        let (_dir, state) = worktree(&[(".agents/adrs/adr_0001_first.md", ADR)]);
        let facts = row_facts(&state, "rec-adr-adr-0001-first").expect("the row");
        assert_eq!(
            (facts.kind, facts.title.as_str(), facts.state.as_str()),
            (RecordType::Adr, "ADR: first", "Proposed")
        );
        assert_eq!(row_facts(&state, "rec-adr-nope"), None);
    }

    #[test]
    fn the_embeds_keep_the_walkers_tag_and_unknown_names_stay() {
        let (_dir, state) = worktree(&[(".agents/adrs/adr_0001_first.md", ADR)]);
        let open = "<hex-records status=\"all\" data-embed=\"records\">";
        let out = embed_at(&state, "", "records", open).expect("the partial");
        assert!(
            out.starts_with(
                "<hex-records status=\"all\" data-count=\"Showing 1 of 1\" data-embed=\"records\">"
            ),
            "{out}"
        );
        assert!(out.ends_with("</hex-records>"));
        let rel = embed_at(
            &state,
            ".agents/adrs/adr_0001_first.md",
            "relations",
            "<hex-relations data-embed=\"relations\">",
        )
        .expect("relations");
        assert!(rel.contains("no link recorded"), "{rel}");
        assert_eq!(embed_at(&state, "", "dag", "<x>"), None);
    }

    #[test]
    fn pipeline_states_are_read_once_within_the_ttl() {
        let memo = Mutex::new(StateMemo::new());
        let key = || (PathBuf::from("/w"), "plan.md".to_owned(), "r1".to_owned());
        let loads = Cell::new(0);
        let load = || {
            loads.set(loads.get() + 1);
            Some(BTreeMap::from([("P1".to_owned(), WorkState::Done)]))
        };
        let start = Instant::now();
        let first = remembered(&memo, key(), start, load);
        let second = remembered(&memo, key(), start + Duration::from_secs(1), load);
        assert_eq!((loads.get(), &first), (1, &second));
        let later = remembered(&memo, key(), start + STATE_TTL, load);
        assert_eq!((loads.get(), &later), (2, &first));
        let other = (PathBuf::from("/w"), "plan.md".to_owned(), "r2".to_owned());
        remembered(&memo, other, start + STATE_TTL, load);
        assert_eq!(loads.get(), 3, "a changed index revision is a new key");
    }

    #[test]
    fn a_failed_state_read_is_asked_again_and_a_new_revision_reads_fresh() {
        let plan = ".agents/plans/plan_shipped.md";
        let (dir, state) = worktree(&[]);
        assert_eq!(pipeline_states(&state, plan, "r1"), None);
        let path = dir.path().join(plan);
        fs::create_dir_all(path.parent().expect("a parent")).expect("dirs");
        fs::write(&path, PLAN).expect("the plan");
        let first = pipeline_states(&state, plan, "r1").expect("the plan reads now");
        assert_eq!(first.get("A"), Some(&WorkState::Pending));
        fs::write(
            &path,
            PLAN.replace(
                "| A | Covers C-1 | 1 | | pending |",
                "| A | Covers C-1 | 1 | | parked |",
            ),
        )
        .expect("the plan");
        let same = pipeline_states(&state, plan, "r1").expect("remembered");
        assert_eq!(same, first, "the same revision is the remembered read");
        let fresh = pipeline_states(&state, plan, "r2").expect("a fresh read");
        assert_eq!(
            fresh.get("A"),
            Some(&WorkState::Parked),
            "a new revision is a new read"
        );
    }
}
