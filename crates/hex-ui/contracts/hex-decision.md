# hex-decision

A decision record in the states open, proceeded, answered and expired.

The server emits `<hex-decision id ref data-s>` with a question line (`.glyph` with the state word), an optional `[data-field=answer]` line and, while the decision can be answered, a `role="group"` of native buttons. `ref` is the decision id. Until the queue record exists the gallery uses the stub fields `id`, `state`, `question`, `options`, `answer`.

## States

- `open`: option buttons `data-act="decision.answer" data-option=<value>`; the recommended one carries `.rec`.
- `proceeded`: the agent went on with an option. `data-act="decision.confirm"` accepts it, `data-act="decision.reverse" data-option=<other>` reverses to a different option.
- `answered`: the answer line shows; the group is hidden.
- `expired`: the buttons are `disabled`.
- Approval gate: awaiting is `open`, approved and rejected are `answered` with the answer line "Answer: approved" or "Answer: rejected". There is no gate directive.

## Keys

While focus is inside: `a` presses the recommended option when open (a note says so when none is recommended) or confirms when proceeded; `x` reverses when proceeded (a note when there is no different option or more than one); `1` to `9` press the nth option button. A one-way decision ignores all of them, on every page. There is no undo key. The key bindings are released when the element leaves the page and made again when it returns.

## Something else

An open decision that can be answered here carries a textarea "Something else? Send as a comment" and a "Send as comment" button. The button dispatches a bubbling `hex:comment-request` with `detail {text, key}` (`key` is `ref`); the comment handler anchors it. The decision stays open, and the keys above are off while the textarea has focus. A one-way or fallback decision has no such box.

## Sends

`decision.answer {decision, option}` for every answer, confirm and reverse: `decision` is `ref`. The pressed button is `aria-busy` until the ack. An `applied` ack settles the decision as answered with `Answer: <label>`, where the label is the pressed button's visible text without its key hint and recommended mark; the same text is announced.

## Receives

- A `decision` event `{id, state, answer?}` whose `id` equals `ref` patches only `data-s`, the glyph word and its `data-s`, the answer line's text (created if absent; removed when the new state is not answered and no answer is given) and the buttons' `disabled` state. When the focused button becomes disabled or hidden by answering or expiring, focus moves to the answer line, else to the question line (both `tabindex="-1"`). States are open, proceeded, answered, expired, awaiting, approved, rejected; any other state is ignored.
- An ack with error class `policy` shows "This decision is one-way: ratify through hex-gate. It stays open." in a note tied to the group by `aria-describedby`; the decision stays open. An `unknown` outcome shows "The answer may not have arrived. Check the decision before you answer again."; any other error shows its message, else "Not sent. Send it again."

## Answer treatment by credential

- Link: an ancestor `data-hex-credential="link"` marks the session page. An `applied` ack to `decision.answer` is a proposal, not an answer: no confirmation is asked, the decision stays open, and a note tied to the group names the decision and says it was sent as a proposal, with a Withdraw button (`data-act="decision.withdraw"`) that sends `inbox.withdraw {id: <answer action id>}`. An `applied` withdraw ack removes the note; any other outcome shows its message and keeps the button.
- Paired: under an ancestor `data-hex-gate`, `a`, `x` and `1` to `9` on a two-way decision open a modal `<dialog>` naming the decision and the option with a verb label. Focus starts on Cancel and Enter confirms. Clicking a button answers directly. A one-way decision still ignores the keys.
- Signed: a one-way answer arrives only through the gate's confirm view, never from this element.
- Without either marker the element settles on `applied` as before.

## One-way decisions

A one-way decision (`data-class="one_way"`, set by the server) carries a link to the confirm view instead of buttons, on the session page and on a page served under `<html data-hex-gate="1">` alike. The element sends no `decision.answer` for it and the CSS hides any `role="group"` inside it, so no session-port approve exists. The server wraps the link in `<p data-field="gate-link">` and emits the link as an absolute gate-origin URL, `http://hex-gate.localhost:<port>/confirm/<sid>/<decision id>`, because the confirm view is served only on the gate origin and a relative link would resolve on the session origin (adr_0033 C-3313, C-3339). The element treats `href` as opaque. The server percent-encodes the `<sid>` and `<decision id>` segments, since the decision id comes from agent-written data, and serves gate pages with `Referrer-Policy: no-referrer` so the session id in the path does not leak through the `Referer` header. The element and the CSS read the attribute from any ancestor, so the gallery shows the state as a static example by putting `data-hex-gate="1"` on the example's panel, not on `html`.

## Fallback

The server sets `data-fallback` on a one-way decision when the console has no consent path (adr_0031 C-3116). The value is `not_running`, `not_paired` or `key_missing`; any other value reads as `not_running`. The element hides the `[data-field=gate-link]` element with `hidden` and appends one `<p class="note" data-field="fallback">` holding the line below. Removing the attribute removes the line and shows the link again. The attribute is observed, so a morph that changes it updates the card without a reload. No answer control appears in any case, and a `link` answer still records a proposal for a two-way decision.

| `data-fallback` | Line |
|---|---|
| `not_running` | Answer in the session. hex-gate is not running. |
| `not_paired` | Answer in the session. This browser is not paired with hex-gate. |
| `key_missing` | Answer in the session. hex-gate's key is missing; answers cannot be verified. |
