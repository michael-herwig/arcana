// The small DOM builders the records table, the overview lists and the ribbon share.
export function make<K extends keyof HTMLElementTagNameMap>(tag: K, className?: string, text?: string): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  if (className !== undefined) element.className = className;
  if (text !== undefined) element.textContent = text;
  return element;
}

export const href = (path: string): string => `/r/${path.split("/").map(encodeURIComponent).join("/")}`;

export function plainTime(stamp: string): string {
  return stamp.length >= 16 ? `${stamp.slice(0, 10)} ${stamp.slice(11, 16)} UTC` : stamp;
}

const PILL: readonly (readonly [readonly string[], string])[] = [
  [["accepted", "done", "merged", "complete", "completed", "current", "approved"], "done"],
  [["executing", "active", "review", "in"], "active"],
  [["proposed", "draft", "pending", "planned"], "pending"],
  [["superseded", "archived", "parked", "deprecated", "expired", "abandoned"], "parked"],
  [["failed", "rejected"], "failed"],
];

export function pillFor(state: string): HTMLElement | undefined {
  if (state === "") return undefined;
  const key = PILL.find(([words]) => words.includes(state.toLowerCase()))?.[1] ?? "info";
  const pill = document.createElement("hex-pill");
  pill.textContent = state;
  pill.setAttribute("state", key);
  pill.setAttribute("data-s", key);
  return pill;
}

export function timeFor(stamp: string): HTMLElement | undefined {
  if (stamp === "") return undefined;
  const time = document.createElement("hex-time");
  time.textContent = plainTime(stamp);
  time.setAttribute("datetime", stamp);
  return time;
}

export function typeBadge(kind: string): HTMLElement {
  const badgeEl = make("span", "ro-badge", kind);
  badgeEl.dataset["type"] = kind;
  return badgeEl;
}

