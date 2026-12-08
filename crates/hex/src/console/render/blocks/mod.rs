//! The `tabs`, `formats`, `compare` and `matrix` directives and the
//! `formats=` fence.

pub(super) mod compare;
pub(super) mod formats;
mod matrix;
mod show;
pub(super) mod tabs;
pub(super) mod weights;

use comrak::nodes::Node;
use hex_ui::Directive;

use super::walk::Walk;

/// Writes the directive's element and returns true; false while the part is
/// not built, and the walker writes the plain element around its children.
pub(super) fn part(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) -> bool {
    match def.name.as_str() {
        "tabs" => tabs::render(walk, node, def, pairs, out),
        "compare" => compare::render(walk, node, def, pairs, out),
        "formats" => show::container(walk, node, def, pairs, out),
        "matrix" => matrix::render(walk, node, def, pairs, out),
        _ => return false,
    }
    true
}

/// Writes a fence carrying `formats=` as its own `formats` element; false for
/// any other fence.
pub(super) fn fence(walk: &mut Walk<'_>, node: Node<'_>, out: &mut String) -> bool {
    show::fence(walk, node, out)
}

/// Writes a table whose second header is `Weight` as a matrix; false for any
/// other table.
pub(super) fn derived_table(walk: &mut Walk<'_>, node: Node<'_>, out: &mut String) -> bool {
    matrix::derived(walk, node, out)
}

/// First and last source line of `node`, 1-based.
fn lines_of(node: Node<'_>) -> (usize, usize) {
    let pos = node.data().sourcepos;
    (pos.start.line, pos.end.line)
}
