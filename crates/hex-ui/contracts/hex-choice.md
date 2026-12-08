# hex-choice

A fieldset of options that sends the picked values and shows the acknowledged outcome.

The server emits `<hex-choice id [multiple] [submit] [against]>` around a `<form data-act="choose">` holding a `fieldset` with a `legend` and the options explorer: a `.list` (one `hex-option` row per option, an "Other, explain" row, the answer bar) beside a `.view` (a caption and one `section.panel` per option, plus hidden diff `template`s). The nearest ancestor `[data-path]` gives the `path`. Nothing is checked before the reader picks.

## Attributes

- `id` (required): the control name sent with the answer.
- `multiple`: checkboxes instead of radio inputs.
- `submit`: the Send button's label.
- `against`: the option value Compare starts from.
- `data-s="answered"`: the answered state: the list is a vertical tab list (`role=tablist`, one tab per option, the chosen one marked), the panels are tab panels, and the bar reads "Answered: <label>" with Compare.
- `data-matrix`: set by the server on a choice of six or more options when a matrix names it: the matrix's `id`, the target of the Compare note's link.
- `data-cmp`: set by script while Compare is open.

## Keys

Only with focus inside and single-key shortcuts on. `1` to `9` pick the nth option (a checkbox toggles) and the panel follows; once answered they show option n. `a` sends the recommended option. `v` opens and closes Compare; Esc closes it. Enter sends the pick. Inside a `hex-decision` or an inbox row the explorer binds no key. Comment mode silences all of them.

## View

The panel of the picked row shows, every other panel is `hidden="until-found"`. The caption reads "Showing the recommended option. Not picked.", "Showing <label>. Your pick: <label>, not sent." or, after find in page reveals a panel, "Showing <label>, found by search. Your pick: <label or none>."; find only changes the view. The list sits 240 px beside the panel when the choice is 900 px wide or more, else above it. Without script every panel shows and the form sends nothing.

## Sends

`choose {path, control, values[, note]}`: `values` are the checked inputs' values in document order; with Other checked `values` holds `other` and `note` the textarea text. The Send button is `aria-busy` and `aria-disabled` until the ack. Send with nothing picked sends nothing and says "Pick one of <n> options before sending".

## Acks

- `applied`: the list becomes the view-only tab list, focus is on the selected tab and the status says "Sent <label>. Answered. Options are now view only." once. Undo returns to the radio group with focus on the checked radio.
- `not_applied`: the group stays editable with a note tied to the fieldset by `aria-describedby`: the ack's `error.message`, else "Not sent. Send it again."; Send reads "Send again" unless the error is not retryable.
- `unknown`: the same note placement, always "The answer may not have arrived. Check before you answer again."
- A new Send clears the note.

## Compare

The Compare button (`aria-pressed`) or `v` replaces the panels with a region headed "Comparing <shown> with <base>" (the base marked "(recommended)" when it is); the heading takes focus and the status adds "<k> of <n> rows differ." Leaving puts focus back on the button and says "Compare closed.". The facet table has a column per option up to five, a row per facet plus Preview and Matrix total, "not written" for a missing cell, and the "Only differences" checkbox with "Showing <k> of <n> rows"; six to nine options show the shown option and the base with a link to the matrix that names the choice (`data-matrix`), else to the list. Below 720 px two columns remain and the first column is sticky; the table sits in a labelled scroll region with no focusable cell. The base is `against` or the recommended option while open and the chosen option once answered; the native "Compare with" select changes it, and picking the base moves it. The preview diff is the pre-rendered pair (removed and added swapped when the order is reversed), else the previews side by side; nothing enters the URL.
