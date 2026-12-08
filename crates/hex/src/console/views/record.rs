//! The common record view: header, contents, the record's blocks and its
//! threads in the margin. Every record type renders through it; typed views
//! add to it.

use crate::console::ConsoleState;
use crate::console::anchor::{PartEntry, RECORD_TOP, index, resolve_indexed};
use crate::console::comments::render_indexed;
use crate::console::error::Error;
use crate::console::model::{AnchorState, ThreadState};
use crate::console::records::ViewModel;
use crate::console::render::{Heading, RenderCtx};

use super::shell::{esc, needs_phrase};
use super::threads::{
    ElementMark, Gutters, Placed, block_of, element_marks, gutter_html, line_threads, mark,
    mark_html, mark_name, orphan_note, put_at_end, put_stop_marks, thread_html,
};
use super::typed::{self, Typed};

/// A control element whose `data-key` the morph uses to keep focus.
const CONTROLS: [&str; 3] = ["hex-button", "hex-choice", "hex-decision"];

/// One block as the page and `record.changed` carry it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PageBlock {
    /// The `data-block` key.
    pub(super) key: String,
    /// The block's whole outer element.
    pub(super) html: String,
}

/// A record ready to be laid out.
pub(super) struct Built {
    pub(super) model: ViewModel,
    pub(super) title: String,
    pub(super) blocks: Vec<PageBlock>,
    pub(super) headings: Vec<Heading>,
    /// The open threads that are placed, numbered.
    pub(super) margin: String,
    /// How many threads each of the panel's groups holds: open, unanchored, resolved.
    pub(super) counts: (usize, usize, usize),
    /// The open threads that lost their anchor, each with the line of what it was on.
    pub(super) orphans: String,
    /// The resolved threads.
    pub(super) closed: String,
    /// The marks the record top shows: orphans that lost every target.
    pub(super) top: Vec<ElementMark>,
    /// The comment targets of this revision.
    pub(super) parts: Vec<PartEntry>,
    /// The newest comment event id, the revision of the `comments` topic.
    pub(super) comments_rev: String,
    /// What the record's type adds to the header.
    pub(super) typed: Typed,
    /// Each thread's state and where its anchor sits in this revision.
    pub(super) places: Vec<ThreadPlace>,
}

/// One thread's state and anchor placement in a built record.
pub(super) struct ThreadPlace {
    pub(super) thread: String,
    pub(super) state: ThreadState,
    pub(super) anchor: Option<AnchorState>,
}

/// Reads and renders the record at `path` with its comment marks.
///
/// # Errors
/// `not_found` for a missing record, `policy` for a forbidden path.
pub(super) fn build(state: &ConsoleState, path: &str) -> Result<Built, Error> {
    let model = state.records.view_model(path)?;
    let ctx = RenderCtx::new(path).with_root(&state.config.worktree);
    let rendered = render_indexed(&model.source, &ctx);
    let threads = state.comments.threads(path).unwrap_or_else(|error| {
        tracing::warn!(%error, path, "the comments could not be read; the page shows none");
        Vec::new()
    });
    let indexed = index(&rendered, &model.rev);
    let placed: Vec<Placed<'_>> = threads
        .iter()
        .enumerate()
        .map(|(index, thread)| Placed {
            number: index + 1,
            thread,
            resolved: thread
                .events
                .iter()
                .find_map(|event| event.anchor.as_ref())
                .map(|anchor| resolve_indexed(anchor, &indexed)),
        })
        .collect();
    let marks = element_marks(&placed, &indexed.parts);
    let gutters = line_threads(&placed, &indexed.parts);
    let mut blocks: Vec<PageBlock> = rendered
        .blocks
        .iter()
        .map(|block| {
            let mut html = block.html.clone();
            for thread in placed
                .iter()
                .filter(|t| block_of(t) == Some(block.key.as_str()))
            {
                html = mark(&html, thread);
            }
            html = with_element_marks(html, &block.key, &indexed.parts, &marks, &gutters);
            PageBlock {
                key: block.key.clone(),
                html: add_keys(&demote_h1(&html), &block.key),
            }
        })
        .collect();
    // After the comment marks: they are placed by the renderer's text offsets.
    let typed = typed::apply(state, &model, &rendered.headings, &mut blocks);
    let title = rendered
        .headings
        .iter()
        .find(|heading| heading.level == 1)
        .map_or_else(|| file_stem(path), |heading| heading.text.clone());
    let comments_rev = threads
        .iter()
        .flat_map(|thread| &thread.events)
        .map(|event| event.id.as_str())
        .max()
        .unwrap_or_default()
        .to_owned();
    let positions = placed
        .iter()
        .map(|p| ThreadPlace {
            thread: p.thread.id.clone(),
            state: p.thread.state,
            anchor: p.resolved.as_ref().map(|resolved| resolved.state),
        })
        .collect();
    let top: Vec<ElementMark> = marks
        .into_iter()
        .filter(|found| found.key == RECORD_TOP)
        .collect();
    let (margin, orphans, closed, counts) = panel_groups(&placed, &indexed.parts);
    Ok(Built {
        places: positions,
        title,
        blocks,
        headings: rendered.headings,
        margin,
        counts,
        orphans,
        closed,
        top,
        parts: indexed.parts,
        comments_rev,
        typed,
        model,
    })
}

