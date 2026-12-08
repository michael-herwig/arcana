//! Comment threads in the served HTML: the anchor mark inside a record block
//! and the margin thread beside it, in the shape of the gallery's
//! `comments.html`.

use std::collections::BTreeMap;

use crate::console::anchor::{PartEntry, RECORD_TOP, Resolved};
use crate::console::model::{Anchor, AnchorState, Author, CommentKind, Thread, ThreadState};

use super::shell::esc;

/// Elements the renderer writes without a closing tag.
const VOID: [&str; 5] = ["br", "hr", "img", "input", "wbr"];
/// Elements after which a mark is a sibling: a mark inside a list or a table is no valid child.
const SIBLING_AFTER: [&str; 10] = [
    "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "table", "pre",
];
/// Quoted text of an orphan's `was` line is cut to this many characters.
const WAS_QUOTE: usize = 40;

/// The longest run of an entity name, `&quot;` being the longest one the renderer writes.
const MAX_ENTITY: usize = 8;

/// One thread with its number on the page and where its anchor landed.
pub(super) struct Placed<'a> {
    /// 1-based position among the record's threads.
    pub(super) number: usize,
    /// The thread.
    pub(super) thread: &'a Thread,
    /// The resolved anchor; `None` for a thread without one.
    pub(super) resolved: Option<Resolved>,
}

impl Placed<'_> {
    pub(super) fn anchor_word(&self) -> &'static str {
        match self.resolved.as_ref().map(|resolved| resolved.state) {
            Some(AnchorState::Fuzzy) => "fuzzy",
            Some(AnchorState::Orphaned) | None => "orphaned",
            Some(AnchorState::Anchored) => "anchored",
        }
    }

    /// The thread's messages: its comment and replies, in order.
    fn messages(&self) -> impl Iterator<Item = &crate::console::model::CommentEvent> {
        self.thread
            .events
            .iter()
            .filter(|event| matches!(event.kind, CommentKind::Comment | CommentKind::Reply))
    }

    /// `data-s` and the word of the thread: resolved, else derived from the
    /// last message's author.
    pub(super) fn word(&self) -> (&'static str, &'static str) {
        if self.thread.state == ThreadState::Resolved {
            return ("resolved", "resolved");
        }
        match self.messages().last().map(|event| event.author) {
            None => ("open", "open"),
            Some(Author::Agent) => ("open", "your turn"),
            Some(Author::Human) => ("running", "agent reading"),
        }
    }

    fn quote(&self) -> &str {
        self.thread
            .events
            .iter()
            .find_map(|event| event.anchor.as_ref())
            .map_or("", |anchor| anchor.quote.exact.as_str())
    }

    fn opening_mark(&self) -> String {
        let id = esc(&self.thread.id);
        let data_s = if self.thread.state == ThreadState::Resolved {
            "resolved"
        } else {
            "open"
        };
        format!(
            "<a class=\"anchor\" id=\"anchor-{id}\" href=\"#thread-{id}\" data-thread=\"{id}\" \
             data-s=\"{data_s}\" data-anchor=\"{}\"><span class=\"sr-only\" data-proj=\"skip\">\
             Comment {}: </span>",
            self.anchor_word(),
            self.number
        )
    }

    fn closing_mark(&self) -> String {
        format!(
            "<sup data-proj=\"skip\" aria-hidden=\"true\">{}</sup></a>",
            self.number
        )
    }
}

/// The key of the block holding the thread's anchor, when it was placed in one.
pub(super) fn block_of<'a>(placed: &'a Placed<'_>) -> Option<&'a str> {
    placed
        .resolved
        .as_ref()
        .filter(|resolved| resolved.state != AnchorState::Orphaned)
        .and_then(|resolved| resolved.block.as_deref())
}

/// Wraps the thread's span of `html`, a block's markup, in its anchor mark.
/// The mark covers the part of the span inside the text run that holds its
/// start: a mark never crosses a tag, so a span over `<em>` is clipped at it.
/// Returns `html` unchanged when the span lies in no text.
pub(super) fn mark(html: &str, placed: &Placed<'_>) -> String {
    let Some(resolved) = placed.resolved.as_ref() else {
        return html.to_owned();
    };
    let (start, end) = (resolved.start as usize, resolved.end as usize);
    if start >= end {
        return html.to_owned();
    }
    wrap_run(
        html,
        start,
        end,
        &placed.opening_mark(),
        &placed.closing_mark(),
    )
    .unwrap_or_else(|| html.to_owned())
}

