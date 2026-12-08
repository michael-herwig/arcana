# hex-time

An inline relative time such as "5 seconds ago" that keeps itself current.

- **Attributes:** `datetime` (an RFC 3339 timestamp). The element's text is the server's fallback.
- **Content:** the fallback text. When `datetime` parses, the text becomes the age in English from `Intl.RelativeTimeFormat` with `numeric: "auto"`, in the largest whole unit from years down to seconds. A timestamp in the future reads as now. An absent or unparsable `datetime` leaves the fallback text untouched.
- **Title:** the absolute time, from `toLocaleString`, is written to `title` on every render.
- **Updating:** one shared timer re-renders every connected instance. The next tick comes after the shortest delay any instance needs: 5 s while the age is under a minute, 30 s under an hour, 5 min under a day, and 1 h beyond. Connecting an instance or changing its `datetime` re-renders at once; disconnecting removes it, and the timer stops when none are left.
- **Receives:** nothing from the event stream.
- **Announcing:** never. It has no `role` or `aria-live` and never writes to `hex-status`; the text changes in place.
- **Sends:** nothing. Not interactive.
