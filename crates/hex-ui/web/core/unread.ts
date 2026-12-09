// What the human has not looked at in the inbox. The server keeps no read marker, so this tab keeps one:
// a map from item id to the signature the human last saw, in localStorage (per console origin).
// A signature is "<wire state>/<id of the newest agent message in the thread>". An item is unread
// while its current signature differs from the seen one; opening its inbox pane or thread popover marks it read.
import { announce } from "./announce.ts";
import { onEvent } from "./socket.ts";

export interface Signal {
  thread: string;
  sig: string;
}
export type Seen = Readonly<Record<string, string>>;

const KEY = "hex.inbox.seen";
export const CHANGED = "hex:unread";

export function unreadIds(signals: ReadonlyMap<string, Signal>, seen: Seen): string[] {
  return [...signals].filter(([id, signal]) => seen[id] !== signal.sig).map(([id]) => id);
}

// Where an item's signature is after an `inbox.item` event: the state moves, the agent part stays.
export function withState(previous: Signal | undefined, state: string, thread: string): Signal {
  const agent = previous?.sig.split("/")[1] ?? "";
  return { thread: thread === "" ? (previous?.thread ?? "") : thread, sig: `${state}/${agent}` };
}

// An item the human just created is already seen: every inbox item is human input, so the first event of an
// id marks it read at its state. Later events (the agent's state changes) are not marked. shortcut: another
// human's input in the same session is also treated as seen; the wire carries no author, add one to tell.
export function seenOnArrival(previous: Signal | undefined, seen: Seen, id: string, next: Signal): Seen {
  return previous === undefined ? { ...seen, [id]: next.sig } : seen;
}

// An agent message moves the agent part of a signature and keeps the state.
export function withAgent(signal: Signal, messageId: string): Signal {
  return { thread: signal.thread, sig: `${signal.sig.split("/")[0] ?? ""}/${messageId}` };
}

// The ids a pane stands for: an item with that id, or every item of that thread.
export function idsOfPane(signals: ReadonlyMap<string, Signal>, pane: string): string[] {
  return [...signals].filter(([id, signal]) => id === pane || signal.thread === pane).map(([id]) => id);
}

// The words a screen reader adds to the link's name; the badge itself is aria-hidden.
export function badgeLabel(count: number): string {
  return count === 0 ? "" : `, ${String(count)} unread`;
}

const signals = new Map<string, Signal>();
let seen: Seen = {};
let last = 0;

function load(): Seen {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return typeof parsed === "object" && parsed !== null ? (parsed as Seen) : {};
  } catch {
    return {};
  }
}

function save(): void {
  // Only items still in the inbox are worth remembering.
  const kept = Object.fromEntries(Object.entries(seen).filter(([id]) => signals.has(id)));
  seen = kept;
  try {
    localStorage.setItem(KEY, JSON.stringify(kept));
  } catch {
    // A full or blocked store leaves this page's marks in memory only.
  }
}

export const unread = (): ReadonlySet<string> => new Set(unreadIds(signals, seen));

function changed(live: boolean): void {
  const count = unreadIds(signals, seen).length;
  // Only a rise is announced, and `announce` merges a burst into one message.
  if (live && count > last) announce(`${String(count)} unread in the inbox`);
  last = count;
  document.dispatchEvent(new CustomEvent(CHANGED, { detail: count }));
}

export function markPaneRead(pane: string): void {
  const ids = idsOfPane(signals, pane).filter((id) => seen[id] !== signals.get(id)?.sig);
  if (ids.length === 0) return;
  seen = { ...seen, ...Object.fromEntries(ids.map((id) => [id, signals.get(id)?.sig ?? ""])) };
  save();
  changed(false);
}

// The server's list, as the shell writes it: [[id, thread, signature], ...].
export function seedUnread(raw: string | null | undefined): void {
  seen = load();
  try {
    const rows: unknown = JSON.parse(raw ?? "[]");
    if (Array.isArray(rows)) {
      for (const row of rows) {
        if (Array.isArray(row) && row.every((cell) => typeof cell === "string")) {
          const [id = "", thread = "", sig = ""] = row;
          signals.set(id, { thread, sig });
        }
      }
    }
  } catch {
    // An unreadable seed leaves the count at zero until events arrive.
  }
  last = unreadIds(signals, seen).length;
  changed(false);
}

function text(data: object, key: string): string | undefined {
  const value: unknown = Reflect.get(data, key);
  return typeof value === "string" ? value : undefined;
}

onEvent("inbox.item", ({ data }) => {
  if (typeof data !== "object" || data === null) return;
  const id = text(data, "id");
  const state = text(data, "state");
  if (id === undefined || state === undefined) return;
  if (state === "withdrawn") signals.delete(id);
  else {
    const previous = signals.get(id);
    const next = withState(previous, state, text(data, "thread") ?? "");
    signals.set(id, next);
    const marked = seenOnArrival(previous, seen, id, next);
    if (marked !== seen) {
      seen = marked;
      save();
    }
  }
  changed(true);
});

// An agent message moves every item of its thread: one in a thread this page watches arrives as `comment`,
// any other as `thread.reply` on the inbox topic.
function agentMessage(thread: string | undefined, id: string | undefined): void {
  if (thread === undefined || id === undefined) return;
  for (const [key, signal] of signals) {
    if (signal.thread === thread) signals.set(key, withAgent(signal, id));
  }
  changed(true);
}

onEvent("comment", ({ data }) => {
  if (typeof data === "object" && data !== null && text(data, "author") === "agent") {
    agentMessage(text(data, "thread"), text(data, "id"));
  }
});

onEvent("thread.reply", ({ data }) => {
  if (typeof data === "object" && data !== null) agentMessage(text(data, "thread"), text(data, "id"));
});

if (typeof window !== "undefined") {
  window.addEventListener("storage", (event) => {
    if (event.key !== KEY) return;
    seen = load();
    changed(false);
  });
}
