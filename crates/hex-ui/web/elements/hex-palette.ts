import { registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import { HexElement, readPrefs, socketUrl } from "../core/element.ts";
import { GLOBAL_KEYS, registerKeyHandler } from "../core/keymap.ts";
import { send } from "../core/socket.ts";
import { focusTarget, revealGroup } from "../parts/record-nav.ts";

const MAX_SHOWN = 50;
const TARGETS = "h1[id], h2[id], h3[id], h4[id], h5[id], h6[id], hex-step[id], hex-decision[id], [id^=\"pipe-\"]";

export const RECORD_GROUP = "In this record";

interface Entry {
  id: string;
  label: string;
  kind: string;
  run: () => void;
  // Set on the entries of a record page's own parts; the Contents button lists only these.
  group?: string;
}

// Commands other parts add (comment mode, comment on...), by id; a second registration replaces the first.
const added = new Map<string, Entry>();

export function registerPaletteCommand(id: string, label: string, run: () => void): () => void {
  const entry: Entry = { id, label, kind: "Command", run };
  added.set(id, entry);
  return () => {
    if (added.get(id) === entry) added.delete(id);
  };
}

export function registeredCommands(): Entry[] {
  return [...added.values()];
}

function words(text: string | null | undefined): string {
  return (text ?? "").replace(/\s+/g, " ").trim();
}

// A decision's question sits in its first paragraph beside a state glyph that is not part of the label.
function decisionLabel(element: Element): string {
  const question = element.querySelector("p")?.cloneNode(true);
  if (!(question instanceof Element)) return "";
  question.querySelectorAll(".glyph").forEach((glyph) => {
    glyph.remove();
  });
  return words(`${element.getAttribute("ref") ?? ""} ${question.textContent}`);
}

function labelOf(element: Element): { label: string; kind: string } {
  const tag = element.tagName.toLowerCase();
  if (tag === "hex-decision") return { label: decisionLabel(element), kind: "Decision" };
  if (tag === "hex-step") return { label: words(element.querySelector("h1, h2, h3, h4, h5, h6")?.textContent), kind: "Step" };
  if (element.id.startsWith("pipe-")) {
    // A pipeline row's label is its id cell and first data cell; later cells hold state pills.
    return { label: words(`${element.querySelector("th")?.textContent ?? ""} ${element.querySelector("td")?.textContent ?? ""}`), kind: "Pipeline" };
  }
  return { label: words(element.textContent), kind: "Heading" };
}

function click(selector: string): () => void {
  return () => {
    document.querySelector<HTMLElement>(selector)?.click();
  };
}

function toggleShortcuts(): void {
  const shell = document.querySelector("hex-shell");
  if (shell === null) return;
  const prefs = readPrefs();
  const shortcuts = !prefs.shortcuts;
  shell.setAttribute("data-prefs", JSON.stringify({ theme: prefs.theme, shortcuts }));
  if (socketUrl() !== undefined) send("prefs.set", { theme: prefs.theme ?? "system", shortcuts });
  announce(shortcuts ? "Single-key shortcuts on" : "Single-key shortcuts off");
}

// Commands use the key sheet's wording for the same action.
function keyLabel(handler: string): string {
  return GLOBAL_KEYS.find((key) => key.handler === handler)?.label ?? handler;
}

// A record page's own parts, in page order: the overview, the slots, the decisions, the contracts and the scenarios.
const RECORD_PARTS: readonly (readonly [string, string])[] = [
  [".overview h2[id]", "Overview"],
  ["h2[id], .slot-ph[id]", "Slot"],
  ["hex-decision[id], hex-choice[id]", "Decision"],
  [".contract-card[id]", "Contract"],
  [".scenario-row[id]", "Scenario"],
];

function partLabel(element: Element, kind: string): string {
  if (kind !== "Decision") return words(element.querySelector("h1, h2, h3")?.textContent ?? element.textContent);
  return element.tagName === "HEX-DECISION" ? decisionLabel(element) : words(element.querySelector("legend")?.textContent);
}

function recordEntries(follow: (id: string) => void): Entry[] {
  const found: Entry[] = [];
  for (const record of document.querySelectorAll('[data-topic="record"]')) {
    for (const [selector, kind] of RECORD_PARTS) {
      for (const element of record.querySelectorAll(selector)) {
        // A slot is a heading of the record itself; a heading inside a part is that part's.
        if (kind === "Slot" && element.parentElement !== record) continue;
        const label = partLabel(element, kind);
        if (label === "" || element.id === "") continue;
        const { id } = element;
        found.push({
          id,
          label,
          kind: `${RECORD_GROUP} · ${kind}`,
          group: RECORD_GROUP,
          run: () => {
            follow(id);
          },
        });
      }
    }
  }
  return found;
}

// The shell owns these actions; the palette presses the controls that carry them.
const COMMANDS: readonly Entry[] = [
  { id: "cmd.inbox", label: keyLabel("nav.inbox"), kind: "Command", run: click('header a[data-nav="inbox"]') },
  { id: "cmd.home", label: keyLabel("nav.home"), kind: "Command", run: click('header a[data-nav="home"]') },
  { id: "cmd.theme", label: keyLabel("theme.cycle"), kind: "Command", run: click('[data-act="theme.cycle"]') },
  { id: "cmd.keys", label: keyLabel("keys.show"), kind: "Command", run: click('[data-act="keys.show"]') },
  { id: "cmd.shortcuts", label: "Toggle single-key shortcuts", kind: "Command", run: toggleShortcuts },
];

// Prefix matches first, then the rest, each in the order given.
export function filterEntries(all: readonly Entry[], query: string, only?: string): Entry[] {
  const entries = only === undefined ? all : all.filter((entry) => entry.group === only);
  const q = query.trim().toLowerCase();
  if (q === "") return entries.slice(0, MAX_SHOWN);
  const prefix: Entry[] = [];
  const inside: Entry[] = [];
  for (const entry of entries) {
    const label = entry.label.toLowerCase();
    const id = entry.id.toLowerCase();
    if (label.startsWith(q) || id.startsWith(q)) prefix.push(entry);
    else if (label.includes(q) || id.includes(q)) inside.push(entry);
  }
  return [...prefix, ...inside].slice(0, MAX_SHOWN);
}

export class HexPalette extends HexElement {
  #entries: Entry[] = [];
  #shown: Entry[] = [];
  #active = 0;
  #opener: HTMLElement | undefined;
  #restore = true;
  #only: string | undefined;

  protected override upgrade(): void {
    registerKeyHandler("palette.open", () => {
      this.#open();
    });
    registerAction("contents.open", ({ type }) => {
      if (type === "click") this.#open(RECORD_GROUP);
    });
    registerAction("palette.query", ({ type, event, control }) => {
      if (!(control instanceof HTMLInputElement)) return;
      if (type === "input") {
        this.#active = 0;
        this.#render(control.value);
      } else if (type === "keydown" && event instanceof KeyboardEvent) {
        this.#key(event);
      }
    });
    registerAction("palette.run", ({ type, control }) => {
      if (type !== "click") return;
      const index = Number(control.dataset["i"]);
      this.#run(this.#shown[index]);
    });
    registerAction("palette.backdrop", ({ type, event, control }) => {
      if (type === "click" && event.target === control) this.#dialog()?.close();
    });
    // `close` does not bubble, so no delegated listener can see it.
    this.#dialog()?.addEventListener("close", () => {
      if (this.#restore && this.#opener?.isConnected === true) this.#opener.focus();
    });
  }

  #dialog(): HTMLDialogElement | null {
    return this.querySelector("dialog");
  }

  #input(): HTMLInputElement | null {
    return this.querySelector('input[role="combobox"]');
  }

  #list(): HTMLElement | null {
    return this.querySelector('[role="listbox"]');
  }

  #collect(): Entry[] {
    const found: Entry[] = [];
    for (const element of document.querySelectorAll(TARGETS)) {
      if (this.contains(element)) continue;
      const { label, kind } = labelOf(element);
      if (label === "") continue;
      const id = element.id;
      found.push({ id, label, kind, run: () => {
          this.#follow(id);
        } });
    }
    // The record's own parts come first, whichever way the palette opened.
    return [
      ...recordEntries((id) => {
        this.#follow(id);
      }),
      ...COMMANDS,
      ...registeredCommands(),
      ...found,
    ];
  }

  // `only` limits the list to one group: the header's Contents button opens the record's parts.
  #open(only?: string): void {
    const dialog = this.#dialog();
    const input = this.#input();
    if (dialog === null || input === null || dialog.open) return;
    this.#opener = document.activeElement instanceof HTMLElement ? document.activeElement : undefined;
    this.#restore = true;
    this.#only = only;
    this.#entries = this.#collect();
    this.#active = 0;
    input.value = "";
    this.#render("");
    dialog.showModal();
    input.focus();
  }

  #render(query: string): void {
    const input = this.#input();
    const list = this.#list();
    const none = this.querySelector<HTMLElement>("[data-none]");
    // Inside the dialog: the page's live region is inert while the dialog is modal.
    const count = this.querySelector<HTMLElement>("[data-count]");
    if (input === null || list === null || none === null) return;
    this.#shown = filterEntries(this.#entries, query, this.#only);
    const id = list.id;
    list.replaceChildren(
      ...this.#shown.map((entry, index) => {
        const item = document.createElement("li");
        item.id = `${id}-o${String(index)}`;
        item.setAttribute("role", "option");
        item.setAttribute("data-act", "palette.run");
        item.dataset["i"] = String(index);
        const label = document.createElement("span");
        label.className = "l";
        label.textContent = entry.label;
        const kind = document.createElement("span");
        kind.className = "k";
        kind.textContent = entry.kind;
        item.append(label, kind);
        return item;
      }),
    );
    const empty = this.#shown.length === 0;
    list.hidden = empty;
    none.hidden = !empty;
    input.setAttribute("aria-expanded", String(!empty));
    let spoken = "";
    if (empty) {
      none.textContent = `No entry matches “${query.trim()}”.`;
      spoken = none.textContent;
    } else if (query.trim() !== "") {
      spoken = `${String(this.#shown.length)} ${this.#shown.length === 1 ? "entry" : "entries"}`;
    }
    if (count !== null) count.textContent = spoken;
    this.#mark();
  }

  #mark(): void {
    const input = this.#input();
    const list = this.#list();
    if (input === null || list === null) return;
    [...list.children].forEach((item, index) => {
      item.setAttribute("aria-selected", String(index === this.#active));
      if (index === this.#active) {
        input.setAttribute("aria-activedescendant", item.id);
        item.scrollIntoView({ block: "nearest" });
      }
    });
    if (this.#shown.length === 0) input.removeAttribute("aria-activedescendant");
  }

  #key(event: KeyboardEvent): void {
    const count = this.#shown.length;
    if (event.key === "Enter") {
      event.preventDefault();
      this.#run(this.#shown[this.#active]);
      return;
    }
    if (count === 0) return;
    const step: Record<string, number> = { ArrowDown: 1, ArrowUp: count - 1 };
    const by = step[event.key];
    if (by !== undefined) this.#active = (this.#active + by) % count;
    else if (event.key === "Home") this.#active = 0;
    else if (event.key === "End") this.#active = count - 1;
    else return;
    event.preventDefault();
    this.#mark();
  }

  // Commands hand focus back first so a control they open takes it from the opener.
  #run(entry: Entry | undefined): void {
    if (entry === undefined) return;
    this.#restore = false;
    this.#dialog()?.close();
    if (entry.kind === "Command" && this.#opener?.isConnected === true) this.#opener.focus();
    entry.run();
  }

  #follow(id: string): void {
    const target = document.getElementById(id);
    if (target === null) return;
    if (!target.hasAttribute("tabindex") && !target.matches("a[href], button, input")) target.setAttribute("tabindex", "-1");
    // A closed group or fold opens first, also when the hash does not change.
    revealGroup(target);
    location.hash = id;
    focusTarget(target);
  }
}
