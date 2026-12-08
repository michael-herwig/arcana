# hex-tabs

A set of 2 to 8 panels, one shown at a time, built on the shipped tabs part.

- **Attributes:** `id` (required); `label` (optional, the tablist's accessible name).
- **Content:** each direct child fence or `###` section is a panel, named by its `title`, its language or its heading.
- **Without script:** every panel shows stacked under its name.
- **Never an answer control:** digits pass through to the enclosing choice.
- **Targets:** the element (`x-<id>`) and each tab (`x-<id>/tab<n>`).
- **Orientation:** a tablist with `aria-orientation="vertical"` moves with Up, Down, Home and End; a horizontal one with Left, Right, Home and End. Activation is automatic in both.
- **Hidden panels:** script gives every panel not shown `hidden="until-found"`, so find in page can reveal it. A `beforematch` on a hidden panel shows that panel and never picks anything.
- **Show by index:** `showTab(root, index)` in `web/parts/tabs.ts` shows tab `index` (0-based) of the tablist in or at `root`; the options explorer uses it for "digit n shows option n". It shows, it never picks.
- **Sends and receives:** a `tab-select` event bubbles from the selected tab; it receives nothing and answers no key but the arrows, Home and End.
