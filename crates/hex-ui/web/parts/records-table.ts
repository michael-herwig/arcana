// The home page records table: search, type chips and sortable headers over server-rendered rows.
import { registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import type { Rec } from "../core/records-model.ts";
import { countText, firstDir, matches, sortRows } from "./records-rows.ts";
import type { Row, SortDir, SortKey } from "./records-rows.ts";
import { href, pillFor, timeFor, typeBadge } from "./records-dom.ts";

const KEYS: readonly SortKey[] = ["type", "title", "state", "path", "open", "updated"];

function rowOf(tr: HTMLElement): Row {
  const d = tr.dataset;
  return {
    type: d["type"] ?? "",
    title: d["title"] ?? "",
    path: d["path"] ?? "",
    state: d["state"] ?? "",
    open: d["open"] ?? "",
    updated: d["updated"] ?? "",
  };
}

// The pressed type chips as `?type=a,b`, kept in the address with replaceState so a reload or a link keeps the filter.
function syncUrl(types: ReadonlySet<string>): void {
  const url = new URL(location.href);
  if (types.size === 0) url.searchParams.delete("type");
  else url.searchParams.set("type", [...types].join(","));
  history.replaceState(history.state, "", url);
}

function refresh(root: HTMLElement, user = true): void {
  const trs = [...root.querySelectorAll<HTMLElement>("[data-ro-rows] > tr")];
  const input = root.querySelector<HTMLInputElement>("[data-ro-q]");
  const types = new Set(
    [...root.querySelectorAll<HTMLElement>(".ro-chip[aria-pressed='true']")].map((c) => c.dataset["type"] ?? ""),
  );
  let shown = 0;
  const per = new Map<string, number>();
  for (const tr of trs) {
    tr.hidden = !matches(rowOf(tr), input?.value ?? "", types);
    if (!tr.hidden) shown += 1;
    per.set(tr.dataset["type"] ?? "", (per.get(tr.dataset["type"] ?? "") ?? 0) + 1);
  }
  for (const chip of root.querySelectorAll<HTMLElement>(".ro-chip")) {
    const n = chip.querySelector("[data-ro-n]");
    if (n !== null) n.textContent = String(per.get(chip.dataset["type"] ?? "") ?? 0);
  }
  const text = countText(shown, trs.length);
  const count = root.querySelector("[data-ro-count]");
  if (count !== null && count.textContent !== text) {
    count.textContent = text;
    if (user) announce(text);
  }
  if (user && root.querySelector(".ro-chip") !== null) syncUrl(types);
  const empty = root.querySelector<HTMLElement>("[data-ro-empty]");
  if (empty !== null) empty.hidden = shown > 0;
}

function sortBy(root: HTMLElement, key: SortKey): void {
  const th = root.querySelector<HTMLElement>(`th[data-key="${key}"]`);
  if (th === null) return;
  const current = th.getAttribute("aria-sort");
  const dir: SortDir = current === null ? firstDir(key) : current === "ascending" ? "descending" : "ascending";
  order(root, key, dir);
}

// Sorts the rows by `key` and marks the header; a table that holds a limit drops the rows beyond it.
function order(root: HTMLElement, key: SortKey, dir: SortDir): void {
  const th = root.querySelector<HTMLElement>(`th[data-key="${key}"]`);
  const body = root.querySelector("[data-ro-rows]");
  if (th === null || body === null) return;
  for (const other of root.querySelectorAll("th[aria-sort]")) other.removeAttribute("aria-sort");
  th.setAttribute("aria-sort", dir);
  const trs = [...body.querySelectorAll<HTMLElement>(":scope > tr")];
  const byPath = new Map(trs.map((tr) => [tr.dataset["path"] ?? "", tr]));
  for (const row of sortRows(trs.map(rowOf), key, dir)) {
    const tr = byPath.get(row.path);
    if (tr !== undefined) body.append(tr);
  }
  const limit = Number(root.dataset["roLimit"] ?? "0");
  if (limit > 0) for (const extra of [...body.children].slice(limit)) extra.remove();
}

function resort(root: HTMLElement): void {
  const th = root.querySelector<HTMLElement>("th[aria-sort]");
  const key = th?.dataset["key"] as SortKey | undefined;
  if (key !== undefined) order(root, key, th?.getAttribute("aria-sort") === "ascending" ? "ascending" : "descending");
}

function cell(...children: (Node | string | undefined)[]): HTMLTableCellElement {
  const td = document.createElement("td");
  td.append(...children.filter((child) => child !== undefined));
  return td;
}

// Inserts or updates the row of `rec`, keeping the table's sort; a changed record's Updated time moves it.
export function upsertRow(root: HTMLElement, rec: Rec): void {
  const body = root.querySelector("[data-ro-rows]");
  if (body === null) return;
  const title = rec.title === "" ? (rec.path.split("/").pop() ?? rec.path) : rec.title;
  let tr = [...body.children].find((row) => row instanceof HTMLElement && row.dataset["path"] === rec.path);
  if (!(tr instanceof HTMLElement)) {
    tr = document.createElement("tr");
    body.append(tr);
  }
  const row = tr as HTMLElement;
  const open = rec.open === 0 ? "" : String(rec.open);
  Object.assign(row.dataset, { type: rec.kind, title, path: rec.path, state: rec.state, open, updated: rec.updated });
  const link = document.createElement("a");
  link.href = href(rec.path);
  link.textContent = title;
  const path = cell(rec.path);
  path.className = "ro-path";
  path.title = rec.path;
  const num = cell(open);
  num.className = "ro-num";
  const when = cell(timeFor(rec.updated));
  when.className = "ro-when";
  row.replaceChildren(cell(typeBadge(rec.kind)), cell(link), cell(pillFor(rec.state)), path, num, when);
  resort(root);
  refresh(root, false);
}

export function removeRow(root: HTMLElement, path: string): void {
  for (const row of root.querySelectorAll<HTMLElement>("[data-ro-rows] > tr")) {
    if (row.dataset["path"] === path) row.remove();
  }
  refresh(root, false);
}

// The toolbar and the header buttons are script-only: without it the table is a plain sorted table.
function enhance(): void {
  for (const root of document.querySelectorAll<HTMLElement>("[data-ro]")) {
    root.querySelector<HTMLElement>("[data-ro-bar]")?.removeAttribute("hidden");
    refresh(root, false);
    for (const th of root.querySelectorAll<HTMLElement>("th[data-key]")) {
      if (th.querySelector("button") !== null || !KEYS.includes(th.dataset["key"] as SortKey)) continue;
      const button = document.createElement("button");
      button.type = "button";
      button.dataset["act"] = "ro.sort";
      button.dataset["key"] = th.dataset["key"] ?? "";
      button.textContent = th.textContent;
      th.replaceChildren(button);
    }
  }
}

export function registerRecordsTable(): void {
  registerAction("ro.filter", ({ type, control }) => {
    const root = control.closest<HTMLElement>("[data-ro]");
    if (type === "input" && root !== null) refresh(root);
  });
  registerAction("ro.type", ({ type, control }) => {
    const root = control.closest<HTMLElement>("[data-ro]");
    if (type !== "click" || root === null) return;
    control.setAttribute("aria-pressed", control.getAttribute("aria-pressed") === "true" ? "false" : "true");
    refresh(root);
  });
  registerAction("ro.sort", ({ type, control }) => {
    const root = control.closest<HTMLElement>("[data-ro]");
    const key = control.dataset["key"] as SortKey | undefined;
    if (type === "click" && root !== null && key !== undefined) sortBy(root, key);
  });
  enhance();
}
