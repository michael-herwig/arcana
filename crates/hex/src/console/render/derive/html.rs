//! The HTML of the derived parts and their comment targets. Every part is
//! server-derived text, so it carries `data-proj="skip"`, and each
//! target is recorded through the same `Targets` collector the walker uses.

use super::overview::{Row, State as RowState};
use super::ruler::Entry;
use super::scan::inline;
use super::{Clarify, Derived, Form, Ledger, Opt, Options, Outcome, Overview, Ruler, Unparsed};
use crate::console::render::ids::{Spec, TargetKind, Targets, quoted, slug, target_for};
use crate::console::render::rules::slots::State;
use crate::console::render::{Heading, Part, esc, put};

/// Coverage of a contract id: `(pipeline, state)` pairs of the plans that cover it.
pub(crate) type Coverage<'a> = &'a dyn Fn(&str) -> Vec<(String, String)>;

/// `html` with `id` and `tabindex="-1"` on its `n`th (from 0) `tag`; the
/// body rows only when `tag` is `tr`. `None` when there is no such element.
pub(crate) fn tag_source(html: &str, tag: &str, nth: usize, id: &str) -> Option<String> {
    let open = format!("<{tag}");
    let mut from = if tag == "tr" { html.find("<tbody")? } else { 0 };
    let mut seen = 0;
    loop {
        let at = from + html.get(from..)?.find(&open)?;
        let after = at + open.len();
        from = after;
        if !html.get(after..)?.starts_with([' ', '>']) {
            continue;
        }
        if seen == nth {
            let tag_end = after + html.get(after..)?.find('>')?;
            if html.get(after..tag_end)?.contains(" id=\"") {
                return None;
            }
            let (head, tail) = html.split_at(after);
            return Some(format!("{head} id=\"{}\" tabindex=\"-1\"{tail}", esc(id)));
        }
        seen += 1;
    }
}

/// `html` with `tabindex="-1"` on the element whose id is `id`.
pub(crate) fn tab_stop(html: &str, id: &str) -> Option<String> {
    let needle = format!(" id=\"{}\"", esc(id));
    let at = html.find(&needle)?;
    let end = at + needle.len();
    let tag_start = html.get(..at)?.rfind('<')?;
    let tag_end = end + html.get(end..)?.find('>')?;
    if html.get(tag_start..tag_end)?.contains(" tabindex=") {
        return None;
    }
    let (head, tail) = html.split_at(end);
    Some(format!("{head} tabindex=\"-1\"{tail}"))
}

fn overview_row(row: &Row) -> String {
    let (mark, word) = row.state.words();
    let stop = row
        .target
        .as_deref()
        .and_then(|key| target_for(key).ok())
        .unwrap_or_default();
    let question = match &row.target {
        Some(target) => format!("<a href=\"#{}\">{}</a>", esc(target), inline(&row.question)),
        None => inline(&row.question),
    };
    format!(
        "<tr{stop}><th scope=\"row\">{question}</th>\
         <td><span class=\"state\"><span aria-hidden=\"true\">{mark}</span> {word}</span></td>\
         <td>{}</td></tr>",
        inline(&row.answer)
    )
}

fn overview_table(caption: &str, rows: &[&Row]) -> String {
    let body: String = rows.iter().map(|row| overview_row(row)).collect();
    format!(
        "<table><caption>{caption}</caption><thead><tr><th scope=\"col\">Question</th>\
         <th scope=\"col\">State</th><th scope=\"col\">Answer</th></tr></thead>\
         <tbody>{body}</tbody></table>"
    )
}

