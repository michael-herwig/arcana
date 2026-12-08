//! The `decision` directive: the card of a queued question. A question raised
//! with `--source` shows the options of the record version it asked about,
//! read only as `git show <source_rev>:<path>`.

use std::fs;
use std::io::Read;
use std::path::{Component, Path};

use comrak::nodes::{Node, NodeValue};
use comrak::{Arena, parse_document};
use hex_ui::Directive;

use crate::console::http::safe::open_regular;
use crate::git;
use crate::queue::fold;
use crate::queue::store::read_queue;
use crate::queue::types::{Class, Folded, Question, State};
use crate::rundir;

use super::choice::authored_label;
use super::directive;
use super::walk::{element_attrs, esc, put, value_of};

/// A record is read whole; this bounds a blob that is not a record.
const MAX_RECORD_BYTES: u64 = 1 << 20;

/// The choice a question was asked from, read from the question's own fields.
/// The record's text is not read here; `question.json` holds no preview.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Asked<'q> {
    /// The repo-relative path of the record.
    pub(super) path: &'q str,
    /// The id of the choice in that record, without the `x-` prefix.
    pub(super) choice: &'q str,
    /// The commit the record was asked at; `None` is an uncommitted version.
    pub(super) rev: Option<&'q str>,
    /// The `value` of each option of the question, in key order; `None` for an
    /// option raised without one.
    pub(super) values: Vec<Option<&'q str>>,
}

impl<'q> Asked<'q> {
    /// What `question` was asked from; `None` for a question raised without
    /// `--source` (or one whose source names no choice).
    pub(super) fn of(question: &'q Question) -> Option<Self> {
        let (path, choice) = question.source.as_deref()?.split_once("#x-")?;
        Some(Self {
            path,
            choice,
            rev: question.source_rev.as_deref(),
            values: question
                .options
                .iter()
                .map(|option| option.value.as_deref())
                .collect(),
        })
    }

    /// For each option of the question, the index of the option of the asked
    /// version's choice (`choice_values`, in order) that carries its value.
    /// `None` renders that option label-only.
    pub(super) fn locate(&self, choice_values: &[&str]) -> Vec<Option<usize>> {
        self.values
            .iter()
            .map(|value| choice_values.iter().position(|seen| Some(*seen) == *value))
            .collect()
    }
}

/// What a decision card needs besides the question.
pub struct Card<'a> {
    /// The queued question.
    pub question: &'a Question,
    /// `open`, `proceeded`, `answered` or `expired`: the `data-s` of the card.
    pub state: &'a str,
    /// The key of the option that answered, when the state is `answered`.
    pub answer: Option<&'a str>,
    /// The element id; the question line is `<id>-q`.
    pub id: &'a str,
    /// More attributes of the element (`ref`, `data-c`), each led by a space.
    pub attrs: &'a str,
    /// The gate confirm URL of a one-way decision.
    pub gate_link: Option<&'a str>,
    /// `not_running`, `not_paired` or `key_missing` for a one-way decision
    /// the console has no consent path for.
    pub fallback: Option<&'a str>,
}

/// One option of the asked version's choice.
struct Choice {
    legend: String,
    options: Vec<ChoiceOption>,
}

struct ChoiceOption {
    value: String,
    title: String,
    /// The summary and the facet items as plain text; previews are left out.
    text: Vec<String>,
}

/// Which version of the record the card shows, and what it says about it.
enum Chip {
    /// The commit asked about is still the last to change the record.
    Same,
    ChangedSince,
    Uncommitted,
}

