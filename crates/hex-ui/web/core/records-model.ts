// What the page knows of the records that matter now, and the pure rules over it. The server seeds the
// active records and those with open clarifications or decisions; `records.changed` events then move them.
export interface Rec {
  path: string;
  kind: string;
  title: string;
  state: string;
  open: number;
  updated: string;
  active: boolean;
}

export interface Change extends Rec {
  change: "created" | "changed" | "removed";
  prevState?: string;
}

export interface Waiting {
  rec: Rec | undefined;
  path: string;
  open: number;
  decisions: number;
}

// Records outside a seeded or evented list are unknown here, so the store only holds those that matter or moved.
export interface Model {
  recs: Map<string, Rec>;
  // Waiting decision items: item id to record path.
  decisions: Map<string, string>;
}

export const emptyModel = (): Model => ({ recs: new Map(), decisions: new Map() });

const str = (value: unknown): string => (typeof value === "string" ? value : "");
const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

// The server's seed: {"recs": [[path, kind, title, state, open, updated, active]], "decisions": [[id, record]]}.
export function seed(model: Model, raw: string | null | undefined): void {
  try {
    const parsed: unknown = JSON.parse(raw ?? "{}");
    if (!isObject(parsed)) return;
    const { recs, decisions } = parsed;
    for (const row of Array.isArray(recs) ? (recs as unknown[]) : []) {
      if (!Array.isArray(row)) continue;
      const [path, kind, title, state, open, updated, active] = row as unknown[];
      model.recs.set(str(path), {
        path: str(path),
        kind: str(kind),
        title: str(title),
        state: str(state),
        open: typeof open === "number" ? open : 0,
        updated: str(updated),
        active: active === 1,
      });
    }
    for (const row of Array.isArray(decisions) ? (decisions as unknown[]) : []) {
      if (Array.isArray(row)) model.decisions.set(str(row[0]), str(row[1]));
    }
  } catch {
    // An unreadable seed leaves the lists empty until events arrive.
  }
}

// A `records.changed` payload as a Change, or undefined when it is not one.
export function parseChange(data: unknown): Change | undefined {
  if (!isObject(data)) return undefined;
  const change = data["change"];
  if (change !== "created" && change !== "changed" && change !== "removed") return undefined;
  const path = str(data["path"]);
  if (path === "") return undefined;
  const prev = str(data["prev_state"]);
  return {
    change,
    path,
    kind: str(data["kind"]),
    title: str(data["title"]),
    state: str(data["state"]),
    open: typeof data["open"] === "number" ? data["open"] : 0,
    updated: str(data["updated"]),
    active: data["active"] === true,
    ...(prev === "" ? {} : { prevState: prev }),
  };
}

// Applies a change; a record that neither matters nor moved is not kept.
export function apply(model: Model, change: Change): void {
  if (change.change === "removed") {
    model.recs.delete(change.path);
    return;
  }
  model.recs.set(change.path, {
    path: change.path,
    kind: change.kind,
    title: change.title,
    state: change.state,
    open: change.open,
    updated: change.updated,
    active: change.active,
  });
}

// A waiting decision item moves in or out with its state; withdrawn and answered ones leave.
export function applyDecision(model: Model, data: unknown): boolean {
  if (!isObject(data) || data["kind"] !== "decision_answer") return false;
  const id = str(data["id"]);
  if (id === "") return false;
  const waiting = data["state"] === "pending" || data["state"] === "handed_off";
  const had = model.decisions.has(id);
  if (waiting) model.decisions.set(id, str(data["record"]));
  else model.decisions.delete(id);
  return waiting !== had;
}

export function active(model: Model): Rec[] {
  return [...model.recs.values()].filter((rec) => rec.active).sort(byNewest);
}

// Records with open clarifications or waiting decision items, newest first.
export function waiting(model: Model): Waiting[] {
  const rows = new Map<string, Waiting>();
  for (const rec of model.recs.values()) {
    if (rec.open > 0) rows.set(rec.path, { rec, path: rec.path, open: rec.open, decisions: 0 });
  }
  for (const path of model.decisions.values()) {
    const row = rows.get(path) ?? { rec: model.recs.get(path), path, open: 0, decisions: 0 };
    row.decisions += 1;
    rows.set(path, row);
  }
  return [...rows.values()].sort((a, b) => byNewest(a.rec, b.rec) || a.path.localeCompare(b.path));
}

function byNewest(a: Rec | undefined, b: Rec | undefined): number {
  return (b?.updated ?? "").localeCompare(a?.updated ?? "");
}

export function waitingNote(open: number, decisions: number): string {
  const parts: string[] = [];
  if (open > 0) parts.push(`${String(open)} to clarify`);
  if (decisions > 0) parts.push(decisions === 1 ? "1 decision" : `${String(decisions)} decisions`);
  return parts.join(", ");
}

// The words a screen reader adds to the link's name; the badge itself is aria-hidden.
export function homeLabel(count: number): string {
  return count === 0 ? "" : `, ${String(count)} waiting`;
}

// "2 active: A, B"; the names collapse to the count when `narrow`.
export function ribbonText(recs: readonly Rec[], narrow: boolean): string {
  if (recs.length === 0) return "";
  const head = `${String(recs.length)} active`;
  return narrow ? head : `${head}: ${recs.map((rec) => rec.title || rec.path).join(", ")}`;
}

const KIND_WORD: Record<string, string> = { adr: "ADR" };
export const kindLabel = (kind: string): string => KIND_WORD[kind] ?? kind.slice(0, 1).toUpperCase() + kind.slice(1);

export interface Notice {
  message: string;
  href: string;
}

// The toast a change earns: a new record, or a state that moved. Content edits earn none.
export function notice(change: Change): Notice | undefined {
  const href = `/r/${change.path.split("/").map(encodeURIComponent).join("/")}`;
  // A record's heading often repeats its kind ("Plan: X"); the notice names the kind once.
  const prefix = `${kindLabel(change.kind)}: `;
  const full = change.title === "" ? change.path : change.title;
  const title = full.startsWith(prefix) ? full.slice(prefix.length) : full;
  if (change.change === "created") return { message: `New ${kindLabel(change.kind)}: ${title}`, href };
  if (change.change === "changed" && change.prevState !== undefined) {
    return { message: `${kindLabel(change.kind)} ${title}: ${change.prevState} → ${change.state}`, href };
  }
  return undefined;
}

// More than this many notices in one window become a single "N records changed".
export const MAX_NOTICES = 3;

export function coalesce(notices: readonly Notice[]): Notice[] {
  if (notices.length <= MAX_NOTICES) return [...notices];
  return [{ message: `${String(notices.length)} records changed`, href: "/records" }];
}
