//! `pseudo`: a tokenizer of the fixed words of the console's pseudo-code. It
//! colours; it never parses, and the caption says the text is not valid syntax.

use super::{Line, Own, Piece, chip, split};
use crate::console::render::walk::push_esc;

const KEYWORDS: [&str; 12] = [
    "on", "if", "else", "for", "each", "when", "wait", "until", "loop", "call", "return", "exit",
];

pub(super) fn render(literal: &str) -> Own {
    Own {
        pieces: vec![Piece {
            label: "",
            lines: split(literal)
                .into_iter()
                .map(|line| Line::plain(line_html(line)))
                .collect(),
            caution: false,
            chips: vec![chip("info", "pseudo-code, not valid syntax")],
        }],
        fold: None,
    }
}

fn span(out: &mut String, class: &str, text: &str) {
    out.push_str("<span class=\"t-");
    out.push_str(class);
    out.push_str("\">");
    push_esc(out, text);
    out.push_str("</span>");
}

/// A `<placeholder>`: letters, digits, `_`, `-` and spaces between the angle brackets.
fn placeholder(rest: &str) -> Option<&str> {
    let end = rest.find('>')?;
    let inner = rest.get(1..end)?;
    let ok = inner.starts_with(|c: char| c.is_ascii_alphabetic())
        && inner
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '));
    ok.then(|| rest.get(..=end)).flatten()
}

/// The prefix of `rest` that is a word or a number, and which of the two.
fn word(rest: &str) -> (&str, bool) {
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let text = rest.get(..end).unwrap_or_default();
    (text, text.starts_with(|c: char| c.is_ascii_digit()))
}

fn line_html(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 16);
    let mut rest = line;
    while let Some(first) = rest.chars().next() {
        let taken = if first == '#' || rest.starts_with("//") {
            span(&mut out, "comment", rest);
            rest.len()
        } else if first == '"' {
            let end = rest
                .get(1..)
                .and_then(|tail| tail.find('"'))
                .map_or(rest.len(), |at| at + 2);
            span(&mut out, "string", rest.get(..end).unwrap_or(rest));
            end
        } else if first == '<'
            && let Some(name) = placeholder(rest)
        {
            span(&mut out, "variable", name);
            name.len()
        } else if rest.starts_with("->") || rest.starts_with("=>") {
            span(&mut out, "punct", rest.get(..2).unwrap_or(rest));
            2
        } else if first.is_ascii_alphanumeric() || first == '_' {
            let (text, number) = word(rest);
            if number {
                span(&mut out, "number", text);
            } else if KEYWORDS.contains(&text) {
                span(&mut out, "keyword", text);
            } else {
                push_esc(&mut out, text);
            }
            text.len()
        } else {
            push_esc(&mut out, rest.get(..first.len_utf8()).unwrap_or(rest));
            first.len_utf8()
        };
        rest = rest.get(taken..).unwrap_or_default();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(html: &str) -> String {
        let mut out = String::new();
        let mut tag = false;
        for c in html.chars() {
            match c {
                '<' => tag = true,
                '>' if tag => tag = false,
                _ if !tag => out.push(c),
                _ => {}
            }
        }
        out.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&")
    }

    #[test]
    fn words_strings_numbers_comments_and_placeholders_get_a_class() {
        let html = line_html("  if ready -> call <handler> 3 \"a b\"  # then leave");
        for want in [
            "<span class=\"t-keyword\">if</span>",
            "<span class=\"t-punct\">-&gt;</span>",
            "<span class=\"t-keyword\">call</span>",
            "<span class=\"t-variable\">&lt;handler&gt;</span>",
            "<span class=\"t-number\">3</span>",
            "<span class=\"t-string\">&quot;a b&quot;</span>",
            "<span class=\"t-comment\"># then leave</span>",
        ] {
            assert!(html.contains(want), "{want} in {html}");
        }
        assert!(
            html.contains(" ready "),
            "an ordinary word stays text: {html}"
        );
    }

    #[test]
    fn the_text_of_every_line_is_the_source() {
        for line in [
            "on start",
            "  wait until done // later",
            "a < b && c > d",
            "x => \"open",
            "é — ü <not a placeholder",
            "",
            "exiting 3x exit",
        ] {
            assert_eq!(text_of(&line_html(line)), line, "{line}");
        }
    }

    #[test]
    fn the_caption_says_the_text_is_not_valid_syntax() {
        let own = render("on a\nreturn 0\n");
        assert_eq!(own.pieces.len(), 1);
        assert!(
            own.pieces[0]
                .chips
                .iter()
                .any(|c| c.contains("pseudo-code, not valid syntax"))
        );
        assert!(!line_html("exiting").contains("t-keyword"));
    }
}
