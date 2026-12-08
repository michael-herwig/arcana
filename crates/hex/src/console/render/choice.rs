//! The `choice` container and its `option`s: one fieldset form, one radio or
//! checkbox row per option, and each option's facets and previews.

use std::time::{Duration, Instant};

use comrak::nodes::{Node, NodeValue};
use hex_ui::Directive;

use super::super::anchor::projection;
use super::blocks::{compare, weights};
use super::directive;
use super::ids::{self, TargetKind, target_for};
use super::tradeoffs::{self, Lead};
use super::walk::{Walk, element_attrs, esc, put, value_of};
use super::{Chosen, OptionRef, chosen_option, resolve_chosen};

/// An open `choice` container: its element id and the options so far.
pub(super) struct Choice {
    pub(super) id: String,
    pub(super) count: usize,
    opts: Vec<Opt>,
    /// The first choice under an ADR's `## Considered Options`: its options
    /// with no authored id are anchored `option-<n>`.
    numbered: bool,
}

impl Choice {
    fn new(id: &str, numbered: bool) -> Self {
        Self {
            id: id.to_owned(),
            count: 0,
            opts: Vec::new(),
            numbered,
        }
    }
}

/// True when the container opening at 1-based `line` is the first choice
/// under a `## Considered Options` heading.
fn first_under_considered(lines: &[&str], line: usize) -> bool {
    let (mut fenced, mut inside, mut seen) = (false, false, false);
    for text in lines.iter().take(line.saturating_sub(1)) {
        let text = text.trim_start();
        if text.starts_with("```") || text.starts_with("~~~") {
            fenced = !fenced;
        } else if fenced {
            // Source inside a fence is no heading and no choice.
        } else if let Some(title) = text.strip_prefix("## ") {
            let title = title.trim().to_ascii_lowercase();
            inside = title == "considered options" || title == "options considered";
            seen = false;
        } else if inside && text.starts_with("::::choice") {
            seen = true;
        }
    }
    inside && !seen
}

/// One option as the explorer needs it: the parts of its list row and its panel.
struct Opt {
    value: String,
    title: String,
    number: usize,
    recommended: bool,
    /// The element's opening tag up to its attributes, without the closing `>`.
    open: String,
    element: String,
    effort: Option<String>,
    door: Option<String>,
    /// The anchor id of the row.
    anchor: String,
    /// The target key of the option, when it is a valid target.
    key: Option<String>,
    summary: String,
    summary_id: Option<String>,
    /// The panel's inner html and its `data-c` attribute.
    panel: String,
    target: String,
    /// The language and text of the one preview fence, when there is exactly one.
    single: Option<(String, String)>,
}

/// Which options the record's `**Chosen Option:**` line names, by index.
fn answered_options(lines: &[&str], opts: &[Opt]) -> Vec<usize> {
    let named = lines.iter().any(|line| {
        line.trim()
            .trim_start_matches('*')
            .to_ascii_lowercase()
            .starts_with("chosen option")
    });
    let source = lines.join("\n");
    let Some(value) = named.then(|| chosen_option(&source)).flatten() else {
        return Vec::new();
    };
    let refs: Vec<OptionRef> = opts
        .iter()
        .map(|o| OptionRef {
            value: o.value.clone(),
            id: o.anchor.clone(),
            label: o.title.clone(),
            number: u32::try_from(o.number).ok(),
        })
        .collect();
    resolve_chosen(&value, &refs)
        .into_iter()
        .filter_map(|c| match c {
            Chosen::Option(at) => Some(at),
            Chosen::Unresolved(_) => None,
        })
        .collect()
}

/// The facet groups after the previews, in panel order.
const GROUPS: [(&str, &str, &[Lead]); 5] = [
    ("pro", "Gains", &[Lead::Pro]),
    ("con", "Costs", &[Lead::Con, Lead::Cost]),
    ("risk", "Risks", &[Lead::Risk]),
    ("neutral", "Neutral", &[Lead::Neutral]),
    ("then", "If chosen", &[Lead::Consequence]),
];

/// One facet item of an option, rendered.
struct Facet {
    lead: Lead,
    html: String,
}

/// An option body split into its summary, facets, previews and prose.
#[derive(Default)]
struct Body<'a> {
    summary: Option<Node<'a>>,
    facets: Vec<(Lead, Node<'a>)>,
    previews: Vec<Node<'a>>,
    prose: Vec<Node<'a>>,
}

