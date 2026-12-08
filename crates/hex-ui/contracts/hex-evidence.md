# hex-evidence

One piece of proof for an interface change: what kind it is, where it came from, and whether it passed.

- **Attributes:** `id`, `level` (none, static, unit, contract, black-box, real-env or probe), `source` (ran, ci, cited or planned) and `result` (pass, fail, not-run or unknown) are required. `covers` names `hex-interface-change` ids; `test`, `cmd`, `at`, `run` and `step` carry the source's own facts; `by` is author or review (default author); `label`.
- **Source rules:** `ran` needs `cmd` and `at`; `ci` needs `run` and `at`; `cited` needs `test`; `planned` needs `test` and `step`. The allowed `result` follows the source.
- **Levels** are kinds, never a ladder, and are never summed. A probe, a static check, a cited test and a planned test never qualify as a pass.
- **Look:** level, source and result as words with a glyph; colour is never the only cue. A `ran` claim reads "author's claim" until a `by=review` block with the same `cmd` and `at` passes.
- **Where:** the same scope as `hex-interface-change`; at most 64 per record.
- **Sends and receives:** nothing.
