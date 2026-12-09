import { registerAction } from "../core/actions.ts";
import { announce, clearFailure, reportFailure } from "../core/announce.ts";
import { HexElement } from "../core/element.ts";
import { bindKeys } from "../core/keymap.ts";
import { onAck, onEvent, send } from "../core/socket.ts";
import { CHANGED, markPaneRead, unread } from "../core/unread.ts";
import { successor } from "../core/successor.ts";
import { parseHtml } from "../core/trusted.ts";

// The inbox item states of the record, and the decision words the rows show.
const STATE: Readonly<Record<string, string>> = {
  pending: "open",
  open: "open",
  handed_off: "proceeded",
  proceeded: "proceeded",
  acknowledged: "answered",
  answered: "answered",
  expired: "expired",
};

const ROW = "li[data-key]";
const PANEL = '[role="tabpanel"]';

function titleCase(word: string): string {
  return word.slice(0, 1).toUpperCase() + word.slice(1);
}

// The pane a row opens: the thread's, shared by every item of the thread, else the item's own.
function paneOf(row: HTMLElement | undefined): string | undefined {
  return row?.dataset["pane"] ?? row?.dataset["key"];
}

function text(data: object, key: string): string | undefined {
  const value: unknown = Reflect.get(data, key);
  return typeof value === "string" ? value : undefined;
}

export class HexInbox extends HexElement {
  #unbind: (() => void) | undefined;

  override connectedCallback(): void {
    super.connectedCallback();
    document.addEventListener(CHANGED, this.#onUnread);
    // A morph move disconnects and reconnects; the keys must follow, once.
    this.#unbind ??= this.#bind();
  }

  disconnectedCallback(): void {
    document.removeEventListener(CHANGED, this.#onUnread);
    this.#unbind?.();
    this.#unbind = undefined;
  }

  #bind(): () => void {
    const move = (step: number) => (event: KeyboardEvent) => this.#move(step, event);
    return bindKeys(this, [
      { keys: "j", label: "Next inbox row", run: move(1) },
      { keys: "k", label: "Previous inbox row", run: move(-1) },
      { keys: "ArrowDown", label: "Next inbox row", run: move(1) },
      { keys: "ArrowUp", label: "Previous inbox row", run: move(-1) },
      { keys: "f", label: "Next inbox filter", run: () => this.#cycle() },
      ...["1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "x"].map((key) => ({
        keys: key,
        label: key === "a" ? "Accept the decision" : key === "x" ? "Reverse the decision" : `Pick option ${key}`,
        run: (event: KeyboardEvent) => this.#forward(event),
      })),
    ]);
  }

  protected override upgrade(): void {
    const first = this.#current() ?? this.querySelector<HTMLElement>(ROW);
    this.select(first ?? undefined, "none");
    this.refresh();
    this.syncUnread();
  }

