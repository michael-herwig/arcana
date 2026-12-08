import { HexElement, actionPath } from "../core/element.ts";
import { bindKeys } from "../core/keymap.ts";
import { onEvent } from "../core/socket.ts";
import { edgeKind } from "./edge-kind.ts";

// Glow and edge flow run this long after load or after a state patch.
const LIVE_MS = 4000;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export class HexDag extends HexElement {
  #timer: number | undefined;
  #offs: (() => void)[] = [];
  // Step id to its agent, and to the tool call the badge shows (a later finish clears only its own call).
  #agents = new Map<string, string>();
  #tools = new Map<string, { id: string; text: string }>();

  override connectedCallback(): void {
    super.connectedCallback();
    // A morph move disconnects and reconnects; the subscriptions must follow.
    if (this.#offs.length === 0) this.#subscribe();
  }

  disconnectedCallback(): void {
    for (const off of this.#offs) off();
    this.#offs = [];
    window.clearTimeout(this.#timer);
    this.removeAttribute("data-live");
  }

  #subscribe(): void {
    const onHash = (): void => {
      const hash = window.location.hash;
      const hit = this.#nodes().find((link) => link.getAttribute("href") === hash);
      if (hit !== undefined) this.#select(hit.dataset["id"] ?? null);
    };
    window.addEventListener("hashchange", onHash);
    this.#offs = [
      bindKeys(this, [
        { keys: "j", label: "Next node", run: () => this.#move(1) },
        { keys: "k", label: "Previous node", run: () => this.#move(-1) },
        // Returning false keeps the link's own navigation.
        { keys: "Enter", label: "Open the focused node", run: () => false },
      ]),
      () => {
        window.removeEventListener("hashchange", onHash);
      },
      onEvent("plan.state", (event) => {
        this.#patch(event.data);
      }),
      onEvent("activity", (event) => {
        this.#onActivity(event.data);
      }),
    ];
  }

  protected override upgrade(): void {
    for (const link of this.#nodes()) {
      const li = link.parentElement;
      const col = Number.parseInt(link.dataset["col"] ?? "", 10);
      const row = Number.parseInt(link.dataset["row"] ?? "", 10);
      if (li === null || Number.isNaN(col) || Number.isNaN(row)) continue;
      li.style.gridColumn = String(col + 1);
      li.style.gridRow = String(row + 1);
    }
    this.#select(this.getAttribute("focus"));
    this.setAttribute("data-ready", "");
    this.#live();
  }

  #nodes(): HTMLAnchorElement[] {
    return [...this.querySelectorAll<HTMLAnchorElement>("ol a[data-id]")];
  }

  #edges(): SVGPathElement[] {
    return [...this.querySelectorAll<SVGPathElement>(":scope > svg path[data-from][data-to]")];
  }

  #move(delta: number): boolean {
    const nodes = this.#nodes();
    const at = nodes.findIndex((link) => link === document.activeElement);
    const next = at < 0 ? (delta > 0 ? 0 : nodes.length - 1) : Math.min(nodes.length - 1, Math.max(0, at + delta));
    nodes[next]?.focus();
    return true;
  }

  #select(id: string | null): void {
    for (const link of this.#nodes()) {
      if (id !== null && link.dataset["id"] === id) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    }
  }

  // Restarts the motion window; CSS runs the animations only while data-live is set.
  #live(): void {
    this.setAttribute("data-live", "");
    window.clearTimeout(this.#timer);
    this.#timer = window.setTimeout(() => {
      this.removeAttribute("data-live");
    }, LIVE_MS);
  }

  #onActivity(data: unknown): void {
    if (!isRecord(data)) return;
    const { step, tool_use_id: id, tool_name: name, phase, summary } = data;
    if (typeof step !== "string" || typeof id !== "string" || typeof phase !== "string") return;
    const text = typeof summary === "string" && summary !== "" ? summary : typeof name === "string" ? name : "";
    if (phase === "started") {
      this.#tools.set(step, { id, text });
    } else if (this.#tools.get(step)?.id === id) {
      if (phase === "failed") this.#tools.set(step, { id, text: `${text} (failed)` });
      else this.#tools.delete(step);
    }
    // Before the first plan.state the server-rendered badges stand.
    if (this.#agents.size > 0) this.#badges();
  }

  // Each node shows the agents of its steps with their tools; a step belongs to the
  // node its id names before the dot (`P1.2` to `P1`), as the server groups them.
  // shortcut: a legacy plan whose step ids do not start with the work package id shows no live badge, upgrade by carrying the owner in plan.state.
  #badges(): void {
    const byNode = new Map<string, string[]>();
    for (const [step, agent] of this.#agents) {
      const tool = this.#tools.get(step)?.text;
      const owner = (step.split(".", 1)[0] ?? step).toLowerCase();
      byNode.set(owner, [...(byNode.get(owner) ?? []), tool === undefined ? agent : `${agent} · ${tool}`]);
    }
    for (const link of this.#nodes()) {
      const text = byNode.get((link.dataset["id"] ?? "").toLowerCase())?.join(", ") ?? "";
      let badge = link.querySelector<HTMLElement>(".agent");
      if (badge === null && text !== "") {
        badge = document.createElement("span");
        badge.className = "agent";
        badge.dataset["proj"] = "skip";
        link.append(" ", badge);
      }
      if (badge !== null) {
        badge.textContent = text;
        badge.hidden = text === "";
      }
    }
  }

  #patch(data: unknown): void {
    if (!isRecord(data)) return;
    const plan = this.getAttribute("plan") ?? actionPath(this);
    if (typeof data["path"] === "string" && plan !== undefined && data["path"] !== plan) return;

    const pipelines = data["pipelines"];
    const nodes = this.#nodes();
    if (isRecord(pipelines)) {
      for (const link of nodes) {
        const state = pipelines[link.dataset["id"] ?? ""];
        if (typeof state !== "string") continue;
        link.setAttribute("data-s", state);
        link.querySelector(".glyph")?.setAttribute("data-s", state);
      }
    }

    const path = data["critical_path"];
    const critical = Array.isArray(path)
      ? new Set(path.filter((id): id is string => typeof id === "string"))
      : undefined;
    if (critical !== undefined) {
      for (const link of nodes) {
        const on = critical.has(link.dataset["id"] ?? "");
        link.toggleAttribute("data-critical", on);
        const tag = link.querySelector<HTMLElement>(".tag");
        if (tag !== null) tag.hidden = !on;
      }
    }

    const steps = data["steps"];
    if (isRecord(steps)) {
      this.#agents.clear();
      for (const [step, status] of Object.entries(steps)) {
        const agent = isRecord(status) ? status["agent"] : undefined;
        if (typeof agent === "string") this.#agents.set(step, agent);
      }
      for (const step of this.#tools.keys()) if (!this.#agents.has(step)) this.#tools.delete(step);
      this.#badges();
    }

    const states = new Map(nodes.map((link) => [link.dataset["id"], link.getAttribute("data-s") ?? undefined]));
    for (const edge of this.#edges()) {
      const from = edge.getAttribute("data-from") ?? "";
      const to = edge.getAttribute("data-to") ?? "";
      edge.setAttribute("data-s", edgeKind(states.get(from), states.get(to)));
      if (critical !== undefined) edge.toggleAttribute("data-critical", critical.has(from) && critical.has(to));
    }
    this.#live();
  }
}
