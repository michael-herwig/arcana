import { HexElement } from "../core/element.ts";
import { needsPhrase, onNeeds, seedNeeds } from "../core/needs.ts";
import { onEvent } from "../core/socket.ts";
import type { ServerEvent } from "../core/socket.ts";

const MERGED = new Set(["merged", "done"]);
const ACTIVE = new Set(["active", "running", "executing", "reviewing"]);

function record(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

// Steps are the finer grain; a payload with none falls back to its pipelines.
function states(body: Record<string, unknown>): string[] {
  const steps = record(body["steps"]);
  const fromSteps = Object.values(steps ?? {}).flatMap((step) => {
    const state = record(step)?.["state"];
    return typeof state === "string" ? [state] : [];
  });
  if (fromSteps.length > 0) return fromSteps;
  return Object.values(record(body["pipelines"]) ?? {}).filter((state): state is string => typeof state === "string");
}

export class HexRecordHeader extends HexElement {
  #off: (() => void) | undefined;
  #offNeeds: (() => void) | undefined;

  override connectedCallback(): void {
    super.connectedCallback();
    // A morph move disconnects and reconnects; the subscription must follow.
    this.#off ??= onEvent("plan.state", (event) => {
      this.#apply(event);
    });
    seedNeeds(this.#readout("needs-you")?.textContent);
    this.#offNeeds ??= onNeeds((count) => {
      this.#showNeeds(count);
    });
  }

  disconnectedCallback(): void {
    this.#off?.();
    this.#off = undefined;
    this.#offNeeds?.();
    this.#offNeeds = undefined;
  }

  // Session-wide, not this record's: the counter follows the inbox topic.
  #showNeeds(count: number): void {
    const ask = this.#readout("needs-you");
    const link = ask?.querySelector("a") ?? ask;
    if (link) link.textContent = needsPhrase(count);
  }

  #readout(name: string): Element | null {
    return this.querySelector(`[data-readout="${name}"]`);
  }

  #apply(event: ServerEvent): void {
    const body = record(event.data);
    if (body === undefined) return;
    const path = this.getAttribute("data-path");
    if (path !== null && body["path"] !== path) return;
    const all = states(body);
    const count = (set: ReadonlySet<string>): number => all.filter((state) => set.has(state)).length;
    const text = (name: string, value: string): void => {
      const cell = this.#readout(name);
      if (cell !== null) cell.textContent = value;
    };
    text("merged", String(count(MERGED)));
    text("active", String(count(ACTIVE)));
    text("failed", String(all.filter((state) => state === "failed").length));
    // Elapsed stays as the server wrote it: a ticking clock would fail WCAG 2.2.2.
  }
}
