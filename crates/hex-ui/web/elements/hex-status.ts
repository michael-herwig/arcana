import { registerAction } from "../core/actions.ts";
import { HexElement } from "../core/element.ts";

export class HexStatus extends HexElement {
  protected override upgrade(): void {
    registerAction("toast.dismiss", ({ type, control }) => {
      if (type !== "click") return;
      const toast = control.closest(".toast");
      if (toast === null) return;
      // Removing the focused button would drop focus to body.
      // A mouse press leaves focus where the pointer was; only keyboard use needs it kept.
      if (toast.contains(document.activeElement) && control.matches(":focus-visible")) {
        const next = toast.nextElementSibling ?? toast.previousElementSibling;
        (next?.querySelector<HTMLElement>('[data-act="toast.dismiss"]') ?? document.querySelector<HTMLElement>("main"))?.focus();
      }
      toast.remove();
    });
  }
}
