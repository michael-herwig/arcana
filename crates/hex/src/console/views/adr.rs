//! The ADR page: the derived parts a decision record gains (overview, slot
//! ruler and placeholders, outcome, options, ledger, contract and scenario
//! cards, timeline, "Not parsed as" notes), the long-record folds of the
//! contract and scenario parts, and the one-column layout. The parts come
//! from `render/derive/`; this file places them next to their headings.

use crate::console::ConsoleState;
use crate::console::model::{RecordType, ThreadState};
use crate::console::records::ViewModel;
use crate::console::render::{
    Contract, Derived, Heading, esc, parse_derived, render_derived, strip_html, tab_stop,
    tag_source,
};

use super::record::{self, Built, PageBlock};

/// Contract cards and scenario rows fold above this many.
const FOLD_AFTER: usize = 12;

/// The open comment threads of the record at `path`.
fn open_threads(state: &ConsoleState, path: &str) -> usize {
    state.comments.threads(path).map_or(0, |threads| {
        threads
            .iter()
            .filter(|thread| thread.state == ThreadState::Open)
            .count()
    })
}

/// A derived section split into its opening part and its `article` cards.
fn cards(html: &str) -> Option<(&str, Vec<&str>)> {
    let first = html.find("<article")?;
    let (head, body) = html.split_at(first);
    let body = body.strip_suffix("</section>")?;
    Some((head, body.split_inclusive("</article>").collect()))
}

/// The contract index: one row per contract.
fn index_html(
    derived: &Derived,
    coverage: &dyn Fn(&str) -> Vec<(String, String)>,
    fold: bool,
) -> String {
    let mut out = String::from(
        "<section class=\"derived contract-index\" data-block=\"derived-contract-index\" \
         data-proj=\"skip\" role=\"region\" aria-label=\"Contract index\" tabindex=\"0\">",
    );
    if fold {
        out.push_str(
            "<p><button type=\"button\" class=\"btn btn-g\" data-act=\"groups.open-all\">\
             Open all groups</button></p>",
        );
    }
    out.push_str(
        "<table><thead><tr><th scope=\"col\">ID</th><th scope=\"col\">Title</th>\
         <th scope=\"col\">Group</th><th scope=\"col\">Coverage</th>\
         <th scope=\"col\">Scenarios</th></tr></thead><tbody>",
    );
    for contract in &derived.contracts {
        let scenarios = derived
            .scenarios
            .iter()
            .filter(|scenario| scenario.contracts.contains(&contract.id))
            .count();
        let word = if coverage(&contract.id).is_empty() {
            "Uncovered"
        } else {
            "Covered"
        };
        put!(
            out,
            "<tr><th scope=\"row\"><a href=\"#{}\">{}</a></th><td>{}</td><td>{}</td>\
             <td>{word}</td><td>{scenarios}</td></tr>",
            esc(&contract.id.to_ascii_lowercase()),
            esc(&contract.id),
            esc(&contract.name),
            esc(&contract.group),
        );
    }
    out.push_str("</tbody></table></section>");
    out
}

/// The contract cards with each `###` group in a closed `details`.
fn fold_groups(html: &str, contracts: &[Contract]) -> String {
    let Some((head, cards)) = cards(html).filter(|(_, cards)| cards.len() == contracts.len())
    else {
        return html.to_owned();
    };
    let mut runs: Vec<(&str, Vec<&str>)> = Vec::new();
    for (card, contract) in cards.into_iter().zip(contracts) {
        match runs.last_mut() {
            Some((group, items)) if *group == contract.group => items.push(card),
            _ => runs.push((contract.group.as_str(), vec![card])),
        }
    }
    let mut out = head.to_owned();
    for (group, items) in runs {
        if group.is_empty() {
            out.push_str(&items.concat());
        } else {
            let noun = if items.len() == 1 {
                "contract"
            } else {
                "contracts"
            };
            put!(
                out,
                "<details class=\"group\"><summary>{} ({} {noun})</summary>{}</details>",
                esc(group),
                items.len(),
                items.concat()
            );
        }
    }
    out.push_str("</section>");
    out
}

