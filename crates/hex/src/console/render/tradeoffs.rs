//! Facet lists (C-3407, C-3428): the eight lead words, the part a list of
//! them renders as outside an option, and the helpers an option's facets use.

use comrak::nodes::{Node, NodeValue};

use super::ids::TargetKind;
use super::walk::{Walk, esc, put};

/// A lead word of a facet list item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lead {
    Effect,
    Pro,
    Con,
    Cost,
    Risk,
    Neutral,
    Consequence,
    Touches,
}

impl Lead {
    const ALL: [Self; 8] = [
        Self::Effect,
        Self::Pro,
        Self::Con,
        Self::Cost,
        Self::Risk,
        Self::Neutral,
        Self::Consequence,
        Self::Touches,
    ];

    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Effect => "Effect",
            Self::Pro => "Pro",
            Self::Con => "Con",
            Self::Cost => "Cost",
            Self::Risk => "Risk",
            Self::Neutral => "Neutral",
            Self::Consequence => "Consequence",
            Self::Touches => "Touches",
        }
    }

    /// A mark beside the word, so the meaning never rests on colour.
    const fn glyph(self) -> &'static str {
        match self {
            Self::Effect => "\u{2192}",
            Self::Pro => "+",
            Self::Con | Self::Cost => "\u{2212}",
            Self::Risk => "!",
            Self::Neutral => "=",
            Self::Consequence => "\u{21b3}",
            Self::Touches => "\u{2022}",
        }
    }
}

/// The text of the first paragraph of `item`, markup dropped.
fn item_text(item: Node<'_>) -> String {
    let mut text = String::new();
    let Some(paragraph) = item
        .first_child()
        .filter(|c| matches!(c.data().value, NodeValue::Paragraph))
    else {
        return text;
    };
    for node in paragraph.descendants().skip(1) {
        match &node.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(c) => text.push_str(&c.literal),
            _ => {}
        }
    }
    text
}

/// The lead word `item` opens with (`Pro: …`).
pub(super) fn lead_of(item: Node<'_>) -> Option<Lead> {
    let text = item_text(item);
    let text = text.trim_start();
    Lead::ALL.into_iter().find(|lead| {
        text.strip_prefix(lead.word())
            .is_some_and(|rest| rest.starts_with(':'))
    })
}

/// Whether `list` is a bullet list whose every item opens with a lead word.
pub(super) fn is_facet_list(list: Node<'_>) -> bool {
    matches!(&list.data().value, NodeValue::List(_))
        && list.first_child().is_some()
        && list.children().all(|item| lead_of(item).is_some())
}

/// `html` (an item's rendered first paragraph) without its lead word.
pub(super) fn strip_lead(html: &str, lead: Lead) -> String {
    let word = lead.word();
    let forms = [
        format!("{word}:"),
        format!("<strong>{word}:</strong>"),
        format!("<strong>{word}</strong>:"),
        format!("<em>{word}:</em>"),
        format!("<em>{word}</em>:"),
    ];
    let trimmed = html.trim_start();
    for form in &forms {
        if let Some(rest) = trimmed.strip_prefix(form.as_str()) {
            return rest.trim_start().to_owned();
        }
    }
    trimmed.to_owned()
}

impl Walk<'_> {
    /// A list of lead-word items outside an option as part `trade-offs`, a
    /// glyph and the word in authored order. False for any other list.
    pub(super) fn trade_offs(&mut self, list: Node<'_>, out: &mut String) -> bool {
        if !is_facet_list(list) {
            return false;
        }
        let span = list.data().sourcepos;
        let base_path = if self.depth <= 1 {
            String::new()
        } else {
            format!("l{}", span.start.line)
        };
        let target = self.target_at(
            (span.start.line, span.end.line),
            TargetKind::List,
            None,
            &base_path,
            "Trade-offs",
        );
        put!(out, "<ul class=\"trade-offs\"{target}>");
        for (index, item) in list.children().enumerate() {
            let Some(lead) = lead_of(item) else {
                continue;
            };
            let pos = item.data().sourcepos;
            let path = if base_path.is_empty() {
                format!("li{}", index + 1)
            } else {
                format!("{base_path}/li{}", index + 1)
            };
            let body = self.facet_body(item, lead);
            let name = format!("{}: {}", lead.word(), super::ids::quoted(&body.plain));
            let target = self.target_at(
                (pos.start.line, pos.end.line),
                TargetKind::Item,
                None,
                &path,
                &name,
            );
            put!(
                out,
                "<li class=\"to-{}\"{target}>{}{}</li>",
                lead.word().to_ascii_lowercase(),
                lead_chip(lead),
                body.html
            );
        }
        out.push_str("</ul>");
        true
    }
}

/// The glyph and the lead word of a facet item.
pub(super) fn lead_chip(lead: Lead) -> String {
    format!(
        "<span class=\"lead\"><span aria-hidden=\"true\">{}</span> {}</span> ",
        lead.glyph(),
        esc(lead.word())
    )
}

/// An item's rendered body and its plain text.
pub(super) struct Body {
    pub(super) html: String,
    pub(super) plain: String,
}

impl Walk<'_> {
    /// The item without its lead word: the first paragraph's inlines, then any
    /// further blocks of the item.
    pub(super) fn facet_body(&mut self, item: Node<'_>, lead: Lead) -> Body {
        let plain = item_text(item);
        let plain = plain
            .trim_start()
            .strip_prefix(lead.word())
            .and_then(|rest| rest.strip_prefix(':'))
            .unwrap_or(&plain)
            .trim()
            .to_owned();
        let mut html = String::new();
        for (at, child) in item.children().enumerate() {
            if at == 0 && matches!(child.data().value, NodeValue::Paragraph) {
                let mut inner = String::new();
                self.inlines(child, &mut inner);
                html.push_str(&strip_lead(&inner, lead));
            } else {
                self.block(child, &mut html);
            }
        }
        Body { html, plain }
    }
}
