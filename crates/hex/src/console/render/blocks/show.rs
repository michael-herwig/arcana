//! The `formats` element (C-3431), as a container and as the `formats=`
//! attribute of a fence: the source first, then each listed format written
//! from it with every loss stated in that panel.

use comrak::nodes::{Node, NodeValue};
use hex_ui::Directive;

use super::super::super::model::{Finding, Severity};
use super::super::code::authored_id;
use super::super::directive;
use super::super::ids::TargetKind;
use super::super::walk::{Walk, element_attrs, error_html, esc, put, value_of};
use super::formats::{self, Format};
use super::{lines_of, tabs};

const DEFAULT_SHOW: &str = "json,toml,yaml";

/// What one `formats` element shows.
struct Request<'a, 'n> {
    /// The source fence: line keys and targets of every panel derive from it.
    node: Node<'n>,
    /// The host's id (`x-<id>`), when it has one.
    host: Option<String>,
    attrs: String,
    label: Option<&'a str>,
    lines: (usize, usize),
    format: Format,
    text: &'a str,
    show: Vec<Format>,
    /// The format shown first; `None` is the source.
    first: Option<Format>,
}

/// The container form: the body's one fence is the source.
pub(super) fn container(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) {
    let source = node.children().find_map(|child| match &child.data().value {
        NodeValue::CodeBlock(cb) if cb.fenced => Some((child, cb.clone())),
        _ => None,
    });
    let format = source.as_ref().and_then(|(_, cb)| fence_format(&cb.info));
    let show = formats::parse_show(value_of(pairs, "show").unwrap_or(DEFAULT_SHOW));
    let (Some((fence_node, cb)), Some(format), Some(show)) = (source, format, show) else {
        return walk.children(node, out);
    };
    let first = value_of(pairs, "default").and_then(Format::from_lang);
    let request = Request {
        node: fence_node,
        host: authored_id(pairs),
        attrs: format!("<{}{}", def.element, element_attrs(def, pairs, &["label"])),
        label: value_of(pairs, "label"),
        lines: lines_of(node),
        format,
        text: &cb.literal,
        show,
        first,
    };
    render(walk, &request, out);
}

/// The fence form. False when the fence is no `formats` source and the walker
/// writes it as code.
pub(super) fn fence(walk: &mut Walk<'_>, node: Node<'_>, out: &mut String) -> bool {
    let NodeValue::CodeBlock(cb) = &node.data().value else {
        return false;
    };
    let Ok((lang, attrs)) = directive::parse_info(&cb.info) else {
        return false;
    };
    let Some(list) = value_of(&attrs.pairs, "formats") else {
        return false;
    };
    let line = u32::try_from(node.data().sourcepos.start.line).unwrap_or(u32::MAX);
    let mut refused = false;
    let own =
        |f: &&Finding| f.line == line && f.directive == "formats" && f.severity == Severity::Error;
    for finding in walk.findings.iter().filter(own) {
        refused = true;
        let shown = format!("```{}", cb.info);
        error_html(out, line, &shown, &finding.message);
    }
    let format = lang.and_then(Format::from_lang);
    let (Some(format), Some(show), false) = (format, formats::parse_show(list), refused) else {
        return refused;
    };
    let request = Request {
        node,
        host: authored_id(&attrs.pairs),
        attrs: match authored_id(&attrs.pairs) {
            Some(id) => format!("<hex-formats id=\"{}\"", esc(&id)),
            None => "<hex-formats".to_owned(),
        },
        label: value_of(&attrs.pairs, "title"),
        lines: lines_of(node),
        format,
        text: &cb.literal,
        show,
        first: None,
    };
    render(walk, &request, out);
    true
}

fn fence_format(info: &str) -> Option<Format> {
    let (lang, _) = directive::parse_info(info).ok()?;
    lang.and_then(Format::from_lang)
}

struct Item {
    format: Format,
    mark: String,
    text: String,
    notes: Vec<String>,
}

/// A fence literal ends each line with a newline, the last one too: the projection counts it.
fn lined(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_owned()
    } else {
        format!("{text}\n")
    }
}

fn render(walk: &mut Walk<'_>, request: &Request<'_, '_>, out: &mut String) {
    let Ok(source) = formats::read(request.format, request.text) else {
        // The finding of the lint replaces the element; this keeps the text visible.
        walk.code_block(
            request.node,
            request.format.word(),
            &lined(request.text),
            out,
        );
        return;
    };
    let mut items = vec![Item {
        format: request.format,
        mark: "source".to_owned(),
        text: request.text.trim_end().to_owned(),
        notes: Vec::new(),
    }];
    let mut omitted = Vec::new();
    for format in request.show.iter().filter(|f| **f != request.format) {
        match formats::write(&source, *format) {
            Ok(written) => items.push(Item {
                format: *format,
                mark: format!("derived from {}", request.format.upper()),
                text: written.text.trim_end().to_owned(),
                notes: written.notes,
            }),
            Err(why) => omitted.push(why),
        }
    }
    let selected = request
        .first
        .and_then(|first| items.iter().position(|item| item.format == first))
        .unwrap_or(0);
    let name = request.label.unwrap_or("Formats");
    if let Some(host) = &request.host {
        walk.targets.reserve(host);
    }
    let target = walk.target_at(
        request.lines,
        TargetKind::Formats,
        request.host.as_deref(),
        "",
        name,
    );
    let host = request.host.clone().unwrap_or_else(|| "formats".to_owned());
    let titles: Vec<String> = items.iter().map(|i| i.format.upper().to_owned()).collect();
    put!(out, "{}{target}>", request.attrs);
    let outer = request
        .host
        .as_ref()
        .map(|id| std::mem::replace(&mut walk.base, id.clone()));
    let list = tabs::list(walk, &host, request.label, &titles, selected, request.lines);
    out.push_str(&list.html);
    for (at, item) in items.iter().enumerate() {
        out.push_str(&list.open(at, item.format.upper()));
        put!(out, "<p class=\"fmt-mark\">{}</p>", esc(&item.mark));
        walk.texts.push(item.mark.clone());
        if !item.notes.is_empty() {
            out.push_str("<ul class=\"fmt-notes\">");
            for note in &item.notes {
                walk.texts.push(note.clone());
                put!(out, "<li>{}</li>", esc(note));
            }
            out.push_str("</ul>");
        }
        walk.code.panel = true;
        walk.code_block(request.node, item.format.word(), &lined(&item.text), out);
        walk.code.panel = false;
        out.push_str("</div>");
    }
    for why in &omitted {
        walk.texts.push(why.clone());
        put!(out, "<p class=\"fmt-omitted\">{}</p>", esc(why));
    }
    out.push_str("</hex-formats>");
    if let Some(outer) = outer {
        walk.base = outer;
    }
}