/// The scenario rows past [`FOLD_AFTER`] in one closed `details`.
fn fold_scenarios(html: &str, total: usize) -> String {
    let Some((head, cards)) = cards(html).filter(|(_, cards)| cards.len() > FOLD_AFTER) else {
        return html.to_owned();
    };
    let (shown, rest) = cards.split_at(FOLD_AFTER);
    format!(
        "{head}{}<details><summary>Show all {total} scenarios</summary>{}</details></section>",
        shown.concat(),
        rest.concat()
    )
}

/// The index before the contract cards, and the folds of a long record.
fn fold_long(
    derived: &Derived,
    coverage: &dyn Fn(&str) -> Vec<(String, String)>,
    blocks: &mut Vec<PageBlock>,
) {
    let fold = derived.contracts.len() > FOLD_AFTER;
    if let Some(at) = blocks.iter().position(|b| b.key == "derived-contracts") {
        if fold && let Some(block) = blocks.get_mut(at) {
            block.html = fold_groups(&block.html, &derived.contracts);
        }
        blocks.insert(
            at,
            PageBlock {
                key: "derived-contract-index".to_owned(),
                html: index_html(derived, coverage, fold),
            },
        );
    }
    if derived.scenarios.len() > FOLD_AFTER
        && let Some(block) = blocks.iter_mut().find(|b| b.key == "derived-scenarios")
    {
        block.html = fold_scenarios(&block.html, derived.scenarios.len());
    }
}

const OPEN: &str = "[NEEDS CLARIFICATION:";

/// The content of the list item that holds only the marker of the escaped
/// `question`: after the item's opening tag, optionally a `<p>`, up to `</li>`.
fn marker_item(list: &str, question: &str) -> Option<std::ops::Range<usize>> {
    let (at, close) = list.match_indices(OPEN).find_map(|(at, _)| {
        let close = at + list.get(at..)?.find("</li>")?;
        list.get(at..close)?
            .contains(question)
            .then_some((at, close))
    })?;
    let head = list.get(..at)?;
    let open = head.rfind("<li")?;
    let content = open + head.get(open..)?.find('>')? + 1;
    matches!(head.get(content..)?, "" | "<p>").then_some(content..close)
}

/// Replaces the paragraph that holds only the marker of `question`, or the
/// list item that does, with the control `html`. A paragraph keeps its block
/// key; no match leaves the text as it is.
fn swap_marker(blocks: &mut [PageBlock], question: &str, html: &str) {
    let question = esc(question);
    let held_item = blocks
        .iter_mut()
        .filter(|block| {
            !block.key.starts_with("derived-")
                && (block.html.starts_with("<ul") || block.html.starts_with("<ol"))
        })
        .find_map(|block| marker_item(&block.html, &question).map(|range| (block, range)));
    if let Some((block, range)) = held_item {
        block.html.replace_range(range, html);
        return;
    }
    let held = blocks.iter_mut().find(|block| {
        !block.key.starts_with("derived-")
            && block.html.starts_with("<p ")
            && block.html.matches(OPEN).count() == 1
            && block
                .html
                .split_once('>')
                .is_some_and(|(_, text)| text.starts_with(OPEN))
            && block.html.contains(&question)
    });
    if let Some(block) = held {
        let own = format!("data-block=\"{}\"", esc(&block.key));
        let derived = html
            .split_once("data-block=\"")
            .and_then(|(_, rest)| rest.split_once('"'));
        if let Some((key, _)) = derived {
            block.html = html.replacen(&format!("data-block=\"{key}\""), &own, 1);
        }
    }
}

