//! The header strip: status, door and relation chips, the status note and
//! the links that sit beside the title.

use super::metadata;
use super::scan::{Src, first_word, inline};
use crate::console::render::{esc, put};

/// `html` with each distinct `adr_<digits>` token, in order of first
/// appearance, replaced by the link of the same position in `links`; the words
/// around the tokens stay. A token with no link stays as written.
fn link_tokens(html: &str, links: &[String]) -> String {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = String::new();
    let mut rest = html;
    while let Some(at) = rest.find("adr_") {
        let tail = rest.get(at + 4..).unwrap_or_default();
        let digits = tail.chars().take_while(char::is_ascii_digit).count();
        let end = at + 4 + digits;
        out.push_str(rest.get(..at).unwrap_or_default());
        let token = rest.get(at..end).unwrap_or_default();
        if digits == 0 {
            out.push_str(token);
        } else {
            let n = seen.iter().position(|t| *t == token).unwrap_or_else(|| {
                seen.push(token);
                seen.len() - 1
            });
            out.push_str(links.get(n).map_or(token, String::as_str));
        }
        rest = rest.get(end..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// What `## Metadata` says about the record.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Header {
    /// The first Status word, as written.
    pub(crate) status: String,
    /// The rest of the Status value, else the `**Status note:**` field.
    pub(crate) note: String,
    /// The note says "until" or "provisional".
    pub(crate) provisional: bool,
    /// The word after `One-way door:`.
    pub(crate) door: Option<String>,
    /// `(label, text)` of the `Supersedes`, `Amends` and `Related…` fields.
    pub(crate) relations: Vec<(String, String)>,
    /// The `**Superseded By:**` value when it names a successor.
    pub(crate) superseded_by: Option<String>,
    /// The date of the newest amendment.
    pub(crate) amended: Option<String>,
    /// Links to the successor records, resolved by the view; empty shows the
    /// `Superseded By` text.
    pub(crate) successor_links: Vec<String>,
}

/// True for a field value that names something.
fn names_something(value: &str) -> bool {
    let plain = value.trim().trim_matches(|c: char| !c.is_alphanumeric());
    !plain.is_empty() && !["none", "n/a", "na"].contains(&plain.to_ascii_lowercase().as_str())
}

pub(super) fn parse(src: &Src<'_>, amended: Option<String>) -> Header {
    let fields = metadata(src);
    let get = |key: &str| {
        fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    let status_value = get("Status").unwrap_or_default();
    let status = first_word(status_value).to_owned();
    let rest = status_value
        .find(status.as_str())
        .and_then(|at| status_value.get(at + status.len()..))
        .unwrap_or_default();
    let note = get("Status note").map_or_else(
        || {
            rest.trim_start_matches([' ', ',', ';', ':', '-', '\u{2014}'])
                .trim()
                .to_owned()
        },
        str::to_owned,
    );
    let lower = note.to_ascii_lowercase();
    let door = (0..src.len())
        .filter(|&at| !src.is_code(at))
        .find_map(|at| {
            let line = src.line(at).trim();
            let head = line.get(..13)?;
            head.eq_ignore_ascii_case("one-way door:").then(|| {
                line.get(13..)
                    .unwrap_or_default()
                    .trim()
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '-')
                    .collect::<String>()
            })
        })
        .filter(|word| !word.is_empty());
    let relations = fields
        .iter()
        .filter(|(key, value)| {
            (key.starts_with("Related") || key == "Supersedes" || key == "Amends")
                && names_something(value)
        })
        .cloned()
        .collect();
    Header {
        status,
        provisional: lower.contains("until") || lower.contains("provisional"),
        note,
        door,
        relations,
        superseded_by: get("Superseded By")
            .filter(|value| names_something(value))
            .map(str::to_owned),
        amended,
        successor_links: Vec::new(),
    }
}

/// The strip's HTML: `needs` open decisions, `threads` open comment threads.
pub(crate) fn strip_html(header: &Header, needs: usize, threads: usize) -> String {
    let mut out = String::from("<div class=\"strip\" data-proj=\"skip\">");
    if needs > 0 {
        put!(
            out,
            "<a class=\"chip chip-ask\" href=\"#decisions\">Needs you: {needs}</a> "
        );
    }
    out.push_str(
        "<button type=\"button\" class=\"btn btn-g\" data-act=\"contents.open\">Contents</button> ",
    );
    if header.provisional {
        out.push_str("<span class=\"chip\">Provisional</span> ");
    }
    if let Some(door) = &header.door {
        let mut chars = door.chars();
        let word: String = chars
            .next()
            .map_or_default(|first| first.to_uppercase().chain(chars).collect());
        put!(out, "<span class=\"chip door\">{} door</span> ", esc(&word));
    }
    for (label, text) in &header.relations {
        put!(
            out,
            "<span class=\"chip\">{}: {}</span> ",
            esc(label),
            inline(text)
        );
    }
    put!(
        out,
        "<a class=\"chip\" href=\"#comments\">Comments \u{b7} {threads} open</a> "
    );
    if let Some(date) = &header.amended {
        put!(
            out,
            "<span class=\"pill\" data-s=\"info\">Amended {}</span> ",
            esc(date)
        );
    }
    if !header.note.is_empty() {
        put!(
            out,
            "<details class=\"note\"><summary>Status note</summary><p>{}</p></details>",
            inline(&header.note)
        );
    }
    if let Some(next) = &header.superseded_by {
        let named = link_tokens(&inline(next), &header.successor_links);
        put!(
            out,
            "<p class=\"banner\" role=\"note\">Superseded by {named}</p>"
        );
    }
    out.push_str("</div>");
    out
}
