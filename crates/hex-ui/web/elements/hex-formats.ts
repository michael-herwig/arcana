import { HexElement } from "../core/element.ts";
import { enhance } from "../parts/tabs.ts";

// Its panels are server HTML in the tabs part's markup; connecting hides the ones not shown.
export class HexFormats extends HexElement {
  protected override upgrade(): void {
    enhance(this);
  }
}
