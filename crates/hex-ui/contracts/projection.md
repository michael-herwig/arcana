# Projection

The text rules that turn a block of served HTML into the string whose UTF-16 offsets a comment anchor uses. The browser (`web/core/projection.ts`) and the Rust projection of the console server must give the same result for every case of `e2e/fixtures/projection.json`. `proj_version` is `1`; a change to any rule below is a new version.

## Block text

A block is an element with a `data-block` attribute. Its projection is built from the HTML5 parse of the served markup:

1. Walk the block's descendants in document order.
2. A text node adds its data unchanged. There is no whitespace collapsing, trimming or entity handling beyond the parse: a newline and the indent after it in the source are part of the text.
3. A `br` element adds `\n`.
4. An element with `data-proj="skip"` is left out with everything under it. The server marks copy buttons, heading copy-links, chips it adds and the "updated" chip.
5. Everything else adds nothing: comments, other elements' tags, attributes, the content of `template`.

## Record text

The projection of a record is the projections of its blocks in document order, joined by `\n\n`. A record with one block has no separator.

## Offsets

Offsets count UTF-16 code units of the block text, so an astral character such as an emoji counts 2. An offset is `0` at the start of the block text and the text length at its end.

A DOM boundary point (node, offset) maps to the length of the block text that precedes it. A point inside a skipped subtree maps to the length before that subtree, so a selection that ends in a skipped chip ends where the chip begins.

## Anchor of a selection

For a selection inside one block, with `start` and `end` the offsets of its boundary points and `text` the block text:

- `exact` is `text[start, end)`.
- `prefix` is the up to 32 code units before `start`, `suffix` the up to 32 code units from `end`.
- Both clip at the block edges: they never reach into the neighbouring block or the `\n\n` separator.
- A cut that falls between the two halves of a surrogate pair drops the whole pair from the prefix or suffix, so a prefix or suffix is never a lone surrogate and may hold 31 units.

A selection whose `exact` is empty is not anchorable.

## Corpus

`e2e/fixtures/projection.json` has `version` and two lists.

`cases`: `name`, `block` (the outer HTML of one block element), `text` (its projection), `selection` (`start` and `end`, each `{path, offset}`; `path` is the child-node indexes from the block element, `[]` being the block itself, and `offset` is the DOM offset in that node), and `expect` (`start`, `end`, `exact`, `prefix`, `suffix`).

`records`: `name`, `blocks` (the outer HTML of each block element, in order) and `text` (the record projection).