/// `html` of block `block` with the marks and gutters of the targets it holds.
/// They carry no record text, so they go after the in-text marks.
fn with_element_marks(
    mut html: String,
    block: &str,
    parts: &[PartEntry],
    marks: &[ElementMark],
    gutters: &Gutters,
) -> String {
    for found in marks {
        let home = parts.iter().find(|entry| entry.key == found.key);
        let owner = home.map_or(found.key.as_str(), |entry| entry.block.as_str());
        if owner != block {
            continue;
        }
        let snippet = mark_html(found, &mark_name(parts, &found.key));
        html = put_stop_marks(&html, &found.key, &snippet);
        html = put_at_end(&html, &found.key, block, &snippet);
    }
    for (key, lines) in gutters {
        if parts
            .iter()
            .any(|entry| &entry.key == key && entry.block == block)
        {
            html = put_at_end(&html, key, block, &gutter_html(lines));
        }
    }
    html
}

/// The panel's three groups as markup, and how many threads each holds:
/// open and placed, open and unanchored, resolved.
fn panel_groups(
    placed: &[Placed<'_>],
    parts: &[PartEntry],
) -> (String, String, String, (usize, usize, usize)) {
    let unanchored = |item: &Placed<'_>| {
        item.thread.state == ThreadState::Open && item.anchor_word() == "orphaned"
    };
    let resolved = |item: &Placed<'_>| item.thread.state == ThreadState::Resolved;
    let group = |keep: &dyn Fn(&Placed<'_>) -> bool, note: bool| -> (String, usize) {
        let mut out = String::new();
        let mut n = 0;
        for item in placed.iter().filter(|item| keep(item)) {
            if note {
                out.push_str(&orphan_note(item, parts));
            }
            out.push_str(&thread_html(item));
            n += 1;
        }
        (out, n)
    };
    let (open, open_n) = group(&|item| !unanchored(item) && !resolved(item), false);
    let (orphans, orphan_n) = group(&unanchored, true);
    let (closed, closed_n) = group(&resolved, false);
    (open, orphans, closed, (open_n, orphan_n, closed_n))
}