/// Writes the `hex-decision` element of `card` to `out`. With `root` and a
/// sourced question the options of the version asked about follow the question
/// line as view-only tabs; an option whose value the version lacks is a tab
/// with no panel.
pub fn card(root: Option<&Path>, card: &Card<'_>, out: &mut String) {
    let question = card.question;
    let id = esc(card.id);
    let state = esc(card.state);
    let one_way = question.class == Class::OneWay;
    put!(out, "<hex-decision id=\"{id}\"{}", card.attrs);
    put!(out, " data-s=\"{state}\"");
    if one_way {
        out.push_str(" data-class=\"one_way\"");
        if let Some(fallback) = card.fallback {
            put!(out, " data-fallback=\"{}\"", esc(fallback));
        }
    }
    out.push('>');
    put!(
        out,
        "<p id=\"{id}-q\"><span class=\"glyph\" data-s=\"{state}\">{}</span> {}",
        glyph_word(card.state),
        esc(&question.question)
    );
    if card.state == "proceeded" {
        put!(
            out,
            " The agent went on with: {}.",
            esc(label_of(question, &question.recommended))
        );
    }
    out.push_str("</p>");
    if card.state == "answered" {
        let key = card.answer.unwrap_or_default();
        put!(
            out,
            "<p data-field=\"answer\">Answer: {}</p>",
            esc(label_of(question, key))
        );
    }
    if let (Some(root), Some(asked)) = (root, Asked::of(question)) {
        out.push_str(&asked_version(root, &asked, question, card.id));
    }
    if one_way {
        if let (Some(link), "open") = (card.gate_link, card.state) {
            put!(
                out,
                "<p data-field=\"gate-link\"><a class=\"btn btn-p\" href=\"{}\">\
                 Review and confirm in the gate</a></p>",
                esc(link)
            );
        }
    } else if card.state != "answered" {
        out.push_str(&buttons(card, &id));
    }
    out.push_str("</hex-decision>");
}

/// The label of the option `key`, or `key` when the question has none.
fn label_of<'a>(question: &'a Question, key: &'a str) -> &'a str {
    question
        .options
        .iter()
        .find(|option| option.key == key)
        .map_or(key, |option| option.label.as_str())
}

fn glyph_word(state: &str) -> &'static str {
    match state {
        "proceeded" => "Proceeded",
        "answered" => "Answered",
        "expired" => "Expired",
        _ => "Open",
    }
}

/// The `role=group` of buttons of a decision that is not answered or one-way.
fn buttons(card: &Card<'_>, id: &str) -> String {
    let question = card.question;
    let mut out = format!("<div role=\"group\" aria-labelledby=\"{id}-q\">");
    let button = |out: &mut String, act: &str, key: &str, class: &str, hint: &str, text: &str| {
        let disabled = if card.state == "expired" {
            " disabled"
        } else {
            ""
        };
        put!(
            out,
            "<button type=\"button\" class=\"{class}\" data-act=\"{act}\" data-option=\"{}\"\
             {disabled}>{hint}{text}</button>",
            esc(key)
        );
    };
    match card.state {
        "proceeded" => {
            let others: Vec<_> = question
                .options
                .iter()
                .filter(|option| option.key != question.recommended)
                .collect();
            if let Some(accepted) = question
                .options
                .iter()
                .find(|option| option.key == question.recommended)
            {
                button(
                    &mut out,
                    "decision.confirm",
                    &accepted.key,
                    "btn btn-p",
                    "<kbd>a</kbd> ",
                    &format!("Accept {}", esc(&accepted.label)),
                );
            }
            // `x` reverses only when one other option exists.
            let hint = if others.len() == 1 {
                "<kbd>x</kbd> "
            } else {
                ""
            };
            for option in others {
                button(
                    &mut out,
                    "decision.reverse",
                    &option.key,
                    "btn",
                    hint,
                    &format!("Reverse to {}", esc(&option.label)),
                );
            }
        }
        state => {
            for (at, option) in question.options.iter().enumerate() {
                let live = state == "open";
                let recommended = live && option.key == question.recommended;
                let class = if recommended { "btn btn-p" } else { "btn" };
                let hint = if live {
                    format!("<kbd>{}</kbd> ", at + 1)
                } else {
                    String::new()
                };
                let mut text = esc(&option.label);
                if recommended {
                    text.push_str(" <span class=\"rec\">recommended</span>");
                }
                button(
                    &mut out,
                    "decision.answer",
                    &option.key,
                    class,
                    &hint,
                    &text,
                );
            }
        }
    }
    out.push_str("</div>");
    out
}

/// The chip line and the view-only tabs of the version `asked` names.
fn asked_version(root: &Path, asked: &Asked<'_>, question: &Question, id: &str) -> String {
    let (chip, text) = fetch(root, asked);
    let mut out = String::from("<p class=\"asked\" data-proj=\"skip\">");
    match chip {
        Chip::Same => {}
        Chip::ChangedSince => put!(
            out,
            "<span class=\"chip\">Record changed since this was asked</span> \
             <a class=\"btn btn-g\" href=\"{}\">Show current version</a>",
            esc(&record_href(asked))
        ),
        Chip::Uncommitted => {
            out.push_str("<span class=\"chip\">Asked about an uncommitted version</span>");
        }
    }
    out.push_str("</p>");
    let choice = text.and_then(|text| choice_of(&text, asked.choice));
    out.push_str(&tabs(asked, question, choice.as_ref(), id));
    out
}