fn overview_html(overview: &Overview, threads: usize, targets: &mut Targets) -> String {
    let data_c = target(
        targets,
        ("decisions", None, ""),
        TargetKind::Overview,
        "Decisions in this record",
        0,
    );
    let (open, decided): (Vec<&Row>, Vec<&Row>) =
        overview.rows.iter().partition(|row| row.state.is_open());
    let mut out = format!(
        "<section class=\"derived overview\" id=\"decisions\" data-block=\"derived-overview\" \
         data-proj=\"skip\" aria-labelledby=\"decisions-h\"{data_c}>\
         <h2 id=\"decisions-h\" tabindex=\"-1\">Decisions in this record</h2>"
    );
    if open.is_empty() {
        out.push_str("<p>Nothing waits for you.</p>");
    } else {
        out.push_str(&overview_table("Questions that wait for you", &open));
    }
    if !decided.is_empty() {
        let defaults = decided
            .iter()
            .filter(|row| row.state == RowState::AgentDefault)
            .count();
        put!(
            out,
            "<details{}><summary>Decided here: {} (agent defaults: {defaults})</summary>{}</details>",
            if open.is_empty() { " open" } else { "" },
            decided.len(),
            overview_table("Decided and defaulted questions", &decided),
        );
    }
    let noun = if threads == 1 { "thread" } else { "threads" };
    put!(
        out,
        "<footer><a href=\"#comments\">{threads} open {noun}</a>"
    );
    if overview.markers >= 2 {
        put!(
            out,
            " <button type=\"button\" class=\"btn btn-g\" data-act=\"clarify.accept-all\" \
             data-count=\"{0}\">Accept all {0} recommendations</button>",
            overview.markers
        );
    }
    out.push_str("</footer></section>");
    out
}

fn ruler_html(ruler: &Ruler, contracts: usize) -> String {
    let (mut filled, mut unfilled) = (0_usize, 0_usize);
    let mut items = String::new();
    for entry in &ruler.entries {
        let link = |href: &str| {
            let stop = target_for(href.trim_start_matches('#')).unwrap_or_default();
            format!("<a href=\"{}\"{stop}>{}</a>", esc(href), esc(&entry.name))
        };
        let anchor = entry.anchor.as_deref().map(|a| format!("#{a}"));
        let (name, mark, word) = match entry.state {
            State::Filled => {
                filled += 1;
                (anchor.as_deref().map(link), "\u{2713}", "filled")
            }
            State::NotApplicable => (anchor.as_deref().map(link), "N/A", "N/A"),
            State::Empty => {
                unfilled += 1;
                let word = if ruler.error { "not filled" } else { "empty" };
                (anchor.as_deref().map(link), "\u{25cb}", word)
            }
            State::Missing => {
                unfilled += 1;
                if ruler.error {
                    (
                        Some(link(&format!("#slot-{}", entry.slug))),
                        "\u{25cb}",
                        "not filled",
                    )
                } else {
                    (None, "\u{25cb}", "not in this record")
                }
            }
            State::Absent => continue,
        };
        let count = if entry.slug == "contracts" && contracts > 0 {
            format!(" <span class=\"count\">{contracts}</span>")
        } else {
            String::new()
        };
        put!(
            items,
            "<li>{}{count} <span aria-hidden=\"true\">{mark}</span> <span class=\"word\">{word}</span></li>",
            name.unwrap_or_else(|| esc(&entry.name)),
        );
    }
    for (text, anchor) in &ruler.extras {
        let stop = target_for(anchor).unwrap_or_default();
        put!(
            items,
            "<li><a href=\"#{}\"{stop}>{}</a> <span class=\"word\">extra</span></li>",
            esc(anchor),
            esc(text)
        );
    }
    format!(
        "<nav class=\"derived slots\" data-block=\"derived-slots\" data-proj=\"skip\" \
         aria-label=\"Slots\"><details open><summary>Slots: {filled} filled, {unfilled} not filled\
         </summary><ol>{items}</ol></details></nav>"
    )
}