/// The `[label]` after a container's name on its opener line, unescaped.
pub(super) fn bracket_label(opener: &str) -> Option<String> {
    let rest = opener.trim_start().trim_start_matches(':');
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '-');
    let inner = rest.strip_prefix('[')?;
    let (mut depth, mut escaped, mut label) = (1_u32, false, String::new());
    for c in inner.chars() {
        match (escaped, c) {
            (true, _) => {
                escaped = false;
                label.push(c);
            }
            (false, '\\') => escaped = true,
            (false, '[') => {
                depth += 1;
                label.push(c);
            }
            (false, ']') => {
                depth -= 1;
                if depth == 0 {
                    return Some(label);
                }
                label.push(c);
            }
            _ => label.push(c),
        }
    }
    None
}

/// The label of a container: its `label` attribute, else its `[label]`;
/// `None` when blank.
pub(super) fn authored_label(
    lines: &[&str],
    node: Node<'_>,
    pairs: &[(String, String)],
) -> Option<String> {
    let line = node.data().sourcepos.start.line.checked_sub(1);
    value_of(pairs, "label")
        .map(str::to_owned)
        .or_else(|| {
            line.and_then(|at| lines.get(at))
                .and_then(|l| bracket_label(l))
        })
        .filter(|l| !l.trim().is_empty())
}

/// Whether `node` is a preview: a fence, or a `compare`, `formats` or `tabs`.
pub(super) fn is_preview(node: Node<'_>, lines: &[&str]) -> bool {
    match &node.data().value {
        NodeValue::CodeBlock(cb) => cb.fenced && !cb.info.trim().starts_with("hex-"),
        NodeValue::BlockDirective(_) => directive::found_at(node, lines)
            .is_some_and(|f| matches!(f.name.as_str(), "compare" | "formats" | "tabs")),
        _ => false,
    }
}

fn split<'a>(node: Node<'a>, lines: &[&str]) -> Body<'a> {
    let mut body = Body::default();
    for (at, child) in node.children().enumerate() {
        if at == 0 && matches!(child.data().value, NodeValue::Paragraph) {
            body.summary = Some(child);
        } else if tradeoffs::is_facet_list(child) {
            for item in child.children() {
                if let Some(lead) = tradeoffs::lead_of(item) {
                    body.facets.push((lead, item));
                }
            }
        } else if is_preview(child, lines) {
            body.previews.push(child);
        } else {
            body.prose.push(child);
        }
    }
    body
}

/// Options a Compare table shows side by side; past it the table keeps two.
const MAX_COLUMNS: usize = 5;

/// The element id of the first `matrix` directive whose `for` names `choice`;
/// `None` when no matrix names it or the matrix has no authored id.
fn matrix_id(root: Node<'_>, lines: &[&str], choice: &str) -> Option<String> {
    root.descendants().find_map(|node| {
        let found = directive::found_at(node, lines).filter(|f| f.name == "matrix")?;
        let pairs = found.attrs.ok()?.pairs;
        (value_of(&pairs, "for") == Some(choice))
            .then(|| value_of(&pairs, "id").map(|id| format!("x-{id}")))
            .flatten()
    })
}

