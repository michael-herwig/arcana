# hex-shell

The page chrome: skip link, top bar, theme toggle, status bar and keyboard sheet. The gallery's `shell.html` is its server HTML.

## Attributes

- `data-ws`: the socket URL. Absent means no socket; the status bar then reads "No live session".
- `data-prefs`: the embedded preferences as JSON, `{"theme": "light" | "dark" | "system", "shortcuts": false}`. Malformed JSON falls back to the defaults.

## Parts

- The skip link is the first focusable element and targets `main`.
- The top bar holds the brand, the views (`a[data-nav]`, the current one marked `aria-current="page"`), the theme toggle and the key sheet button. The inbox link carries `data-unread-seed` (the server's `[[item id, thread, signature]]`) and a hidden `[data-unread-badge]`; the shell shows the unread count from `core/unread.ts` there and, with a count above zero, writes ", N unread" into the screen-reader-only `[data-unread-name]` span after it, so the link reads "Inbox, N unread" (an `aria-label` would fail the label-in-name rule against the visible count). A rise in the count is announced once through `hex-status` ("N unread in the inbox"); the badge itself is `aria-hidden`.
- The views are Home, Records, Inbox and Activity. The Home link carries `data-records-seed` (the escaped JSON `{"recs": [[path, kind, title, state, open, updated, active]], "decisions": [[item id, record]]}` of the active records, those with open clarifications and the waiting decision items) and a hidden `[data-waiting-badge]`, which shows the count of records that wait for the human and writes ", N waiting" into the screen-reader-only `[data-waiting-name]` span after it, so the link reads "Home, N waiting". Under the bar sits `[data-ribbon]` (a region named "Active records", hidden when nothing is active): the count `a.rb-count` linking to `/#home-active` and, beside it, one link per active record; on a narrow screen only the count shows. `parts/records-live.ts` keeps all of it, the `[data-ov]` lists and the `[data-ro]` tables in step with the events below.
- The status bar holds `[data-conn]` (No live session, Connecting, Live, Reconnecting, Console stopped; it follows the `data-conn` attribute the socket link keeps on `hex-shell`; on a terminal stop it shows the `data-conn-reason` text instead, the cause and the user's next step), `[data-session]` (hidden until the first `session` event), the needs-you link `a[data-needs]` (the server renders its text; it is then written from the session-wide counter in `core/needs.ts`: "Nothing needs you", "1 needs you", "N need you") and a `?` hint.
- The key sheet is a native `<dialog id="keys">` opened with `showModal()`. Its rows are written from `listKeys()` each time it opens: global keys, then the keys registered by page elements.

## Events received

- `session` (`state` working, idle, waiting): sets `[data-session]` and its state glyph.
- `decision` (`id`, `state`; the `inbox` topic): moves the needs-you counter. Open and proceeded decisions count; the first value is the one the server rendered, and a decision first seen as open adds one, as answered or expired takes one away. A blocked step never counts.
- `notice` (`message`): passed to `announce`.
- `records.changed` (`change` created, changed or removed, `path`, `kind`, `title`, `state`, `prev_state` when the state moved, `open`, `active`, `updated`; the `records` topic, which every page declares): updates the Home badge, the ribbon, the Active and Waiting lists and the rows of every records table, and earns a toast with a link: "New ADR: title" for a created record, "Plan title: executing → review" for a state that moved. Other edits earn none. Notices within 1 s become one toast, and more than 3 become "N records changed" linking to `/records`. A toast is announced through `hex-status`, dismisses itself and keeps still under `prefers-reduced-motion`; the initial load earns none.
- `inbox.item` (the `inbox` topic): a decision item that is pending or handed off adds its record to Waiting until it is answered, expired or withdrawn.
- `thread.reply` (`record`, `thread`, `id`, `excerpt`; the `inbox` topic): an agent message in a thread whose record the page does not watch; it moves the unread signature like a `comment` event.

## Events sent

- `prefs.set` with `theme` (`system`, `light`, `dark`) and `shortcuts`, after each theme change, only when the page has a socket. A refused ack shows a failure note on the theme toggle and a fail toast.

## Keys

The shell registers `nav.inbox` (`g i`), `nav.home` (`g h`), `nav.records` (`g o`, opens `/records`), `next.pending` (`n`), `theme.cycle` (`t`), `keys.show` (`?`) and `layer.close` (`Esc`). `palette.open` belongs to `hex-palette`; `nav.decisions` (`g d`) is a global entry whose handler the record navigation part registers only on a page with a decisions overview, so elsewhere it does nothing. Single keys and sequences act outside text inputs only, are off when the `shortcuts` preference is off and do nothing while a modal dialog is open; Ctrl+K and `Esc` always work. `n` looks only inside `main`, never at the status bar or toasts. A `g` sequence times out after 1 s. `Esc` closes the topmost open dialog (the one opened last) and focus returns to the control that opened it.

## Theme

The toggle cycles auto, light and dark. `data-theme` is set on the root element for light and dark and removed for auto. The shell writes the live theme into `data-prefs` on every change, so it is the one owner other elements read. A failed `prefs.set` ack is shown only for the latest one sent.

## ARIA

The theme toggle and the key sheet button carry `aria-keyshortcuts`. The key sheet is labelled by its heading. State is shown by a glyph and a word, never colour alone.