fn placeholder_html(entry: &Entry, heading: bool, targets: &mut Targets) -> String {
    let key = format!("slot-{}", entry.slug);
    let data_c = target(
        targets,
        (&key, None, ""),
        TargetKind::Slot,
        &format!("{} (not filled)", entry.name),
        0,
    );
    let prefill = format!("Please fill the {} slot. {}", entry.name, entry.instruction);
    format!(
        "<section class=\"derived slot-ph\" id=\"{key}\" tabindex=\"-1\" data-block=\"derived-{key}\" \
         data-proj=\"skip\"{data_c}>{}<span class=\"pill\" data-s=\"pending\">Not filled</span>\
         <p>{}</p><button type=\"button\" class=\"btn btn-g\" data-act=\"slot.fill\" \
         data-kind=\"slot\" data-target=\"{key}\" data-body=\"{}\">Ask the agent to fill</button></section>",
        if heading {
            format!("<h2>{}</h2>", esc(&entry.name))
        } else {
            String::new()
        },
        esc(entry.instruction),
        esc(&prefill),
    )
}

/// A derived block and where it goes: after the block of the heading `after`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Placed {
    /// The block comes before the block `after` instead of after it.
    pub(crate) before: bool,
    /// The block key (heading id) the block follows.
    pub(crate) after: String,
    pub(crate) key: String,
    pub(crate) html: String,
}

/// Records a target and returns its `data-c` attribute, empty when the key is taken.
fn target(
    targets: &mut Targets,
    (base, id, path): (&str, Option<&str>, &str),
    kind: TargetKind,
    label: &str,
    line: u32,
) -> String {
    let at = usize::try_from(line).ok().filter(|at| *at > 0);
    targets
        .target(&Spec {
            base,
            id,
            path,
            kind,
            label,
            lines: at.map(|at| (at, at)),
            span: None,
        })
        .unwrap_or_default()
}

/// The base key and `id` attribute of a card the contract names by `id`
/// (`outcome`, `ledger`): the id when the page has it free, else the card's
/// block key, which is what the client sends for an element with no id.
fn card_key(targets: &mut Targets, id: &str) -> (String, String) {
    if targets.take(id) {
        (id.to_owned(), format!(" id=\"{id}\""))
    } else {
        (format!("derived-{id}"), String::new())
    }
}

fn options_html(options: &Options, outcome: Option<&Outcome>, targets: &mut Targets) -> String {
    let mut out = String::from(
        "<section class=\"derived options\" data-block=\"derived-options\" data-proj=\"skip\" \
         aria-label=\"Options\">",
    );
    for opt in &options.items {
        let id = format!("option-{}", opt.position);
        let chosen =
            outcome.is_some_and(|o| o.word == "Chosen" && o.picked.contains(&opt.position));
        let data_c = target(
            targets,
            (&id, Some(&id), ""),
            TargetKind::OptionCard,
            &opt.label,
            0,
        );
        let anchor = if targets.take(&id) {
            format!(" id=\"{id}\"")
        } else {
            String::new()
        };
        put!(
            out,
            "<article class=\"option-card\"{anchor}{data_c}{}><h3>{}</h3>{}<p>{}</p></article>",
            if chosen { " data-chosen" } else { "" },
            inline(&opt.label),
            if chosen {
                "<span class=\"pill\" data-s=\"done\">Chosen</span>"
            } else {
                ""
            },
            inline(&opt.summary),
        );
    }
    out.push_str("</section>");
    out
}