/// Wraps text units `start..end` of `html` in `open` and `close`, stopping
/// at the end of the text run that holds `start`. A tag is zero units, `<br>`
/// one, an entity one and any other character its UTF-16 length.
pub(super) fn wrap_run(
    html: &str,
    start: usize,
    end: usize,
    open: &str,
    close: &str,
) -> Option<String> {
    let mut out = String::with_capacity(html.len() + open.len() + close.len());
    let (mut pos, mut at) = (0_usize, 0_usize);
    let (mut opened, mut done) = (false, false);
    while let Some(rest) = html.get(at..).filter(|rest| !rest.is_empty()) {
        if rest.starts_with('<') {
            let len = rest.find('>').map_or(rest.len(), |close_at| close_at + 1);
            if opened {
                out.push_str(close);
                (opened, done) = (false, true);
            }
            if rest.starts_with("<br") {
                pos += 1;
            }
            out.push_str(rest.get(..len)?);
            at += len;
            continue;
        }
        let (len, units) = if rest.starts_with('&') {
            rest.get(..rest.len().min(MAX_ENTITY + 2))
                .and_then(|head| head.find(';'))
                .map_or((1, 1), |semi| (semi + 1, 1))
        } else {
            let c = rest.chars().next()?;
            (c.len_utf8(), c.len_utf16())
        };
        if opened && pos >= end {
            out.push_str(close);
            (opened, done) = (false, true);
        }
        if !opened && !done && pos >= start && pos < end {
            out.push_str(open);
            opened = true;
        }
        out.push_str(rest.get(..len)?);
        pos += units;
        at += len;
    }
    if opened {
        out.push_str(close);
    }
    (opened || done).then_some(out)
}

/// The margin markup of one thread.
pub(super) fn thread_html(placed: &Placed<'_>) -> String {
    let id = esc(&placed.thread.id);
    let n = placed.number;
    let (data_s, word) = placed.word();
    let resolved = placed.thread.state == ThreadState::Resolved;
    let mut out = String::new();
    put!(
        out,
        "<hex-thread id=\"thread-{id}\" role=\"group\" aria-labelledby=\"thread-{id}-h\" \
         tabindex=\"-1\" data-thread=\"{id}\" data-s=\"{data_s}\" data-anchor=\"{}\">\n\
         <div class=\"head\"><span class=\"num\" aria-hidden=\"true\">{n}</span>\
         <h4 id=\"thread-{id}-h\">Comment {n}</h4>\
         <span class=\"pill\" data-s=\"{data_s}\" data-field=\"state\">{word}</span></div>\n\
         <blockquote>{}</blockquote>\n<ol>\n",
        placed.anchor_word(),
        esc(placed.quote()),
    );
    for event in placed.messages() {
        let (who, name) = match event.author {
            Author::Human => ("human", "You"),
            Author::Agent => ("agent", "Agent"),
        };
        put!(
            out,
            "<li data-author=\"{who}\" data-id=\"{}\"><strong data-field=\"author\">{name}</strong> \
             <span data-field=\"text\">{}</span></li>\n",
            esc(&event.id),
            esc(&event.body)
        );
    }
    let hidden = |on: bool| if on { " hidden" } else { "" };
    let last_to = placed
        .thread
        .events
        .iter()
        .rev()
        .find_map(|event| event.to.as_deref())
        .map_or_else(String::new, |to| format!(" data-to=\"{}\"", esc(to)));
    put!(
        out,
        "</ol>\n<hex-composer data-thread=\"{id}\"{last_to}{}>\n<form data-act=\"comment.reply\">\n\
         <label for=\"thread-{id}-reply\">Reply to comment {n}</label>\n\
         <textarea id=\"thread-{id}-reply\" name=\"body\" maxlength=\"4000\"></textarea>\n\
         <p data-field=\"notice\" role=\"alert\" hidden></p>\n\
         <div class=\"actions\"><button type=\"submit\" class=\"btn btn-p\">Send \
         <kbd>Ctrl</kbd> + <kbd>Enter</kbd></button></div>\n</form>\n</hex-composer>\n\
         <div class=\"actions\">\n\
         <button type=\"button\" class=\"btn btn-g\" data-act=\"thread.resolve\"{}>Resolve comment {n}</button>\n\
         <button type=\"button\" class=\"btn btn-g\" data-act=\"thread.reopen\"{}>Reopen comment {n}</button>\n\
         </div>\n</hex-thread>\n",
        hidden(resolved),
        hidden(resolved),
        hidden(!resolved),
    );
    out
}

