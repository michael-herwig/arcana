// Applies `record.changed` and `record.removed` to the page: changed blocks are
// swapped by their `data-block` key and the rest reordered, but a block the
// reader is using is left alone, marked "updated", and swapped on release.
import { announce } from "./announce.ts";
import { bus as defaultBus, type Bus } from "./socket.ts";
import { parseHtml } from "./trusted.ts";

interface Change {
  rev: string | undefined;
  order: string[];
  // Blocks still waiting for their reader, key to server HTML.
  blocks: Map<string, string>;
  // Keys the new order drops, kept until their reader leaves.
  removals: Set<string>;
  // Keys that were held by focus, so the focus can land somewhere near.
  focused: Set<string>;
}

const RELEASE_EVENTS = ["focusin", "focusout", "selectionchange", "input", "change", "reset"] as const;

function field(data: unknown, name: string): unknown {
  return typeof data === "object" && data !== null ? Reflect.get(data, name) : undefined;
}

function readChange(data: unknown): { path: string; change: Change } | undefined {
  const path = field(data, "path");
  const order = field(data, "order");
  const blocks = field(data, "blocks");
  if (typeof path !== "string" || !Array.isArray(order) || !Array.isArray(blocks)) return undefined;
  const rev = field(data, "rev");
  const html = new Map<string, string>();
  for (const entry of blocks as unknown[]) {
    const key = field(entry, "key");
    const markup = field(entry, "html");
    if (typeof key === "string" && typeof markup === "string") html.set(key, markup);
  }
  return {
    path,
    change: {
      rev: typeof rev === "string" ? rev : undefined,
      order: order.filter((key): key is string => typeof key === "string"),
      blocks: html,
      removals: new Set(),
      focused: new Set(),
    },
  };
}

function recordRoot(path: string): Element | undefined {
  return [...document.querySelectorAll('[data-topic="record"]')].find(
    (element) => element.getAttribute("data-key") === path,
  );
}

// A diagram block keeps the markup it came with, which a morph compares with the markup it is sent.
interface Drawn extends HTMLElement {
  sig?: Node;
}

// Top-level blocks of a record in document order; a block nested in another
// travels with its parent.
function blocksOf(root: Element): Map<string, Drawn> {
  const found = new Map<string, Drawn>();
  for (const element of root.querySelectorAll<Drawn>("[data-block]")) {
    const outer = element.parentElement?.closest("[data-block]");
    if (outer !== null && outer !== undefined && root.contains(outer)) continue;
    const key = element.getAttribute("data-block");
    if (key === null || key === "") continue;
    if (found.has(key)) console.warn(`record: duplicate data-block="${key}"; only the last one is kept in sync`);
    found.set(key, element);
  }
  return found;
}

// The markup each block was built from, so a snapshot swaps only blocks that changed. Taken at module
// evaluation, before any element upgrades and rewrites its own attributes.
const built = new WeakMap<Element, string>();
const markup = (element: Element): string => new XMLSerializer().serializeToString(element);
if (typeof document !== "undefined") {
  for (const root of document.querySelectorAll('[data-topic="record"]')) {
    for (const block of blocksOf(root).values()) built.set(block, markup(block));
  }
}

// Focus in a diagram's stage does not hold the block: a redraw replaces it and focus goes to its source summary.
function holdsFocus(block: Element): boolean {
  return block.contains(document.activeElement) && document.activeElement?.closest(".stage") === null;
}

function holdsSelection(block: Element): boolean {
  const selection = getSelection();
  if (selection === null || selection.isCollapsed || selection.rangeCount === 0) return false;
  return selection.getRangeAt(0).intersectsNode(block);
}

function holdsDirtyControl(block: Element): boolean {
  for (const control of block.querySelectorAll("input, textarea, select")) {
    if (control instanceof HTMLInputElement) {
      if (control.type === "checkbox" || control.type === "radio") {
        if (control.checked !== control.defaultChecked) return true;
      } else if (control.type !== "file" && control.value !== control.defaultValue) {
        return true;
      }
    } else if (control instanceof HTMLTextAreaElement) {
      if (control.value !== control.defaultValue) return true;
    } else if (control instanceof HTMLSelectElement) {
      if ([...control.options].some((option) => option.selected !== option.defaultSelected)) return true;
    }
  }
  return false;
}

