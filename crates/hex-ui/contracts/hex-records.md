# hex-records

The records overview: what needs you, then every record grouped by program, kind or none.

- **Attributes:** `kinds` (as `hex-relations`); `status` (open, all or needs-you; default open); `group` (program, kind or none; default program); `limit` (1 to 200 per group; default 50).
- **Layout:** the "Needs you" strip with zero counts shown; filter links that carry the query and work without script; program groups with a pipeline strip per plan in wave order; records outside programs; superseded and archived records in a closed `details`.
- **Rows:** anchor `rec-<kind>-<file slug>`; a pipeline cell is `rec-<plan slug>--pipe-<id lower>`, a ready cell outlined with the word "ready".
- **Keys** (scoped to the focused list, behind the shortcuts preference): `j`, `k`, Up and Down move rows; Left and Right move between pipeline cells; Enter opens; `l` opens the trace of the plan; `/` focuses the text filter (labelled "Filter the records (the palette stays on Ctrl+K)" in the key sheet, because it takes `/` from the global palette key on this page).
- **Filter:** the text field (`data-act="records.filter"`) hides non-matching rows in place and mirrors the text (at most 200 characters) to `q` with `history.replaceState`. After each change it announces "Showing <n> of <m> records" when the count changed, and when every row is hidden it shows the paragraph `[data-records-empty]`, "No records match the filter. Clear it to see all records." Without script the field does nothing and the filter links carry the query.
- **Receives:** nothing. The root's `data-count` text ("Showing 7 of 29") goes to `announce()` on load.
- **Targets:** each row (`rec-<kind>-<file slug>`) and each pipeline cell.
