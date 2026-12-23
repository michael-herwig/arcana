# hex-relations

The records a record or a pipeline is tied to, as a list or a trace.

- **Attributes:** `of` (a record path, `pipe-<id>`, `<record>#pipe-<id>` or a step reference; default this record); `depth` (1 or 2; default 1); `kinds` (plan, adr, discussion, research, goal, spec, review); `view` (list or trace; default list).
- **List:** rows grouped per edge verb, each a link with a state pill.
- **Trace:** walks from the work back to its reasons: pipeline, plan, contracts covered, owning ADRs, source discussion and research, goal, branches and `Hex-Step:` commits of the plan, then "Also touches". A commit without a `Hex-Plan:` trailer that no merge explains is listed with "names no plan". A merged pipeline whose step boxes are unticked reads "step boxes not ticked", never "0 of <n>".
- **Targets:** the element and each row (`<key>/<record ref>`).
- **Sends and receives:** nothing; the server renders the edges.