  readonly #onUnread = (): void => {
    this.syncUnread();
  };

  // The rows whose item the human has not opened since it last changed carry `data-unread`.
  syncUnread(): void {
    const ids = unread();
    for (const row of this.querySelectorAll<HTMLElement>(ROW)) {
      const on = ids.has(row.dataset["key"] ?? "");
      row.toggleAttribute("data-unread", on);
      const label = row.querySelector<HTMLElement>("[data-unread-label]");
      if (label !== null) label.hidden = !on;
    }
  }

  #rows(): HTMLElement[] {
    // A panel the tabs part hides reads `hidden === "until-found"`, never `true`; match the attribute.
    return [...this.querySelectorAll<HTMLElement>(ROW)].filter((row) => row.closest(`${PANEL}[hidden]`) === null);
  }

  #current(): HTMLElement | undefined {
    return this.querySelector<HTMLElement>(`${ROW} > a[aria-current="true"]`)?.closest<HTMLElement>(ROW) ?? undefined;
  }

  // Marks one row current and shows only its detail; `focus` moves focus to the row link or the detail.
  select(row: HTMLElement | undefined, focus: "row" | "detail" | "none"): void {
    for (const other of this.querySelectorAll<HTMLElement>(ROW)) {
      const link = other.querySelector("a");
      if (other === row) link?.setAttribute("aria-current", "true");
      else link?.removeAttribute("aria-current");
    }
    const key = paneOf(row);
    let detail: HTMLElement | undefined;
    for (const pane of this.querySelectorAll<HTMLElement>("[data-detail]")) {
      pane.hidden = pane.dataset["detail"] !== key;
      if (!pane.hidden) detail = pane;
    }
    // Opening a pane (a click, a key, a move) reads it; the first row shown at load stays as it was.
    if (focus !== "none" && key !== undefined) markPaneRead(key);
    if (focus === "row") row?.querySelector("a")?.focus();
    else if (focus === "detail") detail?.focus();
  }

  // Counts and empty states follow whatever the rows did. A live update keeps the current row, and so its
  // pane and drafts, even when it moved to another tab; a tab change or a removed row picks a visible one.
  refresh(keep = false): void {
    for (const tab of this.querySelectorAll<HTMLElement>('[role="tab"]')) {
      const panelId = tab.getAttribute("aria-controls");
      const panel = panelId === null ? null : document.getElementById(panelId);
      if (panel === null) continue;
      const count = panel.querySelectorAll(ROW).length;
      const badge = tab.querySelector(".badge");
      if (badge !== null) badge.textContent = String(count);
      const empty = panel.querySelector<HTMLElement>("[data-empty]");
      if (empty !== null) empty.hidden = count > 0;
    }
    const current = this.#current();
    if (current === undefined || (!keep && !this.#rows().includes(current))) this.select(this.#rows()[0], "none");
  }

  // The thread was resolved: work on with the next row, taking focus along only when it was in the pane.
  advance(thread: string): void {
    const row = this.#current();
    const pane = this.querySelector<HTMLElement>(`[data-detail="${CSS.escape(paneOf(row) ?? "")}"]`);
    if (row === undefined || pane?.querySelector(`hex-thread[data-thread="${CSS.escape(thread)}"]`) == null) return;
    const rows = this.#rows();
    const next = rows[successor(rows.length, rows.indexOf(row)) ?? -1];
    if (next !== undefined) this.select(next, pane.contains(document.activeElement) ? "row" : "none");
  }

  #move(step: number, event: KeyboardEvent): boolean {
    const target = event.target;
    const inDetail = target instanceof Element && target.closest("[data-detail]") !== null;
    if (inDetail && !(target instanceof HTMLElement && target.hasAttribute("data-detail"))) return false;
    const rows = this.#rows();
    if (rows.length === 0) return false;
    const focused = target instanceof Element ? target.closest<HTMLElement>(ROW) : null;
    const from = rows.indexOf(focused ?? this.#current() ?? rows[0] ?? document.body);
    const next = rows[Math.min(rows.length - 1, Math.max(0, from + step))];
    this.select(next, "row");
    return true;
  }

  #cycle(): boolean {
    const tabs = [...this.querySelectorAll<HTMLElement>('[role="tab"]')];
    if (tabs.length < 2) return false;
    const index = tabs.findIndex((tab) => tab.getAttribute("aria-selected") === "true");
    const next = tabs[(index + 1) % tabs.length];
    next?.click();
    next?.focus();
    return true;
  }

  // The decision binds its own keys inside itself; from the rows and the detail pane they are replayed on it.
  #forward(event: KeyboardEvent): boolean {
    const decision = this.querySelector<HTMLElement>("[data-detail]:not([hidden]) hex-decision");
    if (decision === null || (event.target instanceof Node && decision.contains(event.target))) return false;
    return !decision.dispatchEvent(new KeyboardEvent("keydown", { key: event.key, bubbles: true, cancelable: true }));
  }

  #find(key: string): HTMLElement | undefined {
    return [...this.querySelectorAll<HTMLElement>(ROW)].find((row) => row.dataset["key"] === key);
  }

  #setState(row: HTMLElement, state: string): void {
    row.dataset["s"] = state;
    const glyph = row.querySelector<HTMLElement>(".glyph");
    if (glyph !== null) {
      glyph.dataset["s"] = state;
      glyph.textContent = titleCase(state);
    }
    const panel = [...this.querySelectorAll<HTMLElement>(PANEL)].find((candidate) =>
      candidate.dataset["states"]?.split(" ").includes(state),
    );
    const list = panel?.querySelector("ul");
    if (list !== null && list !== undefined && row.parentElement !== list) list.append(row);
  }

  dismiss(key: string): void {
    const row = this.#find(key);
    const pane = this.querySelector(`[data-detail="${CSS.escape(paneOf(row) ?? key)}"]`);
    const shared = [...this.querySelectorAll<HTMLElement>(ROW)].some((other) => other !== row && paneOf(other) === paneOf(row));
    const focused = document.activeElement;
    const hadFocus = focused !== null && (pane?.contains(focused) === true || row?.contains(focused) === true);
    row?.remove();
    if (!shared) pane?.remove();
    this.refresh();
    // The removed pane held focus; without a move it falls to the body.
    if (hadFocus) {
      const next = this.#current()?.querySelector("a") ?? this.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
      next?.focus();
    }
  }

  // Patches the row with this id, or clones the server's row template for a new one.
  apply(data: object): void {
    const key = text(data, "id");
    if (key === undefined) return;
    const raw = text(data, "state");
    if (raw === "withdrawn") {
      this.dismiss(key);
      return;
    }
    const state = raw === undefined ? undefined : STATE[raw];
    let row = this.#find(key);
    if (row === undefined) {
      const template = this.querySelector("template");
      const fresh = template?.content.querySelector("li")?.cloneNode(true);
      if (state === undefined || !(fresh instanceof HTMLElement)) return;
      row = fresh;
      row.dataset["key"] = key;
      row.dataset["pane"] = text(data, "thread") ?? key;
      row.id = `${this.id}-row-${key}`;
      void this.#load(row, key);
    }
    for (const field of row.querySelectorAll<HTMLElement>("[data-field]")) {
      const value = text(data, field.dataset["field"] ?? "");
      if (value === undefined) continue;
      if (field.localName === "hex-time") field.setAttribute("datetime", value);
      else field.textContent = value;
      if (field.dataset["field"] === "record") field.title = value;
    }
    if (state !== undefined) this.#setState(row, state);
    this.refresh(true);
    this.syncUnread();
  }

  // A row that arrives live gets its pane from the server's own page for the item, unless its thread has one.
  async #load(row: HTMLElement, key: string): Promise<void> {
    const pane = paneOf(row) ?? key;
    row.querySelector("a")?.setAttribute("href", `#inbox-detail-${pane}`);
    if (this.querySelector(`[data-detail="${CSS.escape(pane)}"]`) !== null) return;
    try {
      const response = await fetch(`/inbox/${encodeURIComponent(key)}`, { headers: { accept: "text/html" } });
      if (!response.ok) return;
      const page = parseHtml(await response.text());
      const fresh = page.querySelector(`[data-detail="${CSS.escape(pane)}"]`);
      if (fresh === null || this.querySelector(`[data-detail="${CSS.escape(pane)}"]`) !== null) return;
      this.append(document.importNode(fresh, true));
      this.select(this.#current(), "none");
    } catch {
      // The row still works without a pane; the next page load has it.
    }
  }
}

