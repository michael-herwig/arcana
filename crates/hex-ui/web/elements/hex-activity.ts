import { HexElement } from "../core/element.ts";
import { onEvent } from "../core/socket.ts";
import type { ServerEvent } from "../core/socket.ts";

function record(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function text(value: unknown): string | undefined {
  return typeof value === "string" && value !== "" ? value : undefined;
}

export class HexActivity extends HexElement {
  #offs: (() => void)[] = [];

  override connectedCallback(): void {
    super.connectedCallback();
    // A morph move disconnects and reconnects; the subscriptions must follow.
    if (this.#offs.length === 0) {
      this.#offs = [
        onEvent("agent", (event) => {
          this.#agent(event);
        }),
        onEvent("activity", (event) => {
          this.#activity(event);
        }),
      ];
    }
  }

  disconnectedCallback(): void {
    for (const off of this.#offs) off();
    this.#offs = [];
  }

  // The live region is never written: a tool change per second would drown a reader.
  #field(name: string, value: string): void {
    const cell = this.querySelector(`[data-field="${name}"]`);
    if (cell !== null) cell.textContent = value;
  }

  #mine(body: Record<string, unknown> | undefined): body is Record<string, unknown> {
    const id = this.getAttribute("data-agent");
    return body !== undefined && id !== null && body["agent_id"] === id;
  }

  #agent(event: ServerEvent): void {
    const body = record(event.data);
    if (!this.#mine(body)) return;
    const type = text(body["agent_type"]);
    if (type !== undefined) this.#field("agent", type);
    if (body["phase"] === "started") this.setAttribute("data-s", "active");
    else if (body["phase"] === "stopped") {
      this.setAttribute("data-s", "idle");
      this.#field("tool", "idle");
    }
  }

  #activity(event: ServerEvent): void {
    const body = record(event.data);
    if (!this.#mine(body)) return;
    const label = text(body["summary"]) ?? text(body["tool_name"]) ?? "";
    switch (body["phase"]) {
      case "started":
        this.setAttribute("data-s", "active");
        this.#field("tool", label);
        break;
      case "failed":
        this.setAttribute("data-s", "failed");
        this.#field("tool", label);
        break;
      case "finished":
        this.setAttribute("data-s", "idle");
        this.#field("tool", "idle");
        break;
      default:
    }
  }
}
