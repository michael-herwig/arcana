//! The arithmetic and column mapping of a weighted matrix. Weights
//! are read as millionths, so a total is exact to six decimals and a tie
//! never rests on a float.

use std::collections::BTreeSet;

use comrak::nodes::{Node, NodeValue};

use super::super::directive::found_at;
use super::super::walk::value_of;

/// One unit: `1.00` in millionths.
const ONE: i64 = 1_000_000;
/// 0.005 in millionths: the tie and `matrix-total` tolerance.
const TOLERANCE: i64 = 5_000;
/// 0.01: how far the weights may sit from 1.00.
const WEIGHT_SLACK: i64 = 10_000;
/// 0.10: the weight a sensitivity shift moves.
const SHIFT: i64 = 100_000;

/// One criterion row of a matrix table.
pub(in crate::console::render) struct Row {
    pub(in crate::console::render) criterion: String,
    pub(in crate::console::render) weight_text: String,
    weight: Option<i64>,
    /// The score cells as written.
    pub(in crate::console::render) cells: Vec<String>,
    /// First and last source line of the row.
    pub(in crate::console::render) lines: (usize, usize),
}

/// A parsed matrix table.
pub(in crate::console::render) struct Parsed {
    /// The option columns' headers.
    pub(in crate::console::render) options: Vec<String>,
    pub(in crate::console::render) rows: Vec<Row>,
    /// The authored `Total` or `Weighted` row's score cells.
    authored: Option<Vec<String>>,
    pub(in crate::console::render) line: u32,
}

/// The text of the table cells in each row.
fn grid(table: Node<'_>) -> Vec<Vec<String>> {
    table
        .children()
        .map(|row| row.children().map(text_of).collect())
        .collect()
}

fn text_of(node: Node<'_>) -> String {
    let mut text = String::new();
    for child in node.descendants().skip(1) {
        match &child.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(c) => text.push_str(&c.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push(' '),
            _ => {}
        }
    }
    text.trim().to_owned()
}

/// True when `table`'s second header cell reads `Weight`.
pub(in crate::console::render) fn is_weight_table(table: Node<'_>) -> bool {
    matches!(&table.data().value, NodeValue::Table(_))
        && grid(table)
            .first()
            .and_then(|header| header.get(1))
            .is_some_and(|cell| cell == "Weight")
}

/// The table read as a matrix; `None` when its second header is not `Weight`.
pub(in crate::console::render) fn parse(table: Node<'_>) -> Option<Parsed> {
    if !is_weight_table(table) {
        return None;
    }
    let mut grid = grid(table);
    let mut spans: Vec<(usize, usize)> = table
        .children()
        .map(|row| {
            let pos = row.data().sourcepos;
            (pos.start.line, pos.end.line)
        })
        .collect();
    spans.remove(0);
    let header = grid.remove(0);
    let options: Vec<String> = header.into_iter().skip(2).collect();
    let is_total = |row: &Vec<String>| {
        row.first()
            .is_some_and(|c| matches!(c.to_ascii_lowercase().as_str(), "total" | "weighted"))
    };
    let authored = grid
        .last()
        .filter(|row| is_total(row))
        .map(|row| row.iter().skip(2).cloned().collect::<Vec<_>>());
    if authored.is_some() {
        grid.pop();
    }
    let rows = grid
        .into_iter()
        .zip(spans)
        .map(|(cells, lines)| {
            let mut cells = cells.into_iter();
            let criterion = cells.next().unwrap_or_default();
            let weight_text = cells.next().unwrap_or_default();
            Row {
                weight: millionths(&weight_text),
                criterion,
                weight_text,
                cells: cells.collect(),
                lines,
            }
        })
        .collect();
    let line = u32::try_from(table.data().sourcepos.start.line).unwrap_or(u32::MAX);
    Some(Parsed {
        options,
        rows,
        authored,
        line,
    })
}