// --- element marks ---------------------------------------------------------------------

fn root_anchor(thread: &Thread) -> Option<&Anchor> {
    thread.events.iter().find_map(|event| event.anchor.as_ref())
}

/// The open threads one target shows a mark for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ElementMark {
    /// The target's key.
    pub(super) key: String,
    /// The open threads, the first being the mark's link.
    pub(super) threads: Vec<String>,
    /// For an orphan, where it was: the trail labels.
    pub(super) was: Option<String>,
}

/// Where an orphan is shown: the deepest part of its stored trail that is
/// still in the record, else its block, else the record top.
fn orphan_place(
    anchor: &Anchor,
    resolved: Option<&Resolved>,
    known: &dyn Fn(&str) -> bool,
) -> (String, String) {
    let (surviving, was) = match &anchor.part {
        Some(part) => {
            let labels: Vec<&str> = part
                .trail
                .iter()
                .map(|entry| entry.label.as_str())
                .chain([part.label.as_str()])
                .collect();
            let found = resolved
                .and_then(|placed| placed.part.as_deref())
                .into_iter()
                .chain([part.key.as_str()])
                .chain(part.trail.iter().rev().map(|entry| entry.key.as_str()))
                .find(|key| known(key))
                .map(str::to_owned);
            (found, labels.join(" \u{203a} "))
        }
        None => (
            None,
            format!(
                "\u{201c}{}\u{201d}",
                crate::console::anchor::head(&anchor.quote.exact, WAS_QUOTE)
            ),
        ),
    };
    let key = surviving
        .or_else(|| known(&anchor.block).then(|| anchor.block.clone()))
        .unwrap_or_else(|| RECORD_TOP.to_owned());
    (key, was)
}

/// The line an unanchored thread shows above its text: what it was on.
pub(super) fn orphan_note(item: &Placed<'_>, parts: &[PartEntry]) -> String {
    let Some(anchor) = root_anchor(item.thread) else {
        return String::new();
    };
    let known = |key: &str| parts.iter().any(|entry| entry.key == key);
    let (_, was) = orphan_place(anchor, item.resolved.as_ref(), &known);
    format!(
        "<p class=\"was\" data-for=\"{}\" data-proj=\"skip\">unanchored \u{b7} was: {}</p>\n",
        esc(&item.thread.id),
        esc(&was)
    )
}

