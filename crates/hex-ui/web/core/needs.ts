// The session-wide needs-you counter shared by the record header and the status bar.
// The server renders the first value; the `inbox` topic's `decision` events move it.
// Open and proceeded decisions count, a blocked step never does.
import { onEvent } from "./socket.ts";

const COUNTED = new Set(["open", "proceeded"]);

let count: number | undefined;
// Whether each decision seen on the wire counts now, so a repeat event moves the count once.
const counted = new Map<string, boolean>();
const listeners = new Set<(value: number) => void>();

export function needsPhrase(value: number): string {
  if (value === 0) return "Nothing needs you";
  return value === 1 ? "1 needs you" : `${String(value)} need you`;
}

// The first server-rendered text wins; later calls leave the count alone.
export function seedNeeds(text: string | null | undefined): void {
  if (count !== undefined) return;
  const match = /^(\d+)\s/.exec(text?.trim() ?? "");
  count = match?.[1] === undefined ? 0 : Number(match[1]);
}

export function onNeeds(listener: (value: number) => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

onEvent("decision", ({ data }) => {
  if (typeof data !== "object" || data === null) return;
  const id: unknown = Reflect.get(data, "id");
  const state: unknown = Reflect.get(data, "state");
  if (typeof id !== "string" || typeof state !== "string") return;
  const now = COUNTED.has(state);
  // A decision first seen here was already in the server's value unless it is newly open:
  // proceeded and every later state follow an open one.
  const before = counted.get(id) ?? state !== "open";
  counted.set(id, now);
  if (now === before) return;
  count = Math.max(0, (count ?? 0) + (now ? 1 : -1));
  for (const listener of listeners) listener(count);
});