/// `0.45` as 450,000; `None` for anything that is not a decimal of at most six places.
fn millionths(text: &str) -> Option<i64> {
    let (whole, frac) = text.trim().split_once('.').unwrap_or((text.trim(), ""));
    if whole.is_empty() && frac.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
        || frac.len() > 6
    {
        return None;
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let frac: i64 = format!("{frac:0<6}").parse().ok()?;
    whole.checked_mul(ONE)?.checked_add(frac)
}

/// The weighted score of column `at`. A weight is any number the author wrote, so
/// the sums saturate: a hostile weight shows a huge total and never overflows.
fn total_at(weights: &[i64], scores: &[Vec<i64>], at: usize) -> i64 {
    weights.iter().zip(scores).fold(0_i64, |acc, (w, row)| {
        acc.saturating_add(w.saturating_mul(row.get(at).copied().unwrap_or(0)))
    })
}

/// Millionths as `4.35`: rounded half up to two decimals.
pub(in crate::console::render) fn show(total: i64) -> String {
    let cents = total.saturating_add(TOLERANCE).div_euclid(10_000);
    format!("{}.{:02}", cents.div_euclid(100), cents.rem_euclid(100))
}

/// The computed figures and the faults of one matrix.
pub(in crate::console::render) struct Analysis {
    pub(in crate::console::render) totals: Vec<i64>,
    /// `matrix-score`.
    pub(in crate::console::render) score: Option<String>,
    /// `matrix-weights`.
    pub(in crate::console::render) weights: Option<String>,
    /// `matrix-total`.
    pub(in crate::console::render) total: Option<String>,
    /// Per row: every option scores the same.
    pub(in crate::console::render) same: Vec<bool>,
    /// The columns at the top, more than one for a tie.
    pub(in crate::console::render) leaders: Vec<usize>,
    /// The margin of a single leader: the gap and whether a 0.10 shift flips it.
    pub(in crate::console::render) margin: Option<(String, bool)>,
}

pub(in crate::console::render) fn analyse(parsed: &Parsed, scale: u32) -> Analysis {
    let width = parsed.options.len();
    let mut score_fault = None;
    let scores: Vec<Vec<i64>> = parsed
        .rows
        .iter()
        .map(|row| {
            (0..width)
                .map(|at| {
                    let cell = row.cells.get(at).map_or("", String::as_str);
                    match cell.parse::<i64>() {
                        Ok(n) if (0..=i64::from(scale)).contains(&n) => n,
                        _ => {
                            score_fault.get_or_insert_with(|| {
                                format!(
                                    "The score `{cell}` for `{}` is not an integer from 0 to {scale}.",
                                    row.criterion
                                )
                            });
                            0
                        }
                    }
                })
                .collect()
        })
        .collect();
    let weights: Vec<i64> = parsed.rows.iter().map(|r| r.weight.unwrap_or(0)).collect();
    let bad_weight = parsed.rows.iter().find(|r| r.weight.is_none());
    let sum = weights.iter().fold(0_i64, |acc, w| acc.saturating_add(*w));
    let weights_fault = if let Some(row) = bad_weight {
        Some(format!(
            "The weight `{}` of `{}` is not a decimal number.",
            row.weight_text, row.criterion
        ))
    } else {
        ((sum - ONE).abs() > WEIGHT_SLACK).then(|| {
            format!(
                "The weights sum to {}; they must sum to 1.00, give or take 0.01.",
                show(sum)
            )
        })
    };
    let totals: Vec<i64> = (0..width)
        .map(|at| total_at(&weights, &scores, at))
        .collect();
    let total_fault = authored_fault(parsed, &totals);
    let best = totals.iter().copied().max().unwrap_or(0);
    let leaders: Vec<usize> = totals
        .iter()
        .enumerate()
        .filter(|(_, t)| best - **t <= TOLERANCE)
        .map(|(at, _)| at)
        .collect();
    let margin = match leaders.as_slice() {
        [winner] if width > 1 => {
            let second = totals
                .iter()
                .enumerate()
                .filter(|(at, _)| at != winner)
                .map(|(_, t)| *t)
                .max()
                .unwrap_or(0);
            Some((
                show(best - second),
                flips(&weights, &scores, *winner, width),
            ))
        }
        _ => None,
    };
    Analysis {
        same: scores
            .iter()
            .map(|row| row.windows(2).all(|pair| pair.first() == pair.get(1)))
            .collect(),
        totals,
        score: score_fault,
        weights: weights_fault,
        total: total_fault,
        leaders,
        margin,
    }
}

/// `matrix-total`: the authored Total row against the computed totals.
fn authored_fault(parsed: &Parsed, totals: &[i64]) -> Option<String> {
    let cells = parsed.authored.as_ref()?;
    let off: Vec<String> = parsed
        .options
        .iter()
        .zip(totals)
        .enumerate()
        .filter_map(|(at, (option, computed))| {
            let cell = cells.get(at).map_or("", String::as_str);
            let differs = millionths(cell).is_none_or(|v| (v - computed).abs() > TOLERANCE);
            differs.then(|| {
                format!(
                    "`{option}` says {} and computes to {}",
                    if cell.is_empty() { "nothing" } else { cell },
                    show(*computed)
                )
            })
        })
        .collect();
    (!off.is_empty()).then(|| format!("The authored Total row is wrong: {}.", off.join("; ")))
}

/// True when moving 0.10 of weight (or all of a lighter weight) from any
/// criterion to any other puts another option strictly above `winner`.
fn flips(weights: &[i64], scores: &[Vec<i64>], winner: usize, width: usize) -> bool {
    let mut shifted = weights.to_vec();
    for from in 0..weights.len() {
        for to in (0..weights.len()).filter(|to| *to != from) {
            let moved = SHIFT.min(weights.get(from).copied().unwrap_or(0));
            shifted.clone_from_slice(weights);
            if let Some(w) = shifted.get_mut(from) {
                *w -= moved;
            }
            if let Some(w) = shifted.get_mut(to) {
                *w = w.saturating_add(moved);
            }
            let lead = total_at(&shifted, scores, winner);
            if (0..width)
                .filter(|at| *at != winner)
                .any(|at| total_at(&shifted, scores, at) > lead)
            {
                return true;
            }
        }
    }
    false
}

/// `a`, `a and b` or `a, b and c`.
pub(in crate::console::render) fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// The option the `**Chosen Option:**` value names among `options`.
pub(in crate::console::render) fn chosen_column(options: &[String], chosen: &str) -> Option<usize> {
    let token = chosen.split(',').next()?.trim().to_lowercase();
    let number = token
        .strip_prefix("option")
        .and_then(|rest| rest.trim().parse::<usize>().ok());
    options
        .iter()
        .position(|option| option.to_lowercase() == token)
        .or_else(|| {
            number
                .and_then(|n| n.checked_sub(1))
                .filter(|at| *at < options.len())
        })
}

/// The sentence that tells the matrix and the outcome disagree, or `None`
/// when `chosen` names a column at the top (or no column).
pub(in crate::console::render) fn outcome(
    options: &[String],
    analysis: &Analysis,
    chosen: &str,
) -> Option<String> {
    let at = chosen_column(options, chosen)?;
    if analysis.leaders.contains(&at) {
        return None;
    }
    let top: Vec<&str> = analysis
        .leaders
        .iter()
        .filter_map(|lead| options.get(*lead).map(String::as_str))
        .collect();
    Some(format!(
        "The matrix puts {} highest, but the Chosen Option names {}.",
        list(&top),
        options.get(at)?
    ))
}

/// What the column headers of a matrix are measured against.
pub(in crate::console::render) enum Expected {
    /// `for` names no choice.
    NoChoice(String),
    /// `for` names a choice whose option values these are.
    Choice(Vec<String>),
    /// No `for`: the candidate sets of the first Considered Options section.
    Section(Vec<Vec<String>>),
}

/// The directive named `name` that `node` is, with its attributes.
fn directive_of(node: Node<'_>, lines: &[&str], name: &str) -> Option<Vec<(String, String)>> {
    let found = found_at(node, lines).filter(|f| f.name == name)?;
    found.attrs.ok().map(|attrs| attrs.pairs)
}

/// The option values of a `choice` container.
fn choice_values(choice: Node<'_>, lines: &[&str]) -> Vec<String> {
    choice
        .children()
        .filter_map(|child| directive_of(child, lines, "option"))
        .filter_map(|pairs| value_of(&pairs, "value").map(str::to_owned))
        .collect()
}

/// The expected option names for a matrix with `for_id`, from the record `root`.
pub(in crate::console::render) fn expected(
    root: Node<'_>,
    lines: &[&str],
    for_id: Option<&str>,
) -> Expected {
    if let Some(id) = for_id {
        let found = root.descendants().find(|n| {
            directive_of(n, lines, "choice").is_some_and(|p| value_of(&p, "id") == Some(id))
        });
        return found.map_or_else(
            || Expected::NoChoice(id.to_owned()),
            |choice| Expected::Choice(choice_values(choice, lines)),
        );
    }
    let mut sets: Vec<Vec<String>> = Vec::new();
    let mut inside = false;
    let (mut table_done, mut headings) = (false, Vec::new());
    for child in root.children() {
        if let NodeValue::Heading(h) = &child.data().value {
            if h.level == 2 {
                if inside {
                    break;
                }
                inside = text_of(child).eq_ignore_ascii_case("considered options");
                continue;
            }
            if inside && h.level == 3 {
                let text = text_of(child);
                if text.to_ascii_lowercase().starts_with("option ") {
                    headings.push(text.split(':').next().unwrap_or(&text).trim().to_owned());
                }
            }
        }
        if !inside {
            continue;
        }
        for node in child.descendants() {
            if directive_of(node, lines, "choice").is_some() && sets.is_empty() {
                sets.push(choice_values(node, lines));
            } else if matches!(&node.data().value, NodeValue::Table(_))
                && !table_done
                && !is_weight_table(node)
            {
                table_done = true;
                sets.push(
                    grid(node)
                        .into_iter()
                        .skip(1)
                        .filter_map(|row| row.into_iter().next())
                        .collect(),
                );
            }
        }
    }
    if !headings.is_empty() {
        sets.push(headings);
    }
    Expected::Section(sets)
}

/// True when `headers` and `names` name the same options, in any order.
pub(in crate::console::render) fn same_names(headers: &[String], names: &[String]) -> bool {
    let norm = |list: &[String]| -> BTreeSet<String> {
        list.iter().map(|n| n.trim().to_lowercase()).collect()
    };
    !headers.is_empty() && headers.len() == names.len() && norm(headers) == norm(names)
}

/// Every `matrix` directive that names `choice`, with its totals: the option
/// value and its total to two decimals, in column order. A choice with no
/// matrix gives an empty list.
pub(in crate::console::render) fn totals_for_choice(
    root: Node<'_>,
    source: &str,
    choice: &str,
) -> Vec<(String, String)> {
    let lines: Vec<&str> = source.lines().collect();
    for node in root.descendants() {
        let Some(found) = found_at(node, &lines) else {
            continue;
        };
        let Ok(attrs) = &found.attrs else {
            continue;
        };
        if found.name != "matrix" || value_of(&attrs.pairs, "for") != Some(choice) {
            continue;
        }
        let Some(parsed) = node.children().find_map(parse) else {
            continue;
        };
        let scale = value_of(&attrs.pairs, "scale")
            .and_then(|s| s.parse().ok())
            .unwrap_or(5);
        let analysis = analyse(&parsed, scale);
        return parsed
            .options
            .iter()
            .zip(&analysis.totals)
            .map(|(option, total)| (option.clone(), show(*total)))
            .collect();
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_read_exactly_and_show_rounds_half_up() {
        assert_eq!(millionths("0.45"), Some(450_000));
        assert_eq!(millionths("1"), Some(ONE));
        assert_eq!(millionths(".5"), Some(500_000));
        assert_eq!(millionths("0.1234567"), None);
        assert_eq!(millionths("x"), None);
        assert_eq!(millionths("-1"), None);
        assert_eq!(show(3_404_000), "3.40");
        assert_eq!(show(3_405_000), "3.41");
        assert_eq!(show(4_350_000), "4.35");
    }

    #[test]
    fn the_totals_of_a_named_choice_are_public() {
        let source = "::::choice{#pick}\n:::option{value=a}\n:::\n\n:::option{value=b}\n:::\n::::\n\n\
:::matrix{#m for=pick}\n\n| Criterion | Weight | a | b |\n|---|---|---|---|\n| Cost | 0.50 | 3 | 5 |\n| Risk | 0.50 | 3 | 4 |\n\n:::\n";
        let arena = comrak::Arena::new();
        let root =
            comrak::parse_document(&arena, source, &super::super::super::directive::options());
        assert_eq!(
            totals_for_choice(root, source, "pick"),
            [
                ("a".to_owned(), "3.00".to_owned()),
                ("b".to_owned(), "4.50".to_owned())
            ]
        );
        assert_eq!(totals_for_choice(root, source, "other"), []);
    }

    #[test]
    fn names_list_with_and() {
        assert_eq!(list(&["a", "b"]), "a and b");
        assert_eq!(list(&["a", "b", "c"]), "a, b and c");
    }

    #[test]
    fn the_chosen_option_is_found_by_name_or_number() {
        let options = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(chosen_column(&options, "B"), Some(1));
        assert_eq!(chosen_column(&options, "Option 1"), Some(0));
        assert_eq!(chosen_column(&options, "c"), None);
    }
}