const isHeld = (block: Element): boolean =>
  holdsFocus(block) || holdsSelection(block) || holdsDirtyControl(block);

function markUpdated(block: HTMLElement): void {
  if (block.querySelector(":scope > [data-updated]") !== null) return;
  const chip = document.createElement("span");
  chip.className = "chip";
  chip.dataset["proj"] = "skip";
  chip.dataset["updated"] = "";
  chip.textContent = "updated";
  block.append(chip);
  announce("A newer version of this block waits until you leave it.");
}

function blockFromHtml(html: string, key: string): HTMLElement | undefined {
  const fragment = parseHtml(html);
  for (const child of fragment.children) {
    if (child instanceof HTMLElement && child.getAttribute("data-block") === key) return child;
  }
  console.warn(`record.changed: no element with data-block="${key}" in the block HTML`);
  return undefined;
}

// Focus is named by the nearest `data-key`, since the node itself may not survive.
interface FocusMark {
  element: Element;
  key: string | undefined;
  // The block whose stage had focus.
  stage: string | undefined;
  start: number | null;
  end: number | null;
}

function markFocus(root: Element): FocusMark | undefined {
  const element = document.activeElement;
  if (element === null || element === document.body || !root.contains(element)) return undefined;
  const text = element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement ? element : undefined;
  return {
    element,
    key: element.closest("[data-key]")?.getAttribute("data-key") ?? undefined,
    stage: element.closest(".stage")?.closest("[data-block]")?.getAttribute("data-block") ?? undefined,
    start: text?.selectionStart ?? null,
    end: text?.selectionEnd ?? null,
  };
}

function restoreFocus(root: Element, mark: FocusMark): void {
  if (document.activeElement === mark.element) return;
  const target = mark.element.isConnected
    ? mark.element
    : mark.stage !== undefined
      ? root.querySelector(`[data-block="${CSS.escape(mark.stage)}"] .dg-src > summary`)
      : [...root.querySelectorAll("[data-key]")].find((element) => element.getAttribute("data-key") === mark.key);
  if (!(target instanceof HTMLElement)) return;
  target.focus({ preventScroll: true });
  if (mark.start !== null && mark.end !== null && (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement)) {
    target.setSelectionRange(mark.start, mark.end);
  }
}

function focusBlock(block: HTMLElement): void {
  if (!block.hasAttribute("tabindex")) block.tabIndex = -1;
  block.focus();
}

// The block next to a gone one: the previous survivor, else the next.
function nearest(before: string[], gone: string, alive: Map<string, HTMLElement>): HTMLElement | undefined {
  const at = before.indexOf(gone);
  const ahead = before.slice(at + 1);
  const behind = before.slice(0, Math.max(at, 0)).reverse();
  for (const key of [...behind, ...ahead]) {
    const block = alive.get(key);
    if (block !== undefined) return block;
  }
  return undefined;
}

