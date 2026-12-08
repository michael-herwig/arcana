import { registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import { HexElement } from "../core/element.ts";

let registered = false;

// "Show only differences": a native checkbox hides the rows the server marked
// `data-same` and tells `hex-status` how many criteria remain.
export class HexMatrix extends HexElement {
  protected override upgrade(): void {
    if (registered) return;
    registered = true;
    registerAction("matrix-diff", ({ type, control }) => {
      if (type !== "click" || !(control instanceof HTMLInputElement)) return;
      const rows = [...(control.closest("hex-matrix")?.querySelectorAll<HTMLElement>("tbody tr") ?? [])];
      for (const row of rows) row.hidden = control.checked && row.hasAttribute("data-same");
      announce(`Showing ${rows.filter((row) => !row.hidden).length.toString()} of ${rows.length.toString()} criteria`);
    });
  }
}
