//! The diagram pipeline's hub: the walker hands every `mermaid` fence and
//! every `diagram` container to [`render_block`] (C-3501), `hex lint` asks
//! [`lint`] for the refusals of a source, and under `test-seams` the fuzz
//! target calls [`fuzz_source`]. The stages in between (preflight, reader,
//! checks) each own a file.

mod block;
pub mod check;
pub mod comments;
pub mod frame;
pub mod link;
pub mod model;
pub mod preflight;
pub mod reader;
pub mod text;
pub mod types;

use model::Refusal;

/// One diagram source and what the walker knows around it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Request<'a> {
    /// The diagram text: the fence body, or the container body without its closer.
    pub(crate) source: &'a str,
    /// The element attributes of a container; empty for a fence.
    pub(crate) attrs: &'a str,
    /// The fence `title` or the container `caption`.
    pub(crate) caption: Option<&'a str>,
    /// The fence `desc`; a container has none.
    pub(crate) takeaway: Option<&'a str>,
    /// The block's own id, already `x-<id>`, when the fence or container has one.
    pub(crate) own: Option<&'a str>,
    /// The file line of the opener (the fence or the `:::diagram` line): the
    /// source's first line stands on the next, and 0 puts it on line 1.
    pub(crate) line: u32,
}

/// The source of a diagram that is not drawn, shown as a code block.
pub(crate) struct SourceView<'a> {
    /// The block's id, already claimed through [`Page::claim`].
    pub(crate) id: &'a str,
    pub(crate) text: &'a str,
    /// The file line of the opener; line `n` of `text` stands on `opener + n`.
    pub(crate) opener: u32,
    /// The line of `text`, counted from 1, that carries the refusal.
    pub(crate) error: Option<u32>,
}

/// What a block takes from the page it is written into: its ids, its comment
/// target and the code block of its source.
pub(crate) trait Page {
    /// The id the block's ids start from: the enclosing anchor, else `diagram`.
    fn base(&self) -> String;
    /// A page-unique id derived from `id`.
    fn claim(&mut self, id: String) -> String;
    /// The comment-target attributes of the block, named after `caption`.
    fn target(&mut self, own: Option<&str>, caption: &str) -> String;
    /// The diagrams of the record that count against `MAX_BLOCKS`, this one included.
    fn drawn(&mut self) -> usize;
    /// Writes `view` as a code block, highlighted by the `mermaid` language.
    fn source_view(&mut self, view: &SourceView<'_>, out: &mut String);
    /// Where a `%% link` of the block leads, or `None` when the link is refused
    /// (no such node, a scheme, a climb, an anchor the page does not hold yet).
    fn href(&self, link: &model::Link, outline: &model::Outline) -> Option<String>;
}

/// Writes the block of `request` into `out`. Returns whether the block wrote
/// a stage the page must load the diagram assets for.
pub(crate) fn render_block(page: &mut dyn Page, request: &Request<'_>, out: &mut String) -> bool {
    block::render(page, request, out)
}

/// What [`lint_at`] found: the refusals, and the preflighted text and
/// outline they came from when preflight let the source through.
#[derive(Debug, Clone)]
pub struct Linted {
    /// The refusals in record order; every `line` is a file line.
    pub refusals: Vec<Refusal>,
    /// The preflighted source and its outline; `None` after a preflight refusal.
    pub read: Option<(model::Preflighted, model::Outline)>,
}

/// [`lint`] for a source whose first line stands on `first_line` of the record.
#[must_use]
pub fn lint_at(source: &str, first_line: u32) -> Linted {
    match preflight::preflight_at(source, first_line) {
        Ok(preflighted) => {
            let outline = reader::read(&preflighted);
            let refusals = check::check(&outline)
                .into_iter()
                .map(|mut refusal| {
                    refusal.line = refusal
                        .line
                        .map(|line| preflighted.file_line(line).unwrap_or(line));
                    refusal
                })
                .collect();
            Linted {
                refusals,
                read: Some((preflighted, outline)),
            }
        }
        Err(refusal) => Linted {
            refusals: vec![refusal],
            read: None,
        },
    }
}

/// The refusals of one diagram source in record order, as `hex lint` reports
/// them: the preflight refusal when there is one, else what the checks find
/// in the reader's outline. A source that draws gives none.
#[must_use]
pub fn lint(source: &str) -> Vec<Refusal> {
    lint_at(source, 1).refusals
}

/// The fuzz target's entry: any bytes through preflight, the reader and the
/// checks. It never panics and never draws.
#[cfg(feature = "test-seams")]
#[must_use]
pub fn fuzz_source(data: &[u8]) -> Vec<Refusal> {
    lint(&String::from_utf8_lossy(data))
}