/// `/r/<path>#x-<choice id>` with the path percent-encoded.
fn record_href(asked: &Asked<'_>) -> String {
    let mut href = String::from("/r/");
    for byte in asked.path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/._-~".contains(&byte) {
            href.push(char::from(byte));
        } else {
            put!(href, "%{byte:02X}");
        }
    }
    put!(href, "#x-{}", asked.choice);
    href
}

/// The tab list and panels of the question's options, in key order.
///
/// shortcut: a panel holds the option's summary and facet items as plain
/// text, with no previews or Compare; upgrade when the asked version needs
/// the full explorer panel.
fn tabs(asked: &Asked<'_>, question: &Question, choice: Option<&Choice>, id: &str) -> String {
    let values: Vec<&str> = choice.map_or_else(Vec::new, |c| {
        c.options.iter().map(|o| o.value.as_str()).collect()
    });
    let found = asked.locate(&values);
    let shown = |at: usize| found.get(at).copied().flatten();
    let first = |wanted: bool| {
        question
            .options
            .iter()
            .enumerate()
            .find(|(at, option)| {
                shown(*at).is_some() && (!wanted || option.key == question.recommended)
            })
            .map(|(at, _)| at)
    };
    let selected = first(true).or_else(|| first(false));
    let legend = choice.map_or(question.question.as_str(), |c| c.legend.as_str());
    let mut list = format!(
        "<div role=\"tablist\" hidden aria-orientation=\"vertical\" aria-label=\"Options for {}\">",
        esc(legend)
    );
    let mut panels = String::new();
    for (at, option) in question.options.iter().enumerate() {
        let theirs = shown(at).and_then(|index| choice?.options.get(index));
        let title = theirs.map_or(option.label.as_str(), |o| o.title.as_str());
        let base = format!("{}-o{}", esc(id), at + 1);
        let on = selected == Some(at);
        let controls = if theirs.is_some() {
            format!(" aria-controls=\"{base}-panel\"")
        } else {
            " aria-disabled=\"true\"".to_owned()
        };
        put!(
            list,
            "<button type=\"button\" role=\"tab\" id=\"{base}-tab\"{controls} aria-selected=\"{on}\" \
             tabindex=\"{}\" data-act=\"tab\"><span class=\"ttl\">{}</span>",
            if on { 0 } else { -1 },
            esc(title)
        );
        if option.key == question.recommended {
            list.push_str(" <span class=\"rec\">recommended</span>");
        }
        list.push_str("</button>");
        if let Some(theirs) = theirs {
            put!(
                panels,
                "<section class=\"panel\" id=\"{base}-panel\" role=\"tabpanel\" \
                 aria-labelledby=\"{base}-tab\" tabindex=\"0\" data-opt=\"{}\"><h3>{}</h3>",
                esc(&theirs.value),
                esc(title)
            );
            for line in &theirs.text {
                put!(panels, "<p>{}</p>", esc(line));
            }
            panels.push_str("</section>");
        }
    }
    list.push_str("</div>");
    format!(
        "<hex-choice data-s=\"answered\" id=\"{}-opts\"><form><fieldset><legend>{}</legend>\
         <div class=\"ex\"><div class=\"list\">{list}</div><div class=\"view\">{panels}</div>\
         </div></fieldset></form></hex-choice>",
        esc(id),
        esc(legend)
    )
}

/// The text of a node's inline content.
fn plain(node: Node<'_>) -> String {
    let mut text = String::new();
    for part in node.descendants() {
        match &part.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(c) => text.push_str(&c.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push(' '),
            _ => {}
        }
    }
    text.trim().to_owned()
}

