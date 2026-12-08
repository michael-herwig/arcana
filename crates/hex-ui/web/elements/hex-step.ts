import { HexElement, actionPath } from "../core/element.ts";
import { onEvent } from "../core/socket.ts";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// hex-pill's `state` enum is narrower than the data-s vocabulary.
function pillState(state: string): string {
  return state === "merged" ? "done" : state;
}

export class HexStep extends HexElement {
  // The tool call the line shows, so a later finish only clears its own call.
  #toolUse: string | undefined;

  #offs: (() => void)[] = [];

  override connectedCallback(): void {
    super.connectedCallback();
    // A morph move disconnects and reconnects; the subscriptions must follow.
    if (this.#offs.length === 0) {
      this.#offs = [
        onEvent("plan.state", (event) => {
          this.#onPlan(event.data);
        }),
        onEvent("activity", (event) => {
          this.#onActivity(event.data);
        }),
      ];
    }
  }

  disconnectedCallback(): void {
    for (const off of this.#offs) off();
    this.#offs = [];
  }

  #ours(path: unknown): boolean {
    const plan = this.getAttribute("plan") ?? actionPath(this);
    return typeof path !== "string" || plan === undefined || path === plan;
  }

  // Sets a field's text and shows its row only while it has text.
  #field(name: string, text: string): void {
    const row = this.querySelector<HTMLElement>(`[data-row="${name}"]`);
    const cell = this.querySelector(`[data-field="${name}"]`);
    if (cell === null) return;
    cell.textContent = text;
    if (row !== null) row.hidden = text === "";
  }

  #onPlan(data: unknown): void {
    if (!isRecord(data) || !this.#ours(data["path"])) return;
    const steps = data["steps"];
    const mine = isRecord(steps) ? steps[this.getAttribute("ref") ?? ""] : undefined;
    if (!isRecord(mine)) return;
    const state = mine["state"];
    if (typeof state === "string") {
      this.setAttribute("data-s", state);
      const pill = this.querySelector("hex-pill");
      pill?.setAttribute("data-s", state);
      pill?.setAttribute("state", pillState(state));
    }
    const agent = mine["agent"];
    if (typeof agent === "string") this.#field("agent", agent);
  }

  #onActivity(data: unknown): void {
    if (!isRecord(data) || data["step"] !== this.getAttribute("ref")) return;
    const { tool_use_id: id, tool_name: name, phase, summary } = data;
    if (typeof id !== "string" || typeof phase !== "string") return;
    const text = typeof summary === "string" && summary !== "" ? summary : typeof name === "string" ? name : "";
    if (phase === "started") {
      this.#toolUse = id;
      this.#field("tool", text);
    } else if (id === this.#toolUse) {
      this.#toolUse = undefined;
      this.#field("tool", phase === "failed" ? `${text} (failed)` : "");
    }
  }
}
