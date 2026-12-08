//! The `matrix` element, as the directive and as a table whose
//! second header is `Weight`.

use comrak::nodes::Node;
use hex_ui::Directive;

use super::super::code::authored_id;
use super::super::ids::{TargetKind, slug};
use super::super::walk::{Walk, element_attrs, esc, note_html, put, value_of};
use super::lines_of;
use super::weights::{self, Analysis, Expected, Parsed};

const DEFAULT_SCALE: u32 = 5;

/// The directive: one weight table in its body, prose around it kept.
pub(super) fn render(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) {
    let table = node.children().find(|c| weights::is_weight_table(c));
    let Some(parsed) = table.and_then(weights::parse) else {
        return walk.children(node, out);
    };
    let scale = value_of(pairs, "scale")
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_SCALE);
    let id = authored_id(pairs);
    let target = walk.target_at(
        lines_of(node),
        TargetKind::Matrix,
        id.as_deref(),
        "",
        value_of(pairs, "label").unwrap_or("Matrix"),
    );
    put!(
        out,
        "<{}{}{target}>",
        def.element,
        element_attrs(def, pairs, &["label"])
    );
    if let Some(label) = value_of(pairs, "label") {
        walk.texts.push(label.to_owned());
        put!(out, "<p class=\"mx-label\">{}</p>", esc(label));
    }
    write(walk, node, &parsed, scale, value_of(pairs, "for"), out);
    for child in node
        .children()
        .filter(|c| table.is_none_or(|t| !std::ptr::eq(t, *c)))
    {
        walk.block(child, out);
    }
    put!(out, "</{}>", def.element);
}

/// A `Weight` table outside any directive. False for every other table.
pub(super) fn derived(walk: &mut Walk<'_>, node: Node<'_>, out: &mut String) -> bool {
    let Some(parsed) = weights::parse(node) else {
        return false;
    };
    let line = u32::try_from(node.data().sourcepos.start.line).unwrap_or(u32::MAX);
    let path = if walk.depth <= 1 { "" } else { "matrix" };
    let target = walk.target_at(lines_of(node), TargetKind::Matrix, None, path, "Matrix");
    put!(out, "<hex-matrix{target}>");
    write(walk, node, &parsed, DEFAULT_SCALE, None, out);
    out.push_str("</hex-matrix>");
    let notes: Vec<String> = walk
        .findings
        .iter()
        .filter(|f| f.line == line && f.directive == "matrix")
        .map(|f| f.message.clone())
        .collect();
    for message in notes {
        note_html(out, &message);
    }
    true
}

