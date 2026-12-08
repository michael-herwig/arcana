//! `console`: `$ ` lines are commands, every other line is output.

use super::{Line, Own, Piece, chip, split};
use crate::console::render::walk::esc;

/// Output folds past this many lines unless the fence says `fold`.
const FOLD: usize = 20;

pub(super) fn render(literal: &str, exit: Option<u16>) -> Own {
    let mut after_output = false;
    let lines = split(literal)
        .into_iter()
        .map(|line| {
            if let Some(command) = line.strip_prefix("$ ") {
                after_output = false;
                Line {
                    class: "cmd",
                    html: format!(
                        "<span class=\"sr-only\" data-proj=\"skip\">Command: </span>\
                         <span class=\"ps\" aria-hidden=\"true\">$ </span>{}",
                        esc(command)
                    ),
                }
            } else {
                let lead = if after_output {
                    ""
                } else {
                    "<span class=\"sr-only\" data-proj=\"skip\">Output: </span>"
                };
                after_output = true;
                Line {
                    class: "out",
                    html: format!("{lead}{}", esc(line)),
                }
            }
        })
        .collect();
    Own {
        pieces: vec![Piece {
            label: "",
            lines,
            caution: false,
            chips: exit
                .map(|code| {
                    chip(
                        if code == 0 { "done" } else { "failed" },
                        &format!("exit {code}"),
                    )
                })
                .into_iter()
                .collect(),
        }],
        fold: Some(FOLD),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_keep_their_prompt_as_text_and_output_is_plain() {
        let own = render(
            "$ hex lint a.md\n$ hex status\n{\"ok\": true}\nmore\n",
            Some(65),
        );
        let piece = &own.pieces[0];
        assert_eq!(piece.lines.len(), 4);
        assert_eq!(piece.lines[0].class, "cmd");
        assert!(
            piece.lines[0]
                .html
                .contains("<span class=\"ps\" aria-hidden=\"true\">$ </span>hex lint a.md")
        );
        assert_eq!(piece.lines[2].class, "out");
        assert!(piece.lines[2].html.starts_with("<span class=\"sr-only\""));
        assert!(
            !piece.lines[3].html.contains("sr-only"),
            "one Output: per run"
        );
        assert!(piece.chips[0].contains("exit 65") && piece.chips[0].contains("failed"));
        assert_eq!(own.fold, Some(20));
    }

    #[test]
    fn exit_zero_is_done_and_no_exit_has_no_chip() {
        assert!(render("$ a\n", Some(0)).pieces[0].chips[0].contains("state=\"done\""));
        assert_eq!(render("$ a\n", None).pieces[0].chips, Vec::<String>::new());
    }
}