registerAction("inbox.select", ({ type, event, control }) => {
  if (type !== "click") return;
  const row = control.closest<HTMLElement>(ROW);
  const inbox = control.closest("hex-inbox");
  if (row === null || !(inbox instanceof HexInbox)) return;
  event.preventDefault();
  inbox.select(row, "detail");
});

function request(name: "inbox.withdraw" | "inbox.reassign"): void {
  registerAction(name, ({ type, control }) => {
    const key = control.dataset["key"];
    if (type !== "click" || key === undefined || control.getAttribute("aria-busy") === "true") return;
    clearFailure(control);
    const id = send(name, { id: key }, control);
    onAck(id, (ack) => {
      if (!ack.ok || ack.outcome !== "applied") {
        const verb = name === "inbox.withdraw" ? "withdraw" : "reassign";
        reportFailure(
          control,
          ack.outcome === "unknown"
            ? `The ${verb} may have arrived. Check the inbox before you ${verb} again.`
            : `Not sent. ${ack.error?.message ?? ""}`.trim(),
        );
        return;
      }
      if (name === "inbox.reassign") {
        announce("Reassigned");
        return;
      }
      const inbox = control.closest("hex-inbox");
      if (inbox instanceof HexInbox) inbox.dismiss(key);
      announce("Withdrawn");
    });
  });
}
request("inbox.withdraw");
request("inbox.reassign");

// The tabs part announces a change; the current row must stay in the visible panel.
document.addEventListener("tab-select", (event) => {
  const inbox = event.target instanceof Element ? event.target.closest("hex-inbox") : null;
  if (inbox instanceof HexInbox) inbox.refresh();
});

onEvent("thread.state", ({ data }) => {
  if (typeof data !== "object" || data === null || text(data, "state") !== "resolved") return;
  const thread = text(data, "thread");
  if (thread === undefined) return;
  for (const inbox of document.querySelectorAll("hex-inbox")) {
    if (inbox instanceof HexInbox) inbox.advance(thread);
  }
});

onEvent("inbox.item", ({ data }) => {
  if (typeof data !== "object" || data === null) return;
  for (const inbox of document.querySelectorAll("hex-inbox")) {
    if (inbox instanceof HexInbox) inbox.apply(data);
  }
});
