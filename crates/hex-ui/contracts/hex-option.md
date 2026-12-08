# hex-option

One option of a choice, with an optional recommended mark.

The server emits `<hex-option value [recommended] [effort] [door]>` around one `label` that wraps a number hint (`kbd`), a native input, the title, a clamped summary and the chips (Recommended, Chosen, Matrix total, Effort, door). The option's body is its panel in the choice's `.view`, never inside the label. The element adds no behaviour of its own; `hex-choice` reads its inputs and owns the keys.

## Attributes

- `value` (required): the value of the wrapped input.
- `effort`, `door`: shown as chips on the row.
- `recommended`: the option carries `<span class="rec">recommended</span>`. The word is always in the markup; the brass diamond is drawn by CSS before it, so the mark is never colour alone.

## Look

The input keeps a 24 by 24 hit box and draws a diamond (a square for checkboxes). A checked option takes the brass wash and a brass edge; forced colours use system colours.
