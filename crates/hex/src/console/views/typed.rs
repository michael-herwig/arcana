//! Typed views: what each record type adds to the common view. A typed view
//! returns header pills and facts and edits the blocks the common view
//! rendered; it never renders the record again.
//!
//! Anything added to a block's text is wrapped in `data-proj="skip"` (or sits
//! in an element that already holds the same text), so the client's text
//! projection still equals the server's and comment anchors keep resolving.

use jiff::civil::Date;

use crate::console::ConsoleState;
use crate::console::model::RecordType;
use crate::console::records::ViewModel;
use crate::console::render::{Heading, chosen_option, names};

use super::adr as derived;
use super::plan;
use super::record::PageBlock;
use super::review;
use super::shell::esc;

/// The `[status · origin]` words of a discussion item and the pill state of each.
const STATUSES: [(&str, &str); 3] = [
    ("settled", "done"),
    ("tentative", "pending"),
    ("open", "info"),
];

/// A ticked criterion as the renderer writes it.
const TICKED: &str = "<input type=\"checkbox\" disabled checked";

/// What a typed view adds to the header.
#[derive(Debug, Default)]
pub(super) struct Typed {
    /// Pills after the type chip, each led by a space.
    pub(super) pills: String,
    /// `dt`/`dd` pairs after the readouts.
    pub(super) facts: String,
}

/// The typed addition for the record's type; untyped records add none. A plan
/// may gain a block of its own, so `blocks` is the vector.
pub(super) fn apply(
    state: &ConsoleState,
    model: &ViewModel,
    headings: &[Heading],
    blocks: &mut Vec<PageBlock>,
) -> Typed {
    let typed = match model.detected.record_type {
        RecordType::Adr => adr(state, model, headings, blocks),
        RecordType::Discussion => discussion(model, blocks),
        RecordType::Goal => goal(state, model, blocks),
        RecordType::Research => research(model),
        RecordType::Spec => spec(headings, blocks),
        RecordType::Plan => plan::apply(state, model, headings, blocks),
        RecordType::Review => review::apply(state, model, blocks),
        RecordType::Generic => Typed::default(),
    };
    if matches!(
        model.detected.record_type,
        RecordType::Adr | RecordType::Plan
    ) {
        derived::derive(state, model, headings, blocks);
    }
    embeds(state, &model.path, blocks);
    typed
}

// --- parts the page resolves from a model ----------------------------------------------

/// The attribute the renderer puts on a directive element whose content the
/// page writes: `dag`, `step`, `relations` and `records`.
const EMBED: &str = " data-embed=\"";

/// Fills every embed marker in `blocks` from the model it names. `here` is
/// the path of the record the page shows, the default plan of a `dag` or `step`.
fn embeds(state: &ConsoleState, here: &str, blocks: &mut [PageBlock]) {
    for block in blocks.iter_mut().filter(|b| b.html.contains(EMBED)) {
        block.html = resolve_embeds(state, here, &block.html);
    }
}

