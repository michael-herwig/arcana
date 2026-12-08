//! The comment targets of a diagram's nodes (C-3545): the rows of "Diagram as
//! text" carry `data-c="n-<node id>"`, which with the block's key is the key
//! `<block key>/n-<node id>`, and an `a.cm` mark that names the node.

use super::model::{Node, NodeKind};
use super::text::label_of;
use crate::console::render::{esc, valid_key};

/// The `data-c` attribute of `node`'s row in the text alternative, or `None`
/// for a node that takes no comment: a pseudostate, a bar, a choice, a note,
/// or an id that makes `<block>/n-<id>` fail the key grammar.
#[must_use]
pub fn node_target(node: &Node, block: &str) -> Option<String> {
    if matches!(
        node.kind,
        NodeKind::Start
            | NodeKind::End
            | NodeKind::Fork
            | NodeKind::Join
            | NodeKind::Choice
            | NodeKind::Note
    ) || node.id.is_empty()
        || node.id.contains('/')
    {
        return None;
    }
    let segment = format!("n-{}", node.id);
    valid_key(&format!("{block}/{segment}")).then(|| format!("data-c=\"{}\"", esc(&segment)))
}

/// The mark that ends the row `row` of `node`: a link the client turns into
/// the composer, named after the node and `caption`.
/// Its text is chrome, so the projection and the target walk skip it; its
/// `data-label` hands the parts index the node's label.
#[must_use]
pub fn node_mark(node: &Node, row: &str, caption: Option<&str>) -> String {
    let mut name = format!("Comment on node \"{}\"", label_of(node));
    if let Some(caption) = caption.filter(|c| !c.trim().is_empty()) {
        name = format!("{name} in diagram \"{caption}\"");
    }
    format!(
        "<a class=\"cm\" href=\"#{}\" role=\"button\" data-act=\"comment.node\" data-c-skip \
         data-proj=\"skip\" data-label=\"{}\" aria-label=\"{}\">Comment</a>",
        esc(row),
        esc(&label_of(node)),
        esc(&name)
    )
}