fn outcome_html(outcome: &Outcome, options: Option<&Options>, targets: &mut Targets) -> String {
    let (base, id_attr) = card_key(targets, "outcome");
    let data_c = target(
        targets,
        (&base, None, ""),
        TargetKind::Outcome,
        &format!("{} option", outcome.word),
        outcome.line,
    );
    let mut out = format!(
        "<section class=\"derived outcome\"{id_attr} data-block=\"derived-outcome\" data-proj=\"skip\"{data_c}>\
         <h3>{} option</h3><p>",
        outcome.word
    );
    let label_of = |position: usize| -> Option<&Opt> {
        options.and_then(|o| o.items.iter().find(|opt| opt.position == position))
    };
    let links: Vec<String> = outcome
        .picked
        .iter()
        .map(|&position| {
            let label = label_of(position).map_or_else(String::new, |opt| inline(&opt.label));
            format!("<a href=\"#option-{position}\">{label}</a>")
        })
        .collect();
    out.push_str(&if links.is_empty() {
        inline(&outcome.value)
    } else {
        links.join(", ")
    });
    out.push_str("</p>");
    if !outcome.unresolved.is_empty() && !outcome.picked.is_empty() {
        put!(out, "<p>{}</p>", inline(&outcome.unresolved.join(", ")));
    }
    if let Some(options) = options.filter(|o| o.form == Form::Choice) {
        for &position in &outcome.picked {
            let Some(opt) = label_of(position) else {
                continue;
            };
            let id = format!("option-{position}");
            let anchor = if targets.take(&id) {
                format!(" id=\"{id}\"")
            } else {
                String::new()
            };
            put!(
                out,
                "<div class=\"option-card\"{anchor}><strong>{}</strong> {}</div>",
                inline(&opt.label),
                inline(&opt.summary)
            );
        }
        if let Some(id) = &options.choice_id {
            if outcome.proposed {
                out.push_str("<span class=\"pill\" data-s=\"pending\">Awaiting you</span> ");
            }
            put!(out, "<a href=\"#x-{}\">The options</a>", esc(id));
        }
    }
    if !outcome.rationale.is_empty() {
        put!(out, "<p>Rationale: {}</p>", inline(&outcome.rationale));
    }
    out.push_str("</section>");
    out
}

fn ledger_html(ledger: &Ledger, targets: &mut Targets) -> String {
    let (base, id_attr) = card_key(targets, "ledger");
    let data_c = target(
        targets,
        (&base, None, ""),
        TargetKind::Ledger,
        "Consequences",
        0,
    );
    let mut out = format!(
        "<section class=\"derived ledger\"{id_attr} data-block=\"derived-ledger\" data-proj=\"skip\"{data_c}>"
    );
    let columns = [
        ("gains", "Gains", &ledger.gains),
        ("costs", "Costs", &ledger.costs),
        ("risks", "Risks", &ledger.risks),
    ];
    for (slug, title, items) in columns {
        if items.is_empty() {
            continue;
        }
        put!(
            out,
            "<div class=\"col\" data-col=\"{slug}\"><h3>{title}</h3><ul>"
        );
        for (n, item) in items.iter().enumerate() {
            let data_c = target(
                targets,
                (&base, None, &format!("{slug}/li{}", n + 1)),
                TargetKind::LedgerItem,
                &quoted(item),
                0,
            );
            put!(out, "<li{data_c}>{}</li>", inline(item));
        }
        out.push_str("</ul></div>");
    }
    if let Some(text) = &ledger.confirmation {
        put!(out, "<p class=\"check\">Confirmation: {}</p>", inline(text));
    }
    if let Some(text) = &ledger.reversibility {
        put!(
            out,
            "<span class=\"chip door\">Reversibility: {}</span>",
            inline(text)
        );
    }
    out.push_str("</section>");
    out
}

/// Real names only: a `none` or dash in the Test column names no test.
fn tests_of(derived: &Derived, id: &str) -> Vec<String> {
    let mut tests: Vec<String> = Vec::new();
    for scenario in derived
        .scenarios
        .iter()
        .filter(|s| s.contracts.iter().any(|c| c == id))
    {
        let test = scenario.test.trim();
        let real = !test.is_empty()
            && !test.eq_ignore_ascii_case("none")
            && !test.starts_with(['-', '\u{2014}']);
        if real && !tests.iter().any(|known| known == test) {
            tests.push(test.to_owned());
        }
    }
    tests
}

