//! `http`: the first blank line splits request from response into two pieces.

use super::{Json, Line, Own, Piece, chip, split};
use crate::console::render::walk::{esc, push_esc};

pub(super) fn render(literal: &str, status: Option<u16>, json: Json<'_>) -> Own {
    let lines = split(literal);
    let blank = lines.iter().position(|line| line.trim().is_empty());
    let pieces = match blank {
        Some(at) if at + 1 < lines.len() => {
            let (head, tail) = lines.split_at(at + 1);
            vec![
                piece("request", head, None, json),
                piece("response", tail, status, json),
            ]
        }
        _ => vec![piece("", &lines, status, json)],
    };
    Own { pieces, fold: None }
}

fn piece(label: &'static str, lines: &[&str], status: Option<u16>, json: Json<'_>) -> Piece {
    let squeezed: String = lines
        .iter()
        .flat_map(|line| line.chars())
        .filter(|c| !c.is_whitespace())
        .collect();
    let caution = squeezed.contains("\"timed_out\":true") || squeezed.contains("\"isError\":true");
    let body_at = lines
        .iter()
        .position(|line| line.trim().is_empty())
        .map(|at| at + 1);
    let json_body = body_at.filter(|at| {
        lines
            .get(*at)
            .is_some_and(|line| line.trim_start().starts_with(['{', '[']))
    });
    let mut rendered: Vec<Line> = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        if json_body.is_some_and(|at| index >= at) {
            continue;
        }
        rendered.push(Line::plain(head_line(line, index == 0)));
    }
    if let Some(at) = json_body {
        let body = lines.get(at..).unwrap_or_default();
        let html = json(body);
        if html.len() == body.len() {
            rendered.extend(html.into_iter().map(Line::plain));
        } else {
            rendered.extend(body.iter().map(|line| Line::plain(esc(line))));
        }
    }
    Piece {
        label,
        lines: rendered,
        caution,
        chips: status
            .map(|code| {
                chip(
                    if code < 400 { "done" } else { "failed" },
                    &format!("status {code}"),
                )
            })
            .into_iter()
            .collect(),
    }
}

fn span(out: &mut String, class: &str, text: &str) {
    out.push_str("<span class=\"t-");
    out.push_str(class);
    out.push_str("\">");
    push_esc(out, text);
    out.push_str("</span>");
}

/// A request line, status line or header; `first` marks the first line of a message.
fn head_line(line: &str, first: bool) -> String {
    let mut out = String::with_capacity(line.len() + 32);
    if first {
        for (index, word) in line.split(' ').enumerate() {
            if index > 0 {
                out.push(' ');
            }
            if word.starts_with("HTTP/") {
                span(&mut out, "type", word);
            } else if index == 0 && word.chars().all(|c| c.is_ascii_uppercase()) && !word.is_empty()
            {
                span(&mut out, "keyword", word);
            } else if word.chars().all(|c| c.is_ascii_digit()) && !word.is_empty() {
                span(&mut out, "number", word);
            } else {
                push_esc(&mut out, word);
            }
        }
    } else if let Some((name, value)) = line.split_once(':') {
        span(&mut out, "variable", name);
        span(&mut out, "punct", ":");
        push_esc(&mut out, value);
    } else {
        push_esc(&mut out, line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_json(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| esc(line)).collect()
    }

    #[test]
    fn the_first_blank_line_splits_and_stays_in_the_request() {
        let own = render(
            "GET /a HTTP/1.1\nHost: x\n\nHTTP/1.1 200 OK\nA: b\n",
            Some(200),
            &no_json,
        );
        assert_eq!(own.pieces.len(), 2);
        assert_eq!(own.pieces[0].label, "request");
        assert_eq!(own.pieces[0].lines.len(), 3);
        assert_eq!(own.pieces[1].label, "response");
        assert_eq!(own.pieces[1].lines.len(), 2);
        assert_eq!(own.pieces[0].chips, Vec::<String>::new());
        assert!(own.pieces[1].chips[0].contains("status 200"));
        assert!(own.pieces[0].lines[0].html.contains("t-keyword\">GET"));
        assert!(own.pieces[1].lines[0].html.contains("t-number\">200"));
    }

    #[test]
    fn an_error_flag_in_the_response_sets_caution() {
        let body = "HTTP/1.1 200 OK\n\n{\"timed_out\":  true}\n";
        let own = render(&format!("GET / HTTP/1.1\n\n{body}"), None, &no_json);
        assert!(!own.pieces[0].caution);
        assert!(own.pieces[1].caution);
        let own = render(
            "GET / HTTP/1.1\n\nHTTP/1.1 200 OK\n\n{\"isError\": false}\n",
            None,
            &no_json,
        );
        assert!(!own.pieces[1].caution);
    }

    #[test]
    fn a_fence_without_a_blank_line_is_one_piece() {
        let own = render("GET / HTTP/1.1\nHost: x\n", Some(404), &no_json);
        assert_eq!(own.pieces.len(), 1);
        assert!(own.pieces[0].chips[0].contains("failed"));
    }
}