impl Walk<'_> {
    pub(super) fn choice(
        &mut self,
        node: Node<'_>,
        def: &Directive,
        pairs: &[(String, String)],
        id: Option<&str>,
        out: &mut String,
    ) {
        let multiple = value_of(pairs, "multiple") == Some("true");
        let name = id.unwrap_or("choice");
        let (texts_from, html_from) = (self.texts.len(), out.len());
        let numbered = first_under_considered(&self.lines, node.data().sourcepos.start.line);
        let previous = self.choice.replace(Choice::new(name, numbered));
        let authored = authored_label(&self.lines, node, pairs);
        // The container is a target before its options, so they sit under it in the index.
        let target = self.target(
            node,
            TargetKind::Choice,
            "choice",
            id,
            authored.as_deref().unwrap_or("Choice"),
        );
        let (mut legend, mut body) = (authored.as_deref().map(esc), String::new());
        for (index, child) in node.children().enumerate() {
            if index == 0 && legend.is_none() && matches!(child.data().value, NodeValue::Paragraph)
            {
                let mut text = String::new();
                self.inlines(child, &mut text);
                legend = Some(text);
            } else {
                self.block(child, &mut body);
            }
        }
        let opts = self.choice.take().map_or_default(|c| c.opts);
        self.choice = previous;
        let legend = legend.unwrap_or_else(|| "Choose an option".to_owned());
        let answered = answered_options(&self.lines.clone(), &opts);
        let totals = match value_of(pairs, "id") {
            Some(raw) if !opts.is_empty() => {
                let source = self.lines.join("\n");
                let root = node.ancestors().last().unwrap_or(node);
                weights::totals_for_choice(root, &source, raw)
            }
            _ => Vec::new(),
        };
        // Past 5 options the table keeps two columns, so Compare links the matrix that names this choice.
        let matrix = match value_of(pairs, "id") {
            Some(raw) if opts.len() > MAX_COLUMNS => {
                let root = node.ancestors().last().unwrap_or(node);
                matrix_id(root, &self.lines, raw)
                    .map_or_default(|id| format!(" data-matrix=\"{}\"", esc(&id)))
            }
            _ => String::new(),
        };
        let submit = value_of(pairs, "submit");
        let view = Explorer {
            name,
            multiple,
            legend: &legend,
            submit,
            other: value_of(pairs, "other") != Some("false"),
            opts: &opts,
            answered: &answered,
            totals: &totals,
        };
        let explorer = self.explorer(&view);
        let state = if answered.is_empty() {
            ""
        } else {
            " data-s=\"answered\""
        };
        put!(
            out,
            "<{el}{attrs}{matrix}{target}{state}>{body}<form data-act=\"choose\"><fieldset><legend>{legend}\
             </legend>{explorer}</fieldset></form></{el}>",
            el = def.element,
            attrs = element_attrs(def, pairs, &["submit"]),
        );
        // The explorer draws the options in a different order than the source states them,
        // so the block's text is what the browser projects from the markup just written.
        self.texts.truncate(texts_from);
        self.texts
            .push(projected(out.get(html_from..).unwrap_or_default()));
    }

    /// One option: its row and panel go to the open `choice`; outside one the
    /// row stands alone.
    pub(super) fn option(
        &mut self,
        node: Node<'_>,
        def: &Directive,
        pairs: &[(String, String)],
        id: Option<&str>,
        out: &mut String,
    ) {
        let value = value_of(pairs, "value").unwrap_or_default().to_owned();
        let title = authored_label(&self.lines, node, pairs).unwrap_or_else(|| value.clone());
        let number = match self.choice.as_mut() {
            Some(choice) => {
                choice.count += 1;
                choice.count
            }
            None => 0,
        };
        let name = self.choice.as_ref().map_or("choice", |c| c.id.as_str());
        let numbered = self.choice.as_ref().is_some_and(|c| c.numbered);
        let anchor = match id {
            Some(authored) => authored.to_owned(),
            None if numbered => self.claim(format!("option-{number}")),
            None => self.claim(format!("{name}-{number}")),
        };
        let lines = (
            node.data().sourcepos.start.line,
            node.data().sourcepos.end.line,
        );
        let (own, facet_prefix) = match id {
            Some(_) => (String::new(), String::new()),
            None => (format!("o{number}"), format!("o{number}/")),
        };
        let target = self.target_at(lines, TargetKind::OptionCard, id, &own, &title);
        let key = id.map_or_else(|| format!("{}/{own}", self.base), str::to_owned);
        let key = ids::check_key(&key).is_ok().then_some(key);

        let container = matches!(node.data().value, NodeValue::BlockDirective(_));
        let parts = if container {
            split(node, &self.lines.clone())
        } else {
            Body::default()
        };
        let mut summary = String::new();
        if let Some(paragraph) = parts.summary {
            self.inlines(paragraph, &mut summary);
        }
        let summary_id = (!summary.is_empty()).then(|| self.claim(format!("{anchor}-sum")));
        self.texts.push(title.clone());
        let single = match parts.previews.as_slice() {
            [only] => match &only.data().value {
                NodeValue::CodeBlock(cb) if cb.fenced => Some((
                    directive::parse_info(&cb.info)
                        .ok()
                        .and_then(|(lang, _)| lang.map(str::to_ascii_lowercase))
                        .unwrap_or_default(),
                    cb.literal.clone(),
                )),
                _ => None,
            },
            _ => None,
        };
        let panel = if container {
            self.panel(&parts, &title, &facet_prefix, &summary)
        } else {
            String::new()
        };
        let opt = Opt {
            value,
            title,
            number,
            recommended: value_of(pairs, "recommended") == Some("true"),
            open: format!(
                "<{el}{attrs} id=\"{}\"",
                esc(&anchor),
                el = def.element,
                attrs = element_attrs(def, pairs, &["label", "id"]),
            ),
            element: def.element.clone(),
            anchor,
            key,
            summary,
            summary_id,
            effort: value_of(pairs, "effort").map(str::to_owned),
            door: value_of(pairs, "door").map(str::to_owned),
            panel,
            target,
            single,
        };
        match self.choice.as_mut() {
            Some(choice) => choice.opts.push(opt),
            None => out.push_str(&row_html(&opt, "choice", "radio", None, false)),
        }
    }

    /// The explorer: the list column with its answer bar, the
    /// panels, and the pre-rendered diffs; tabs once answered.
    fn explorer(&mut self, view: &Explorer<'_>) -> String {
        let kind = if view.multiple { "checkbox" } else { "radio" };
        let total_of = |opt: &Opt| {
            view.totals
                .iter()
                .find(|(value, _)| *value == opt.value)
                .map(|(_, total)| total.as_str())
        };
        let answered = !view.answered.is_empty();
        let mut list = String::new();
        let mut panels = String::new();
        let panel_role = if answered { "tabpanel" } else { "region" };
        if answered {
            put!(
                list,
                "<div role=\"tablist\" hidden aria-orientation=\"vertical\" aria-label=\"Options for {}\">",
                strip_tags(view.legend)
            );
            for (at, opt) in view.opts.iter().enumerate() {
                let chosen = view.answered.contains(&at);
                let selected = view.answered.first() == Some(&at);
                list.push_str(&tab_html(opt, chosen, selected, total_of(opt)));
            }
            list.push_str("</div>");
        } else {
            for opt in view.opts {
                list.push_str(&row_html(opt, view.name, kind, total_of(opt), true));
            }
        }
        for opt in view.opts {
            panels.push_str(&panel_html(opt, panel_role));
        }
        if view.other && !answered {
            let (row, panel) = self.other_row(view.name, kind);
            list.push_str(&row);
            panels.push_str(&panel);
        }
        list.push_str(&Self::bar(view));
        let recommended = view.opts.iter().find(|o| o.recommended);
        let mut view_col = String::from("<div class=\"view\">");
        if !answered {
            let caption = match (recommended, view.opts.first()) {
                (Some(_), _) => "Showing the recommended option. Not picked.".to_owned(),
                (None, Some(first)) => format!("Showing {}. Not picked.", first.title),
                (None, None) => String::new(),
            };
            put!(
                view_col,
                "<p class=\"cap\" data-proj=\"skip\">{}</p>",
                esc(&caption)
            );
        }
        view_col.push_str(&panels);
        view_col.push_str(&diff_templates(view.opts));
        view_col.push_str("</div>");
        format!("<div class=\"ex\"><div class=\"list\">{list}</div>{view_col}</div>")
    }

    /// The answer bar at the list's foot.
    fn bar(view: &Explorer<'_>) -> String {
        let mut bar = String::from("<div class=\"bar\">");
        if view.answered.is_empty() {
            bar.push_str("<span class=\"pick\" data-proj=\"skip\">Your pick: none</span> ");
            let (send, skip) = view
                .submit
                .map_or(("Send", " data-proj=\"skip\""), |label| (label, ""));
            put!(
                bar,
                "<button type=\"submit\" class=\"btn btn-p\"{skip}>{}</button> ",
                esc(send)
            );
            if let Some(rec) = view.opts.iter().find(|o| o.recommended) {
                put!(
                    bar,
                    "<button type=\"button\" class=\"btn\" data-act=\"accept\" \
                     data-value=\"{}\" data-proj=\"skip\">Accept {} (a)</button> ",
                    esc(&rec.value),
                    esc(&rec.title)
                );
            }
        } else {
            let labels: Vec<&str> = view
                .answered
                .iter()
                .filter_map(|at| view.opts.get(*at))
                .map(|o| o.title.as_str())
                .collect();
            put!(
                bar,
                "<span class=\"glyph\" data-s=\"answered\" data-proj=\"skip\">Answered: {}</span> ",
                esc(&labels.join(", "))
            );
        }
        bar.push_str(
            "<button type=\"button\" class=\"btn\" data-act=\"compare\" aria-pressed=\"false\" \
             data-proj=\"skip\" hidden>Compare</button></div>",
        );
        bar
    }

    /// The last row, "Other, explain", and its panel with the labelled textarea.
    fn other_row(&mut self, name: &str, kind: &str) -> (String, String) {
        let id = self.claim(format!("{name}-other"));
        let row = format!(
            "<div class=\"other-row\" id=\"{id}\"><label><input type=\"{kind}\" name=\"{}\" \
             value=\"other\"> <span class=\"ttl\" data-proj=\"skip\">Other, explain</span></label>\
             </div>",
            esc(name)
        );
        let panel = format!(
            "<section class=\"panel other\" id=\"{id}-panel\" role=\"region\" \
             aria-labelledby=\"{id}-h\" data-opt=\"other\"><h3 id=\"{id}-h\" data-proj=\"skip\">\
             Other, explain</h3><label for=\"{id}-note\" data-proj=\"skip\">Your answer in words\
             </label><textarea id=\"{id}-note\" name=\"note\" rows=\"4\" maxlength=\"2000\">\
             </textarea></section>"
        );
        (row, panel)
    }

    /// The panel: summary, "What changes for you", previews, then
    /// the other facet groups.
    fn panel(&mut self, parts: &Body<'_>, title: &str, prefix: &str, summary: &str) -> String {
        let mut html = String::new();
        if !summary.is_empty() {
            put!(html, "<p class=\"summary\">{summary}</p>");
        }
        for node in &parts.prose {
            self.block(node, &mut html);
        }
        let mut facets = Vec::new();
        for (at, (lead, item)) in parts.facets.iter().enumerate() {
            let body = self.facet_body(item, *lead);
            let pos = item.data().sourcepos;
            let label = format!("{}: {}", lead.word(), ids::quoted(&body.plain));
            let target = self.target_at(
                (pos.start.line, pos.end.line),
                TargetKind::Facet,
                None,
                &format!("{prefix}li{}", at + 1),
                &label,
            );
            facets.push((
                Facet {
                    lead: *lead,
                    html: body.html,
                },
                target,
            ));
        }
        let facet_group = |leads: &[Lead], head: &str, class: &str, missing: Option<&str>| {
            let items: Vec<&(Facet, String)> = facets
                .iter()
                .filter(|(f, _)| leads.contains(&f.lead))
                .collect();
            if items.is_empty() && missing.is_none() {
                return String::new();
            }
            let mut group =
                format!("<section class=\"facet f-{class}\"><h4 data-proj=\"skip\">{head}</h4>");
            if items.is_empty() {
                put!(
                    group,
                    "<p class=\"missing\" data-proj=\"skip\">{head}: {}</p>",
                    missing.unwrap_or_default()
                );
            } else {
                group.push_str("<ul>");
                for (facet, target) in items {
                    put!(group, "<li{target}>{}</li>", touch_links(facet));
                }
                group.push_str("</ul>");
            }
            group.push_str("</section>");
            group
        };
        html.push_str(&facet_group(
            &[Lead::Effect],
            "What changes for you",
            "effect",
            Some("not written"),
        ));
        self.previews(&parts.previews, title, &mut html);
        for (class, head, leads) in GROUPS {
            html.push_str(&facet_group(leads, head, class, None));
        }
        html.push_str(&facet_group(&[Lead::Touches], "Touches", "touches", None));
        html
    }

    /// The previews: the first shows, the rest sit under "More previews (<n>)".
    fn previews(&mut self, previews: &[Node<'_>], title: &str, html: &mut String) {
        let name = esc(&format!("Preview of {title}"));
        let pv = |walk: &mut Self, node: Node<'_>, html: &mut String| {
            put!(
                html,
                "<div class=\"pv\" role=\"region\" tabindex=\"0\" aria-label=\"{name}\">"
            );
            walk.block(node, html);
            html.push_str("</div>");
        };
        let Some((first, rest)) = previews.split_first() else {
            return;
        };
        pv(self, *first, html);
        if !rest.is_empty() {
            put!(
                html,
                "<details class=\"more\"><summary data-proj=\"skip\">More previews ({})</summary>",
                rest.len()
            );
            for node in rest {
                pv(self, *node, html);
            }
            html.push_str("</details>");
        }
    }
}