fn contracts_html(derived: &Derived, coverage: Coverage<'_>, targets: &mut Targets) -> String {
    let mut out = String::from(
        "<section class=\"derived contracts\" data-block=\"derived-contracts\" data-proj=\"skip\" \
         aria-label=\"Contract cards\">",
    );
    for contract in &derived.contracts {
        let id = contract.id.to_ascii_lowercase();
        let label = format!("{} {}", contract.id, contract.name);
        let data_c = target(
            targets,
            (&id, Some(&id), ""),
            TargetKind::Contract,
            label.trim(),
            contract.line,
        );
        put!(
            out,
            "<article class=\"contract-card\" id=\"{id}\"{data_c}><h3>{}</h3><p class=\"cov\">",
            inline(label.trim())
        );
        let covered = coverage(&contract.id);
        if covered.is_empty() {
            out.push_str("<span class=\"chip\">Uncovered</span>");
        } else {
            let by: Vec<String> = covered
                .iter()
                .map(|(pipe, state)| format!("{} ({})", esc(pipe), esc(state)))
                .collect();
            put!(out, "Covered by: {}", by.join(", "));
            let tests = tests_of(derived, &contract.id);
            if !tests.is_empty() {
                let shown: Vec<String> = tests
                    .iter()
                    .map(|test| format!("<code>{}</code>", esc(test)))
                    .collect();
                put!(out, " \u{b7} test {}", shown.join(", "));
            }
        }
        out.push_str("</p>");
        let amended = derived
            .timeline
            .iter()
            .filter(|row| row.amendment && row.ids.contains(&contract.id))
            .map(|row| row.date.as_str())
            .max();
        if let Some(date) = amended {
            put!(
                out,
                "<span class=\"pill\" data-s=\"info\">Amended {}</span>",
                esc(date)
            );
        }
        out.push_str("</article>");
    }
    out.push_str("</section>");
    out
}

fn scenarios_html(derived: &Derived, targets: &mut Targets) -> String {
    let mut out = String::from(
        "<section class=\"derived scenarios\" data-block=\"derived-scenarios\" data-proj=\"skip\" \
         aria-label=\"Scenario rows\">",
    );
    for scenario in &derived.scenarios {
        let id = scenario.id.to_ascii_lowercase();
        let data_c = target(
            targets,
            (&id, Some(&id), ""),
            TargetKind::Scenario,
            &scenario.id,
            scenario.line,
        );
        put!(
            out,
            "<article class=\"scenario-row\" id=\"{id}\"{data_c}><h3>{}</h3>\
             <p>Given {} \u{b7} When {} \u{b7} Then {}</p><p>Test: \
             <span class=\"pill\" data-s=\"pending\">not run</span> {}</p></article>",
            esc(&scenario.id),
            inline(&scenario.given),
            inline(&scenario.when),
            inline(&scenario.then),
            if scenario.test.is_empty() {
                String::new()
            } else {
                format!("<code>{}</code>", esc(&scenario.test))
            },
        );
    }
    out.push_str("</section>");
    out
}

fn timeline_html(derived: &Derived, targets: &mut Targets) -> String {
    let mut out = String::from(
        "<section class=\"derived timeline\" data-block=\"derived-timeline\" data-proj=\"skip\" \
         aria-label=\"Timeline\"><ol>",
    );
    for row in &derived.timeline {
        let key = targets.claim(format!("amendment-{}", row.date));
        let data_c = target(
            targets,
            (&key, Some(&key), ""),
            TargetKind::Amendment,
            &quoted(&row.title),
            row.line,
        );
        put!(
            out,
            "<li id=\"{key}\"{data_c}><time>{}</time> ",
            esc(&row.date)
        );
        if row.amendment {
            out.push_str("<span class=\"pill\" data-s=\"info\">Amended</span> ");
        }
        put!(out, "{}", inline(&row.title));
        if !row.author.is_empty() {
            put!(
                out,
                " <span class=\"author\">{}</span>",
                inline(&row.author)
            );
        }
        out.push_str("</li>");
    }
    out.push_str("</ol></section>");
    out
}