export function installMorph(options: { bus?: Bus } = {}): void {
  const { bus = defaultBus } = options;
  const pending = new Map<string, Change>();
  let release: ReturnType<typeof setTimeout> | undefined;

  function apply(path: string): void {
    const change = pending.get(path);
    const root = recordRoot(path);
    if (change === undefined) return;
    if (root === undefined) {
      pending.delete(path);
      return;
    }
    root.querySelector(":scope > [data-gone]")?.remove();

    const existing = blocksOf(root);
    const before = [...existing.keys()];
    const first = existing.values().next().value;
    const parent = first?.parentElement ?? root;
    const head = first === undefined ? root.lastElementChild : first.previousElementSibling;
    const focus = markFocus(root);
    const wanted = new Set(change.order);
    const held = new Map<string, boolean>();
    const heldBy = (key: string, block: HTMLElement): boolean => {
      const cached = held.get(key) ?? isHeld(block);
      held.set(key, cached);
      return cached;
    };

    // A block whose HTML could not be read stays stale, so the record's rev must not advance.
    let unreadable = false;
    const waiting = new Map<string, string>();
    for (const [key, html] of change.blocks) {
      if (!wanted.has(key)) continue;
      const current = existing.get(key);
      const fresh = blockFromHtml(html, key);
      if (fresh === undefined) {
        unreadable = true;
        continue;
      }
      // The markup it was built from, byte for byte: nothing to swap, and its state and image stay.
      if (current !== undefined && (built.get(current) === markup(fresh) || fresh.isEqualNode(current.sig ?? null))) {
        continue;
      }
      if (current !== undefined && heldBy(key, current)) {
        waiting.set(key, html);
        if (holdsFocus(current)) change.focused.add(key);
        continue;
      }
      built.set(fresh, markup(fresh));
      current?.replaceWith(fresh);
      existing.set(key, fresh);
    }

    const removals = new Set<string>();
    for (const [key, block] of [...existing]) {
      if (wanted.has(key)) continue;
      if (heldBy(key, block)) {
        removals.add(key);
        if (holdsFocus(block)) change.focused.add(key);
      } else {
        block.remove();
        existing.delete(key);
      }
    }

    // A block waiting to be removed stays where it was, so the others step over it.
    const lingering = new Set([...removals].map((key) => existing.get(key)));
    const stepOver = (element: Element | null): Element | null => {
      let next = element;
      while (next !== null && lingering.has(next as HTMLElement)) next = next.nextElementSibling;
      return next;
    };
    let misplaced = false;
    let previous: Element | null = null;
    for (const key of change.order) {
      const block = existing.get(key);
      if (block === undefined) continue;
      const at = stepOver(
        previous !== null ? previous.nextElementSibling : head !== null ? head.nextElementSibling : parent.firstElementChild,
      );
      if (at !== block) {
        // A selection would collapse if its block were moved; it waits.
        if (block.isConnected && holdsSelection(block)) misplaced = true;
        else parent.insertBefore(block, at);
      }
      previous = block;
    }

    for (const [key, block] of existing) {
      if (waiting.has(key) || removals.has(key)) markUpdated(block);
      else block.querySelector(":scope > [data-updated]")?.remove();
    }

    const alive = new Map([...existing].filter(([key]) => wanted.has(key)));
    if (focus !== undefined) restoreFocus(root, focus);
    for (const key of change.focused) {
      if (existing.has(key) && !removals.has(key)) {
        change.focused.delete(key);
        continue;
      }
      if (existing.has(key)) continue;
      change.focused.delete(key);
      const lost = document.activeElement === null || document.activeElement === document.body;
      const next = lost ? nearest(before, key, alive) : undefined;
      if (next !== undefined) focusBlock(next);
    }

    change.blocks = waiting;
    change.removals = removals;
    if (waiting.size === 0 && removals.size === 0 && !misplaced) {
      pending.delete(path);
      if (change.rev !== undefined && !unreadable) root.setAttribute("data-rev", change.rev);
    }
  }

  function flush(): void {
    release = undefined;
    for (const path of [...pending.keys()]) apply(path);
  }

  // The focus or selection that held a block has moved on by the time this runs.
  function onActivity(): void {
    if (pending.size === 0 || release !== undefined) return;
    release = setTimeout(flush, 0);
  }

  function onChanged(data: unknown): void {
    const read = readChange(data);
    if (read === undefined) return;
    const earlier = pending.get(read.path);
    if (earlier !== undefined) {
      read.change.blocks = new Map([...earlier.blocks, ...read.change.blocks]);
      read.change.focused = earlier.focused;
    }
    pending.set(read.path, read.change);
    apply(read.path);
  }

  bus.onEvent("record.changed", (event) => {
    onChanged(event.data);
  });

  // A record edited before the socket subscribed answers with its new state, shaped like record.changed;
  // ignoring it leaves the page on the old rev until the next edit.
  bus.onEvent("snapshot", (event) => {
    if (field(event.data, "topic") === "record") onChanged(field(event.data, "state"));
  });

  bus.onEvent("record.removed", (event) => {
    const path = field(event.data, "path");
    if (typeof path !== "string") return;
    pending.delete(path);
    const root = recordRoot(path);
    if (root !== undefined && root.querySelector(":scope > [data-gone]") === null) {
      const note = document.createElement("p");
      note.dataset["gone"] = "";
      note.dataset["proj"] = "skip";
      const strong = document.createElement("strong");
      strong.textContent = "This record is gone.";
      note.append(strong, " Its file was removed.");
      root.prepend(note);
    }
    announce("This record is gone.");
  });

  for (const type of RELEASE_EVENTS) document.addEventListener(type, onActivity);
}
