import { HexElement } from "../core/element.ts";

export class HexError extends HexElement {
  protected override upgrade(): void {
    const line = this.getAttribute("data-line");
    if (line === null || line === "") return;
    const number = document.createElement("span");
    number.className = "hex-error-line";
    number.textContent = line;
    this.prepend(number);
  }
}
