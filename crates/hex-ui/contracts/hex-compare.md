# hex-compare

2 to 4 children set against each other, side by side or as a line diff.

- **Attributes:** `id` (required); `label`; `view` (side or diff; default side); `base` (the 1-based child the others are compared with; default 1).
- **Side:** a CSS grid in columns when the container fits n times 34ch, else the children stack in source order.
- **Diff:** needs every child to be a fence of one language. One DOM order of `del` and `ins` lines, changed words in `mark` and underlined, a +/- gutter, sr-only "Added:" and "Removed:", and a caption "Lines changed versus <base title>: <n>". Unchanged runs over 6 lines fold. A diff that exceeds its deadline falls back to side with the note "Diff too large; shown side by side".
- **Targets:** the element (`x-<id>`) and each side (`x-<id>/side<n>`).
- **Sends and receives:** nothing.