/// The marks of a record: one per target with open threads. An element
/// comment shows on its element; an orphan on the deepest target left of its
/// trail. A selection keeps its in-text mark and has none here.
pub(super) fn element_marks(placed: &[Placed<'_>], parts: &[PartEntry]) -> Vec<ElementMark> {
    let known = |key: &str| parts.iter().any(|entry| entry.key == key);
    let mut found: BTreeMap<(String, bool), ElementMark> = BTreeMap::new();
    for item in placed
        .iter()
        .filter(|item| item.thread.state == ThreadState::Open)
    {
        let Some(anchor) = root_anchor(item.thread) else {
            continue;
        };
        let (key, was) = if item.anchor_word() == "orphaned" {
            let (key, was) = orphan_place(anchor, item.resolved.as_ref(), &known);
            (key, Some(was))
        } else {
            match (
                &anchor.part,
                item.resolved
                    .as_ref()
                    .and_then(|placed| placed.part.as_ref()),
            ) {
                (Some(part), Some(key)) if part.whole => (key.clone(), None),
                _ => continue,
            }
        };
        found
            .entry((key.clone(), was.is_some()))
            .or_insert_with(|| ElementMark {
                key,
                threads: Vec::new(),
                was,
            })
            .threads
            .push(item.thread.id.clone());
    }
    found.into_values().collect()
}

/// "<parent label>, <label>" of the part `key`, the name a mark carries.
pub(super) fn mark_name(parts: &[PartEntry], key: &str) -> String {
    let Some(entry) = parts.iter().find(|entry| entry.key == key) else {
        return key.to_owned();
    };
    let parent = entry
        .parent
        .as_deref()
        .and_then(|parent| parts.iter().find(|other| other.key == parent));
    parent.map_or_else(
        || entry.label.clone(),
        |parent| format!("{}, {}", parent.label, entry.label),
    )
}

/// The mark `a.cm`: a link to the first open thread, its text the open count.
/// Its text is chrome, so the projection skips it.
pub(super) fn mark_html(mark: &ElementMark, name: &str) -> String {
    let n = mark.threads.len();
    let first = esc(mark.threads.first().map_or("", String::as_str));
    let key = esc(&mark.key);
    match &mark.was {
        None => format!(
            "<a class=\"cm\" href=\"#thread-{first}\" data-cm=\"{key}\" data-proj=\"skip\" \
             aria-label=\"{n} open comments on {}\">{n}</a>",
            esc(name)
        ),
        Some(was) => format!(
            "<a class=\"cm cm-orphan\" href=\"#thread-{first}\" data-cm=\"{key}\" data-proj=\"skip\" \
             aria-label=\"{n} open comments on {}, unanchored, was: {}\">unanchored \u{b7} was: {}</a>",
            esc(name),
            esc(was),
            esc(was)
        ),
    }
}

/// An element found in markup: where its start tag ends and where its end tag lies.
struct Span {
    open_end: usize,
    close: usize,
    end: usize,
    name: String,
}

/// The element whose start tag holds the attribute at `attr_at`.
fn element_at(html: &str, attr_at: usize) -> Option<Span> {
    let start = html.get(..attr_at)?.rfind('<')?;
    let tag = html.get(start + 1..)?;
    let name_len = tag.find(|c: char| c.is_whitespace() || c == '>' || c == '/')?;
    let name = tag.get(..name_len)?.to_owned();
    let open_end = start + html.get(start..)?.find('>')? + 1;
    let found = |close: usize, end: usize| Span {
        open_end,
        close,
        end,
        name: name.clone(),
    };
    if VOID.contains(&name.as_str()) {
        return Some(found(open_end, open_end));
    }
    let (mut depth, mut at) = (1_usize, open_end);
    while let Some(next) = html.get(at..)?.find('<') {
        let tag_at = at + next;
        let after = html.get(tag_at + 1..)?;
        let closing = after.starts_with('/');
        let body = if closing { after.get(1..)? } else { after };
        let tag_end = tag_at + html.get(tag_at..)?.find('>')? + 1;
        let same = body.starts_with(name.as_str())
            && body
                .get(name.len()..)?
                .starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/');
        if same && closing {
            depth -= 1;
            if depth == 0 {
                return Some(found(tag_at, tag_end));
            }
        } else if same && !html.get(tag_at..tag_end)?.ends_with("/>") {
            depth += 1;
        }
        at = tag_end;
    }
    None
}

/// Where a mark of the element `span` goes: at its end, after a heading, a
/// list or a table that is not the block's own root, and before the last
/// cell's end tag for a row.
fn insertion(html: &str, span: &Span) -> usize {
    if span.name == "tr" {
        return html
            .get(span.open_end..span.close)
            .and_then(|row| {
                ["</td>", "</th>"]
                    .iter()
                    .filter_map(|tag| row.rfind(tag))
                    .max()
            })
            .map_or(span.close, |at| span.open_end + at);
    }
    if SIBLING_AFTER.contains(&span.name.as_str()) {
        span.end
    } else {
        span.close
    }
}

/// `html` of the block `block` with `snippet` put at the end of the element of `key`;
/// unchanged when the block holds no such element.
pub(super) fn put_at_end(html: &str, key: &str, block: &str, snippet: &str) -> String {
    let path = key
        .strip_prefix(block)
        .and_then(|rest| rest.strip_prefix('/'))
        .filter(|_| !block.is_empty());
    let needles = match path {
        Some(path) => vec![format!(" data-c=\"{}\"", esc(path))],
        None => vec![
            format!(" id=\"{}\"", esc(key)),
            format!(" data-block=\"{}\"", esc(key)),
        ],
    };
    let Some(span) = needles
        .iter()
        .find_map(|needle| html.find(needle.as_str()))
        .and_then(|at| element_at(html, at))
    else {
        return html.to_owned();
    };
    let at = insertion(html, &span);
    let mut out = html.to_owned();
    out.insert_str(at, snippet);
    out
}

/// `html` with `snippet` put at the end of every `data-c-for` stop that names `key`.
pub(super) fn put_stop_marks(html: &str, key: &str, snippet: &str) -> String {
    let needle = format!(" data-c-for=\"{}\"", esc(key));
    let mut at: Vec<usize> = html
        .match_indices(&needle)
        .filter_map(|(found, _)| element_at(html, found))
        .map(|span| insertion(html, &span))
        .collect();
    at.sort_unstable();
    at.dedup();
    let mut out = html.to_owned();
    for place in at.into_iter().rev() {
        out.insert_str(place, snippet);
    }
    out
}

// --- commented lines of a code part ----------------------------------------------------

/// Kinds whose threads can sit on a line: the code parts.
const LINE_KINDS: [&str; 3] = ["code", "tree", "formats"];

/// 1-based line of the UTF-16 unit `rel` in `text`.
fn line_of(text: &str, rel: usize) -> usize {
    let (mut units, mut line) = (0, 1);
    for c in text.chars() {
        if units >= rel {
            break;
        }
        units += c.len_utf16();
        if c == '\n' {
            line += 1;
        }
    }
    line
}

/// The threads on the lines of each code part: part key, line, `(number, thread id)`.
pub(super) type Gutters = BTreeMap<String, BTreeMap<usize, Vec<(usize, String)>>>;

/// The open selection threads of each code part, by line: `(number, thread id)`.
pub(super) fn line_threads(placed: &[Placed<'_>], parts: &[PartEntry]) -> Gutters {
    let mut found = Gutters::new();
    for item in placed
        .iter()
        .filter(|item| item.thread.state == ThreadState::Open)
    {
        let (Some(anchor), Some(resolved)) = (root_anchor(item.thread), item.resolved.as_ref())
        else {
            continue;
        };
        let (Some(part), Some(key)) = (&anchor.part, &resolved.part) else {
            continue;
        };
        if part.whole
            || resolved.state == AnchorState::Orphaned
            || !LINE_KINDS.contains(&part.kind.as_str())
        {
            continue;
        }
        let Some(entry) = parts.iter().find(|entry| &entry.key == key) else {
            continue;
        };
        let Some(rel) = entry
            .offset()
            .and_then(|offset| resolved.start.checked_sub(offset))
        else {
            continue;
        };
        found
            .entry(key.clone())
            .or_default()
            .entry(line_of(&entry.text, rel as usize))
            .or_default()
            .push((item.number, item.thread.id.clone()));
    }
    found
}

/// The gutter buttons of the commented lines and the list below the code.
pub(super) fn gutter_html(lines: &BTreeMap<usize, Vec<(usize, String)>>) -> String {
    let mut out = String::from("<div class=\"cm-gutter\" data-proj=\"skip\">\n");
    let mut list = String::new();
    let mut total = 0;
    for (line, threads) in lines {
        let n = threads.len();
        total += n;
        let first = esc(threads.first().map_or("", |(_, id)| id.as_str()));
        put!(
            out,
            "<a class=\"cm cm-line\" href=\"#thread-{first}\" data-line=\"{line}\" \
             aria-label=\"{n} comments on line {line}\">{n}</a>\n"
        );
        for (number, id) in threads {
            put!(
                list,
                "<li><a href=\"#thread-{}\">Comment {number}, line {line}</a></li>\n",
                esc(id)
            );
        }
    }
    put!(
        out,
        "</div>\n<section class=\"cm-code\" data-proj=\"skip\">\n\
         <h4>Comments on this code ({total})</h4>\n<ul>\n{list}</ul>\n</section>\n"
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_goes_at_the_end_of_its_element_and_after_a_heading() {
        let html = "<p id=\"p\" data-block=\"p\">One <em>two</em></p>";
        assert_eq!(
            put_at_end(html, "p", "p", "<a/>"),
            "<p id=\"p\" data-block=\"p\">One <em>two</em><a/></p>"
        );
        let nested = "<div data-block=\"b\"><h2 id=\"h\" data-c=\"\">T</h2><ul data-c=\"ul1\"><li data-c=\"li1\">a<ul><li>b</li></ul></li></ul></div>";
        let out = put_at_end(nested, "h", "b", "<a/>");
        assert!(out.contains("<h2 id=\"h\" data-c=\"\">T</h2><a/>"), "{out}");
        let out = put_at_end(nested, "b/li1", "b", "<a/>");
        assert!(out.contains("<ul><li>b</li></ul><a/></li>"), "{out}");
        let out = put_at_end(nested, "b/ul1", "b", "<a/>");
        assert!(out.contains("</ul><a/></div>"), "after the list: {out}");
    }

    #[test]
    fn a_heading_that_is_a_block_of_its_own_gets_its_mark_after_it() {
        let html = "<h2 data-block=\"second\" id=\"second\" data-c=\"\">Second</h2>";
        assert_eq!(
            put_at_end(html, "second", "second", "<a/>"),
            "<h2 data-block=\"second\" id=\"second\" data-c=\"\">Second</h2><a/>"
        );
    }

    #[test]
    fn a_row_mark_sits_in_its_last_cell_and_a_missing_key_changes_nothing() {
        let table = "<table data-block=\"t\"><tr data-c=\"tr1\"><td>a</td><td>b</td></tr></table>";
        assert_eq!(
            put_at_end(table, "t/tr1", "t", "<a/>"),
            "<table data-block=\"t\"><tr data-c=\"tr1\"><td>a</td><td>b<a/></td></tr></table>"
        );
        assert_eq!(put_at_end(table, "t/tr9", "t", "<a/>"), table);
    }

    #[test]
    fn every_stop_naming_a_target_shows_its_mark() {
        let html = "<ul><li data-c-for=\"opt\">One</li><li data-c-for=\"other\">Two</li><li data-c-for=\"opt\">Three</li></ul>";
        assert_eq!(
            put_stop_marks(html, "opt", "<a/>"),
            "<ul><li data-c-for=\"opt\">One<a/></li><li data-c-for=\"other\">Two</li><li data-c-for=\"opt\">Three<a/></li></ul>"
        );
    }

    #[test]
    fn a_line_is_counted_in_utf16_units() {
        let code = "one\ntw\u{1F600}o\nthree";
        assert_eq!(line_of(code, 0), 1);
        assert_eq!(line_of(code, 4), 2);
        assert_eq!(line_of(code, 11), 3);
    }

    #[test]
    fn the_gutter_names_each_commented_line_and_lists_the_comments() {
        let mut lines = BTreeMap::new();
        lines.insert(7, vec![(1, "t1".to_owned()), (3, "t3".to_owned())]);
        lines.insert(9, vec![(2, "t2".to_owned())]);
        let html = gutter_html(&lines);
        assert!(
            html.contains("aria-label=\"2 comments on line 7\">2</a>"),
            "{html}"
        );
        assert!(
            html.contains("aria-label=\"1 comments on line 9\">1</a>"),
            "{html}"
        );
        assert!(
            html.contains("<h4>Comments on this code (3)</h4>"),
            "{html}"
        );
        assert!(
            html.contains("<a href=\"#thread-t3\">Comment 3, line 7</a>"),
            "{html}"
        );
    }

    fn event(id: &str, kind: CommentKind, to: Option<&str>) -> crate::console::model::CommentEvent {
        crate::console::model::CommentEvent {
            schema_version: 1,
            id: id.to_owned(),
            thread: "t1".to_owned(),
            kind,
            record: "docs/x.md".to_owned(),
            anchor: None,
            body: "hi".to_owned(),
            author: Author::Human,
            credential: crate::console::model::CommentCredential::Link,
            worktree: String::new(),
            branch: String::new(),
            created: String::new(),
            to: to.map(str::to_owned),
        }
    }

    fn composer_of(events: Vec<crate::console::model::CommentEvent>) -> String {
        let thread = Thread {
            id: "t1".to_owned(),
            record: "docs/x.md".to_owned(),
            state: ThreadState::Open,
            events,
        };
        thread_html(&Placed {
            number: 1,
            thread: &thread,
            resolved: None,
        })
    }

    #[test]
    fn the_composer_carries_the_last_receiver_the_thread_stored() {
        let html = composer_of(vec![
            event("c1", CommentKind::Comment, Some("agent-7")),
            event("c2", CommentKind::Reply, None),
        ]);
        assert!(
            html.contains("<hex-composer data-thread=\"t1\" data-to=\"agent-7\">"),
            "{html}"
        );
        let newer = composer_of(vec![
            event("c1", CommentKind::Comment, Some("agent-7")),
            event("c2", CommentKind::Reply, Some("a\"b")),
        ]);
        assert!(newer.contains(" data-to=\"a&quot;b\""), "{newer}");
        let none = composer_of(vec![event("c1", CommentKind::Comment, None)]);
        assert!(!none.contains("data-to"), "{none}");
    }
}
