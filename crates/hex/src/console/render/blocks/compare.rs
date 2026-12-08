//! The `compare` container: children side by side, or as one line
//! diff against the base child. The diff has a 50 ms deadline and falls back
//! to the side view past it.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use comrak::nodes::{Node, NodeValue};
use hex_ui::Directive;
use similar::{ChangeTag, TextDiff};

use super::super::code::authored_id;
use super::super::directive;
use super::super::ids::TargetKind;
use super::super::walk::{Walk, element_attrs, esc, put, value_of};
use super::{lines_of, tabs};

/// Past this the diff gives way to the side view.
const DIFF_BUDGET: Duration = Duration::from_millis(50);
/// An unchanged run longer than this folds.
const FOLD_OVER: usize = 6;

/// A child of a `compare`: a fence or a paragraph.
struct Child<'a> {
    node: Node<'a>,
    title: String,
    /// The fence's language and text; `None` for a paragraph.
    code: Option<(String, String)>,
}

fn children(node: Node<'_>) -> Vec<Child<'_>> {
    node.children()
        .enumerate()
        .map(|(at, child)| {
            let code = match &child.data().value {
                NodeValue::CodeBlock(cb) if cb.fenced => {
                    let lang = directive::parse_info(&cb.info)
                        .ok()
                        .and_then(|(lang, _)| lang.map(str::to_ascii_lowercase))
                        .unwrap_or_default();
                    Some((lang, cb.literal.clone()))
                }
                _ => None,
            };
            let title = if code.is_some() {
                tabs::fence_title(child, at + 1)
            } else {
                format!("Side {}", at + 1)
            };
            Child {
                node: child,
                title,
                code,
            }
        })
        .collect()
}

/// The sentence `diff-languages` reports when a diff cannot compare its
/// children, or `None` when every child is a fence of one language.
pub(in crate::console::render) fn language_fault(node: Node<'_>) -> Option<String> {
    let kids = children(node);
    if kids.iter().any(|k| k.code.is_none()) {
        return Some("`compare` with `view=diff` needs every child to be a fence.".to_owned());
    }
    let langs: BTreeSet<&str> = kids
        .iter()
        .filter_map(|k| k.code.as_ref().map(|(lang, _)| lang.as_str()))
        .collect();
    (langs.len() > 1).then(|| {
        "`compare` with `view=diff` needs every child to be a fence of one language.".to_owned()
    })
}

pub(super) fn render(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) {
    let kids = children(node);
    let base = value_of(pairs, "base")
        .and_then(|b| b.parse::<usize>().ok())
        .map_or(0, |b| b.clamp(1, kids.len().max(1)) - 1);
    let diff = (value_of(pairs, "view") == Some("diff") && language_fault(node).is_none())
        .then(|| diff_panels(&kids, base, DIFF_BUDGET))
        .flatten();
    let fell_back = value_of(pairs, "view") == Some("diff") && diff.is_none();
    let id = authored_id(pairs);
    let lines = lines_of(node);
    let target = walk.target_at(
        lines,
        TargetKind::Compare,
        id.as_deref(),
        "",
        value_of(pairs, "label").unwrap_or("Compare"),
    );
    // A fallback is a side view: the `view` attribute no longer says `diff`.
    let shown: Vec<(String, String)> = pairs
        .iter()
        .filter(|(k, _)| !(fell_back && k == "view"))
        .cloned()
        .collect();
    put!(
        out,
        "<{}{}{target}>",
        def.element,
        element_attrs(def, &shown, &["label"])
    );
    if let Some(label) = value_of(pairs, "label") {
        walk.texts.push(label.to_owned());
        put!(out, "<p class=\"cmp-label\">{}</p>", esc(label));
    }
    if fell_back {
        let text = "Diff too large; shown side by side";
        walk.texts.push(text.to_owned());
        put!(out, "<p class=\"cmp-note\">{text}</p>");
    }
    if let Some(panels) = diff {
        for (kid, at, panel) in panels {
            let path = format!("side{}", at + 1);
            let target = walk.target_at(
                lines_of(kid.node),
                TargetKind::Side,
                None,
                &path,
                &kid.title,
            );
            put!(
                out,
                "<figure class=\"side diff\"{target}><figcaption>{}</figcaption>{}</figure>",
                esc(&panel.caption),
                panel.html
            );
            walk.texts.push(panel.caption);
            walk.texts.push(panel.text);
        }
    } else {
        out.push_str("<div class=\"sides\">");
        for (at, kid) in kids.iter().enumerate() {
            let path = format!("side{}", at + 1);
            let target = walk.target_at(
                lines_of(kid.node),
                TargetKind::Side,
                None,
                &path,
                &kid.title,
            );
            walk.texts.push(kid.title.clone());
            put!(
                out,
                "<figure class=\"side\"{target}><figcaption>{}</figcaption>",
                esc(&kid.title)
            );
            walk.block(kid.node, out);
            out.push_str("</figure>");
        }
        out.push_str("</div>");
    }
    put!(out, "</{}>", def.element);
}

/// One rendered diff: the caption and the lines.
struct Panel {
    caption: String,
    html: String,
    /// The text the diff body shows: each line and its newline.
    text: String,
}

/// The diff of every child against `base`, with the index of each; `None`
/// when `budget` is spent before they are done.
fn diff_panels<'k, 'a>(
    kids: &'k [Child<'a>],
    base: usize,
    budget: Duration,
) -> Option<Vec<(&'k Child<'a>, usize, Panel)>> {
    let start = Instant::now();
    let base_kid = kids.get(base)?;
    let (_, old) = base_kid.code.as_ref()?;
    let mut panels = Vec::new();
    for (at, kid) in kids.iter().enumerate().filter(|(at, _)| *at != base) {
        let (_, new) = kid.code.as_ref()?;
        let left = budget.checked_sub(start.elapsed())?;
        panels.push((kid, at, diff_one(old, new, &base_kid.title, left)));
        if start.elapsed() >= budget {
            return None;
        }
    }
    Some(panels)
}