/// An item's html; a `Touches:` item links its C-ids and repo paths.
fn touch_links(facet: &Facet) -> String {
    if facet.lead == Lead::Touches {
        link_touches(&facet.html)
    } else {
        facet.html.clone()
    }
}

/// Links the C-ids (`#c-<n>`) and the repo paths in code spans of `html`.
fn link_touches(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<code>")
            && let Some((inner, tail)) = after.split_once("</code>")
        {
            out.push_str(&link_code(inner));
            rest = tail;
        } else if rest.starts_with('<') {
            let end = rest.find('>').map_or(rest.len(), |at| at + 1);
            out.push_str(rest.get(..end).unwrap_or_default());
            rest = rest.get(end..).unwrap_or_default();
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            link_ids(rest.get(..end).unwrap_or_default(), &mut out);
            rest = rest.get(end..).unwrap_or_default();
        }
    }
    out
}

/// A code span: a link when it is a C-id or a repo path.
fn link_code(inner: &str) -> String {
    if let Some(n) = c_id(inner) {
        return format!("<a href=\"#c-{n}\"><code>{inner}</code></a>");
    }
    let path = inner.trim();
    if path.contains('/') && !path.contains([' ', '&']) {
        use super::links::{Target, classify};
        if let Target::Local(href) = classify(&format!("/{path}"), "", false) {
            return format!("<a href=\"{}\"><code>{inner}</code></a>", esc(&href));
        }
    }
    format!("<code>{inner}</code>")
}