/// The choice `id` of `text` with its options, in order.
fn choice_of(text: &str, id: &str) -> Option<Choice> {
    let arena = Arena::new();
    let root = parse_document(&arena, text, &directive::options());
    let lines: Vec<&str> = text.lines().collect();
    let named = |node: Node<'_>, name: &str| {
        let found = directive::found_at(node, &lines)?;
        let pairs = found.attrs.ok()?.pairs;
        (found.name == name).then_some(pairs)
    };
    let (node, pairs) = root.descendants().find_map(|node| {
        let pairs = named(node, "choice")?;
        (value_of(&pairs, "id") == Some(id)).then_some((node, pairs))
    })?;
    let legend = authored_label(&lines, node, &pairs).unwrap_or_else(|| "Choose an option".into());
    let options = node
        .children()
        .filter_map(|child| {
            let pairs = named(child, "option")?;
            let value = value_of(&pairs, "value")?.to_owned();
            let title = authored_label(&lines, child, &pairs).unwrap_or_else(|| value.clone());
            let mut text = Vec::new();
            for part in child.children() {
                match &part.data().value {
                    NodeValue::Paragraph => text.push(plain(part)),
                    NodeValue::List(_) => text.extend(part.children().map(plain)),
                    _ => {}
                }
            }
            text.retain(|line| !line.is_empty());
            Some(ChoiceOption { value, title, text })
        })
        .collect();
    Some(Choice { legend, options })
}

/// The text of the record version the question was asked about, and what to
/// say about it. The asked blob is read only when `rev` verifies as a commit
/// reachable from a local branch and the path in it is a regular blob; any
/// other case reads the current version and says it is uncommitted.
fn fetch(root: &Path, asked: &Asked<'_>) -> (Chip, Option<String>) {
    if !asked
        .path
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
    {
        return (Chip::Uncommitted, None);
    }
    // A name such as `main` or `HEAD~1` moves; only a full hash pins a version.
    let pinned = asked.rev.filter(|rev| is_full_hash(rev));
    if let Some(blob) = pinned.and_then(|rev| blob_at(root, rev, asked.path)) {
        let (sha, text) = blob;
        let current = git::run(
            root,
            &[
                "--literal-pathspecs",
                "log",
                "-1",
                "--format=%H",
                "--",
                asked.path,
            ],
        );
        let dirty = git::run(
            root,
            &[
                "--literal-pathspecs",
                "--no-optional-locks",
                "status",
                "--porcelain",
                "--",
                asked.path,
            ],
        );
        let same = current.success()
            && current.stdout.trim() == sha
            && dirty.success()
            && dirty.stdout.trim().is_empty();
        return (
            if same { Chip::Same } else { Chip::ChangedSince },
            Some(text),
        );
    }
    (Chip::Uncommitted, read_current(root, asked.path))
}

/// True for a full object name: 40 hex digits, or 64 in a SHA-256 repository.
fn is_full_hash(rev: &str) -> bool {
    matches!(rev.len(), 40 | 64) && rev.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The commit `rev` names and the text of `path` in it, after the checks.
fn blob_at(root: &Path, rev: &str, path: &str) -> Option<(String, String)> {
    let verify = format!("{rev}^{{commit}}");
    let out = git::run(
        root,
        &["rev-parse", "--verify", "--end-of-options", &verify],
    );
    let sha = out.success().then(|| out.stdout.trim().to_owned())?;
    let reach = git::run(
        root,
        &[
            "for-each-ref",
            "--count=1",
            "--format=%(refname)",
            "--contains",
            &sha,
            "refs/heads",
        ],
    );
    if !reach.success() || reach.stdout.trim().is_empty() {
        return None;
    }
    let entry = git::run(root, &["--literal-pathspecs", "ls-tree", &sha, "--", path]);
    let mode = entry.stdout.split_whitespace().take(2).collect::<Vec<_>>();
    if !entry.success() || !matches!(mode.as_slice(), ["100644" | "100755", "blob"]) {
        return None;
    }
    let shown = git::run(root, &["show", &format!("{sha}:{path}")]);
    let fits = shown.stdout.len() as u64 <= MAX_RECORD_BYTES;
    (shown.success() && fits).then_some((sha, shown.stdout))
}

/// The text of the regular file `path` under `root`, with no link on the way.
fn read_current(root: &Path, path: &str) -> Option<String> {
    let mut at = root.to_path_buf();
    let parts: Vec<Component<'_>> = Path::new(path).components().collect();
    for (index, part) in parts.iter().enumerate() {
        if !matches!(part, Component::Normal(_)) {
            return None;
        }
        at.push(part);
        if index + 1 < parts.len() && fs::symlink_metadata(&at).ok()?.file_type().is_symlink() {
            return None;
        }
    }
    let mut bytes = Vec::new();
    open_regular(&at)
        .ok()?
        .take(MAX_RECORD_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_RECORD_BYTES)
        .then(|| String::from_utf8(bytes).ok())
        .flatten()
}

/// The queued question `reference` names when it was raised with `--source`,
/// folded as of now.
fn sourced(root: &Path, reference: &str) -> Option<Folded> {
    let common = rundir::common_dir(root).ok()?;
    let queue = read_queue(&common).ok()??;
    let stored = queue
        .records
        .iter()
        .find(|stored| stored.question.id == reference)?;
    Asked::of(&stored.question)?;
    fold::fold(stored, &fold::now()).ok()
}

/// The `data-s` word the folded state shows.
fn phase(folded: &Folded) -> &'static str {
    if folded.overdue {
        return "expired";
    }
    match folded.state {
        State::Answered | State::Applied | State::Frozen => "answered",
        State::Assumed => "proceeded",
        State::Superseded | State::Withdrawn => "expired",
        State::Parked => "open",
    }
}