#[derive(PartialEq, Eq)]
enum Kind {
    Same,
    Gone,
    Added,
}

struct Line {
    kind: Kind,
    html: String,
    plain: String,
}

fn diff_one(old: &str, new: &str, base_title: &str, budget: Duration) -> Panel {
    // One deadline for the line diff and every op's inline refinement.
    let deadline = Instant::now() + budget;
    let diff = TextDiff::configure()
        .deadline(deadline)
        .diff_lines(old, new);
    let changed: usize = diff
        .ops()
        .iter()
        .map(|op| {
            let (old_range, new_range) = (op.old_range(), op.new_range());
            if op.tag() == similar::DiffTag::Equal {
                0
            } else {
                old_range.len().max(new_range.len())
            }
        })
        .sum();
    let mut lines = Vec::new();
    for op in diff.ops() {
        for change in diff.iter_inline_changes_deadline(op, Some(deadline)) {
            let kind = match change.tag() {
                ChangeTag::Equal => Kind::Same,
                ChangeTag::Delete => Kind::Gone,
                ChangeTag::Insert => Kind::Added,
            };
            let mut text = String::new();
            let mut plain = String::new();
            for (emphasised, piece) in change.iter_strings_lossy() {
                let piece = piece.trim_end_matches(['\n', '\r']);
                plain.push_str(piece);
                if emphasised && kind != Kind::Same {
                    put!(text, "<mark>{}</mark>", esc(piece));
                } else {
                    text.push_str(&esc(piece));
                }
            }
            let html = match kind {
                Kind::Same => format!(
                    "<span class=\"dl\"><span class=\"gut\" aria-hidden=\"true\" data-proj=\"skip\"> </span>{text}</span>"
                ),
                Kind::Gone => format!(
                    "<span class=\"dl\"><span class=\"gut\" aria-hidden=\"true\" data-proj=\"skip\">-</span>\
                     <span class=\"sr\" data-proj=\"skip\">Removed: </span><del>{text}</del></span>"
                ),
                Kind::Added => format!(
                    "<span class=\"dl\"><span class=\"gut\" aria-hidden=\"true\" data-proj=\"skip\">+</span>\
                     <span class=\"sr\" data-proj=\"skip\">Added: </span><ins>{text}</ins></span>"
                ),
            };
            lines.push(Line { kind, html, plain });
        }
    }
    let caption = format!("Lines changed versus {base_title}: {changed}");
    let text = lines.iter().fold(String::new(), |mut all, line| {
        all.push_str(&line.plain);
        all.push('\n');
        all
    });
    Panel {
        caption,
        text,
        html: format!(
            "<div class=\"diff-body\" role=\"region\" tabindex=\"0\" aria-label=\"{}\">\
             <pre><code>{}</code></pre></div>",
            esc(&format!("Diff, {changed} lines changed")),
            fold(&lines)
        ),
    }
}

