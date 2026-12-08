import { HexElement, actionPath } from "../core/element.ts";
import { onEvent } from "../core/socket.ts";
import type { ServerEvent } from "../core/socket.ts";

function record(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

// The state a plan.state payload gives one id: a pipeline's string or a step's `state`.
function stateOf(data: unknown, id: string): string | undefined {
  const body = record(data);
  const pipeline = record(body?.["pipelines"])?.[id];
  if (typeof pipeline === "string" && pipeline !== "") return pipeline;
  const step = record(record(body?.["steps"])?.[id])?.["state"];
  return typeof step === "string" && step !== "" ? step : undefined;
}

export class HexPill extends HexElement {
  static observedAttributes = ["state"];
  #off: (() => void) | undefined;

  override connectedCallback(): void {
    super.connectedCallback();
    // A morph move disconnects and reconnects; the subscription must follow.
    if (this.#off === undefined && this.hasAttribute("data-step")) {
      this.#off = onEvent("plan.state", (event) => {
        this.#apply(event);
      });
    }
  }

  disconnectedCallback(): void {
    this.#off?.();
    this.#off = undefined;
  }

  attributeChangedCallback(_name: string, _old: string | null, value: string | null): void {
    if (value !== null && value !== "") this.setAttribute("data-s", value);
  }

  #apply(event: ServerEvent): void {
    const id = this.getAttribute("data-step");
    if (id === null) return;
    const path = record(event.data)?.["path"];
    const plan = actionPath(this);
    if (typeof path === "string" && plan !== undefined && path !== plan) return;
    const raw = stateOf(event.data, id);
    // The record enum has no `merged`; hex-step maps it the same way.
    const next = raw === "merged" ? "done" : raw;
    if (next === undefined || next === this.getAttribute("data-s")) return;
    this.setAttribute("state", next);
    this.setAttribute("data-s", next);
    // The old label names the old state; empty text falls back to the state name.
    this.textContent = "";
  }
}