/// The small `hex-choice` of a marker: its radio group is the one
/// `hex-choice.ts` drives, so the client adds nothing but the confirmation
/// of "Accept all". The page swaps the `data-block` for its paragraph's key.
fn clarify_html(marker: &Clarify, targets: &mut Targets) -> String {
    let id = format!("clarify-{}", marker.n);
    let label = format!("Clarify: {}", marker.question);
    let data_c = target(
        targets,
        (&id, None, ""),
        TargetKind::Clarify,
        &label,
        marker.line,
    );
    let accept = format!("Accept recommendation: {}", marker.recommended);
    let reason = if marker.reason.is_empty() {
        String::new()
    } else {
        format!("<p class=\"summary\">{}</p>", esc(&marker.reason))
    };
    let (row, button, panel, shown) = if marker.recommended.is_empty() {
        (
            String::new(),
            String::new(),
            String::new(),
            "Showing Other. Not picked.",
        )
    } else {
        (
            format!(
                "<hex-option value=\"accept\" recommended id=\"{id}-1\"><label>\
                 <kbd aria-hidden=\"true\" data-proj=\"skip\">1</kbd> \
                 <input type=\"radio\" name=\"{id}\" value=\"accept\"> \
                 <span class=\"ttl\">{accept}</span> <span class=\"rec\">recommended</span>\
                 </label></hex-option>",
                accept = esc(&accept)
            ),
            " <button type=\"button\" class=\"btn\" data-act=\"accept\" data-value=\"accept\" \
             data-proj=\"skip\">Accept (a)</button>"
                .to_owned(),
            format!(
                "<section class=\"panel\" id=\"{id}-1-panel\" role=\"region\" \
                 aria-labelledby=\"{id}-1-h\" data-opt=\"accept\"><h3 id=\"{id}-1-h\">{}</h3>\
                 {reason}</section>",
                esc(&accept)
            ),
            "Showing the recommended option. Not picked.",
        )
    };
    format!(
        "<hex-choice id=\"{id}\" class=\"clarify\" data-block=\"derived-{id}\" data-proj=\"skip\" \
         data-q=\"{q}\" data-sig=\"{sig}\"{data_c}><form data-act=\"choose\"><fieldset>\
         <legend>{label}</legend><div class=\"ex\"><div class=\"list\">{row}\
         <div class=\"other-row\" id=\"{id}-other\"><label>\
         <input type=\"radio\" name=\"{id}\" value=\"other\"> \
         <span class=\"ttl\" data-proj=\"skip\">Other, explain</span></label></div>\
         <div class=\"bar\"><span class=\"pick\" data-proj=\"skip\">Your pick: none</span> \
         <button type=\"submit\" class=\"btn btn-p\" data-proj=\"skip\">Send</button>{button}</div>\
         </div><div class=\"view\"><p class=\"cap\" data-proj=\"skip\">{shown}</p>{panel}\
         <section class=\"panel other\" id=\"{id}-other-panel\" role=\"region\" \
         aria-labelledby=\"{id}-other-h\" data-opt=\"other\">\
         <h3 id=\"{id}-other-h\" data-proj=\"skip\">Other, explain</h3>\
         <label for=\"{id}-other-note\" data-proj=\"skip\">Your answer in words</label>\
         <textarea id=\"{id}-other-note\" name=\"note\" rows=\"4\" maxlength=\"2000\"></textarea>\
         </section></div></div></fieldset></form></hex-choice>",
        q = esc(&slug(&marker.question)),
        sig = marker.sig(),
        label = esc(&label),
    )
}