/// The checkbox, the table and the sentences under it.
fn write(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    parsed: &Parsed,
    scale: u32,
    for_id: Option<&str>,
    out: &mut String,
) {
    let analysis = weights::analyse(parsed, scale);
    let lines: Vec<&str> = walk.lines.clone();
    let root = node.ancestors().last().unwrap_or(node);
    let matched = match weights::expected(root, &lines, for_id) {
        Expected::Choice(values) => weights::same_names(&parsed.options, &values),
        Expected::Section(sets) => sets
            .iter()
            .any(|set| weights::same_names(&parsed.options, set)),
        Expected::NoChoice(_) => false,
    };
    let chosen = matched
        .then(|| crate::console::render::chosen_option(&lines.join("\n")))
        .flatten();
    let chosen_at = chosen
        .as_deref()
        .and_then(|name| weights::chosen_column(&parsed.options, name));
    out.push_str(
        "<label class=\"mx-diff\" data-proj=\"skip\"><input type=\"checkbox\" data-act=\"matrix-diff\"> \
         Show only differences</label>",
    );
    let marked = |at: usize| {
        if chosen_at == Some(at) {
            " data-chosen"
        } else {
            ""
        }
    };
    out.push_str(
        "<table><thead><tr><th scope=\"col\" data-proj=\"skip\">Criterion</th>\
         <th scope=\"col\" data-proj=\"skip\">Weight</th>",
    );
    for (at, option) in parsed.options.iter().enumerate() {
        walk.texts.push(option.clone());
        let chip = if chosen_at == Some(at) {
            "<span class=\"chip\" data-proj=\"skip\"> Chosen</span>"
        } else {
            ""
        };
        put!(
            out,
            "<th scope=\"col\"{}>{}{chip}</th>",
            marked(at),
            esc(option)
        );
    }
    out.push_str("</tr></thead><tbody>");
    for (row_at, row) in parsed.rows.iter().enumerate() {
        walk.texts.push(row.criterion.clone());
        let same = analysis.same.get(row_at).copied().unwrap_or(false);
        let row_path = format!("r-{}", slug(&row.criterion));
        let row_target = walk.target_at(
            row.lines,
            TargetKind::MatrixRow,
            None,
            &row_path,
            &row.criterion,
        );
        walk.texts.push(row.weight_text.clone());
        put!(
            out,
            "<tr{}{row_target}><th scope=\"row\">{}</th><td>{}</td>",
            if same { " data-same" } else { "" },
            esc(&row.criterion),
            esc(&row.weight_text)
        );
        for (at, option) in parsed.options.iter().enumerate() {
            let cell_path = format!("{row_path}/c-{}", slug(option));
            let cell_target = walk.target_at(
                row.lines,
                TargetKind::MatrixCell,
                None,
                &cell_path,
                &format!("{}, {option}", row.criterion),
            );
            let text = row.cells.get(at).map_or("", String::as_str);
            let shown = match text.parse::<u32>() {
                Ok(n) if n <= scale => {
                    // The cell draws the number, so `03` projects as `3`.
                    walk.texts.push(n.to_string());
                    format!(
                        "<span class=\"sc s{n}\"><span class=\"n\">{n}</span>\
                         <span class=\"bar\" aria-hidden=\"true\"></span></span>"
                    )
                }
                _ => {
                    walk.texts.push(text.to_owned());
                    esc(text)
                }
            };
            put!(out, "<td{}{cell_target}>{shown}</td>", marked(at));
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody><tfoot><tr><th scope=\"row\" data-proj=\"skip\">Total</th><td></td>");
    for (at, total) in analysis.totals.iter().enumerate() {
        walk.texts.push(weights::show(*total));
        put!(out, "<td{}>{}</td>", marked(at), weights::show(*total));
    }
    out.push_str("</tr></tfoot></table>");
    sentences(walk, parsed, &analysis, matched, chosen.as_deref(), out);
}

fn sentences(
    walk: &mut Walk<'_>,
    parsed: &Parsed,
    analysis: &Analysis,
    matched: bool,
    chosen: Option<&str>,
    out: &mut String,
) {
    let mut say = |class: &str, text: String| {
        walk.texts.push(text.clone());
        put!(out, "<p class=\"{class}\">{}</p>", esc(&text));
    };
    let name = |at: usize| parsed.options.get(at).map_or("", String::as_str);
    match (analysis.leaders.as_slice(), &analysis.margin) {
        ([_, _, ..], _) => {
            let top: Vec<&str> = analysis.leaders.iter().map(|at| name(*at)).collect();
            let best = analysis.totals.iter().copied().max().unwrap_or(0);
            say(
                "mx-lead",
                format!(
                    "Highest: tie between {} at {}",
                    weights::list(&top),
                    weights::show(best)
                ),
            );
        }
        ([winner], Some((gap, flips))) => say(
            "mx-lead",
            format!(
                "{} leads by {gap}. A single weight shift of 0.10 {} it.",
                name(*winner),
                if *flips { "flips" } else { "does not flip" }
            ),
        ),
        _ => {}
    }
    if !matched {
        say(
            "mx-cols",
            "Columns not matched to options: no outcome check".to_owned(),
        );
    } else if let Some(text) = chosen.and_then(|c| weights::outcome(&parsed.options, analysis, c)) {
        say("mx-outcome", text);
    }
}