/// The digits of `C-<digits>` when `text` is exactly that.
fn c_id(text: &str) -> Option<&str> {
    let digits = text.strip_prefix("C-")?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

/// `text` (escaped html) with each `C-<digits>` linked.
fn link_ids(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some(at) = rest.find("C-") {
        let (before, from) = rest.split_at(at);
        let digits: String = from
            .get(2..)
            .unwrap_or_default()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        let word_start = before
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        out.push_str(before);
        if digits.is_empty() || !word_start {
            out.push_str("C-");
            rest = from.get(2..).unwrap_or_default();
        } else {
            put!(out, "<a href=\"#c-{digits}\">C-{digits}</a>");
            rest = from.get(2 + digits.len()..).unwrap_or_default();
        }
    }
    out.push_str(rest);
}

/// The text `web/core/projection.ts` reads from `html`.
pub(super) fn projected(html: &str) -> String {
    projection(html)
}

/// `html` without its tags: escaped text stays escaped.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// What the explorer draws for one `choice`.
struct Explorer<'a> {
    name: &'a str,
    multiple: bool,
    legend: &'a str,
    submit: Option<&'a str>,
    other: bool,
    opts: &'a [Opt],
    /// The indexes of the options the record names as chosen.
    answered: &'a [usize],
    /// The matrix total of each option value.
    totals: &'a [(String, String)],
}