fn note_html(unparsed: &Unparsed, number: usize) -> String {
    format!(
        "<hex-callout kind=\"note\" data-block=\"derived-note-{number}\" data-proj=\"skip\" \
         data-c-skip><p>Not parsed as {}: {}</p></hex-callout>",
        esc(unparsed.part),
        inline(&unparsed.reason)
    )
}

/// The blocks of `derived` and the comment targets they carry.
pub(crate) fn render(
    derived: &Derived,
    coverage: Coverage<'_>,
    threads: usize,
    written: &[Heading],
) -> (Vec<Placed>, Vec<Part>) {
    let mut targets = Targets::default();
    // The record's own heading ids stay the page's anchors: no derived card repeats one.
    for heading in written {
        targets.reserve(&heading.id);
    }
    let mut placed: Vec<Placed> = Vec::new();
    let mut add = |after: &str, key: &str, html: String| {
        placed.push(Placed {
            before: false,
            after: slug(after),
            key: key.to_owned(),
            html,
        });
    };
    if !derived.overview.rows.is_empty() {
        add(
            &derived.title_key,
            "derived-overview",
            overview_html(&derived.overview, threads, &mut targets),
        );
    }
    if let Some(ruler) = &derived.ruler {
        add(
            &derived.title_key,
            "derived-slots",
            ruler_html(ruler, derived.contracts.len()),
        );
    }
    // Placed by the page in the place of the paragraph that holds the marker.
    for marker in derived.clarify.iter().filter(|marker| marker.leading) {
        add(
            "",
            &format!("derived-clarify-{}", marker.n),
            clarify_html(marker, &mut targets),
        );
    }
    for (number, unparsed) in derived.unparsed.iter().enumerate() {
        add(
            &unparsed.heading,
            &format!("derived-note-{number}"),
            note_html(unparsed, number),
        );
    }
    let options = derived.options.as_ref();
    if let Some(found) = options.filter(|o| o.form != Form::Choice) {
        add(
            &found.heading,
            "derived-options",
            options_html(found, derived.outcome.as_ref(), &mut targets),
        );
    }
    let resolved = |outcome: &&Outcome| options.is_none() || !outcome.picked.is_empty();
    if let Some(outcome) = derived.outcome.as_ref().filter(resolved) {
        add(
            &outcome.heading,
            "derived-outcome",
            outcome_html(outcome, options, &mut targets),
        );
    }
    if let Some(ledger) = &derived.ledger {
        add(
            &ledger.heading,
            "derived-ledger",
            ledger_html(ledger, &mut targets),
        );
    }
    if !derived.contracts.is_empty() {
        add(
            &derived.contracts_heading,
            "derived-contracts",
            contracts_html(derived, coverage, &mut targets),
        );
    }
    if !derived.scenarios.is_empty() {
        add(
            &derived.scenarios_heading,
            "derived-scenarios",
            scenarios_html(derived, &mut targets),
        );
    }
    if !derived.timeline.is_empty() {
        add(
            &derived.timeline_heading,
            "derived-timeline",
            timeline_html(derived, &mut targets),
        );
    }
    placed.extend(placeholders(derived, &mut targets));
    (placed, targets.into_parts())
}

/// The "Not filled" placeholders of a ruler whose findings are errors.
fn placeholders(derived: &Derived, targets: &mut Targets) -> Vec<Placed> {
    let error = derived.ruler.as_ref().is_some_and(|ruler| ruler.error);
    derived
        .ruler
        .iter()
        .filter(|_| error)
        .flat_map(|ruler| &ruler.entries)
        .filter_map(|entry| {
            let missing = entry.state == State::Missing;
            if !missing && entry.state != State::Empty {
                return None;
            }
            let anchor = if missing {
                entry.before.clone()
            } else {
                entry.anchor.clone()
            };
            Some(Placed {
                before: missing,
                after: anchor.unwrap_or_default(),
                key: format!("derived-slot-{}", entry.slug),
                html: placeholder_html(entry, missing, targets),
            })
        })
        .collect()
}
