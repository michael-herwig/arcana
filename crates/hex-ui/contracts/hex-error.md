# hex-error

The static message the server shows in place of a directive it could not render.

- **Attributes:** none authored; `data-line` holds the source line number.
- **Content:** the source line as `<code>` and one sentence as `<p>`, both from the server.
- **Upgrade:** adds the line number (`span.hex-error-line`, shown as "line N") before the content when `data-line` is set.
- **ARIA:** no role and no `aria-live`; it is not `role="alert"`, so it is not announced.
- **Sends and receives:** nothing.