/// The unified diff of `new` against `old` as its caption and html, or `None`
/// when `budget` is spent first; the options explorer pre-renders its pairs
/// with it.
pub(in crate::console::render) fn unified(
    old: &str,
    new: &str,
    base_title: &str,
    budget: Duration,
) -> Option<(String, String)> {
    let start = Instant::now();
    let panel = diff_one(old, new, base_title, budget);
    (start.elapsed() < budget).then_some((panel.caption, panel.html))
}

/// The lines joined by newlines, each unchanged run over [`FOLD_OVER`] lines
/// inside a `details`.
fn fold(lines: &[Line]) -> String {
    let mut out = String::new();
    for chunk in lines.chunk_by(|a, b| a.kind == b.kind) {
        let run = chunk.len();
        let folded = chunk.first().is_some_and(|l| l.kind == Kind::Same) && run > FOLD_OVER;
        if folded {
            put!(
                out,
                "<details class=\"fold\"><summary data-proj=\"skip\">{run} unchanged lines</summary>"
            );
        }
        for line in chunk {
            out.push_str(&line.html);
            out.push('\n');
        }
        if folded {
            out.push_str("</details>");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_one_line_change_marks_the_words_and_counts_one() {
        let panel = diff_one(
            "a\nport: 8080\nb\n",
            "a\nport: 9090\nb\n",
            "before",
            DIFF_BUDGET,
        );
        assert_eq!(panel.caption, "Lines changed versus before: 1");
        assert!(
            panel.html.contains("<del>port: <mark>8080</mark></del>"),
            "{}",
            panel.html
        );
        assert!(
            panel.html.contains("<ins>port: <mark>9090</mark></ins>"),
            "{}",
            panel.html
        );
        assert!(panel.html.contains("Removed: ") && panel.html.contains("Added: "));
    }

    #[test]
    fn a_long_unchanged_run_folds_and_a_short_one_does_not() {
        let same: String = "l\n".repeat(7);
        let long = diff_one(
            &format!("{same}x\n"),
            &format!("{same}y\n"),
            "b",
            DIFF_BUDGET,
        );
        assert!(long.html.contains("7 unchanged lines"), "{}", long.html);
        let short: String = "l\n".repeat(6);
        let kept = diff_one(
            &format!("{short}x\n"),
            &format!("{short}y\n"),
            "b",
            DIFF_BUDGET,
        );
        assert!(!kept.html.contains("<details"), "{}", kept.html);
    }

    #[test]
    fn a_spent_budget_gives_no_diff() {
        let arena = comrak::Arena::new();
        let root = comrak::parse_document(
            &arena,
            ":::compare{#c view=diff}\n```json\n[1]\n```\n\n```json\n[2]\n```\n:::\n",
            &super::super::super::directive::options(),
        );
        let container = root.first_child().expect("the container");
        let kids = children(container);
        assert!(diff_panels(&kids, 0, DIFF_BUDGET).is_some());
        assert!(diff_panels(&kids, 0, Duration::ZERO).is_none());
    }

    #[test]
    fn the_inline_refinement_shares_the_line_diff_budget() {
        // Debug build, idle Linux: 275 ms with the shared deadline, 1.46 s with an unbounded
        // refinement. The fastest of five runs filters load spikes, which only ever add time;
        // 600 ms leaves 2x either side.
        let words: Vec<String> = (0..60_000).map(|n| format!("w{n}")).collect();
        let old = words.join(" ");
        let new = words.iter().rev().cloned().collect::<Vec<_>>().join(" ");
        let fastest = (0..5)
            .map(|_| {
                let started = Instant::now();
                diff_one(&old, &new, "b", DIFF_BUDGET);
                started.elapsed()
            })
            .min()
            .unwrap_or_default();
        assert!(
            fastest < DIFF_BUDGET * 12,
            "one shared deadline, not one per step: {fastest:?}"
        );
    }
}
