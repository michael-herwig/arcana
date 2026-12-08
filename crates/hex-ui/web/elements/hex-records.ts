import { registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import { HexElement } from "../core/element.ts";
import { bindKeys } from "../core/keymap.ts";

const ROW = "li.rec-row";
const CELL = "li.rec-cell";
const MAX_FILTER = 200;

let filterRegistered = false;
let shown = "";

// Applies the text filter to the rows of `root`; a hidden row keeps its place in the DOM.
// The count is announced and, when every row is hidden, a paragraph says so.
function applyFilter(root: Element, text: string): void {
  const needle = text.trim().toLowerCase();
  const rows = [...root.querySelectorAll<HTMLElement>(ROW)];
  for (const row of rows) {
    const haystack = `${row.textContent} ${row.getAttribute("data-path") ?? ""}`.toLowerCase();
    row.hidden = needle !== "" && !haystack.includes(needle);
  }
  const count = rows.filter((row) => !row.hidden).length;
  let empty = root.querySelector<HTMLElement>("[data-records-empty]");
  if (empty === null) {
    empty = document.createElement("p");
    empty.dataset["recordsEmpty"] = "";
    empty.textContent = "No records match the filter. Clear it to see all records.";
    root.append(empty);
  }
  empty.hidden = count > 0;
  const words = `Showing ${String(count)} of ${String(rows.length)} records`;
  if (words !== shown) announce(words);
  shown = words;
}

export class HexRecords extends HexElement {
  #unbind: (() => void) | undefined;

  override connectedCallback(): void {
    super.connectedCallback();
    // A morph move disconnects and reconnects; the key bindings must follow.
    this.#unbind ??= this.#bind();
  }

  disconnectedCallback(): void {
    this.#unbind?.();
    this.#unbind = undefined;
  }

  protected override upgrade(): void {
    const count = this.getAttribute("data-count");
    if (count !== null && count !== "") announce(count);
    if (filterRegistered) return;
    filterRegistered = true;
    registerAction("records.filter", ({ type, control }) => {
      if (type !== "input" || !(control instanceof HTMLInputElement)) return;
      const root = control.closest("hex-records");
      if (root === null) return;
      const text = control.value.slice(0, MAX_FILTER);
      applyFilter(root, text);
      // The address mirrors the filter so a reload or a copied link keeps it.
      const url = new URL(location.href);
      if (text.trim() === "") url.searchParams.delete("q");
      else url.searchParams.set("q", text.trim());
      history.replaceState(history.state, "", url);
    });
  }

  #bind(): () => void {
    return bindKeys(this, [
      { keys: "j", label: "Next record", run: () => this.#row(1) },
      { keys: "ArrowDown", label: "Next record", run: () => this.#row(1) },
      { keys: "k", label: "Previous record", run: () => this.#row(-1) },
      { keys: "ArrowUp", label: "Previous record", run: () => this.#row(-1) },
      { keys: "ArrowRight", label: "Next pipeline", run: () => this.#cell(1) },
      { keys: "ArrowLeft", label: "Previous pipeline", run: () => this.#cell(-1) },
      { keys: "l", label: "Trace of the focused plan or pipeline", run: () => this.#trace() },
      { keys: "/", label: "Filter the records (the palette stays on Ctrl+K)", run: () => this.#focusFilter() },
    ]);
  }

  #rows(): HTMLElement[] {
    return [...this.querySelectorAll<HTMLElement>(ROW)].filter((row) => !row.hidden && row.checkVisibility());
  }

  #current(): Element | null {
    return document.activeElement instanceof Element ? document.activeElement : null;
  }

  #row(step: number): boolean {
    const rows = this.#rows();
    if (rows.length === 0) return false;
    const here = this.#current()?.closest(ROW) ?? null;
    const at = here === null ? -1 : rows.indexOf(here as HTMLElement);
    const next = rows[Math.min(Math.max(at + step, 0), rows.length - 1)];
    next?.querySelector<HTMLElement>("a[href]")?.focus();
    return true;
  }

  #cell(step: number): boolean {
    const here = this.#current();
    const row = here?.closest(ROW) ?? null;
    if (row === null) return false;
    const cells = [...row.querySelectorAll<HTMLElement>(`${CELL} a[data-trace]`)];
    if (cells.length === 0) return false;
    const at = cells.findIndex((link) => link === here);
    cells[Math.min(Math.max(at + step, 0), cells.length - 1)]?.focus();
    return true;
  }

  // `l` follows the trace link of the focused pipeline cell, else the row's first one.
  #trace(): boolean {
    const here = this.#current();
    const link =
      here?.closest(CELL)?.querySelector<HTMLAnchorElement>("a[data-trace]") ??
      here?.closest(ROW)?.querySelector<HTMLAnchorElement>("a[data-trace]") ??
      null;
    if (link === null) return false;
    link.click();
    return true;
  }

  #focusFilter(): boolean {
    const input = this.querySelector<HTMLInputElement>("[data-records-filter]");
    if (input === null) return false;
    input.focus();
    return true;
  }
}