fn resolve_embeds(state: &ConsoleState, here: &str, html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(EMBED) {
        // Record text is escaped, so no `<` or `"` sits between the tag start and the marker.
        let start = rest.get(..at).and_then(|before| before.rfind('<'));
        let open_end = start.and_then(|start| {
            rest.get(start..)
                .and_then(|tag| tag.find('>'))
                .map(|len| start + len + 1)
        });
        let (Some(start), Some(open_end)) = (start, open_end) else {
            break;
        };
        let open = rest.get(start..open_end).unwrap_or_default();
        let tag = open
            .get(1..)
            .and_then(|name| name.split([' ', '>']).next())
            .unwrap_or_default();
        let close = format!("</{tag}>");
        let Some(inner_len) = rest.get(open_end..).and_then(|tail| tail.find(&close)) else {
            break;
        };
        let end = open_end + inner_len + close.len();
        let inner = rest.get(open_end..open_end + inner_len).unwrap_or_default();
        out.push_str(rest.get(..start).unwrap_or_default());
        let name = attribute(open, "data-embed").unwrap_or_default();
        match resolve(state, here, &name, open, inner) {
            Some(resolved) => out.push_str(&resolved),
            None => out.push_str(rest.get(start..end).unwrap_or_default()),
        }
        rest = rest.get(end..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// The content for the embed `name` whose opening tag is `open` and whose
/// shell is `inner`; `None` leaves the element as it is.
fn resolve(
    state: &ConsoleState,
    here: &str,
    name: &str,
    open: &str,
    inner: &str,
) -> Option<String> {
    let plan_path = attribute(open, "plan")
        .filter(|path| !path.trim().is_empty())
        .unwrap_or_else(|| here.to_owned());
    match name {
        "dag" => {
            let focus = attribute(open, "focus").filter(|id| !id.trim().is_empty());
            let panel = plan::dag_page(state, &plan_path, focus.as_deref())
                .ok()
                .and_then(|page| {
                    between(
                        &page.main,
                        "Back to the plan</a></p>\n",
                        "<h2>Pipelines as text</h2>",
                    )
                    .map(str::to_owned)
                });
            Some(match panel {
                Some(panel) => framed(open, &strip_ids(&panel)),
                None => not_found(open, name, inner, "Plan", &plan_path, None),
            })
        }
        "step" => {
            let step = attribute(open, "ref").unwrap_or_default();
            let card = plan::step_page(state, &plan_path, &step)
                .ok()
                .and_then(|page| {
                    let main = page.main;
                    let from = main.find("<div id=\"step-view\"")?;
                    let to = main.find("<h2>Tool events</h2>")?;
                    main.get(from..to).map(str::to_owned)
                });
            Some(match card {
                Some(card) => framed(open, &strip_ids(&card)),
                None => not_found(open, name, inner, "Step", &step, Some(&plan_path)),
            })
        }
        _ => super::records::embed_at(state, here, name, open),
    }
}

/// The text of `text` after `from` and before `to`.
fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let tail = text.get(text.find(from)? + from.len()..)?;
    tail.get(..tail.find(to)?)
}

/// `html` without the ids the plan's own pages give their graph and step card,
/// so an embed repeats no id of the page that holds it.
fn strip_ids(html: &str) -> String {
    ["plan-dag", "plan-graph", "step-view", "step-card"]
        .iter()
        .fold(html.to_owned(), |html, id| {
            html.replace(&format!(" id=\"{id}\""), "")
        })
}

/// The embedded `content` in a `div` that keeps the block key of the element
/// it replaces and stays out of the text projection.
fn framed(open: &str, content: &str) -> String {
    let key = attribute(open, "data-block")
        .map_or_else(String::new, |key| format!(" data-block=\"{}\"", esc(&key)));
    format!("<div{key} data-proj=\"skip\">\n{content}</div>")
}

/// The element as the renderer wrote it, with a note that `what` `source`
/// was not found (in the plan `plan`, for a step).
fn not_found(
    open: &str,
    name: &str,
    inner: &str,
    what: &str,
    source: &str,
    plan: Option<&str>,
) -> String {
    let tag = open
        .get(1..)
        .and_then(|rest| rest.split([' ', '>']).next())
        .unwrap_or_default();
    let open = open.replacen(&format!("{EMBED}{name}\""), "", 1);
    let source = esc(source);
    let place = plan.map_or_else(String::new, |plan| {
        format!(" in <code>{}</code>", esc(plan))
    });
    format!("{open}{inner}<p>{what} <code>{source}</code> not found{place}.</p></{tag}>")
}

/// The value of the attribute `name` in the opening tag `open`, unescaped.
fn attribute(open: &str, name: &str) -> Option<String> {
    let needle = format!(" {name}=\"");
    let tail = open.get(open.find(&needle)? + needle.len()..)?;
    let value = tail.get(..tail.find('"')?)?;
    Some(
        value
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&"),
    )
}

/// `hex-pill` with `label` as HTML the caller has already made safe.
pub(super) fn pill(state: &str, label: &str) -> String {
    format!("<hex-pill state=\"{state}\" data-s=\"{state}\">{label}</hex-pill>")
}

/// A pill the text projection leaves out; `html` is made safe by the caller.
fn chip(html: &str) -> String {
    format!("<span data-proj=\"skip\"> {html}</span>")
}

pub(super) fn fact(term: &str, html: &str) -> String {
    format!("<dt>{term}</dt><dd>{html}</dd>\n")
}

fn get<'a>(meta: &'a [(String, String)], key: &str) -> Option<&'a str> {
    meta.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// The `**Key:** value` fields under `## Metadata`. A value runs on over the
/// plain lines after it, up to a blank line or the next field.
fn metadata(source: &str) -> Vec<(String, String)> {
    let mut fields: Vec<(String, String)> = Vec::new();
    let (mut inside, mut fenced, mut open) = (false, false, false);
    for line in source.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if fenced {
            continue;
        }
        if let Some(heading) = line.strip_prefix("## ") {
            (inside, open) = (heading.trim() == "Metadata", false);
        } else if !inside || line.trim().is_empty() {
            open = false;
        } else if let Some((key, value)) = line
            .strip_prefix("**")
            .and_then(|field| field.split_once(":**"))
        {
            fields.push((key.to_owned(), value.trim().to_owned()));
            open = true;
        } else if open && !line.starts_with(['-', '#', '<']) {
            if let Some((_, value)) = fields.last_mut() {
                value.push(' ');
                value.push_str(line.trim());
            }
        } else {
            open = false;
        }
    }
    fields
}

