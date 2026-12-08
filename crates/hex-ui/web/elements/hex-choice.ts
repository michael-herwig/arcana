import { registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import { HexElement } from "../core/element.ts";
import { bindKeys } from "../core/keymap.ts";
import { onAck, send } from "../core/socket.ts";
import type { Ack } from "../core/socket.ts";
import { enhance, showTab } from "../parts/tabs.ts";

const MAX_KEYS = 9;
const RESEND = "Send again";

// The title of an option row.
function labelOf(input: HTMLInputElement): string {
  return input.closest("label")?.querySelector(".ttl")?.textContent.trim() ?? input.value;
}


const MAX_COLUMNS = 5;
const NO_TEXT = "not written";

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Partial<Record<string, string>> = {},
  ...kids: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) if (value !== undefined) node.setAttribute(name, value);
  return node.append(...kids), node;
}

interface Cell {
  show: string;
  key: string;
}

interface OptionInfo {
  panel: HTMLElement;
  title: string;
  value: string;
  recommended: boolean;
  chosen: boolean;
}

const flat = (text: string): string => text.replace(/\s+/g, " ").trim();

// A chip of an option, found on its row or its tab.
function chipOf(root: ParentNode, panel: HTMLElement, cls: string): string | undefined {
  const holder = root.querySelector(`hex-option[value="${CSS.escape(panel.dataset["opt"] ?? "")}"], ${tabOf(panel)}`);
  return holder?.querySelector(`.${cls}`)?.textContent.trim();
}

// The selector of the tab that controls `panel`.
const tabOf = (panel: HTMLElement): string => `[aria-controls="${CSS.escape(panel.id)}"]`;

// Turns a pre-rendered diff of the earlier option against the later one around: removed and added lines trade places.
function reverse(root: HTMLElement): void {
  const sign = (line: HTMLElement): string => line.querySelector(".gut")?.textContent ?? " ";
  let run: HTMLElement[] = [];
  const close = (): void => {
    for (const line of run) {
      const gone = sign(line) === "-";
      const gutter = line.querySelector(".gut");
      if (gutter) gutter.textContent = gone ? "+" : "-";
      const note = line.querySelector(".sr");
      if (note) note.textContent = gone ? "Added: " : "Removed: ";
      const mark = line.querySelector(gone ? "del" : "ins");
      mark?.replaceWith(el(gone ? "ins" : "del", {}, ...mark.childNodes));
    }
    // The new removed lines (the old added ones) come first.
    run[0]?.before(...run.filter((line) => sign(line) === "-"), ...run.filter((line) => sign(line) === "+"));
    run = [];
  };
  for (const line of root.querySelectorAll<HTMLElement>(".dl")) {
    if (sign(line) === " ") close();
    else run.push(line);
  }
  close();
}

export class HexChoice extends HexElement {
  #submitLabel = "";
  #unbind: (() => void) | undefined;
  // Set before the first await, so a second press returns at once.
  #pending = false;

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
    this.#submitLabel = this.#button()?.textContent ?? "";
    enhance(this);
    // Compare renders hidden: without script it would be a button that does nothing.
    this.querySelector<HTMLElement>('[data-act="compare"]')?.removeAttribute("hidden");
    if (this.#panels().length > 0 && !this.#done()) {
      this.#show(this.#start());
    }
    this.addEventListener("tab-select", () => {
      if (this.#cmp !== undefined) this.#renderCmp();
    });
    // `beforematch` does not delegate: find in page reveals a panel, never picks it.
    this.addEventListener("beforematch", ({ target }) => {
      const at = target instanceof HTMLElement ? this.#panels().indexOf(target) : -1;
      if (at < 0 || this.#done()) return;
      this.#show(at, true);
      announce(this.querySelector(".cap")?.textContent ?? "");
    });
  }


  // --- Compare (the facet table and the preview diff) ---

  #cmp: HTMLElement | undefined;
  #base: number | undefined;
  #last = -1;

  #info(): OptionInfo[] {
    const rec = this.querySelector("hex-option[recommended]")?.getAttribute("value");
    return this.#panels()
      .filter((panel) => panel.dataset["opt"] !== "other")
      .map((panel) => ({
        panel,
        title: panel.querySelector("h3")?.textContent.trim() ?? "",
        value: panel.dataset["opt"] ?? "",
        recommended:
          panel.dataset["opt"] === rec ||
          this.querySelector(`${tabOf(panel)} .rec`) !== null,
        chosen: this.querySelector(`${tabOf(panel)} .chosen`) !== null,
      }));
  }