/// Past this many options with a preview, no pair is pre-rendered (a choice
/// with previews is capped at 5 options).
const DIFF_OPTIONS: usize = 5;
/// The deadline of one pre-rendered diff.
const DIFF_BUDGET: Duration = Duration::from_millis(50);
/// All the pairs of one choice share this, so ten pairs never spend ten budgets.
const DIFF_TOTAL: Duration = Duration::from_millis(200);

/// The chips after a title: Recommended, Chosen, the matrix total, effort, door.
fn chips(opt: &Opt, chosen: bool, total: Option<&str>) -> String {
    let mut out = String::new();
    if opt.recommended {
        out.push_str(" <span class=\"rec\">recommended</span>");
    }
    if chosen {
        out.push_str(" <span class=\"chip chosen\" data-proj=\"skip\">Chosen</span>");
    }
    if let Some(total) = total {
        put!(
            out,
            " <span class=\"chip total\" data-proj=\"skip\">Matrix total {}</span>",
            esc(total)
        );
    }
    if let Some(effort) = &opt.effort {
        put!(
            out,
            " <span class=\"chip\" data-proj=\"skip\">Effort {}</span>",
            esc(effort)
        );
    }
    if let Some(door) = &opt.door {
        let word = if door == "one-way" {
            "One-way door"
        } else {
            "Two-way door"
        };
        put!(
            out,
            " <span class=\"chip door\" data-proj=\"skip\">{word}</span>"
        );
    }
    out
}

/// The `data-c-for` stop of an option's row, led by a space.
fn stop_of(opt: &Opt) -> String {
    opt.key
        .as_deref()
        .and_then(|key| target_for(key).ok())
        .unwrap_or_default()
}

