# hex-time

An inline time that reads "5 seconds ago" at first, then a local clock time or date as it ages, and keeps itself current.

- **Attributes:** `datetime` (an RFC 3339 timestamp). The element's text is the server's fallback.
- **Content:** the fallback text. When `datetime` parses, the text is chosen by age, in the browser's locale and time zone from `Intl`: under a minute and under an hour read "12 seconds ago" and "5 minutes ago"; later today a clock time such as "14:32"; yesterday "yesterday 14:32"; earlier this year "8 Dec, 14:32"; older a date with the year. A timestamp in the future reads as now. An absent or unparsable `datetime` leaves the fallback text untouched.
- **Title:** the full local date and time, from `toLocaleString` with `dateStyle: "full"` and `timeStyle: "medium"`, is written to `title` on every render. The ISO value stays in `datetime`.
- **Updating:** one shared timer re-renders every connected instance. The next tick comes after the shortest delay any instance needs: 5 s while the age is under a minute, 30 s under an hour, 5 min under a day, and 1 h beyond a day. Connecting an instance or changing its `datetime` re-renders at once; disconnecting removes it, and the timer stops when none are left.
- **Receives:** nothing from the event stream.
- **Announcing:** never. It has no `role` or `aria-live` and never writes to `hex-status`; the text changes in place.
- **Sends:** nothing. Not interactive.
