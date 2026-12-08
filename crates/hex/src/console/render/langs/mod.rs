//! The console's own fence languages: `pseudo`, `console`, `http`,
//! `tree` and `mermaid`. Each turns a fence's text into lines of HTML whose text is the
//! literal, byte for byte, so the projection of the fence stays its literal;
//! every word a language adds is a chip or sits under
//! `data-proj="skip"`.

mod console;
mod http;
mod mermaid;
mod pseudo;
pub(super) mod tree;

use super::walk::{esc, push_esc, value_of};

/// One line of a fence as HTML, without its newline, and the class its `span.l` takes.
pub(super) struct Line {
    pub(super) class: &'static str,
    pub(super) html: String,
}

impl Line {
    pub(super) fn plain(html: String) -> Self {
        Self { class: "", html }
    }
}

/// One `figure.code` of a fence: `http` has two.
pub(super) struct Piece {
    /// `request` or `response` for `http`, else empty.
    pub(super) label: &'static str,
    pub(super) lines: Vec<Line>,
    /// The piece holds an error response: it gets a caution border and the word "Error".
    pub(super) caution: bool,
    /// Chips as finished `hex-pill` HTML, shown in the caption.
    pub(super) chips: Vec<String>,
}

/// What an own language shows.
pub(super) struct Own {
    pub(super) pieces: Vec<Piece>,
    /// The default `fold` of the language, when it is not 30.
    pub(super) fold: Option<usize>,
}

/// Highlights the lines of a JSON body: one HTML string per line.
pub(super) type Json<'a> = &'a dyn Fn(&[&str]) -> Vec<String>;

/// A `hex-pill` chip with `label` as text; `state` picks its glyph.
pub(super) fn chip(state: &str, label: &str) -> String {
    format!(
        "<hex-pill state=\"{state}\" data-s=\"{state}\">{}</hex-pill>",
        esc(label)
    )
}

/// The lines of `literal` split at newlines, without the final one.
pub(super) fn split(literal: &str) -> Vec<&str> {
    if literal.is_empty() {
        return Vec::new();
    }
    literal
        .strip_suffix('\n')
        .unwrap_or(literal)
        .split('\n')
        .collect()
}

/// One `mermaid` line as HTML: every token's text is the source, so the
/// text of the line is the literal.
fn mermaid_html(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 16);
    for (class, text) in mermaid::tokens(line) {
        if class.is_empty() {
            push_esc(&mut out, text);
        } else {
            out.push_str("<span class=\"t-");
            out.push_str(class);
            out.push_str("\">");
            push_esc(&mut out, text);
            out.push_str("</span>");
        }
    }
    out
}

/// `pseudo`, `console`, `http` or `mermaid` rendered; `None` for any other
/// language. `pairs` are the fence's attributes.
pub(super) fn render(
    lang: &str,
    literal: &str,
    pairs: &[(String, String)],
    json: Json<'_>,
) -> Option<Own> {
    let number = |key: &str| value_of(pairs, key).and_then(|value| value.parse::<u16>().ok());
    match lang {
        "pseudo" => Some(pseudo::render(literal)),
        "console" => Some(console::render(literal, number("exit"))),
        "http" => Some(http::render(literal, number("status"), json)),
        "mermaid" => Some(Own {
            pieces: vec![Piece {
                label: "",
                lines: split(literal)
                    .into_iter()
                    .map(|line| Line::plain(mermaid_html(line)))
                    .collect(),
                caution: false,
                chips: Vec::new(),
            }],
            fold: None,
        }),
        _ => None,
    }
}
