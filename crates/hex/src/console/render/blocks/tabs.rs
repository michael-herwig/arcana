//! The `tabs` container (C-3430) and the tab list `formats` shares: every
//! panel shows stacked without script, and the tabs part hides the others.

use comrak::nodes::{Node, NodeValue};
use hex_ui::Directive;

use super::super::code::authored_id;
use super::super::directive::{self, heading_id};
use super::super::ids::TargetKind;
use super::super::walk::{Walk, element_attrs, esc, put, value_of};
use super::lines_of;

/// One panel of a `tabs` container: its name and the blocks it shows.
pub(in crate::console::render) struct Panel<'a> {
    pub(in crate::console::render) title: String,
    pub(in crate::console::render) nodes: Vec<Node<'a>>,
}

/// The blocks before the first panel, and the panels. Direct `###` sections
/// are the panels when there are any, else each direct fence.
pub(in crate::console::render) fn panels<'a>(node: Node<'a>) -> (Vec<Node<'a>>, Vec<Panel<'a>>) {
    let is_h3 = |n: &Node<'_>| matches!(&n.data().value, NodeValue::Heading(h) if h.level == 3);
    if node.children().any(|c| is_h3(&c)) {
        let (mut lead, mut panels) = (Vec::new(), Vec::<Panel<'a>>::new());
        for child in node.children() {
            if is_h3(&child) {
                panels.push(Panel {
                    title: heading_title(child),
                    nodes: Vec::new(),
                });
            } else if let Some(last) = panels.last_mut() {
                last.nodes.push(child);
            } else {
                lead.push(child);
            }
        }
        return (lead, panels);
    }
    let (mut lead, mut panels) = (Vec::new(), Vec::new());
    for child in node.children() {
        if matches!(&child.data().value, NodeValue::CodeBlock(cb) if cb.fenced) {
            let title = fence_title(child, panels.len() + 1);
            panels.push(Panel {
                title,
                nodes: vec![child],
            });
        } else {
            lead.push(child);
        }
    }
    (lead, panels)
}

/// A fence's `title`, else its language, else `Panel <n>`.
pub(in crate::console::render) fn fence_title(node: Node<'_>, n: usize) -> String {
    let NodeValue::CodeBlock(cb) = &node.data().value else {
        return format!("Panel {n}");
    };
    let parsed = directive::parse_info(&cb.info).ok();
    let title = parsed
        .as_ref()
        .and_then(|(_, attrs)| value_of(&attrs.pairs, "title"))
        .filter(|t| !t.trim().is_empty());
    let lang = parsed.as_ref().and_then(|(lang, _)| *lang);
    title
        .or(lang)
        .map_or_else(|| format!("Panel {n}"), str::to_owned)
}

fn heading_title(node: Node<'_>) -> String {
    let mut text = String::new();
    for child in node.descendants().skip(1) {
        match &child.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(c) => text.push_str(&c.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push(' '),
            _ => {}
        }
    }
    match heading_id(&text) {
        Some(_) => text
            .rfind("{#")
            .and_then(|cut| text.get(..cut))
            .unwrap_or(&text)
            .trim()
            .to_owned(),
        None => text.trim().to_owned(),
    }
}

/// The tab list, led by the host's own target. `host` is the host's id
/// (`x-<id>`); the returned ids are the panels' ids in order.
pub(super) struct List {
    pub(super) html: String,
    pub(super) panel_ids: Vec<String>,
    tab_ids: Vec<String>,
}

pub(super) fn list(
    walk: &mut Walk<'_>,
    host: &str,
    label: Option<&str>,
    titles: &[String],
    selected: usize,
    lines: (usize, usize),
) -> List {
    let mut html = String::new();
    let aria = label.map_or_else(String::new, |l| format!(" aria-label=\"{}\"", esc(l)));
    put!(html, "<div role=\"tablist\" hidden{aria}>");
    let (mut panel_ids, mut tab_ids) = (Vec::new(), Vec::new());
    for (at, title) in titles.iter().enumerate() {
        let n = at + 1;
        let tab_id = walk.claim(format!("{host}-tab{n}"));
        let panel_id = walk.claim(format!("{host}-panel{n}"));
        let target = walk.target_at(lines, TargetKind::Tab, None, &format!("tab{n}"), title);
        let on = at == selected;
        put!(
            html,
            "<button type=\"button\" role=\"tab\" id=\"{}\" aria-controls=\"{}\" \
             aria-selected=\"{on}\" tabindex=\"{}\" data-act=\"tab\"{target}>{}</button>",
            esc(&tab_id),
            esc(&panel_id),
            if on { 0 } else { -1 },
            esc(title)
        );
        walk.texts.push(title.clone());
        panel_ids.push(panel_id);
        tab_ids.push(tab_id);
    }
    html.push_str("</div>");
    List {
        html,
        panel_ids,
        tab_ids,
    }
}

impl List {
    /// The opening of panel `at`, with the title shown while script is off.
    pub(super) fn open(&self, at: usize, title: &str) -> String {
        let (Some(panel), Some(tab)) = (self.panel_ids.get(at), self.tab_ids.get(at)) else {
            return String::new();
        };
        format!(
            "<div role=\"tabpanel\" id=\"{}\" aria-labelledby=\"{}\">\
             <h4 class=\"tab-title\" data-proj=\"skip\">{}</h4>",
            esc(panel),
            esc(tab),
            esc(title)
        )
    }
}

/// The `tabs` element.
pub(super) fn render(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) {
    let (lead, panels) = panels(node);
    let host = authored_id(pairs);
    let lines = lines_of(node);
    let label = value_of(pairs, "label");
    let name = label.unwrap_or("Tabs");
    let target = walk.target_at(lines, TargetKind::Tabs, host.as_deref(), "", name);
    let host = host.unwrap_or_else(|| "tabs".to_owned());
    put!(
        out,
        "<{}{}{target}>",
        def.element,
        element_attrs(def, pairs, &["label"])
    );
    for block in lead {
        walk.block(block, out);
    }
    let titles: Vec<String> = panels.iter().map(|p| p.title.clone()).collect();
    let tabs = list(walk, &host, label, &titles, 0, lines);
    out.push_str(&tabs.html);
    for (at, panel) in panels.iter().enumerate() {
        out.push_str(&tabs.open(at, &panel.title));
        for block in &panel.nodes {
            walk.block(block, out);
        }
        out.push_str("</div>");
    }
    put!(out, "</{}>", def.element);
}
