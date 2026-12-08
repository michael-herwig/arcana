# hex-interface-change

A card for one changed user-facing surface: a CLI verb, a config key, an HTTP route, a file format.

- **Attributes:** `id` and `label` (the interface name) and `surface` and `kind` (added, changed, removed or deprecated) are required; `compat` (compatible, breaking or unknown; default unknown); `ref` (a repo-relative path with an optional anchor, or an https URL); `option` (an option value of the choice it belongs to).
- **Content:** prose and tables, then its `example` blocks. A `breaking` change shows the pill "breaking".
- **Where:** only under `## Interface changes` or in a review record.
- **Pairing:** `example` blocks with `side=before` and `side=after` sit as columns.
- **Targets:** the element (`x-<id>`) and each example (`<key>/ex<n>`).
- **Sends and receives:** nothing. Example text is data; the console never runs it.