  // The base: the chosen option once answered, else `against`, else the recommended one; never the shown one.
  #pickBase(info: OptionInfo[], shown: number): number {
    const named = (test: (o: OptionInfo) => boolean): number => info.findIndex(test);
    const want = [
      this.#base ?? -1,
      this.#base === undefined ? -1 : this.#last,
      this.#done() ? named((o) => o.chosen) : -1,
      named((o) => o.value === this.getAttribute("against")),
      named((o) => o.recommended),
      this.#last,
      0,
      1,
    ];
    return want.find((at) => at >= 0 && at < info.length && at !== shown) ?? 0;
  }

  compare(open = this.#cmp === undefined): void {
    this.#cmp?.remove();
    this.#cmp = undefined;
    const button = this.querySelector<HTMLElement>('[data-act="compare"]');
    button?.setAttribute("aria-pressed", String(open));
    this.toggleAttribute("data-cmp", open);
    if (!open) {
      button?.focus();
      announce("Compare closed.");
      return;
    }
    this.#base = undefined;
    this.#last = -1;
    this.#renderCmp(true);
  }

  // The facet cells of one option, by row label.
  #facets({ panel }: OptionInfo): Map<string, Cell> {
    const out = new Map<string, Cell>();
    const put = (label: string, show: string, key = show): void => void out.set(label, { show, key });
    for (const facet of panel.querySelectorAll("section.facet")) {
      const items = [...facet.querySelectorAll("li")].map((li) => flat(li.textContent));
      put(facet.querySelector("h4")?.textContent.trim() ?? "", items.join("; ") || NO_TEXT, items.join("\n"));
    }
    const figs = [...panel.querySelectorAll("figure.code")];
    if (figs.length > 0) {
      const show = figs.map((fig) => `${fig.getAttribute("data-lang") ?? "text"}, ${fig.querySelector(".count")?.textContent ?? ""}`);
      put("Preview", show.join("; "), figs.map((fig) => fig.querySelector("pre")?.textContent).join("\n--\n"));
    }
    const total = chipOf(this, panel, "total")?.replace("Matrix total ", "");
    if (total !== undefined) put("Matrix total", total);
    return out;
  }

  #renderCmp(focus = false): void {
    const view = this.querySelector(".view");
    const info = this.#info();
    if (view === null || info.length < 2) return;
    const shown = Math.max(0, info.findIndex((o) => o.panel.hidden === false));
    const base = (this.#base = this.#pickBase(info, shown));
    const wide = info.length <= MAX_COLUMNS;
    const cols = info.map((_, at) => at).filter((at) => wide || at === shown || at === base);
    const col = (at: number): string => (at === shown ? "shown" : at === base ? "base" : "other");
    const name = (at: number): string => `${info[at]?.title ?? ""}${info[at]?.recommended === true ? " (recommended)" : ""}`;
    const cells = info.map((option) => this.#facets(option));
    const only = this.querySelector<HTMLInputElement>(".cmp input[data-act='compare.set']")?.checked ?? false;
    const rows = [...new Set(cells.flatMap((m) => [...m.keys()]))].map((label) => {
      const seen = cols.map((at) => cells[at]?.get(label) ?? { show: NO_TEXT, key: "" });
      return { label, seen, differs: new Set(seen.map((cell) => flat(cell.key).toLowerCase())).size > 1 };
    });
    const listed = rows.filter((r) => r.differs || !only);

    const head = cols.map((at) => el("th", { scope: "col", "data-col": col(at) }, info[at]?.title ?? ""));
    const body = listed.map((r) =>
      el("tr", {}, el("th", { scope: "row" }, r.label), ...r.seen.map((cell, i) => el("td", { "data-col": col(cols[i] ?? 0) }, cell.show))),
    );
    const heading = el("h3", { id: `cmp-${this.id}`, tabindex: "-1" }, `Comparing ${name(shown)} with ${name(base)}`);
    const select = el("select", { "data-act": "compare.set" });
    for (const [at, option] of info.entries()) {
      if (at !== shown) select.append(Object.assign(el("option", { value: String(at) }, option.title), { selected: at === base }));
    }
    const box = Object.assign(el("input", { type: "checkbox", "data-act": "compare.set" }), { checked: only });
    const region = el(
      "section",
      { class: "cmp", "aria-labelledby": heading.id },
      heading,
      el("div", { class: "cmp-bar" }, el("label", {}, "Compare with ", select), el("label", {}, box, " Only differences"), el("span", {}, `Showing ${String(listed.length)} of ${String(rows.length)} rows`)),
      el(
        "div",
        { class: "scroll", role: "region", tabindex: "0", "aria-label": "Option facets" },
        el("table", {}, el("caption", { class: "sr" }, "Option facets"), el("thead", {}, el("tr", {}, el("th", { scope: "col" }, "Facet"), ...head)), el("tbody", {}, ...body)),
      ),
      ...(wide ? [] : [this.#more(info.length)]),
      this.#diff(info, shown, base),
    );
    this.#cmp?.remove();
    view.prepend(region);
    this.#cmp = region;
    this.#last = shown;
    if (focus) {
      heading.focus();
      announce(`${heading.textContent}. ${String(rows.filter((r) => r.differs).length)} of ${String(rows.length)} rows differ.`);
    }
  }

  // Past MAX_COLUMNS the table keeps two columns: the rest are in the matrix that names this choice, else in the list.
  #more(count: number): HTMLElement {
    const matrix = this.getAttribute("data-matrix");
    const target = matrix !== null && matrix !== "" && document.getElementById(matrix) !== null ? matrix : undefined;
    return el(
      "p",
      { class: "cmp-note" },
      `Showing 2 of ${String(count)} options. `,
      el("a", { href: `#${target ?? this.id}` }, target === undefined ? "See all options in the list" : "See all options in the matrix"),
    );
  }

  // The pre-rendered pair, turned round when the base is the later option; else the previews side by side.
  #diff(info: OptionInfo[], shown: number, base: number): HTMLElement {
    const a = info[shown];
    const b = info[base];
    const box = el("div", { class: "cmp-diff" });
    if (a === undefined || b === undefined) return box;
    const pair = [...this.querySelectorAll<HTMLTemplateElement>("template[data-a]")].find(
      (t) => (t.dataset["a"] === a.value && t.dataset["b"] === b.value) || (t.dataset["a"] === b.value && t.dataset["b"] === a.value),
    );
    if (pair?.dataset["mode"] === "diff") {
      const fig = pair.content.firstElementChild?.cloneNode(true);
      if (fig instanceof HTMLElement) {
        if (pair.dataset["a"] !== b.value) {
          reverse(fig);
          const count = /: (\d+)$/.exec(pair.dataset["caption"] ?? "")?.[1] ?? "";
          const cap = fig.querySelector("figcaption");
          if (cap) cap.textContent = `Lines changed versus ${b.title}: ${count}`;
        }
        box.append(fig);
        return box;
      }
    }
    if (pair?.dataset["note"]) box.append(el("p", { class: "cmp-note" }, pair.dataset["note"]));
    const sides = el("div", { class: "sides" });
    for (const option of [b, a]) {
      const pre = option.panel.querySelector("figure.code pre")?.cloneNode(true);
      const stripped = pre instanceof HTMLElement ? pre : null;
      for (const id of stripped?.querySelectorAll("[id]") ?? []) id.removeAttribute("id");
      sides.append(el("figure", { class: "side" }, el("figcaption", {}, option.title), ...(stripped ? [stripped] : [])));
    }
    box.append(sides);
    return box;
  }

  // The "Compare with" select moves the base; the checkbox only redraws.
  recompare(base?: number): void {
    this.#base = base ?? this.#base;
    this.#renderCmp();
  }

  #bind(): () => void {
    // A decision or an inbox row owns its digits; the explorer inside binds none.
    if (this.closest("hex-decision, hex-inbox") !== null) return () => undefined;
    const keys = Array.from({ length: Math.min(this.#rows().length, MAX_KEYS) }, (_, index) => ({
      keys: String(index + 1),
      label: `Pick option ${String(index + 1)}`,
      run: () => this.#digit(index),
    }));
    return bindKeys(this, [
      ...keys,
      { keys: "a", label: "Send the recommended option", run: () => this.accept() },
      { keys: "v", label: "Compare the options", run: () => (this.compare(), true) },
      { keys: "Escape", label: "Close Compare", run: () => (this.#cmp === undefined ? false : (this.compare(false), true)) },
    ]);
  }

  #done(): boolean {
    return this.dataset["s"] === "answered";
  }

  #rows(): HTMLInputElement[] {
    return [...this.querySelectorAll<HTMLInputElement>("hex-option input")];
  }

  // The option inputs, then the Other input when there is one: panel i belongs to input i.
  #inputs(): HTMLInputElement[] {
    return [...this.querySelectorAll<HTMLInputElement>("hex-option input, .other-row input")];
  }

  #panels(): HTMLElement[] {
    return [...this.querySelectorAll<HTMLElement>(".panel")];
  }

  #button(): HTMLButtonElement | null {
    return this.querySelector<HTMLButtonElement>("button[type=submit]");
  }

  #digit(index: number): boolean {
    if (!this.#done()) return this.pick(index);
    showTab(this, index);
    return true;
  }

  pick(index: number): boolean {
    const input = this.#inputs()[index];
    // `disabled` is false for an input inside a disabled fieldset; only the pseudo-class sees it.
    if (input === undefined || input.matches(":disabled")) return false;
    input.checked = input.type === "checkbox" ? !input.checked : true;
    input.focus();
    this.picked(input);
    return true;
  }

  // A row was picked by click, arrow or key: the panel follows and the bar names the pick.
  picked(input: HTMLInputElement): void {
    const at = this.#inputs().indexOf(input);
    if (at < 0) return;
    this.#show(at);
    const names = this.#picks();
    const pick = this.querySelector(".pick");
    if (pick) pick.textContent = `Your pick: ${names.join(", ") || "none"}`;
    const send = this.#button();
    if (send?.dataset["proj"] === "skip") {
      send.textContent = names.length > 0 ? `Send ${names.join(", ")}` : this.#submitLabel;
    }
    const preview = this.#panels()[at]?.querySelector<HTMLElement>("figure.code");
    const detail = preview ? ` Preview ${preview.dataset["lang"] ?? "text"}, ${preview.querySelector(".count")?.textContent ?? ""}.` : "";
    announce(input.checked ? `${labelOf(input)} picked, not sent.${detail}` : `${labelOf(input)} not picked.`);
  }

  #picks(): string[] {
    return this.#inputs().filter((input) => input.checked).map(labelOf);
  }

  // Shows panel `at` and every other panel `until-found`; the caption says what shows and what is picked.
  #show(at: number, found = false): void {
    for (const [index, panel] of this.#panels().entries()) panel.hidden = index === at ? false : "until-found";
    const names = this.#picks();
    const title = labelOf(this.#inputs()[at] ?? document.createElement("input"));
    const lead = !found && names.length === 0 && at === this.#start() && this.querySelector(".rec") ? "the recommended option" : title;
    const pick = found
      ? ` Your pick: ${names.join(", ") || "none"}.`
      : names.length > 0
        ? ` Your pick: ${names.join(", ")}, not sent.`
        : " Not picked.";
    const caption = this.querySelector(".cap");
    if (caption) caption.textContent = `Showing ${lead}${found ? ", found by search" : ""}.${pick}`;
    if (this.#cmp !== undefined) this.#renderCmp();
  }

  #recommended(): number {
    return this.#rows().findIndex((row) => row.closest("hex-option")?.querySelector(".rec") !== null);
  }

  #start(): number {
    return Math.max(0, this.#recommended());
  }

  accept(): boolean {
    if (this.#done() || !this.pick(this.#recommended())) return false;
    this.#button()?.form?.requestSubmit();
    return true;
  }

  // Sends the picked values; called by the delegated submit action.
  submit(path: string | undefined): void {
    const button = this.#button();
    if (this.#pending || button?.getAttribute("aria-busy") === "true") return;
    const picked = this.#inputs().filter((input) => input.checked);
    if (picked.length === 0) {
      this.#note(`Pick one of ${String(this.#rows().length)} options before sending`);
      this.#inputs()[0]?.focus();
      return;
    }
    this.#note(undefined);
    this.#pending = true;
    button?.setAttribute("aria-disabled", "true");
    const values = picked.map((input) => input.value);
    const body: Record<string, unknown> = { path, control: this.id, values };
    // Other sends its text with the answer; the server reads `note`.
    if (values.includes("other")) body["note"] = this.querySelector("textarea")?.value ?? "";
    const id = send("choose", body, button ?? undefined);
    onAck(id, (ack) => {
      this.#pending = false;
      button?.removeAttribute("aria-disabled");
      this.#settle(ack, picked.map(labelOf));
    });
  }

  #settle(ack: Ack, labels: string[]): void {
    if (ack.ok && ack.outcome === "applied") {
      this.#note(undefined);
      this.#mode(true, labels);
      return;
    }
    // An unknown outcome may have been applied, so it never offers a plain resend.
    const unknown = ack.outcome === "unknown";
    const resend = !unknown && (ack.error === undefined || ack.error.retryable);
    this.#note(
      unknown
        ? "The answer may not have arrived. Check before you answer again."
        : (ack.error?.message ?? "Not sent. Send it again."),
    );
    const button = this.#button();
    if (button !== null) button.textContent = resend ? RESEND : this.#submitLabel;
  }

  // The view-only tabs mode (on) and the radio group again (off, by Undo).
  #mode(on: boolean, labels: string[] = []): void {
    const focused = this.contains(document.activeElement);
    const inputs = this.#inputs();
    const chosen = Math.max(0, inputs.findIndex((input) => input.checked));
    if (on) this.dataset["s"] = "answered";
    else delete this.dataset["s"];
    for (const row of this.querySelectorAll<HTMLElement>("hex-option, .other-row")) row.hidden = on;
    this.querySelector("[role=tablist]")?.remove();
    const rows = this.querySelectorAll<HTMLElement>("hex-option");
    const panels = this.#panels();
    if (on) {
      const tabs = [...rows].map((row, index) =>
        el(
          "button",
          { type: "button", id: `${row.id}-tab`, role: "tab", "aria-controls": `${row.id}-panel`, "data-act": "tab" },
          labelOf(inputs[index] ?? row.querySelector("input") ?? document.createElement("input")),
          ...(inputs[index]?.checked === true ? [" ", el("span", { class: "chip chosen" }, "Chosen")] : []),
        ),
      );
      rows[0]?.before(
        el("div", { role: "tablist", "aria-orientation": "vertical", "aria-label": `Options for ${this.querySelector("legend")?.textContent ?? ""}` }, ...tabs),
      );
    }
    for (const [index, panel] of panels.entries()) {
      panel.setAttribute("role", on ? "tabpanel" : "region");
      if (on) panel.tabIndex = 0;
      else panel.removeAttribute("tabindex");
      if (on && panel.classList.contains("other")) panel.hidden = true;
      const row = rows[index];
      if (row) panel.setAttribute("aria-labelledby", on ? `${row.id}-tab` : `${row.id}-h`);
    }
    for (const part of this.querySelectorAll<HTMLElement>(".pick, button[type=submit], [data-act=accept]")) part.hidden = on;
    this.querySelector(".cap")?.toggleAttribute("hidden", on);
    this.querySelector(".answer")?.remove();
    if (on) {
      this.querySelector(".bar")?.prepend(
        el("span", { class: "answer glyph", "data-s": "answered" }, `Answered: ${labels.join(", ")} · `, el("button", { type: "button", class: "btn", "data-act": "choice.undo" }, "Undo")),
      );
      const list = this.querySelector<HTMLElement>("[role=tablist]");
      if (list) {
        enhance(this);
        showTab(list, chosen);
        if (focused) list.querySelectorAll<HTMLElement>("[role=tab]")[chosen]?.focus();
      }
      announce(`Sent ${labels.join(", ")}. Answered. Options are now view only.`);
    } else {
      this.#show(chosen);
      if (focused) inputs[chosen]?.focus();
    }
    if (this.#cmp !== undefined) {
      this.#base = undefined;
      this.#renderCmp();
    }
  }

  undo(): void {
    this.#mode(false);
  }

  // The message sits in the group's own text and is tied to the fieldset, so it is never only a toast.
  #note(message: string | undefined): void {
    const fieldset = this.querySelector("fieldset");
    let note = this.querySelector<HTMLElement>("[data-field=note]");
    if (message === undefined) {
      note?.remove();
      fieldset?.removeAttribute("aria-describedby");
      return;
    }
    if (note === null) {
      note = el("p", { class: "note", id: `${this.id}-note`, "data-field": "note" });
      (fieldset ?? this).after(note);
    }
    note.textContent = message;
    fieldset?.setAttribute("aria-describedby", note.id);
    announce(message);
  }
}

function choiceOf(control: HTMLElement): HexChoice | undefined {
  const choice = control.closest("hex-choice");
  return choice instanceof HexChoice ? choice : undefined;
}

registerAction("choose", ({ type, event, control, path }) => {
  if (type === "submit") {
    event.preventDefault();
    choiceOf(control)?.submit(path);
  } else if (type === "input" && event.target instanceof HTMLInputElement) {
    choiceOf(control)?.picked(event.target);
  }
});
for (const [name, method] of [
  ["accept", "accept"],
  ["choice.undo", "undo"],
  ["compare", "compare"],
] as const) {
  registerAction(name, ({ type, control }) => {
    if (type === "click") choiceOf(control)?.[method]();
  });
}
registerAction("compare.set", ({ type, control }) => {
  if (type === "input") choiceOf(control)?.recompare(control instanceof HTMLSelectElement ? Number(control.value) : undefined);
});
