// The activity page's agent board: one box per agent, patched from live
// events. Cards are server HTML; this adds the cards and calls that arrive later.
import { onEvent } from "../core/socket.ts";
import type { ServerEvent } from "../core/socket.ts";

const MAX_CALLS = 10;
// A stopped agent stays on the board, dimmed, this long.
const KEEP_MS = 5 * 60 * 1000;

const STATE: Record<string, string> = { started: "active", finished: "done", failed: "failed" };

export function elapsedText(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${String(s)}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${String(m)}m ${String(s % 60).padStart(2, "0")}s`;
  return `${String(Math.floor(m / 60))}h ${String(m % 60).padStart(2, "0")}m`;
}

// Milliseconds as the call table's "Took" cell; `took` in views/session.rs is the same table.
export function durationText(ms: number): string {
  return ms < 1000 ? `${String(Math.max(0, Math.round(ms)))}ms` : elapsedText(ms);
}

// The look class of a tool; `tool_class` in views/session.rs is the same table.
export function toolClass(tool: string): string {
  if (tool === "Bash") return "shell";
  if (["Read", "Grep", "Glob", "LS", "NotebookRead"].includes(tool)) return "read";
  if (["Edit", "Write", "MultiEdit", "NotebookEdit"].includes(tool)) return "write";
  if (tool === "Agent" || tool === "Task") return "agent";
  return tool.startsWith("mcp__") ? "mcp" : "other";
}

// The fallback text of a `hex-time`, as `plain_time` in views/session.rs.
export function plainTime(stamp: string): string {
  return stamp.endsWith("Z") && stamp.length >= 16 ? `${stamp.slice(0, 16).replace("T", " ")} UTC` : stamp;
}

const WORD: Record<string, string> = { active: "Running", done: "Done", failed: "Failed" };

function str(value: unknown): string | undefined {
  return typeof value === "string" && value !== "" ? value : undefined;
}

function element(tag: string, text?: string, attrs: Record<string, string> = {}): HTMLElement {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  for (const [name, value] of Object.entries(attrs)) node.setAttribute(name, value);
  return node;
}

function field(root: ParentNode, name: string): Element | null {
  return root.querySelector(`[data-field="${name}"]`);
}

function findCard(board: Element, id: string): Element | undefined {
  return [...board.querySelectorAll(":scope > [data-agent-card]")].find(
    (card) => card.getAttribute("data-agent-card") === id,
  );
}

function newCard(id: string): Element {
  const name = id === "" ? "main" : id;
  const badge = element("hex-activity", undefined, { "data-s": "idle", "data-agent": id });
  badge.append(
    element("span", name, { "data-field": "agent" }),
    " ",
    element("span", "idle", { "data-field": "tool" }),
  );
  const summary = element("summary");
  summary.append(badge, " ", element("span", undefined, { "data-field": "elapsed" }));
  const details = element("details");
  const head = element("tr");
  for (const label of ["State", "Tool", "Command or path", "Time", "Took"]) head.append(element("th", label, { scope: "col" }));
  const table = element("table", undefined, { class: "act-table" });
  table.append(element("thead"), element("tbody", undefined, { "data-calls": "" }));
  table.firstElementChild?.append(head);
  const hist = element("div", undefined, {
    class: "agent-hist",
    tabindex: "0",
    role: "region",
    "aria-label": `Recent tool calls of ${name}`,
  });
  hist.append(table);
  details.append(summary, hist);
  const card = element("li", undefined, { "data-agent-card": id });
  card.append(details);
  return card;
}

// Badge and elapsed clock; the badge element patches itself too, a new card needs it once.
function paint(card: Element, state: string, tool: string): void {
  const badge = card.querySelector("hex-activity");
  badge?.setAttribute("data-s", state);
  const cell = badge === null ? null : field(badge, "tool");
  if (cell !== null) cell.textContent = tool;
  const clock = field(card, "elapsed");
  if (state === "active") {
    if (clock !== null && !clock.hasAttribute("data-since")) {
      clock.setAttribute("data-since", String(Date.now()));
    }
  } else {
    clock?.removeAttribute("data-since");
    if (clock !== null) clock.textContent = "";
  }
}

// Newest on top. A reader scrolled down keeps their place: the list grows above them.
function prepend(list: HTMLElement, body: Element, item: Element): void {
  const before = list.scrollHeight;
  body.prepend(item);
  while (body.children.length > MAX_CALLS) body.lastElementChild?.remove();
  if (list.scrollTop > 0) list.scrollTop += list.scrollHeight - before;
}

// One row of the call table; views/session.rs `call_row` renders the same markup.
function callRow(id: string, tool: string, summary: string, state: string, at: string): HTMLElement {
  const kind = toolClass(tool);
  const cmd = element("td", undefined, { class: "act-cmd" });
  const [tag, cls] = kind === "shell" ? ["code", "act-code"] as const : kind === "read" || kind === "write" ? ["code", "act-path"] as const : ["span", "act-text"] as const;
  cmd.append(element(tag, summary, { class: cls, title: summary }));
  const time = element("td", undefined, { class: "act-time" });
  if (at !== "") time.append(element("hex-time", plainTime(at), { datetime: at }));
  const row = element("tr", undefined, { class: "act-row", "data-call": id, "data-s": state, "data-at": at });
  const stateCell = element("td", undefined, { class: "act-state" });
  stateCell.append(element("span", WORD[state] ?? state, { class: "glyph", "data-s": state }));
  const toolCell = element("td");
  toolCell.append(element("span", tool, { class: "act-tool", "data-tool": kind }));
  row.append(stateCell, toolCell, cmd, time, element("td", "", { class: "act-dur", "data-field": "dur" }));
  return row;
}

function call(list: HTMLElement, data: Record<string, unknown>, state: string, tool: string, summary: string): void {
  const id = str(data["tool_use_id"]) ?? "";
  const at = str(data["at"]) ?? "";
  const body = list.querySelector("tbody");
  if (body === null) return;
  const known = [...body.children].find((tr) => tr.getAttribute("data-call") === id);
  if (known === undefined) {
    prepend(list, body, callRow(id, tool, summary, state, state === "active" ? at : ""));
    return;
  }
  known.setAttribute("data-s", state);
  const glyph = known.querySelector(".glyph");
  glyph?.setAttribute("data-s", state);
  if (glyph !== null) glyph.textContent = WORD[state] ?? state;
  const start = Date.parse(known.getAttribute("data-at") ?? "");
  const end = Date.parse(at);
  const dur = field(known, "dur");
  if (state !== "active" && dur !== null && !Number.isNaN(start) && !Number.isNaN(end)) dur.textContent = durationText(end - start);
}

function ensure(board: Element, id: string): Element {
  let card = findCard(board, id);
  if (card === undefined) {
    card = newCard(id);
    if (id === "") board.prepend(card);
    else board.append(card);
    document.querySelector("[data-agent-empty]")?.remove();
  }
  return card;
}

function onAgent(board: Element, data: Record<string, unknown>): void {
  const card = ensure(board, str(data["agent_id"]) ?? "");
  const details = card.querySelector("details");
  const type = str(data["agent_type"]);
  const name = field(card, "agent");
  if (type !== undefined && name !== null) name.textContent = type;
  if (data["phase"] === "started") {
    card.removeAttribute("data-done");
    return;
  }
  if (data["phase"] !== "stopped") return;
  card.setAttribute("data-done", "");
  details?.removeAttribute("open");
  paint(card, "idle", "stopped");
  setTimeout(() => {
    if (card.hasAttribute("data-done")) card.remove();
  }, KEEP_MS);
}

function onActivity(board: Element, data: Record<string, unknown>): void {
  const state = STATE[String(data["phase"])];
  const tool = str(data["tool_name"]);
  if (state === undefined || tool === undefined) return;
  const card = ensure(board, str(data["agent_id"]) ?? "");
  const summary = typeof data["summary"] === "string" ? data["summary"] : "";
  const list = card.querySelector<HTMLElement>(".agent-hist");
  card.removeAttribute("data-done");
  if (list !== null) call(list, data, state, tool, summary);
  if (state === "done") paint(card, "idle", "idle");
  else paint(card, state, summary === "" ? tool : summary);
}

// A card rendered running by the server has no start time yet; it counts from the first tick.
function tick(): void {
  for (const card of document.querySelectorAll("[data-agent-board] > [data-agent-card]")) {
    const running = card.querySelector("hex-activity")?.getAttribute("data-s") === "active";
    const clock = field(card, "elapsed");
    if (clock === null || !running) continue;
    if (!clock.hasAttribute("data-since")) clock.setAttribute("data-since", String(Date.now()));
    clock.textContent = elapsedText(Date.now() - Number(clock.getAttribute("data-since")));
  }
}

export function registerAgentBoard(): void {
  const route = (event: ServerEvent, handle: typeof onAgent): void => {
    const board = document.querySelector("[data-agent-board]");
    const data: unknown = event.data;
    if (board === null || typeof data !== "object" || data === null || Array.isArray(data)) return;
    handle(board, data as Record<string, unknown>);
  };
  onEvent("agent", (event) => {
    route(event, onAgent);
  });
  onEvent("activity", (event) => {
    route(event, onActivity);
  });
  setInterval(tick, 1000);
}
