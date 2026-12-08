# hex-example

One before, after or standalone sample of an interface, inside `hex-interface-change`.

- **Attributes:** `mode` (pseudo or executed) is required; `id`; `label`; `side` (before, after or only; default only); `shape` (cli, config, http or code; default cli); `exit`, `at` and `ev` (all three required for `executed`, forbidden for `pseudo`; `ev` names an `hex-evidence` block).
- **Pseudo:** a hatched frame with the pill "illustrative, not run"; it may use `<placeholder>` and carries no output.
- **Executed:** shows "run at <at>, exit <exit>" and its real output, shortened only by an explicit `[... <n> lines omitted]` line.
- **Content:** one fence plus optional prose.
- **Targets:** the element and its code (`x-<id>`).
- **Sends and receives:** nothing.