fn file_stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map_or_else(
        || path.to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

/// The page has one `h1`, the header's; a record's own `h1` becomes an `h2`.
/// Record text never writes a raw tag, so the two spellings are the renderer's.
pub(super) fn demote_h1(html: &str) -> String {
    html.replace("<h1 ", "<h2 ")
        .replace("<h1>", "<h2>")
        .replace("</h1>", "</h2>")
}

/// Adds `data-key` to every control element: its id, else its `ref`, else
/// the key of the block that holds it.
pub(super) fn add_keys(html: &str, block: &str) -> String {
    let mut out = html.to_owned();
    for element in CONTROLS {
        let needle = format!("<{element}");
        let mut from = 0;
        while let Some(found) = out.get(from..).and_then(|rest| rest.find(&needle)) {
            let at = from + found + needle.len();
            let Some(tag_end) = out.get(at..).and_then(|rest| rest.find('>')) else {
                break;
            };
            let tag = out.get(at..at + tag_end).unwrap_or_default();
            let boundary = tag.is_empty() || tag.starts_with(' ') || tag.starts_with('/');
            if boundary && !tag.contains(" data-key=\"") {
                let key = attribute(tag, "id")
                    .or_else(|| attribute(tag, "ref"))
                    .unwrap_or_else(|| esc(block));
                let insert = format!(" data-key=\"{key}\"");
                out.insert_str(at, &insert);
                from = at + insert.len();
            } else {
                from = at;
            }
        }
    }
    out
}

/// The escaped value of attribute `name` inside the tag text `tag`.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, after) = tag.split_once(&format!(" {name}=\""))?;
    after.split_once('"').map(|(value, _)| value.to_owned())
}

/// The status pill of a record the common view cannot say more about.
fn status_pill(model: &ViewModel) -> String {
    let label = if model.detected.unexpected_location {
        "unexpected location"
    } else if model.detected.untyped {
        "untyped"
    } else {
        return String::new();
    };
    format!(" <hex-pill state=\"info\" data-s=\"info\">{label}</hex-pill>")
}

fn type_word(model: &ViewModel) -> &'static str {
    use crate::console::model::RecordType as T;
    match model.detected.record_type {
        T::Plan => "plan",
        T::Adr => "adr",
        T::Discussion => "discussion",
        T::Goal => "goal",
        T::Research => "research",
        T::Spec => "spec",
        T::Review => "review",
        T::Generic => "record",
    }
}

/// `hex-record-header`: breadcrumb, title as the page's `h1`, type chip,
/// status pill, date and the readouts.
pub(super) fn header(built: &Built, updated: &str, needs: usize) -> String {
    let path = esc(&built.model.path);
    let title = esc(&built.title);
    let date = if updated.is_empty() {
        String::new()
    } else {
        format!(" <span>Updated {}</span>", esc(updated))
    };
    let top_name = mark_name(&built.parts, RECORD_TOP);
    let top_marks: String = built
        .top
        .iter()
        .map(|found| mark_html(found, &top_name))
        .collect();
    format!(
        "<hex-record-header id=\"record-header\" data-path=\"{path}\">\n\
         <nav aria-label=\"Breadcrumb\">\n<ol>\n<li><a href=\"/\">Home</a></li>\n\
         <li aria-current=\"page\">{title}</li>\n</ol>\n</nav>\n\
         <h1 id=\"{RECORD_TOP}\" data-c=\"\">{title}{top_marks}</h1>\n\
         <p><span class=\"chip\">{}</span>{}{}{date}</p>\n<dl>\n\
         <dt>Needs you</dt><dd data-readout=\"needs-you\"><a class=\"chip chip-ask\" href=\"/inbox\">{}</a></dd>\n\
         {}</dl>\n</hex-record-header>\n",
        type_word(&built.model),
        status_pill(&built.model),
        built.typed.pills,
        needs_phrase(needs),
        built.typed.facts,
    )
}

/// The contents list, empty when the record has under two headings besides its title.
pub(super) fn contents(headings: &[Heading]) -> String {
    let entries: Vec<&Heading> = headings
        .iter()
        .filter(|heading| heading.level > 1)
        .collect();
    if entries.len() < 2 {
        return String::new();
    }
    let mut out = String::from("<nav aria-label=\"Contents\">\n<ol>\n");
    for heading in entries {
        put!(
            out,
            "<li data-level=\"{}\"><a href=\"#{}\">{}</a></li>\n",
            heading.level,
            esc(&heading.id),
            esc(&heading.text)
        );
    }
    out.push_str("</ol>\n</nav>\n");
    out
}

