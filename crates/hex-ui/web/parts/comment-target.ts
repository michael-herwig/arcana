// Comment mode: the `c` key, the cursor over the server's targets
// (`data-c`, `data-c-for`) and the click branch. The composer lives in
// hex-composer.ts and listens for `hex:comment-open`.
import { onCommentClick, registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import { subscriptions } from "../core/element.ts";
import { bindKeys } from "../core/keymap.ts";
import { blockProjection } from "../core/projection.ts";
import { onAck, send } from "../core/socket.ts";
import { registerPaletteCommand } from "../elements/hex-palette.ts";

type El = HTMLElement;

export const TARGET = "[data-c],[data-c-for]";
// Never a stop: hidden panels, chrome zones, and the body of a closed `details`.
const OUT = "[hidden],[data-c-skip],details:not([open])>:not(summary)";
const KIND: Record<string, string> = {
  p: "paragraph",
  li: "item",
  tr: "row",
  td: "cell",
  th: "cell",
  pre: "code",
  ul: "list",
  ol: "list",
  blockquote: "quote",
  h1: "section",
  h2: "section",
  h3: "section",
  h4: "section",
  h5: "section",
  h6: "section",
};
const WELCOME = "Comment mode on. Arrow keys move, Enter comments, Escape leaves. In browse mode, use Comment on… in the palette.";

let cursor: El | undefined;
// The cursor's key, kept because a morphed-out element no longer derives it.
let cursorKey = "";
let back: Element | null = null;

const on = (): boolean => document.body.classList.contains("commenting");
const up = (el: Element): El | null => targetOf(el.parentElement);
const words = (el: Element): string => blockProjection(el).replace(/\s+/g, " ").trim();

// The key of a target, as the server derived it; the browser only reads it.
export function keyOf(el: Element): string {
  const path = el.getAttribute("data-c");
  if (path === null) return el.getAttribute("data-c-for") ?? "";
  if (path === "") return el.id || (el.getAttribute("data-block") ?? "");
  const base = el.parentElement?.closest("[id][data-c='']")?.id ?? el.closest("[data-block]")?.getAttribute("data-block");
  return `${base ?? ""}/${path}`;
}

export const labelOf = (el: Element): string => (el.getAttribute("aria-label") ?? words(el)).slice(0, 40);
export const kindOf = (el: Element): string => KIND[el.localName] ?? el.localName.replace(/^hex-/, "");

export const byKey = (key: string): El | undefined =>
  [...document.querySelectorAll<El>("main [data-c]")].find((target) => keyOf(target) === key);

// The element a stop names, else the target itself.
export function ownerOf(el: Element): El | undefined {
  const key = el.getAttribute("data-c-for");
  if (key === null) return el instanceof HTMLElement ? el : undefined;
  return byKey(key);
}

// The record a comment on `el` lands in, and the block it sits in; no block means the record as a whole.
// The one rule for what can take a comment: `commentData` sends it and the stops, the cursor and the clicks offer only what passes it.
export function recordOf(el: Element): { path: string; block: string | null } | undefined {
  const block = el.closest("[data-block]");
  const path = (block ?? el).closest("[data-path]")?.getAttribute("data-path");
  return path == null ? undefined : { path, block: block?.getAttribute("data-block") ?? null };
}

const takes = (el: Element): boolean => {
  const owner = ownerOf(el);
  return owner !== undefined && recordOf(owner) !== undefined;
};

// The nearest target at or above `from` that can take a comment.
export function targetOf(from: Element | null): El | null {
  for (let at = from?.closest<El>(TARGET) ?? null; at !== null; at = at.parentElement?.closest<El>(TARGET) ?? null) {
    if (takes(at)) return at;
  }
  return null;
}

// The stops and their children by parent stop, kept until the page changes or the next key: every step asks for them again, and each build reads layout.
let memo: { all: El[]; kids: Map<El | null, El[]> } | undefined;

function table(): { all: El[]; kids: Map<El | null, El[]> } {
  if (memo !== undefined) return memo;
  const all = [...document.querySelectorAll<El>(`main :is(${TARGET})`)].filter((el) => !el.closest(OUT) && takes(el) && el.checkVisibility());
  const kids = new Map<El | null, El[]>();
  for (const el of all) {
    const parent = up(el);
    const row = kids.get(parent);
    if (row === undefined) kids.set(parent, [el]);
    else row.push(el);
  }
  memo = { all, kids };
  return memo;
}

// The stops a reader can reach now, in document order.
export const stops = (): El[] => table().all;

const siblings = (el: El): El[] => table().kids.get(up(el)) ?? [];

function describe(el: El): string {
  const row = siblings(el);
  const parent = up(el);
  const open = document.querySelector(`a.cm[data-cm="${CSS.escape(keyOf(el))}"]`)?.textContent ?? "0";
  const kind = kindOf(el);
  return `${kind.charAt(0).toUpperCase()}${kind.slice(1)}, ${String(row.indexOf(el) + 1)} of ${String(row.length)}${
    parent === null ? "" : `, in ${kindOf(parent)} ${labelOf(parent)}`
  }${open === "0" ? "" : `; ${open} open comments`}`;
}

function move(el: El | undefined): void {
  if (el === undefined) return;
  cursor?.classList.remove("cursor");
  cursor = el;
  cursorKey = keyOf(el);
  el.classList.add("cursor");
  if (!el.hasAttribute("tabindex")) el.tabIndex = -1;
  el.setAttribute("aria-describedby", "cm-pos");
  const pos = document.getElementById("cm-pos");
  if (pos !== null) pos.textContent = describe(el);
  el.focus();
}

function mode(next: boolean): void {
  if (next === on()) return;
  memo = undefined;
  document.body.classList.toggle("commenting", next);
  for (const toggle of document.querySelectorAll('[data-act="comment.mode"]')) toggle.setAttribute("aria-pressed", String(next));
  for (const chip of document.querySelectorAll<El>('[data-chip="comment-mode"]')) chip.hidden = !next;
  if (next) {
    back = document.activeElement;
    announce(WELCOME);
    const all = stops();
    const head = document.querySelector(".top")?.getBoundingClientRect().bottom ?? 0;
    move(targetOf(document.activeElement) ?? all.find((el) => el.getBoundingClientRect().top >= head) ?? all[0]);
    return;
  }
  cursor?.classList.remove("cursor");
  cursor?.removeAttribute("aria-describedby");
  cursor = undefined;
  if (back instanceof HTMLElement && back.isConnected) back.focus();
}

// `stop` is the target or stand-in the cursor sits on; no stop means the selection, or the palette's Target select.
function open(stop: El | undefined, pick = false): void {
  if (stop !== undefined && on()) move(stop);
  document.dispatchEvent(
    new CustomEvent("hex:comment-open", { detail: { el: stop && ownerOf(stop), stop, pick } }),
  );
}

// A non-empty selection inside one block: the composer quotes it.
function selecting(): boolean {
  const selection = document.getSelection();
  const blockOf = (node: Node | null | undefined): Element | null | undefined =>
    (node instanceof Element ? node : node?.parentElement)?.closest("[data-block]");
  const block = blockOf(selection?.anchorNode);
  return selection?.isCollapsed === false && block != null && block === blockOf(selection.focusNode);
}

// What the page showed, as strings; the server keeps an allowlist per view.
export function seenOf(el: Element, stop?: Element): Record<string, string> {
  const seen: Record<string, string> = Object.fromEntries(new URLSearchParams(location.search));
  const via = stop?.closest(".slots") ? "ruler" : stop?.closest(".overview") ? "overview" : "";
  if (via !== "") seen["via"] = via;
  const choice = el.closest("hex-choice");
  if (choice === null) return seen;
  const shown = [...choice.querySelectorAll<El>("section.panel")].find((panel) => !panel.hidden);
  const picked = choice.querySelector<HTMLInputElement>("input:checked")?.value;
  if (shown !== undefined) seen["shown"] = keyOf(shown);
  if (picked !== undefined) seen["picked"] = picked;
  if (choice.hasAttribute("data-cmp")) {
    seen["compare"] = "on";
    seen["diff_base"] = choice.querySelector("select")?.selectedOptions[0]?.text ?? "";
  }
  return seen;
}

// The `comment.create` data of an element comment: only the part's key comes from the browser.
export function commentData(el: Element, body: string, stop?: Element): Record<string, unknown> | undefined {
  const at = recordOf(el);
  if (at === undefined) return undefined;
  // No block (a records row, the record's title) or no revision (a page that shows the record without following it, such as a review): the record as a whole, whose revision the server fills in.
  const rev = subscriptions().find((s) => s.topic === "record" && s.key === at.path)?.rev;
  const top = at.block === null || rev === undefined;
  return {
    path: at.path,
    rev: top ? "" : rev,
    proj_version: 1,
    block: top ? "record-top" : at.block,
    exact: "",
    prefix: "",
    suffix: "",
    start: 0,
    end: 0,
    body,
    part: top ? "record-top" : keyOf(el),
    view: { route: `${location.pathname}${location.search}`.slice(0, 200) },
    seen: seenOf(el, stop),
  };
}

const first = (all: El[]): El | undefined => all[0];

// The next (d = 1) or previous sibling, else the parent's.
function step(el: El, d: number): El | undefined {
  for (let at: El | null = el; at !== null; at = up(at)) {
    const row = siblings(at);
    const next = row[row.indexOf(at) + d];
    if (next !== undefined) return next;
  }
  return undefined;
}

function heading(el: El, d: number): El | undefined {
  const all = stops();
  const at = all.indexOf(el);
  const isHead = (other: El): boolean => /^H[1-6]$/.test(other.tagName);
  return d > 0 ? all.slice(at + 1).find(isHead) : all.slice(0, at).reverse().find(isHead);
}

function narrow(el: El): El | undefined {
  if (el instanceof HTMLDetailsElement && !el.open) {
    el.open = true;
    // Its body was out of the stops a moment ago.
    memo = undefined;
  }
  return first(table().kids.get(el) ?? []);
}

// Each acts only on the cursor, so a widget that holds focus keeps its own keys.
const MOVES: [string, string, (el: El) => El | undefined][] = [
  ["ArrowDown", "Next target", (el) => step(el, 1)],
  ["ArrowUp", "Previous target", (el) => step(el, -1)],
  ["ArrowLeft", "Widen to the parent target", (el) => up(el) ?? undefined],
  ["ArrowRight", "Narrow to the first part", narrow],
  ["Home", "First target at this level", (el) => first(siblings(el))],
  ["End", "Last target at this level", (el) => siblings(el).at(-1)],
  ["PageDown", "Next section", (el) => heading(el, 1)],
  ["PageUp", "Previous section", (el) => heading(el, -1)],
];

// Esc acts on the topmost layer: the palette and key sheet are dialogs and keep it; then the composer, then the mode.
function escape(): boolean {
  if (document.querySelector("dialog:modal") !== null) return false;
  const close = document.querySelector<El>("hex-composer:not([data-thread]) form:not([hidden]) [data-act='comment.close']");
  if (close !== null) close.click();
  else if (on()) mode(false);
  else return false;
  return true;
}

// Re-finds the cursor by key after a morph replaced its element.
function refind(): void {
  if (cursor === undefined || cursor.isConnected) return;
  cursor = undefined;
  move(stops().find((el) => keyOf(el) === cursorKey));
}

export function registerCommentTarget(): void {
  registerAction("comment.mode", ({ type }) => {
    if (type === "click") mode(!on());
  });
  // The code figure's own button, and the mark a diagram row carries: both open the composer on their target.
  registerAction("comment.code", ({ type, control }) => {
    if (type === "click") open(targetOf(control.closest("figure.code")) ?? undefined);
  });
  registerAction("comment.node", ({ type, event, control }) => {
    if (type !== "click") return;
    event.preventDefault();
    open(targetOf(document.getElementById(control.getAttribute("href")?.slice(1) ?? "")) ?? undefined);
  });
  onCommentClick((from) => {
    const hit = on() ? targetOf(from) : null;
    if (hit === null || hit.closest("[data-c-skip]") !== null) return false;
    open(hit);
    return true;
  });
  bindKeys(
    document.body,
    MOVES.map(([keys, label, to]) => ({
      keys,
      label,
      run: () => {
        memo = undefined;
        if (cursor === undefined || document.activeElement !== cursor) return false;
        move(to(cursor));
        return true;
      },
    })).concat({
      keys: "Enter",
      label: "Comment on the cursor target",
      run: () => {
        memo = undefined;
        if (cursor === undefined || document.activeElement !== cursor) return false;
        open(cursor);
        return true;
      },
    }),
    { layer: "comment", ungated: true },
  );
  bindKeys(
    document.body,
    [
      {
        keys: "c",
        label: "Comment on selected text, or turn comment mode on",
        run: () => {
          if (selecting()) open(undefined);
          else if (on()) open(targetOf(document.activeElement) ?? cursor);
          else mode(true);
          return true;
        },
      },
    ],
    { modeExempt: true },
  );
  // The sheet's "Close the topmost layer" row already names Escape.
  bindKeys(document.body, [{ keys: "Escape", label: "Leave comment mode", run: escape }], { modeExempt: true, unlisted: true });
  registerPaletteCommand("comment.mode", "Comment mode", () => {
    mode(!on());
  });
  registerPaletteCommand("comment.on", "Comment on…", () => {
    open(undefined, true);
  });
  new MutationObserver(() => {
    memo = undefined;
    refind();
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["hidden", "open", "data-c-skip"] });
  // A decision's "Something else?" box asks for a comment on the decision.
  document.addEventListener("hex:comment-request", (event) => {
    const detail: unknown = event instanceof CustomEvent ? event.detail : undefined;
    const text: unknown = typeof detail === "object" && detail !== null ? Reflect.get(detail, "text") : undefined;
    const owner = event.target instanceof Element ? targetOf(event.target) : null;
    const data = owner !== null && typeof text === "string" ? commentData(owner, text) : undefined;
    if (data === undefined) return;
    onAck(send("comment.create", data), (ack) => {
      announce(ack.ok ? "Comment sent." : `Not sent. ${ack.error?.message ?? ""}`.trim());
    });
  });
}
