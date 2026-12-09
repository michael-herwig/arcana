// The live overview: the Home badge, the active ribbon, the Active and Waiting lists, the records tables
// and the change notices all follow the `records` topic and the inbox's decision items.
import { showToast } from "../core/announce.ts";
import { onEvent } from "../core/socket.ts";
import {
  active,
  apply,
  applyDecision,
  coalesce,
  emptyModel,
  homeLabel,
  notice,
  parseChange,
  ribbonText,
  seed,
  waiting,
  waitingNote,
} from "../core/records-model.ts";
import type { Change, Notice, Rec } from "../core/records-model.ts";
import { href, make, pillFor, timeFor, typeBadge } from "./records-dom.ts";
import { removeRow, upsertRow } from "./records-table.ts";

// Changes that land within this window become one notice or one summary.
const NOTICE_WINDOW_MS = 1000;

const model = emptyModel();
let pending: Notice[] = [];
let timer: ReturnType<typeof setTimeout> | undefined;

function badge(): void {
  const link = document.querySelector<HTMLElement>('a[data-nav="home"]');
  const mark = link?.querySelector<HTMLElement>("[data-waiting-badge]");
  if (link === null || mark === null || mark === undefined) return;
  const count = waiting(model).length;
  mark.hidden = count === 0;
  mark.textContent = count > 99 ? "99+" : String(count);
  const name = link.querySelector("[data-waiting-name]");
  if (name !== null) name.textContent = homeLabel(count);
}

function ribbon(): void {
  const host = document.querySelector<HTMLElement>("[data-ribbon]");
  if (host === null) return;
  const recs = active(model);
  host.hidden = recs.length === 0;
  const count = make("a", "rb-count", `${String(recs.length)} active`);
  count.href = "/#home-active";
  count.title = ribbonText(recs, false);
  const list = make("ul", "rb-list");
  for (const rec of recs) {
    const item = make("li");
    const link = make("a", undefined, rec.title === "" ? rec.path : rec.title);
    link.href = href(rec.path);
    item.append(link);
    list.append(item);
  }
  host.replaceChildren(count, list);
}

function card(rec: Rec | undefined, path: string, note: string): HTMLElement {
  const item = make("li");
  item.dataset["path"] = path;
  const link = make("a", undefined, rec === undefined || rec.title === "" ? (path.split("/").pop() ?? path) : rec.title);
  link.href = href(path);
  const parts: (Node | string | undefined)[] = [typeBadge(rec?.kind ?? "record"), " ", link, " ", pillFor(rec?.state ?? "")];
  if (note !== "") parts.push(" ", make("span", "ov-note", note));
  const when = timeFor(rec?.updated ?? "");
  if (when !== undefined) parts.push(" ", when);
  item.append(...parts.filter((part) => part !== undefined));
  return item;
}

function lists(): void {
  for (const list of document.querySelectorAll<HTMLElement>("[data-ov]")) {
    const rows =
      list.dataset["ov"] === "active"
        ? active(model).map((rec) => card(rec, rec.path, ""))
        : waiting(model).map((row) => card(row.rec, row.path, waitingNote(row.open, row.decisions)));
    list.replaceChildren(...rows);
    const empty = list.parentElement?.querySelector<HTMLElement>("[data-ov-empty]");
    if (empty !== null && empty !== undefined) empty.hidden = rows.length > 0;
  }
}

function render(withLists: boolean): void {
  badge();
  ribbon();
  if (withLists) lists();
}

function flush(): void {
  timer = undefined;
  const batch = coalesce(pending);
  pending = [];
  for (const { message, href: to } of batch) showToast(message, "live", to);
}

function changed(change: Change): void {
  apply(model, change);
  for (const root of document.querySelectorAll<HTMLElement>("[data-ro]")) {
    if (change.change === "removed") removeRow(root, change.path);
    else upsertRow(root, change);
  }
  render(true);
  const note = notice(change);
  if (note === undefined) return;
  pending.push(note);
  timer ??= setTimeout(flush, NOTICE_WINDOW_MS);
}

export function registerRecordsLive(): void {
  seed(model, document.querySelector<HTMLElement>('a[data-nav="home"]')?.dataset["recordsSeed"]);
  render(false);
  onEvent("records.changed", ({ data }) => {
    const change = parseChange(data);
    if (change !== undefined) changed(change);
  });
  onEvent("inbox.item", ({ data }) => {
    if (applyDecision(model, data)) render(true);
  });
}
