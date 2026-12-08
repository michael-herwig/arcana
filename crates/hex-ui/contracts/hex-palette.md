# hex-palette

The command palette: a native `<dialog>` holding an APG combobox over a listbox of the page's headings, steps, decisions and commands. One per page; without script the dialog stays closed.

## Markup

`hex-palette` wraps one `dialog` that carries `data-act="palette.backdrop"`. Inside, in order: an `sr-only` title, a `.palin` row with a labelled `input[role="combobox"]` (`data-act="palette.query"`, `aria-controls` naming the listbox), the `ul[role="listbox"]`, a `p[data-none]` for the no-match text (both start empty or hidden), a `p.sr-only[role="status"][data-count]` for the spoken result count, and a `.hint` line of keys. The element takes no attributes of its own.

## Opening and closing

- `Ctrl+K`, `Cmd+K` and `/` run the `palette.open` key handler. `/` is a single key, so it follows the shortcuts preference and does nothing inside a text field; `Ctrl+K` and `Cmd+K` always work.
- The dialog opens with `showModal()` and focus on the input; the opener is remembered.
- `Esc` (the shell's `layer.close`), a click on the backdrop, or running an entry closes it. Closing by `Esc` or backdrop returns focus to the opener; running an entry moves focus to its target, or back to the opener for a command.

## Entries

Built each time the palette opens, commands first, then page entries in document order.

- Commands: Go to the inbox, Go home, Cycle the theme, Keyboard shortcuts, Toggle single-key shortcuts. The first four use the key sheet's wording and press the shell's controls (`header a[data-nav]`, `[data-act="theme.cycle"]`, `[data-act="keys.show"]`); Toggle single-key shortcuts flips `shortcuts` in `hex-shell[data-prefs]` (the shell keeps the live theme there) and sends `prefs.set` with the live theme when the page has a socket.
- Page entries: `h1` to `h6`, `hex-step` and `hex-decision` elements, and pipeline rows (`[id^="pipe-"]`), that have an `id` and a label. A heading's label is its text, a step's the text of its heading, a decision's its `ref` and question, a pipeline row's its `th` and first `td`. Elements inside the palette are skipped. Following one sets `location.hash` to the id and focuses the element.
- Each option shows its label and its kind (Heading, Pipeline, Step, Decision, Command) as text.

## Filter

Case-insensitive substring over label and id. Entries whose label or id starts with the query come first, then the other matches, each in document order. At most 50 are shown.

## Keys in the input

Down and Up move the active option and wrap; Home and End jump to the ends; Enter follows the active option. DOM focus stays on the input; `aria-activedescendant` names the active option (`aria-selected="true"`). Typing resets the active option to the first.

## ARIA and states

- `role="combobox"` with `aria-expanded` (`true` while there are results), `aria-controls` and `aria-autocomplete="list"`.
- No match: the listbox is hidden, `aria-expanded="false"`, `aria-activedescendant` is removed, and the `[data-none]` text reads `No entry matches “query”.` The same text, and the result count for a non-empty query, are written to the dialog's own `[data-count]` status node: the page's live region is inert while the dialog is modal.
- No socket frames are sent except `prefs.set` from Toggle single-key shortcuts.
