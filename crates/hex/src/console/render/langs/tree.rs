//! `tree`: two-space indentation as nested `details`. The caller keeps the
//! literal in a hidden `pre`, so this view is all `data-proj="skip"` text.

use crate::console::render::rules::code::tree_line;
use crate::console::render::walk::{esc, put};

/// One non-blank line of the tree.
struct Entry<'a> {
    depth: usize,
    marker: Option<char>,
    name: &'a str,
    note: &'a str,
}

fn entries(literal: &str) -> Vec<Entry<'_>> {
    literal
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (marker, spaces, text) = tree_line(line);
            let (name, note) = text.find("  ").map_or((text, ""), |at| {
                (
                    text.get(..at).unwrap_or(text),
                    text.get(at..).unwrap_or_default().trim(),
                )
            });
            Entry {
                depth: spaces.checked_div(2).unwrap_or(0),
                marker,
                name,
                note,
            }
        })
        .collect()
}

fn marker_html(out: &mut String, marker: Option<char>) {
    let (class, word) = match marker {
        Some('+') => ("add", "added"),
        Some('~') => ("chg", "changed"),
        Some('-') => ("del", "removed"),
        _ => return,
    };
    if let Some(sign) = marker {
        put!(
            out,
            "<span class=\"m {class}\" aria-hidden=\"true\">{sign}</span><span class=\"sr-only\">{word}</span> "
        );
    }
}

fn label(out: &mut String, entry: &Entry<'_>, descendants: usize) {
    marker_html(out, entry.marker);
    put!(out, "<span class=\"name\">{}</span>", esc(entry.name));
    if descendants > 0 {
        put!(out, " <span class=\"n\">({descendants})</span>");
    }
    if !entry.note.is_empty() {
        put!(out, " <span class=\"note\">{}</span>", esc(entry.note));
    }
}

fn level(all: &[Entry<'_>], at: &mut usize, depth: usize, open: usize, out: &mut String) {
    while let Some(entry) = all.get(*at) {
        if entry.depth < depth {
            return;
        }
        *at += 1;
        let kids = all
            .get(*at..)
            .unwrap_or_default()
            .iter()
            .take_while(|next| next.depth > entry.depth)
            .count();
        if kids == 0 {
            out.push_str("<div class=\"leaf\">");
            label(out, entry, 0);
            out.push_str("</div>");
            continue;
        }
        let state = if entry.depth < open { " open" } else { "" };
        put!(out, "<details class=\"dir\"{state}><summary>");
        label(out, entry, kids);
        out.push_str("</summary>");
        level(all, at, entry.depth + 1, open, out);
        out.push_str("</details>");
    }
}

/// The nested view of `literal`, open down to `open` levels.
pub(in crate::console::render) fn view(literal: &str, open: usize) -> String {
    let all = entries(literal);
    let mut out = String::new();
    let mut at = 0;
    level(&all, &mut at, 0, open, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directories_nest_open_to_the_level_and_count_their_entries() {
        let html = view("crates/\n  hex/\n    src/\n  hex-ui/\n", 2);
        assert!(
            html.starts_with("<details class=\"dir\" open><summary>"),
            "{html}"
        );
        assert!(html.contains("<span class=\"n\">(3)</span>"), "{html}");
        assert!(
            html.contains("hex/</span> <span class=\"n\">(1)</span>"),
            "{html}"
        );
        assert!(
            html.contains("<div class=\"leaf\"><span class=\"name\">src/"),
            "{html}"
        );
        assert_eq!(html.matches("<details").count(), 2);
        assert_eq!(
            html.matches(" open>").count(),
            2,
            "open=2 opens two levels: {html}"
        );
        assert_eq!(view("a/\n  b/\n    c\n", 0).matches(" open>").count(), 0);
    }

    #[test]
    fn markers_and_notes_are_read_from_the_line() {
        let html = view("+ new.rs  the entry point\n~ old.rs\n- gone.rs\n", 2);
        assert!(html.contains("m add"), "{html}");
        assert!(html.contains("m chg"), "{html}");
        assert!(html.contains("m del"), "{html}");
        assert!(
            html.contains("<span class=\"note\">the entry point</span>"),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"name\">new.rs</span>"),
            "{html}"
        );
    }
}