/// The first word of `value`.
fn first_word(value: &str) -> Option<&str> {
    value
        .split(|c: char| !c.is_alphanumeric())
        .find(|word| !word.is_empty())
}

/// A link to the record at `path` when it is a Markdown file of this worktree.
fn record_link(state: &ConsoleState, path: &str) -> Option<String> {
    let safe = std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        && !path.starts_with('/')
        && !path.contains(['\\', '\0'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    (safe && state.config.worktree.join(path).is_file())
        .then(|| format!("<a href=\"/r/{0}\">{0}</a>", esc(path)))
}

/// `html`, one element, with `attrs` after its tag name and `tail` before its
/// closing tag.
fn embellish(html: &str, attrs: &str, tail: &str) -> String {
    let name_end = html
        .char_indices()
        .skip(1)
        .find(|(_, c)| matches!(c, ' ' | '>' | '/'))
        .map_or(html.len(), |(at, _)| at);
    let (head, rest) = html.split_at(name_end);
    let (middle, close) = rest.split_at(rest.rfind("</").unwrap_or(rest.len()));
    format!("{head}{attrs}{middle}{tail}{close}")
}

/// Marks the block `key` as a card; false when no top-level block has that key.
fn card(blocks: &mut [PageBlock], key: &str, attrs: &str, tail: &str) -> bool {
    let Some(block) = blocks.iter_mut().find(|block| block.key == key) else {
        return false;
    };
    block.html = embellish(&block.html, attrs, tail);
    true
}

/// The change to one list item: attributes for its `li`, text to put in front
/// of the item's content, and how many bytes of that content it replaces.
struct Edit {
    attrs: String,
    put: String,
    consumed: usize,
}

/// Applies `edit` to every `<li id="{prefix}…">` of `html`; `edit` sees the
/// text after the opening tag.
fn edit_items(html: &str, prefix: &str, mut edit: impl FnMut(&str) -> Edit) -> String {
    let needle = format!("<li id=\"{prefix}");
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(&needle) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let Some(close) = from.find('>') else {
            out.push_str(from);
            rest = "";
            break;
        };
        let (open, after) = from.split_at(close + 1);
        let change = edit(after);
        out.push_str(open.get(..close).unwrap_or_default());
        out.push_str(&change.attrs);
        out.push('>');
        out.push_str(&change.put);
        rest = after.get(change.consumed..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

// --- ADR -----------------------------------------------------------------------------

fn adr(
    state: &ConsoleState,
    model: &ViewModel,
    headings: &[Heading],
    blocks: &mut [PageBlock],
) -> Typed {
    let meta = metadata(&model.source);
    let mut typed = Typed::default();
    if let Some(word) = get(&meta, "Status").and_then(first_word) {
        let pill_state = match word.to_ascii_lowercase().as_str() {
            "accepted" => "done",
            "proposed" => "pending",
            "rejected" => "failed",
            "deprecated" | "superseded" => "parked",
            _ => "info",
        };
        typed.pills = format!(" {}", pill(pill_state, word));
    }
    for key in ["Date", "Deciders"] {
        if let Some(value) = get(&meta, key) {
            typed.facts.push_str(&fact(key, &esc(value)));
        }
    }
    let supersedes =
        get(&meta, "Supersedes").map_or_default(|value| supersedes(state, &model.path, value));
    if !supersedes.is_empty() {
        typed
            .facts
            .push_str(&fact("Supersedes", &supersedes.join(", ")));
    }
    let chosen = chosen_option(&model.source);
    for heading in headings
        .iter()
        .filter(|heading| heading.text.starts_with("Option "))
    {
        let picked = chosen
            .as_deref()
            .is_some_and(|name| names(&heading.text, name));
        if picked {
            let tail = chip(&pill("done", "chosen"));
            card(
                blocks,
                &heading.id,
                " data-card=\"option\" data-chosen",
                &tail,
            );
        } else {
            card(blocks, &heading.id, " data-card=\"option\"", "");
        }
    }
    typed
}

/// The ADRs a `Supersedes` value names, as links when their file is beside the record.
pub(super) fn supersedes(state: &ConsoleState, record: &str, value: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    for (at, _) in value.match_indices("adr_") {
        let digits: String = value
            .get(at + 4..)
            .unwrap_or_default()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        let token = format!("adr_{digits}");
        if !digits.is_empty() && !tokens.contains(&token) {
            tokens.push(token);
        }
    }
    tokens
        .iter()
        .map(|token| {
            sibling(state, record, token)
                .and_then(|path| record_link(state, &path))
                .unwrap_or_else(|| esc(token))
        })
        .collect()
}

/// The file beside `record` whose name starts with `token`.
fn sibling(state: &ConsoleState, record: &str, token: &str) -> Option<String> {
    let (dir, _) = record.rsplit_once('/')?;
    let long = format!("{token}_");
    let short = format!("{token}.md");
    let mut names: Vec<String> = std::fs::read_dir(state.config.worktree.join(dir))
        .ok()?
        .filter_map(Result::ok) // an unreadable entry is no candidate
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(&long) || *name == short)
        .collect();
    names.sort();
    names.into_iter().next().map(|name| format!("{dir}/{name}"))
}

// --- discussion ------------------------------------------------------------------------

fn discussion(model: &ViewModel, blocks: &mut [PageBlock]) -> Typed {
    let mut typed = Typed::default();
    let head = model
        .source
        .lines()
        .take(15)
        .find_map(|line| line.strip_prefix("State:"));
    if let Some(word) = head
        .and_then(|value| value.split('·').next())
        .map(str::trim)
        .filter(|word| !word.is_empty())
    {
        let pill_state = match word {
            "active" => "active",
            "parked" => "parked",
            _ if word.starts_with("handed-off") => "done",
            _ => "info",
        };
        typed.pills = format!(" {}", pill(pill_state, &esc(word)));
    }
    let mut counts = [0_usize; STATUSES.len()];
    for block in blocks.iter_mut() {
        block.html = edit_items(&block.html, "item-", |after| {
            let (para, body) = after
                .strip_prefix("<p>")
                .map_or(("", after), |body| ("<p>", body));
            let (index, origin, len) = item_tag(body);
            if let Some(count) = counts.get_mut(index) {
                *count += 1;
            }
            let (word, pill_state) = STATUSES
                .get(index)
                .copied()
                .unwrap_or(("tentative", "pending"));
            let mut pills = pill(pill_state, word);
            let mut attrs = format!(" data-status=\"{word}\"");
            if let Some(origin) = origin.as_deref().map(esc) {
                pills.push(' ');
                pills.push_str(&pill("info", &origin));
                put!(attrs, " data-origin=\"{origin}\"");
            }
            // The tag text stays in the item, read by screen readers and counted
            // by the projection; the pills show it.
            let tag = body
                .get(..len)
                .filter(|tag| !tag.is_empty())
                .map_or_else(String::new, |tag| {
                    format!("<span class=\"sr-only\">{tag}</span>")
                });
            Edit {
                attrs,
                put: format!(
                    "{para}<span data-proj=\"skip\" aria-hidden=\"true\">{pills} </span>{tag}"
                ),
                consumed: para.len() + len,
            }
        });
    }
    if counts.iter().sum::<usize>() > 0 {
        let line: Vec<String> = STATUSES
            .iter()
            .zip(counts)
            .map(|((word, _), count)| format!("{count} {word}"))
            .collect();
        typed.facts.push_str(&fact("Items", &line.join(", ")));
    }
    typed
}

/// The status index, the plain-text origin and the byte length of a leading
/// `[status · origin]` tag in rendered `body`; an untagged item is `tentative`.
/// The origin is text, never markup: callers escape it for an attribute.
fn item_tag(body: &str) -> (usize, Option<String>, usize) {
    tag_text(body)
        .and_then(|(plain, len)| {
            let (status, origin) = plain.split_once('·')?;
            let index = STATUSES
                .iter()
                .position(|(word, _)| *word == status.trim())?;
            Some((index, Some(origin.trim().to_owned()), len))
        })
        .unwrap_or((1, None, 0))
}

/// The text of the `[...]` that opens rendered `html` and its byte length, with
/// tags dropped and entities decoded. `None` when no `]` closes it outside a tag
/// or the span's tags do not balance, since the span is replayed as markup.
fn tag_text(html: &str) -> Option<(String, usize)> {
    let inner = html.strip_prefix('[')?;
    let (mut text, mut in_tag) = (String::new(), false);
    let (mut opened, mut closed) = (0_usize, 0_usize);
    let mut end = None;
    for (at, c) in inner.char_indices() {
        match c {
            '<' if !in_tag => {
                in_tag = true;
                if inner
                    .get(at + 1..)
                    .is_some_and(|rest| rest.starts_with('/'))
                {
                    closed += 1;
                } else {
                    opened += 1;
                }
            }
            '>' if in_tag => in_tag = false,
            ']' if !in_tag => {
                end = Some(at);
                break;
            }
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    let end = end.filter(|_| opened == closed)?;
    let text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&");
    Some((text, end + 2))
}

// --- goal ------------------------------------------------------------------------------

fn goal(state: &ConsoleState, model: &ViewModel, blocks: &mut [PageBlock]) -> Typed {
    let (mut done, mut total) = (0_usize, 0_usize);
    for block in blocks.iter_mut() {
        block.html = edit_items(&block.html, "dod-", |after| {
            let ticked = after.starts_with(TICKED);
            total += 1;
            done += usize::from(ticked);
            Edit {
                attrs: format!(" data-s=\"{}\"", if ticked { "done" } else { "pending" }),
                put: String::new(),
                consumed: 0,
            }
        });
    }
    let mut typed = Typed::default();
    if total > 0 {
        let pill_state = match done {
            0 => "pending",
            n if n == total => "done",
            _ => "active",
        };
        typed.pills = format!(" {}", pill(pill_state, &format!("{done} of {total} done")));
        typed.facts.push_str(&fact(
            "Definition of done",
            &format!(
                "<progress value=\"{done}\" max=\"{total}\" aria-label=\"Definition of done\">\
                 {done} of {total}</progress>"
            ),
        ));
    }
    let line = model
        .source
        .lines()
        .take(12)
        .find_map(|line| line.strip_prefix("Source:"));
    if let Some(value) = line {
        let (source, rest) = value.split_once(" \u{b7} ").unwrap_or((value, ""));
        let source = source.trim();
        let shown = record_link(state, source).unwrap_or_else(|| esc(source));
        typed.facts.push_str(&fact("Source", &shown));
        let written = rest
            .split_once("Written:")
            .and_then(|(_, tail)| tail.split_whitespace().next());
        if let Some(date) = written {
            typed.facts.push_str(&fact("Written", &esc(date)));
        }
    }
    typed
}

// --- research --------------------------------------------------------------------------

fn research(model: &ViewModel) -> Typed {
    let meta = metadata(&model.source);
    let mut typed = Typed::default();
    let today = jiff::tz::TimeZone::UTC
        .to_datetime(jiff::Timestamp::now())
        .date();
    if get(&meta, "Expires").is_some_and(|value| expired(value, today)) {
        typed.pills = format!(" {}", pill("parked", "expired"));
    }
    for key in ["Date", "Domain", "Expires"] {
        if let Some(value) = get(&meta, key) {
            typed.facts.push_str(&fact(key, &esc(value)));
        }
    }
    typed
}

/// True when `value` starts with a date before `today`.
pub(super) fn expired(value: &str, today: Date) -> bool {
    value
        .trim()
        .get(..10)
        .and_then(|date| date.parse::<Date>().ok())
        .is_some_and(|date| date < today)
}

// --- spec ------------------------------------------------------------------------------

/// Cards for each contract and scenario heading, and their counts.
pub(super) fn spec(headings: &[Heading], blocks: &mut [PageBlock]) -> Typed {
    let (mut contracts, mut scenarios) = (0_usize, 0_usize);
    for heading in headings {
        let (kind, tail) = match heading.text.get(..2) {
            Some("C-") => ("contract", heading.text.get(2..)),
            Some("S-") => ("scenario", heading.text.get(2..)),
            _ => continue,
        };
        if !tail.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit())) {
            continue;
        }
        if card(blocks, &heading.id, &format!(" data-card=\"{kind}\""), "") {
            if kind == "contract" {
                contracts += 1;
            } else {
                scenarios += 1;
            }
        }
    }
    let mut typed = Typed::default();
    for (term, count) in [("Contracts", contracts), ("Scenarios", scenarios)] {
        if count > 0 {
            typed.facts.push_str(&fact(term, &count.to_string()));
        }
    }
    typed
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use crate::console::routes::Route;
    use crate::console::{Config, ConsoleState};

    use super::super::page;

    const PLAN: &str = ".agents/plans/plan_pipelines.md";
    const NOTE: &str = "docs/note.md";

    /// A worktree with the fixture plan and a generic record `note` of `body`.
    fn worktree(body: &str) -> (tempfile::TempDir, Arc<ConsoleState>) {
        let dir = tempfile::tempdir().expect("a temporary directory");
        assert_eq!(crate::git::run(dir.path(), &["init", "-q"]).code, 0);
        let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/console");
        let plan = dir.path().join(PLAN);
        fs::create_dir_all(plan.parent().expect("a parent")).expect("the plans home");
        fs::copy(from.join(PLAN), plan).expect("the fixture plan");
        fs::create_dir_all(dir.path().join("docs")).expect("docs");
        fs::write(dir.path().join(NOTE), body).expect("the note");
        let state = ConsoleState::new(Config::new(dir.path(), dir.path().join(".git")));
        (dir, Arc::new(state))
    }

    fn note(state: &ConsoleState) -> String {
        page(
            Route::Record {
                path: NOTE.to_owned(),
            },
            state,
        )
        .expect("the page")
        .0
    }

    #[test]
    fn a_dag_directive_shows_the_named_plans_graph() {
        let body = format!("# Note\n\n```hex-dag {{plan=\"{PLAN}\"}}\n```\n");
        let (_dir, state) = worktree(&body);
        let html = note(&state);
        assert!(
            html.contains("<ol aria-label=\"Pipelines in topological order\">")
                && html.contains("data-id=\"P1\"")
                && html.contains("data-id=\"P3\""),
            "{html}"
        );
        assert!(!html.contains("data-embed"), "the marker is resolved");
        assert!(
            !html.contains("id=\"plan-graph\""),
            "an embed repeats no page id"
        );
    }

    #[test]
    fn a_step_directive_shows_the_named_plans_step_card() {
        let body = format!("# Note\n\n```hex-step {{ref=P1.2 plan=\"{PLAN}\"}}\n```\n");
        let (_dir, state) = worktree(&body);
        let html = note(&state);
        assert!(
            html.contains("<h4><span class=\"id\">P1.2</span> Render the header.</h4>"),
            "{html}"
        );
        assert!(html.contains("<code>src/render/header.rs</code>"), "{html}");
        assert!(!html.contains("data-embed") && !html.contains("id=\"step-card\""));
    }

    #[test]
    fn an_unresolvable_embed_names_its_source_and_says_not_found() {
        let body = format!(
            "# Note\n\n```hex-dag {{plan=\"docs/missing.md\"}}\n```\n\n\
             ```hex-step {{ref=P9.9 plan=\"{PLAN}\"}}\n```\n\n\
             ```hex-step {{ref=P1.1 plan=\"{NOTE}\"}}\n```\n"
        );
        let (_dir, state) = worktree(&body);
        let html = note(&state);
        assert_eq!(html.matches("not found").count(), 3, "{html}");
        for source in ["docs/missing.md", "P9.9", "P1.1"] {
            assert!(html.contains(&format!("<code>{source}</code>")), "{source}");
        }
    }
}