/// The `hex-decision` element for `ref`: the full card for a sourced question
/// the queue holds, else one line of text.
pub(super) fn render(
    root: Option<&Path>,
    def: &Directive,
    pairs: &[(String, String)],
    target: &str,
    out: &mut String,
) {
    let reference = value_of(pairs, "ref").unwrap_or_default();
    let attrs = format!("{}{target}", element_attrs(def, pairs, &["id"]));
    if let Some(folded) = root.and_then(|root| sourced(root, reference)) {
        let id =
            value_of(pairs, "id").map_or_else(|| format!("decision-{reference}"), str::to_owned);
        let answer = folded.answer.as_ref().map(|answer| answer.option.as_str());
        let view = Card {
            question: &folded.question,
            state: phase(&folded),
            answer,
            id: &id,
            attrs: &attrs,
            gate_link: None,
            fallback: None,
        };
        card(root, &view, out);
        return;
    }
    put!(
        out,
        "<{el}{attrs}><p>Decision <code>{}</code></p></{el}>",
        esc(reference),
        el = def.element,
    );
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const REV: &str = "0123456789abcdef0123456789abcdef01234567";

    fn question(source: Option<&str>, rev: Option<&str>, values: [Option<&str>; 3]) -> Question {
        let options: Vec<_> = ["a", "b", "c"]
            .iter()
            .zip(values)
            .map(|(key, value)| json!({"key": key, "label": key, "consequence": key, "value": value}))
            .collect();
        serde_json::from_value(json!({
            "schema_version": 1, "id": "d01", "kind": "decision", "artifact": null,
            "goal": "g.md", "raised_by": "meta", "branch": "main", "worktree": ".",
            "created": "2026-12-01T00:00:00Z", "expires_at": "2026-12-08T00:00:00Z",
            "question": "Which?", "options": options, "recommended": "b", "rationale": "r",
            "blocks": {}, "acts": [], "supersedes": null, "caused_by": null,
            "class": "two_way", "class_reasons": [], "doors_sha": null,
            "source": source, "source_rev": rev,
        }))
        .unwrap_or_else(|error| panic!("the question parses: {error}"))
    }

    #[test]
    fn a_sourced_question_reads_its_path_choice_and_revision() {
        let values = [Some("i1"), Some("i2"), Some("i3")];
        let pinned = question(Some("docs/a.md#x-rung"), Some(REV), values);
        let asked = Asked::of(&pinned).unwrap_or_else(|| panic!("sourced"));
        assert_eq!(
            (asked.path, asked.choice, asked.rev),
            ("docs/a.md", "rung", Some(REV))
        );
        assert_eq!(asked.values, [Some("i1"), Some("i2"), Some("i3")]);
        let loose = question(Some("docs/a.md#x-rung"), None, values);
        assert_eq!(
            Asked::of(&loose).map(|asked| asked.rev),
            Some(None),
            "uncommitted"
        );
    }

    #[test]
    fn a_question_without_a_source_asks_about_nothing() {
        assert_eq!(Asked::of(&question(None, None, [None; 3])), None);
    }

    #[test]
    fn values_match_the_choice_by_value_not_by_position() {
        let q = question(
            Some("docs/a.md#x-rung"),
            Some(REV),
            [Some("i1"), Some("gone"), None],
        );
        let asked = Asked::of(&q).unwrap_or_else(|| panic!("sourced"));
        assert_eq!(asked.locate(&["i2", "i1"]), [Some(1), None, None]);
    }

    const RECORD: &str = "# R\n\n::::choice{#rung label=\"Which rung?\"}\n\
        :::option{value=i1 label=\"Hook asked\"}\nA hook wakes it.\n\n- Effect: none.\n:::\n\
        :::option{value=i3 label=\"Socket asked\"}\nA socket.\n:::\n::::\n";

    fn card_html(state: &str, answer: Option<&str>, q: &Question) -> String {
        let mut out = String::new();
        let view = Card {
            question: q,
            state,
            answer,
            id: "dec",
            attrs: " ref=\"d01\"",
            gate_link: Some("http://hex-gate.localhost:1/confirm/s/d01"),
            fallback: None,
        };
        card(None, &view, &mut out);
        out
    }

    #[test]
    fn an_open_decision_has_the_specimen_markup() {
        let q = question(None, None, [None; 3]);
        assert_eq!(
            card_html("open", None, &q),
            "<hex-decision id=\"dec\" ref=\"d01\" data-s=\"open\">\
             <p id=\"dec-q\"><span class=\"glyph\" data-s=\"open\">Open</span> Which?</p>\
             <div role=\"group\" aria-labelledby=\"dec-q\">\
             <button type=\"button\" class=\"btn\" data-act=\"decision.answer\" data-option=\"a\"><kbd>1</kbd> a</button>\
             <button type=\"button\" class=\"btn btn-p\" data-act=\"decision.answer\" data-option=\"b\"><kbd>2</kbd> b <span class=\"rec\">recommended</span></button>\
             <button type=\"button\" class=\"btn\" data-act=\"decision.answer\" data-option=\"c\"><kbd>3</kbd> c</button>\
             </div></hex-decision>"
        );
    }

    #[test]
    fn the_other_states_follow_the_specimen() {
        let q = question(None, None, [None; 3]);
        let proceeded = card_html("proceeded", None, &q);
        assert!(
            proceeded.contains("The agent went on with: b."),
            "{proceeded}"
        );
        assert!(
            proceeded
                .contains("data-act=\"decision.confirm\" data-option=\"b\"><kbd>a</kbd> Accept b")
        );
        assert!(proceeded.contains("data-act=\"decision.reverse\" data-option=\"a\">Reverse to a"));
        let answered = card_html("answered", Some("c"), &q);
        assert!(
            answered.contains("<p data-field=\"answer\">Answer: c</p>"),
            "{answered}"
        );
        assert!(!answered.contains("role=\"group\""), "{answered}");
        let expired = card_html("expired", None, &q);
        assert!(
            expired.contains("data-option=\"a\" disabled>a</button>"),
            "{expired}"
        );
    }

    #[test]
    fn a_one_way_decision_links_to_the_gate_and_has_no_buttons() {
        let mut q = question(None, None, [None; 3]);
        q.class = Class::OneWay;
        let html = card_html("open", None, &q);
        assert!(html.contains(" data-class=\"one_way\""), "{html}");
        assert!(html.contains("<p data-field=\"gate-link\"><a class=\"btn btn-p\" href=\"http://hex-gate.localhost:1/confirm/s/d01\">"), "{html}");
        assert!(!html.contains("role=\"group\""), "{html}");
    }

    #[test]
    fn the_tabs_show_the_asked_labels_and_a_missing_value_label_only() {
        let q = question(
            Some("docs/a.md#x-rung"),
            Some(REV),
            [Some("i1"), Some("i2"), Some("i3")],
        );
        let asked = Asked::of(&q).unwrap_or_else(|| panic!("sourced"));
        let choice = choice_of(RECORD, "rung").unwrap_or_else(|| panic!("the choice"));
        let html = tabs(&asked, &q, Some(&choice), "dec");
        assert!(html.contains("role=\"tablist\""), "{html}");
        assert!(
            html.contains("<span class=\"ttl\">Hook asked</span>"),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"ttl\">Socket asked</span>"),
            "{html}"
        );
        assert!(
            html.contains("A hook wakes it.") && html.contains("Effect: none."),
            "{html}"
        );
        // i2 is not in the asked version: its tab carries the question's label and no panel.
        assert!(html.contains("<span class=\"ttl\">b</span>"), "{html}");
        assert!(
            html.contains("id=\"dec-o2-tab\" aria-disabled=\"true\""),
            "{html}"
        );
        assert!(!html.contains("dec-o2-panel"), "{html}");
        // The recommended option has no panel, so the first option with one is selected.
        assert!(
            html.contains(
                "id=\"dec-o1-tab\" aria-controls=\"dec-o1-panel\" aria-selected=\"true\""
            ),
            "{html}"
        );
    }
    const ID: [&str; 4] = ["-c", "user.name=t", "-c", "user.email=t@t"];

    fn git_ok(root: &Path, args: &[&str]) -> String {
        let out = git::run(root, args);
        assert!(out.success(), "git {args:?}: {}", out.stdout);
        out.stdout.trim().to_owned()
    }

    fn commit(root: &Path, message: &str) -> String {
        let mut args: Vec<&str> = ID.to_vec();
        args.extend(["commit", "-q", "--allow-empty", "-m", message]);
        git_ok(root, &args);
        git_ok(root, &["rev-parse", "HEAD"])
    }

    /// A repository on `main` whose one commit holds `docs/a.md`.
    fn repo_with_record() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("temp dir: {error}"));
        git_ok(dir.path(), &["init", "-q", "-b", "main"]);
        fs::create_dir_all(dir.path().join("docs")).unwrap_or_else(|e| panic!("docs: {e}"));
        fs::write(dir.path().join("docs/a.md"), RECORD).unwrap_or_else(|e| panic!("record: {e}"));
        git_ok(dir.path(), &["add", "."]);
        let sha = commit(dir.path(), "record");
        (dir, sha)
    }

    #[test]
    fn the_asked_blob_is_read_from_a_reachable_commit() {
        let (dir, sha) = repo_with_record();
        assert_eq!(
            blob_at(dir.path(), &sha, "docs/a.md"),
            Some((sha, RECORD.to_owned()))
        );
    }

    #[test]
    fn a_commit_on_no_local_branch_is_never_read() {
        let (dir, _) = repo_with_record();
        let mut args: Vec<&str> = ID.to_vec();
        args.extend(["commit-tree", "HEAD^{tree}", "-m", "orphan"]);
        let orphan = git_ok(dir.path(), &args);
        assert_eq!(blob_at(dir.path(), &orphan, "docs/a.md"), None);
        git_ok(dir.path(), &["branch", "side", &orphan]);
        assert!(blob_at(dir.path(), &orphan, "docs/a.md").is_some());
    }

    #[test]
    fn a_symlink_entry_is_never_read() {
        let (dir, _) = repo_with_record();
        let blob = {
            fs::write(dir.path().join("target.txt"), "docs/a.md")
                .unwrap_or_else(|e| panic!("target: {e}"));
            git_ok(dir.path(), &["hash-object", "-w", "target.txt"])
        };
        let entry = format!("120000,{blob},docs/link.md");
        git_ok(
            dir.path(),
            &["update-index", "--add", "--cacheinfo", &entry],
        );
        let sha = commit(dir.path(), "a link");
        assert_eq!(blob_at(dir.path(), &sha, "docs/link.md"), None);
        assert!(blob_at(dir.path(), &sha, "docs/a.md").is_some());
    }

    #[test]
    fn a_revision_that_looks_like_an_option_starts_nothing() {
        let (dir, _) = repo_with_record();
        let loot = dir.path().join("loot");
        let rev = format!("--output={}", loot.display());
        assert_eq!(blob_at(dir.path(), &rev, "docs/a.md"), None);
        assert!(!loot.exists(), "the revision was never an option");
    }

    #[test]
    fn a_blob_over_the_record_bound_is_never_shown() {
        let (dir, _) = repo_with_record();
        let big = "x".repeat(usize::try_from(MAX_RECORD_BYTES).unwrap_or(0) + 1);
        fs::write(dir.path().join("docs/big.md"), big).unwrap_or_else(|e| panic!("big: {e}"));
        git_ok(dir.path(), &["add", "."]);
        let sha = commit(dir.path(), "big");
        assert_eq!(blob_at(dir.path(), &sha, "docs/big.md"), None);
    }

    /// `fetch` of `source` asked at `rev` in `dir`.
    fn fetched(dir: &Path, source: &str, rev: &str) -> (Chip, Option<String>) {
        let q = question(Some(source), Some(rev), [Some("i1"), None, None]);
        let asked = Asked::of(&q).unwrap_or_else(|| panic!("sourced"));
        fetch(dir, &asked)
    }

    #[test]
    fn a_revision_that_is_no_full_hash_reads_the_current_version() {
        let (dir, sha) = repo_with_record();
        let source = "docs/a.md#x-rung";
        let abbreviated = sha.get(..12).unwrap_or_default().to_owned();
        for rev in [
            "main",
            "HEAD",
            "HEAD~0",
            abbreviated.as_str(),
            "refs/heads/main",
        ] {
            let (chip, text) = fetched(dir.path(), source, rev);
            assert!(matches!(chip, Chip::Uncommitted), "{rev}");
            assert_eq!(text.as_deref(), Some(RECORD), "{rev}: the current version");
        }
        let (chip, _) = fetched(dir.path(), source, &sha);
        assert!(matches!(chip, Chip::Same), "the full hash is read");
    }

    #[test]
    fn a_hostile_blob_is_uncommitted_and_never_shown() {
        let (dir, _) = repo_with_record();
        let mut args: Vec<&str> = ID.to_vec();
        args.extend(["commit-tree", "HEAD^{tree}", "-m", "orphan"]);
        let orphan = git_ok(dir.path(), &args);
        let big = "x".repeat(usize::try_from(MAX_RECORD_BYTES).unwrap_or(0) + 1);
        fs::write(dir.path().join("docs/big.md"), big).unwrap_or_else(|e| panic!("big: {e}"));
        let blob = git_ok(dir.path(), &["hash-object", "-w", "docs/a.md"]);
        let entry = format!("120000,{blob},docs/link.md");
        git_ok(dir.path(), &["add", "."]);
        git_ok(
            dir.path(),
            &["update-index", "--add", "--cacheinfo", &entry],
        );
        let head = commit(dir.path(), "hostile");
        for (source, rev) in [
            ("docs/a.md#x-rung", orphan.as_str()),
            ("docs/big.md#x-rung", head.as_str()),
            ("docs/link.md#x-rung", head.as_str()),
            ("docs/a.md/../a.md#x-rung", head.as_str()),
        ] {
            let (chip, text) = fetched(dir.path(), source, rev);
            assert!(matches!(chip, Chip::Uncommitted), "{source}");
            assert!(
                text.is_none_or(|t| t.len() as u64 <= MAX_RECORD_BYTES),
                "{source}: nothing over the bound"
            );
        }
        let (chip, text) = fetched(dir.path(), "docs/a.md#x-rung", &head);
        assert!(
            !matches!(chip, Chip::Uncommitted) && text.is_some(),
            "control"
        );
    }

    #[test]
    fn a_path_that_leaves_the_tree_reads_nothing() {
        let (dir, sha) = repo_with_record();
        for path in ["../a.md", "docs/../docs/a.md", "docs//a.md", "./docs/a.md"] {
            let q = question(
                Some(&format!("{path}#x-rung")),
                Some(&sha),
                [Some("i1"), None, None],
            );
            let asked = Asked::of(&q).unwrap_or_else(|| panic!("sourced"));
            let (chip, text) = fetch(dir.path(), &asked);
            assert!(
                matches!(chip, Chip::Uncommitted) && text.is_none(),
                "{path}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_current_version_is_never_read_through_a_link() {
        let (dir, _) = repo_with_record();
        let outside = tempfile::tempdir().unwrap_or_else(|e| panic!("outside: {e}"));
        fs::write(outside.path().join("secret.md"), "secret").unwrap_or_else(|e| panic!("{e}"));
        std::os::unix::fs::symlink(outside.path(), dir.path().join("dirlink"))
            .unwrap_or_else(|e| panic!("dir link: {e}"));
        std::os::unix::fs::symlink(outside.path().join("secret.md"), dir.path().join("a.md"))
            .unwrap_or_else(|e| panic!("file link: {e}"));
        assert_eq!(read_current(dir.path(), "dirlink/secret.md"), None);
        assert_eq!(read_current(dir.path(), "a.md"), None);
        assert_eq!(
            read_current(dir.path(), "docs/a.md").as_deref(),
            Some(RECORD)
        );
    }
}
