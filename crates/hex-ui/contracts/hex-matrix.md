# hex-matrix

A weighted decision matrix: criteria in rows, options in columns, a computed total per option.

- **Attributes:** `id` (required); `label`; `for` (the id of the choice whose option values are the column headers); `scale` (the highest score, 2 to 10; default 5).
- **Content:** one table whose header is `Criterion | Weight |` then one column per option. Scores are integers from 0 to `scale`; weights sum to 1.00 within 0.01.
- **Totals:** computed exactly and shown to 2 decimals; an authored `Total` row is checked and never trusted. The margin sentence states the leader and whether a single weight shift of 0.10 flips it.
- **Show only differences:** a native checkbox hides rows where every option scores equally and tells `hex-status` "Showing <k> of <n> criteria".
- **Look:** a score is the number plus a bar by class `s0` to `s<scale>`; once the choice is answered the chosen column gets a border and the word "Chosen".
- **Targets:** the element, each row (`x-<id>/r-<criterion slug>`) and each cell (`x-<id>/r-<criterion slug>/c-<option value>`).
- **Derived form:** a table whose second header cell is `Weight` renders the same way with no directive.
- **Totals for a choice:** `totals_for_choice` in `crates/hex/src/console/render/blocks/weights.rs` returns the exact total per option of the matrix that names a choice; the options explorer reads it.
- **Sends and receives:** the checkbox action `matrix-diff` only; the row filter is client state and is never sent.