/// Adds the derived parts of the ADR or plan `model` to its `blocks`, each
/// next to the block of the heading it belongs to (the end when none matches).
/// A plan gets the decisions overview only, and only with 2 or more rows.
pub(super) fn derive(
    state: &ConsoleState,
    model: &ViewModel,
    headings: &[Heading],
    blocks: &mut Vec<PageBlock>,
) {
    let adr = model.detected.record_type == RecordType::Adr;
    let derived = parse_derived(&model.source);
    let overview = &derived.overview;
    if !adr && overview.rows.len() < 2 + usize::from(overview.titled) {
        return;
    }
    let index = state.records.index();
    let coverage = |id: &str| -> Vec<(String, String)> {
        index
            .pipes
            .iter()
            .filter(|pipe| pipe.contracts.iter().any(|found| found == id))
            .map(|pipe| (pipe.id.clone(), pipe.status.clone()))
            .collect()
    };
    let (placed, _parts) = render_derived(
        &derived,
        &coverage,
        open_threads(state, &model.path),
        headings,
    );
    let (controls, placed): (Vec<_>, Vec<_>) = placed
        .into_iter()
        .partition(|part| part.key.starts_with("derived-clarify-"));
    if adr {
        for (part, marker) in controls
            .iter()
            .zip(derived.clarify.iter().filter(|m| m.leading))
        {
            swap_marker(blocks, &marker.question, &part.html);
        }
    }
    for part in placed
        .into_iter()
        .filter(|part| adr || part.key == "derived-overview")
    {
        let found = blocks.iter().position(|block| block.key == part.after);
        let at = match found {
            Some(heading) if part.before => heading,
            Some(heading) => {
                let derived_after = blocks
                    .iter()
                    .skip(heading + 1)
                    .take_while(|block| block.key.starts_with("derived-"))
                    .count();
                heading + 1 + derived_after
            }
            None => blocks.len(),
        };
        blocks.insert(
            at,
            PageBlock {
                key: part.key,
                html: part.html,
            },
        );
    }
    if adr {
        fold_long(&derived, &coverage, blocks);
    }
    for source in &overview.ids {
        let Some(heading) = blocks.iter().position(|block| block.key == source.heading) else {
            continue;
        };
        for block in blocks.iter_mut().skip(heading + 1) {
            if let Some(html) = tag_source(&block.html, source.tag, source.nth, &source.id) {
                block.html = html;
                break;
            }
        }
    }
    for target in overview.rows.iter().filter_map(|row| row.target.as_deref()) {
        for block in blocks
            .iter_mut()
            .filter(|block| !block.key.starts_with("derived-"))
        {
            if let Some(html) = tab_stop(&block.html, target) {
                block.html = html;
                break;
            }
        }
    }
}

/// The content of `main` for an ADR: one column with no rails.
/// The header strip follows the record header; the record ends with the
/// same margin, composer and templates as every record page.
pub(super) fn page(state: &ConsoleState, built: &Built, updated: &str, needs: usize) -> String {
    let derived = parse_derived(&built.model.source);
    let mut header = derived.header.clone();
    if let Some(next) = &header.superseded_by {
        header.successor_links = super::typed::supersedes(state, &built.model.path, next);
    }
    let open = derived
        .overview
        .rows
        .iter()
        .filter(|row| row.state.is_open())
        .count();
    let strip = strip_html(&header, open, open_threads(state, &built.model.path));
    let path = esc(&built.model.path);
    let mut out = format!(
        "<article id=\"record\" class=\"adr-page\" data-path=\"{path}\" data-topic=\"record\" \
         data-key=\"{path}\" data-rev=\"{}\">\n{}{strip}\n",
        esc(&built.model.rev),
        record::header(built, updated, needs),
    );
    for block in &built.blocks {
        out.push_str(&block.html);
        out.push('\n');
    }
    out.push_str("</article>\n");
    out.push_str(&record::margin(built));
    out.push_str(record::COMPOSER);
    out.push_str(record::TEMPLATES);
    out
}