/// The record element: header, contents and blocks, subscribed to the
/// `record` topic.
pub(super) fn article(built: &Built, updated: &str, needs: usize) -> String {
    let path = esc(&built.model.path);
    let mut out = format!(
        "<article id=\"record\" data-path=\"{path}\" data-topic=\"record\" data-key=\"{path}\" \
         data-rev=\"{}\">\n{}{}",
        esc(&built.model.rev),
        header(built, updated, needs),
        contents(&built.headings),
    );
    for block in &built.blocks {
        out.push_str(&block.html);
        out.push('\n');
    }
    out.push_str("</article>\n");
    out
}

/// Where a page puts its `hex-composer`. `page` replaces it with
/// [`super::shell::composer`], which lists the sessions this clone has.
pub(super) const COMPOSER: &str = "<!--hex-composer-->\n";

/// The templates the client clones for a live `comment` event: a message in
/// a thread, and a whole thread for a comment on a thread the page lacks.
/// The gallery's `comments.html` carries the same two.
pub(super) const TEMPLATES: &str = "<template data-template=\"thread-message\"><li data-author=\"human\"><strong data-field=\"author\"></strong> <span data-field=\"text\"></span></li></template>\n\
<template data-template=\"thread\"><hex-thread role=\"group\" tabindex=\"-1\" data-s=\"open\" data-anchor=\"anchored\">\n\
<div class=\"head\"><span class=\"num\" aria-hidden=\"true\"></span><h4></h4><span class=\"pill\" data-s=\"open\" data-field=\"state\">open</span></div>\n\
<blockquote></blockquote>\n<ol></ol>\n\
<hex-composer>\n<form data-act=\"comment.reply\">\n<label></label>\n\
<textarea name=\"body\" maxlength=\"4000\"></textarea>\n\
<p data-field=\"notice\" role=\"alert\" hidden></p>\n\
<div class=\"actions\"><button type=\"submit\" class=\"btn btn-p\">Send <kbd>Ctrl</kbd> + <kbd>Enter</kbd></button></div>\n\
</form>\n</hex-composer>\n<div class=\"actions\">\n\
<button type=\"button\" class=\"btn btn-g\" data-act=\"thread.resolve\"></button>\n\
<button type=\"button\" class=\"btn btn-g\" data-act=\"thread.reopen\" hidden></button>\n\
</div>\n</hex-thread></template>\n";

/// The comments panel: open threads, the ones that lost their anchor, and
/// the resolved ones folded away. The open group is the `comments` topic's
/// subscriber, so a live comment lands in it.
pub(super) fn margin(built: &Built) -> String {
    let path = esc(&built.model.path);
    let rev = if built.comments_rev.is_empty() {
        String::new()
    } else {
        format!(" data-rev=\"{}\"", esc(&built.comments_rev))
    };
    let (open, orphans, closed) = built.counts;
    let mut out = format!(
        "<section id=\"comments\" aria-labelledby=\"comments-h\" data-c-skip>\n\
         <h2 id=\"comments-h\">Comments</h2>\n\
         <h3 id=\"comments-open-h\">Open ({open})</h3>\n\
         <aside id=\"margin\" aria-labelledby=\"comments-open-h\" data-path=\"{path}\" \
         data-topic=\"comments\" data-key=\"{path}\"{rev}>\n{}</aside>\n",
        built.margin
    );
    put!(
        out,
        "<h3 id=\"comments-orphans-h\">Unanchored ({orphans})</h3>\n\
         <div id=\"comments-orphans\" role=\"group\" aria-labelledby=\"comments-orphans-h\">\n{}</div>\n\
         <details id=\"comments-resolved\">\n<summary>Resolved ({closed})</summary>\n{}</details>\n\
         </section>\n",
        built.orphans,
        built.closed
    );
    out
}
