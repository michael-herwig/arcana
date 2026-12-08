# hex-formats

One structured source shown as JSON, TOML and YAML in tabs.

- **Attributes:** `id` (required); `label`; `show` (1 to 3 distinct values of json, toml, yaml; default all three); `default` (the panel shown first: source, json, toml or yaml; a value other than source must be in `show`).
- **Content:** exactly one json, toml or yaml fence is the source. The server writes the other panels, each marked "derived from <SOURCE>", and states every loss of a conversion in text inside that panel.
- **Fence form:** `formats="<list>"` on a json, toml or yaml fence has the same contract with no container.
- **Without script:** every panel shows stacked. Script runs the tabs part over its tablist when it connects, so a morph-inserted element needs no click.
- **Targets:** the element (`x-<id>`) and its lines (`x-<id>-l<n>`), as for code.
- **Sends and receives:** nothing.
