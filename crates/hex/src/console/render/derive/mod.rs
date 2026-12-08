//! The parts derived from a record's own text: header, outcome, options,
//! ledger, contract and scenario cards and the timeline. Each parser
//! reads source lines; a trigger that does not parse is an [`Unparsed`]:
//! the page keeps the source and adds a note, the lint a warning.

mod cards;
mod clarify;
mod header;
mod html;
mod ledger;
mod options;
mod overview;
mod ruler;
mod scan;
mod timeline;

#[cfg(test)]
mod tests;

pub(crate) use cards::{Contract, Scenario};
pub(crate) use clarify::Clarify;
pub(crate) use header::{Header, strip_html};
pub(crate) use html::{render, tab_stop, tag_source};
pub(crate) use ledger::Ledger;
pub(crate) use options::{Form, Opt, Options, Outcome};
pub(crate) use overview::Overview;
pub(crate) use ruler::Ruler;
pub(crate) use timeline::Row;

use comrak::nodes::Node;

use super::ids;
use scan::{Src, fields};

/// A trigger that matched and did not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unparsed {
    /// The 1-based line of the trigger.
    pub(crate) line: u32,
    /// The part's name: `outcome`, `options`, `ledger`, `contract`, `timeline`.
    pub(crate) part: &'static str,
    pub(crate) reason: String,
    /// The heading text of the section that holds the source, for the note.
    pub(crate) heading: String,
}

/// Everything the derived parts read from one record.
#[derive(Debug, Default)]
pub(crate) struct Derived {
    pub(crate) header: Header,
    /// The block key of that heading: the overview and the ruler follow it.
    pub(crate) title_key: String,
    pub(crate) overview: Overview,
    /// The clarification markers, each a `clarify-<n>` control.
    pub(crate) clarify: Vec<Clarify>,
    /// The slot ruler; `None` for a record with no `# ADR` title.
    pub(crate) ruler: Option<Ruler>,
    pub(crate) options: Option<Options>,
    pub(crate) outcome: Option<Outcome>,
    pub(crate) ledger: Option<Ledger>,
    pub(crate) contracts: Vec<Contract>,
    /// The `## Contracts` heading text, for placing the cards.
    pub(crate) contracts_heading: String,
    pub(crate) scenarios: Vec<Scenario>,
    /// The `## Scenarios` heading text, for placing the rows.
    pub(crate) scenarios_heading: String,
    pub(crate) timeline: Vec<Row>,
    /// The `## Changelog` heading text, for placing the timeline.
    pub(crate) timeline_heading: String,
    pub(crate) unparsed: Vec<Unparsed>,
}

#[cfg(test)]
thread_local! {
    static RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times this thread has run the derived-part parsers.
#[cfg(test)]
pub(crate) fn parse_runs() -> usize {
    RUNS.with(std::cell::Cell::get)
}

thread_local! {
    static LAST: std::cell::RefCell<Option<(String, std::rc::Rc<Derived>)>> =
        const { std::cell::RefCell::new(None) };
}

/// [`parse`] of the record last parsed on this thread, kept so the lint, the
/// slot check and the page of one render read one parse. It holds one record
/// and outlives the render, because the page build reads it after `render_record`
/// returns; a thread keeps at most that one source and parse until it exits.
pub(crate) fn parse_shared(source: &str) -> std::rc::Rc<Derived> {
    shared(source, || parse(source))
}

/// [`parse_shared`] for a caller that already holds the parsed `root` of `source`.
pub(crate) fn parse_shared_in(root: Node<'_>, source: &str) -> std::rc::Rc<Derived> {
    shared(source, || parse_in(root, source))
}

fn shared(source: &str, make: impl FnOnce() -> Derived) -> std::rc::Rc<Derived> {
    if let Some(hit) = LAST.with(|last| {
        last.borrow()
            .as_ref()
            .filter(|(text, _)| text == source)
            .map(|(_, derived)| std::rc::Rc::clone(derived))
    }) {
        return hit;
    }
    let derived = std::rc::Rc::new(make());
    LAST.with(|last| *last.borrow_mut() = Some((source.to_owned(), std::rc::Rc::clone(&derived))));
    derived
}

/// Parses the derived parts of the record `source`.
pub(crate) fn parse(source: &str) -> Derived {
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, source, &super::directive::options());
    parse_in(root, source)
}

/// [`parse`] of the already parsed `root` of `source`.
pub(crate) fn parse_in(root: Node<'_>, source: &str) -> Derived {
    #[cfg(test)]
    RUNS.with(|runs| runs.set(runs.get() + 1));
    let src = Src::new(source);
    let mut unparsed = Vec::new();
    let timeline = timeline::parse(&src, &mut unparsed);
    let amended = timeline
        .iter()
        .filter(|row| row.amendment)
        .map(|row| row.date.clone())
        .max();
    let header = header::parse(&src, amended);
    let options = options::parse_options(&src, &mut unparsed);
    let outcome = options::parse_outcome(&src, options.as_ref(), &header.status, &mut unparsed);
    let ledger = ledger::parse(&src, &mut unparsed);
    let contracts = cards::parse_contracts(&src, &mut unparsed);
    let heading_of = |name: &str| {
        src.find(2, &[name])
            .and_then(|at| src.heading(at))
            .map_or_default(|(_, text)| text.to_owned())
    };
    unparsed.sort_by_key(|u| u.line);
    let heading = (0..src.len())
        .find_map(|at| src.heading(at).filter(|(level, _)| *level == 1))
        .map_or("", |(_, text)| text);
    let title = heading
        .strip_prefix("ADR:")
        .unwrap_or(heading)
        .trim()
        .to_owned();
    let clarify = clarify::parse(&src);
    let overview = overview::parse(&src, &title, &header.status, outcome.as_ref(), &clarify);
    Derived {
        title_key: ids::slug(heading),
        overview,
        clarify,
        ruler: ruler::parse(&src, root, source),
        header,
        options,
        outcome,
        ledger,
        contracts,
        contracts_heading: heading_of("contracts"),
        scenarios: cards::parse_scenarios(&src),
        scenarios_heading: heading_of("scenarios"),
        timeline,
        timeline_heading: heading_of("changelog"),
        unparsed,
    }
}

/// The `## Metadata` fields of `src`.
fn metadata(src: &Src<'_>) -> Vec<(String, String)> {
    src.find(2, &["metadata"])
        .map_or_default(|at| fields(src, src.body(at)))
}
