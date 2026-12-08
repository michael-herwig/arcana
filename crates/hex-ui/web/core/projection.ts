// A block's projection text and the offsets of a selection in it, in UTF-16
// code units. The rules are in contracts/projection.md.
export interface SelectionAnchor {
  start: number;
  end: number;
  exact: string;
  prefix: string;
  suffix: string;
}

const CONTEXT = 32;

function textOf(parent: Node): string {
  let text = "";
  for (const child of parent.childNodes) {
    if (child instanceof Text) text += child.data;
    else if (child instanceof Element) {
      if (child.getAttribute("data-proj") === "skip") continue;
      text += child.localName === "br" ? "\n" : textOf(child);
    }
  }
  return text;
}

export function blockProjection(block: Element): string {
  return textOf(block);
}

export function recordProjection(blocks: readonly Element[]): string {
  return blocks.map(blockProjection).join("\n\n");
}

// The projected text before a boundary point: the clone of the block's
// content up to that point keeps partial ancestors and their attributes.
function offsetOf(block: Element, node: Node, offset: number): number {
  const head = block.ownerDocument.createRange();
  head.setStart(block, 0);
  head.setEnd(node, offset);
  return textOf(head.cloneContents()).length;
}

const isHigh = (unit: number): boolean => unit >= 0xd800 && unit <= 0xdbff;
const isLow = (unit: number): boolean => unit >= 0xdc00 && unit <= 0xdfff;

export function selectionAnchor(block: Element, range: Range): SelectionAnchor {
  const text = blockProjection(block);
  const start = offsetOf(block, range.startContainer, range.startOffset);
  const end = offsetOf(block, range.endContainer, range.endOffset);
  let from = Math.max(0, start - CONTEXT);
  if (from > 0 && isLow(text.charCodeAt(from)) && isHigh(text.charCodeAt(from - 1))) from += 1;
  let to = Math.min(text.length, end + CONTEXT);
  if (to < text.length && isLow(text.charCodeAt(to)) && isHigh(text.charCodeAt(to - 1))) to -= 1;
  return {
    start,
    end,
    exact: text.slice(start, end),
    prefix: text.slice(from, start),
    suffix: text.slice(end, to),
  };
}