/// A list row: the label wraps the digit, the native input, the title, the
/// summary (clamped by CSS) and the chips.
fn row_html(opt: &Opt, name: &str, kind: &str, total: Option<&str>, stop: bool) -> String {
    let stop = if stop { stop_of(opt) } else { String::new() };
    let hint = if (1..=9).contains(&opt.number) {
        format!(
            "<kbd aria-hidden=\"true\" data-proj=\"skip\">{}</kbd> ",
            opt.number
        )
    } else {
        String::new()
    };
    let described = opt
        .summary_id
        .as_ref()
        .map_or_else(String::new, |sid| format!(" aria-describedby=\"{sid}\""));
    let mut row = format!(
        "{}{stop}><label>{hint}<input type=\"{kind}\" name=\"{}\" value=\"{}\"{described}> \
         <span class=\"ttl\">{}</span>",
        opt.open,
        esc(name),
        esc(&opt.value),
        esc(&opt.title),
    );
    if let Some(sid) = &opt.summary_id {
        put!(
            row,
            " <span class=\"sum\" id=\"{sid}\" data-proj=\"skip\">{}</span>",
            opt.summary
        );
    }
    row.push_str(&chips(opt, false, total));
    put!(row, "</label></{}>", opt.element);
    row
}

/// A tab of the answered explorer.
fn tab_html(opt: &Opt, chosen: bool, selected: bool, total: Option<&str>) -> String {
    let anchor = esc(&opt.anchor);
    format!(
        "<button type=\"button\" role=\"tab\" id=\"{anchor}-tab\" aria-controls=\"{anchor}-panel\" \
         aria-selected=\"{selected}\" tabindex=\"{}\" data-act=\"tab\"{}><span class=\"ttl\">{}\
         </span>{}</button>",
        if selected { 0 } else { -1 },
        stop_of(opt),
        esc(&opt.title),
        chips(opt, chosen, total),
    )
}

/// An option's panel: a region named by its `h3`, or a tab panel once answered.
fn panel_html(opt: &Opt, role: &str) -> String {
    let anchor = esc(&opt.anchor);
    let (label, tabindex) = if role == "tabpanel" {
        (format!("{anchor}-tab"), " tabindex=\"0\"")
    } else {
        (format!("{anchor}-h"), "")
    };
    format!(
        "<section class=\"panel\" id=\"{anchor}-panel\" role=\"{role}\" aria-labelledby=\"{label}\" \
         data-opt=\"{}\"{tabindex}{}><h3 id=\"{anchor}-h\">{}</h3>{}</section>",
        esc(&opt.value),
        opt.target,
        esc(&opt.title),
        opt.panel,
    )
}

/// One hidden template per unordered pair of options that each hold exactly
/// one preview fence: the unified diff of the later against the earlier, or an
/// empty side-by-side marker past the deadline or across languages.
fn diff_templates(opts: &[Opt]) -> String {
    let singles: Vec<&Opt> = opts
        .iter()
        .filter(|o| o.single.is_some())
        .take(DIFF_OPTIONS)
        .collect();
    let mut out = String::new();
    let started = Instant::now();
    for (at, a) in singles.iter().enumerate() {
        for b in singles.iter().skip(at + 1) {
            let (Some((lang_a, text_a)), Some((lang_b, text_b))) = (&a.single, &b.single) else {
                continue;
            };
            let head = format!(
                "<template data-proj=\"skip\" data-a=\"{}\" data-b=\"{}\"",
                esc(&a.value),
                esc(&b.value)
            );
            let same = lang_a == lang_b;
            let budget = DIFF_BUDGET.min(DIFF_TOTAL.saturating_sub(started.elapsed()));
            let diff = (same && !budget.is_zero())
                .then(|| compare::unified(text_a, text_b, &a.title, budget))
                .flatten();
            if let Some((caption, html)) = diff {
                put!(
                    out,
                    "{head} data-mode=\"diff\" data-caption=\"{cap}\"><figure class=\"side diff\">\
                     <figcaption>{cap}</figcaption>{html}</figure></template>",
                    cap = esc(&caption)
                );
            } else {
                let note = if same {
                    " data-note=\"Diff too large; shown side by side\""
                } else {
                    ""
                };
                put!(out, "{head} data-mode=\"side\"{note}></template>");
            }
        }
    }
    out
}
