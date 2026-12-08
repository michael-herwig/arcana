import { HexElement } from "../core/element.ts";
import { enhance } from "../parts/tabs.ts";

// The behaviour is the shared tabs part; connecting runs it for this element's own tablist.
export class HexTabs extends HexElement {
  protected override upgrade(): void {
    enhance(this);
  }
}
