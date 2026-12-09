import { registerAction } from "../core/actions.ts";
import { announce, clearFailure, reportFailure } from "../core/announce.ts";
import { HexElement } from "../core/element.ts";
import { bindKeys } from "../core/keymap.ts";
import { clampSpot, placeBeside } from "../core/place.ts";
import { onAck, onEvent, send } from "../core/socket.ts";
import { markPaneRead } from "../core/unread.ts";

const ANCHOR_STATES = new Set(["anchored", "fuzzy", "orphaned"]);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function findThread(id: string): HexThread | null {
  const found = document.querySelector(`hex-thread[data-thread="${CSS.escape(id)}"]`);
  return found instanceof HexThread ? found : null;
}

function anchorsOf(id: string): NodeListOf<Element> {
  return document.querySelectorAll(`a.anchor[data-thread="${CSS.escape(id)}"]`);
}

function toggle(thread: HexThread, selector: string, hidden: boolean): void {
  for (const element of thread.querySelectorAll(selector)) {
    if (element instanceof HTMLElement) element.hidden = hidden;
  }
}

// An open thread's word follows who wrote last; a resolved thread keeps its word.
function showState(thread: HexThread, resolved: boolean): void {
  const author = thread.querySelector("ol > li:last-child")?.getAttribute("data-author");
  const [s, word] = resolved
    ? ["resolved", "resolved"]
    : author === "agent"
      ? ["open", "your turn"]
      : author === "human"
        ? ["running", "agent reading"]
        : ["open", "open"];
  thread.dataset["s"] = s;
  const pill = thread.querySelector('[data-field="state"]');
  if (pill instanceof HTMLElement) {
    pill.dataset["s"] = s;
    pill.textContent = word;
  }
  toggle(thread, '[data-act="thread.resolve"]', resolved);
  toggle(thread, '[data-act="thread.reopen"]', !resolved);
  toggle(thread, "hex-composer", resolved);
  for (const anchor of anchorsOf(thread.dataset["thread"] ?? "")) {
    if (anchor instanceof HTMLElement) anchor.dataset["s"] = resolved ? "resolved" : "open";
  }
}

export interface NewThread {
  id: string;
  number: string;
  quote: string;
  anchor: string;
}

// What a root `comment` event gives a thread the page lacks; a reply or a malformed event gives none.
export function newThreadOf(data: unknown, existing: number): NewThread | null {
  if (!isRecord(data) || data["kind"] !== "comment" || typeof data["thread"] !== "string") return null;
  const { anchor, anchor_state: state } = data;
  const exact = isRecord(anchor) && isRecord(anchor["quote"]) ? anchor["quote"]["exact"] : undefined;
  return {
    id: data["thread"],
    number: String(existing + 1),
    quote: typeof exact === "string" ? exact : "",
    anchor: typeof state === "string" && ANCHOR_STATES.has(state) ? state : "anchored",
  };
}

// A comment on an unknown thread opens it at the end of the margin, from the page's thread template.
function openThread(data: unknown): void {
  // A record heading `## Margin` gets the id `margin` too; only the shell's aside carries the topic.
  const margin = document.querySelector('aside#margin[data-topic="comments"]');
  const template = document.querySelector('template[data-template="thread"]');
  if (margin === null || !(template instanceof HTMLTemplateElement)) return;
  const fresh = newThreadOf(data, margin.querySelectorAll("hex-thread").length);
  const root = document.importNode(template.content, true).firstElementChild;
  if (fresh === null || !(root instanceof HTMLElement)) return;
  const base = `thread-${fresh.id}`;
  const set = (selector: string, text: string): Element | null => {
    const element = root.querySelector(selector);
    if (element) element.textContent = text;
    return element;
  };
  root.id = base;
  root.dataset["thread"] = fresh.id;
  root.dataset["anchor"] = fresh.anchor;
  root.setAttribute("aria-labelledby", `${base}-h`);
  set(".num", fresh.number);
  set("h4", `Comment ${fresh.number}`)?.setAttribute("id", `${base}-h`);
  set("blockquote", fresh.quote);
  root.querySelector("hex-composer")?.setAttribute("data-thread", fresh.id);
  const reply = root.querySelector("textarea");
  reply?.setAttribute("id", `${base}-reply`);
  set("label", `Reply to comment ${fresh.number}`)?.setAttribute("for", `${base}-reply`);
  set('[data-act="thread.resolve"]', `Resolve comment ${fresh.number}`);
  set('[data-act="thread.reopen"]', `Reopen comment ${fresh.number}`);
  margin.append(root);
}

function onComment(data: unknown): void {
  if (!isRecord(data)) return;
  const { id, thread: threadId, kind, author, body } = data;
  if (typeof id !== "string" || typeof threadId !== "string" || typeof body !== "string") return;
  if (kind !== "comment" && kind !== "reply") return;
  if (findThread(threadId) === null) openThread(data);
  const thread = findThread(threadId);
  const template = document.querySelector('template[data-template="thread-message"]');
  const list = thread?.querySelector("ol");
  if (thread === null || !(template instanceof HTMLTemplateElement) || !list) return;
  // The sender's own message arrives as an event too.
  if (list.querySelector(`[data-id="${CSS.escape(id)}"]`) !== null) return;
  const item = template.content.firstElementChild?.cloneNode(true);
  if (!(item instanceof HTMLElement)) return;
  const agent = author === "agent";
  item.dataset["author"] = agent ? "agent" : "human";
  item.dataset["id"] = id;
  const name = item.querySelector('[data-field="author"]');
  const text = item.querySelector('[data-field="text"]');
  if (name) name.textContent = agent ? "Agent" : "You";
  if (text) text.textContent = body;
  list.append(item);
  if (thread.dataset["s"] !== "resolved") showState(thread, false);
  regroup(thread);
  announce(agent ? "The agent replied in a comment thread." : "Comment added.");
}

// The three groups of the panel and where a thread belongs: resolved in the closed fold, an unanchored open one
// under Unanchored, any other in the margin.
function homeOf(thread: HexThread): Element | null {
  if (thread.dataset["s"] === "resolved") return document.getElementById("comments-resolved");
  return document.querySelector(thread.dataset["anchor"] === "orphaned" ? "#comments-orphans" : 'aside#margin[data-topic="comments"]');
}

// Moves the thread to its group and rewrites the three counts; the fold keeps its open or closed state.
function regroup(thread: HexThread): void {
  const home = homeOf(thread);
  // A thread open in the popover stays where it is until it closes.
  if (home !== null && thread.parentElement !== home && popped?.thread !== thread) home.append(thread);
  for (const [heading, group] of [
    ["comments-open-h", "#margin"],
    ["comments-orphans-h", "#comments-orphans"],
    ["comments-resolved", "#comments-resolved"],
  ] as const) {
    const title = heading === "comments-resolved" ? document.querySelector("#comments-resolved > summary") : document.getElementById(heading);
    const n = document.querySelectorAll(`${group} > hex-thread`).length;
    if (title !== null) title.textContent = title.textContent.replace(/\d+/, String(n));
  }
}

function onThreadState(data: unknown): void {
  if (!isRecord(data)) return;
  const { thread: threadId, state, anchor_state: anchorState } = data;
  if (typeof threadId !== "string") return;
  const thread = findThread(threadId);
  if (thread === null) return;
  if (state === "open" || state === "resolved") showState(thread, state === "resolved");
  if (typeof anchorState === "string" && ANCHOR_STATES.has(anchorState)) {
    thread.dataset["anchor"] = anchorState;
    for (const anchor of anchorsOf(threadId)) {
      if (anchor instanceof HTMLElement) anchor.dataset["anchor"] = anchorState;
    }
  }
  regroup(thread);
}

let lit: string | undefined;

function pairOf(id: string): (Element | null)[] {
  return [...anchorsOf(id), findThread(id), ...document.querySelectorAll(`a.cm[href="#thread-${CSS.escape(id)}"]`)];
}

// The anchor and its thread light up together on hover and focus.
function highlight(target: EventTarget | null): void {
  const source = target instanceof Element ? target.closest("a.anchor, a.cm, hex-thread") : null;
  const id = source?.getAttribute("data-thread") ?? source?.getAttribute("href")?.slice(8);
  // Leaving for plain text keeps the last pair lit; only another pair replaces it.
  if (id === undefined || (id === lit && source?.hasAttribute("data-focus"))) return;
  // The first call also clears a pair the server rendered lit.
  const stale = lit === undefined ? [...document.querySelectorAll("[data-focus]")] : pairOf(lit);
  for (const marked of stale) {
    marked?.removeAttribute("data-focus");
    if (marked?.matches("a.cm")) marked.parentElement?.removeAttribute("data-lit");
  }
  for (const element of pairOf(id)) {
    element?.setAttribute("data-focus", "");
    if (element?.matches("a.cm")) targetOf(element)?.setAttribute("data-lit", "");
  }
  lit = id;
}

// The element a mark comments on. A mark on the whole page or on a block taller than most of the screen names no
// element worth outlining, so the mark alone shows.
export function targetOf(mark: Element): Element | null {
  const parent = mark.parentElement;
  if (parent === null || parent.matches("main, article, body, [data-topic=record]")) return null;
  return parent.getBoundingClientRect().height > window.innerHeight * 0.6 ? null : parent;
}

// The thread floating beside its mark: the mark that opened it, and what was changed on the page for it.
interface Popped {
  thread: HexThread;
  opener: HTMLElement;
  target: Element | null;
  bar: HTMLElement;
  moved: boolean;
  // The fold a resolved thread sat in, and whether the popover opened it.
  fold: HTMLDetailsElement | null;
  unfolded: boolean;
}

let popped: Popped | undefined;
const narrow = (): boolean => window.matchMedia("(max-width: 40rem)").matches;

function control(act: string, label: string, text: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "btn btn-g";
  button.dataset["act"] = act;
  button.setAttribute("aria-label", label);
  button.textContent = text;
  return button;
}

function setSpot(thread: HTMLElement, spot: { left: number; top: number }): void {
  thread.style.left = `${String(spot.left)}px`;
  thread.style.top = `${String(spot.top)}px`;
}

function placePopped(): void {
  if (popped === undefined) return;
  const { thread, opener } = popped;
  thread.style.removeProperty("left");
  thread.style.removeProperty("top");
  if (narrow()) return;
  const rect = opener.getBoundingClientRect();
  const size = { width: thread.offsetWidth, height: thread.offsetHeight };
  const spot = placeBeside(rect, size, { width: window.innerWidth, height: window.innerHeight });
  setSpot(thread, spot);
}

export function closePopped(restoreFocus = true): void {
  if (popped === undefined) return;
  const { thread, opener, target, bar, fold, unfolded } = popped;
  popped = undefined;
  if (unfolded && fold !== null) fold.open = false;
  bar.remove();
  thread.removeAttribute("data-pop");
  thread.removeAttribute("data-collapsed");
  thread.removeAttribute("aria-modal");
  thread.setAttribute("role", "group");
  thread.style.removeProperty("left");
  thread.style.removeProperty("top");
  target?.removeAttribute("data-pop-target");
  opener.removeAttribute("aria-expanded");
  if (restoreFocus && opener.isConnected) opener.focus();
}

function openPopped(thread: HexThread, opener: HTMLElement): void {
  closePopped(false);
  markPaneRead(thread.dataset["thread"] ?? "");
  // A resolved thread sits in a closed fold, which would not draw it.
  const fold = thread.closest("details");
  const unfolded = fold !== null && !fold.open;
  if (fold !== null) fold.open = true;
  const bar = document.createElement("div");
  bar.className = "pop-bar";
  const grip = control("thread.pop.move", "Move comment. Arrow keys move it, drag the bar to place it.", "☰");
  const shrink = control("thread.pop.collapse", "Collapse comment", "−");
  shrink.setAttribute("aria-expanded", "true");
  bar.append(grip, shrink, control("thread.pop.close", "Close comment", "×"));
  thread.prepend(bar);
  thread.setAttribute("role", "dialog");
  thread.dataset["pop"] = "";
  opener.setAttribute("aria-expanded", "true");
  const target = opener.matches("a.cm") ? targetOf(opener) : null;
  target?.setAttribute("data-pop-target", "");
  popped = { thread, opener, target, bar, moved: false, fold, unfolded };
  placePopped();
  thread.focus();
  announce(`Comment ${thread.querySelector(".num")?.textContent ?? ""} opened.`);
}

// A click on a mark opens its thread beside it; a mark whose thread the page lacks keeps its link.
function onMarkClick(event: Event): void {
  const mark = event.target instanceof Element ? event.target.closest<HTMLElement>("a.anchor, a.cm") : null;
  if (mark === null || event.defaultPrevented) return;
  const id = mark.getAttribute("data-thread") ?? mark.getAttribute("href")?.slice(8);
  const thread = id === undefined ? null : findThread(id);
  if (thread === null) return;
  event.preventDefault();
  if (popped?.thread === thread) closePopped();
  else openPopped(thread, mark);
}

function drag(event: PointerEvent): void {
  const bar = event.target instanceof Element ? event.target.closest(".pop-bar") : null;
  if (popped === undefined || bar !== popped.bar || narrow()) return;
  if (event.target instanceof Element && event.target.closest('[data-act="thread.pop.close"], [data-act="thread.pop.collapse"]')) return;
  const { thread } = popped;
  const box = thread.getBoundingClientRect();
  const [dx, dy] = [event.clientX - box.left, event.clientY - box.top];
  const move = (at: PointerEvent): void => {
    const size = { width: thread.offsetWidth, height: thread.offsetHeight };
    const spot = clampSpot({ left: at.clientX - dx, top: at.clientY - dy }, size, { width: window.innerWidth, height: window.innerHeight });
    setSpot(thread, spot);
    if (popped !== undefined) popped.moved = true;
  };
  const stop = (): void => {
    document.removeEventListener("pointermove", move);
    document.removeEventListener("pointerup", stop);
    document.removeEventListener("pointercancel", stop);
  };
  document.addEventListener("pointermove", move);
  document.addEventListener("pointerup", stop);
  document.addEventListener("pointercancel", stop);
  event.preventDefault();
}

// Overlays and the composer keep the popover open; marks open their own thread.
const KEEP_OPEN = 'dialog, [role="dialog"], [popover], [role="menu"], hex-composer, hex-palette, a.anchor, a.cm';

// A press and a click both outside the panel dismiss it, unless a draft, a selection or another overlay is involved.
let pressedOutside = false;

function onPress(event: Event): void {
  pressedOutside = popped !== undefined && event.target instanceof Node && !popped.thread.contains(event.target);
}

function onOutsideClick(event: Event): void {
  const started = pressedOutside;
  pressedOutside = false;
  if (!started || popped === undefined || !(event.target instanceof Element)) return;
  const { thread } = popped;
  if (thread.contains(event.target) || event.target.closest(KEEP_OPEN) !== null) return;
  if (window.getSelection()?.isCollapsed === false) return;
  if ([...thread.querySelectorAll("textarea")].some((field) => field.value.trim() !== "")) return;
  closePopped(false);
}

const STEP = 16;
const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-STEP, 0], ArrowRight: [STEP, 0], ArrowUp: [0, -STEP], ArrowDown: [0, STEP] };

function wirePopover(): void {
  registerAction("thread.pop.close", ({ type }) => {
    if (type === "click") closePopped();
  });
  registerAction("thread.pop.collapse", ({ type, control: button }) => {
    if (type !== "click" || popped === undefined) return;
    const collapsed = popped.thread.toggleAttribute("data-collapsed");
    button.setAttribute("aria-expanded", String(!collapsed));
    button.setAttribute("aria-label", collapsed ? "Expand comment" : "Collapse comment");
    button.textContent = collapsed ? "+" : "\u2212";
  });
  registerAction("thread.pop.move", ({ type, event }) => {
    const delta = event instanceof KeyboardEvent ? ARROWS[event.key] : undefined;
    if (type !== "keydown" || delta === undefined || popped === undefined || narrow()) return;
    event.preventDefault();
    const { thread } = popped;
    const box = thread.getBoundingClientRect();
    const spot = clampSpot({ left: box.left + delta[0], top: box.top + delta[1] }, { width: box.width, height: box.height }, { width: window.innerWidth, height: window.innerHeight });
    setSpot(thread, spot);
    popped.moved = true;
  });
  bindKeys(
    document.body,
    [
      {
        keys: "Escape",
        label: "Close the open comment",
        run: () => {
          if (popped === undefined || !popped.thread.contains(document.activeElement)) return false;
          closePopped();
          return true;
        },
      },
    ],
    { ungated: true, unlisted: true },
  );
  document.addEventListener("click", onMarkClick);
  document.addEventListener("pointerdown", onPress, true);
  document.addEventListener("click", onOutsideClick);
  document.addEventListener("pointerdown", drag);
  // The panel follows its mark while the page moves, until the reader has put it somewhere.
  for (const type of ["scroll", "resize"]) {
    window.addEventListener(type, () => {
      if (popped !== undefined && (!popped.moved || narrow())) placePopped();
    }, { passive: true });
  }
}

function resolveOrReopen(type: "thread.resolve" | "thread.reopen") {
  const verb = type === "thread.resolve" ? "resolve" : "reopen";
  return ({ type: eventType, control }: { type: string; control: HTMLElement }): void => {
    if (eventType !== "click" || control.getAttribute("aria-busy") === "true") return;
    const thread = control.closest("hex-thread")?.getAttribute("data-thread");
    if (thread === null || thread === undefined) return;
    clearFailure(control);
    const id = send(type, { thread }, control);
    onAck(id, (ack) => {
      if (ack.ok && ack.outcome === "applied") return;
      reportFailure(
        control,
        ack.outcome === "unknown"
          ? `The ${verb} may have arrived. Check the thread before you ${verb} again.`
          : `Could not ${verb} the comment. Not sent. ${ack.error?.message ?? ""}`.trim(),
      );
    });
  };
}

// j and k move between the panel's threads while focus is inside it.
function hop(step: number): boolean {
  if (document.activeElement?.closest("#comments") == null) return false;
  const all = [...document.querySelectorAll<HTMLElement>("#comments hex-thread")];
  const at = all.indexOf(document.activeElement.closest<HTMLElement>("hex-thread") ?? document.body);
  const next: HTMLElement | undefined = all[at < 0 ? (step > 0 ? 0 : all.length - 1) : at + step];
  next?.focus();
  return next !== undefined;
}

let wired = false;

// Called once at page start: a page with no thread yet must still open the first one from an event.
export function wire(): void {
  if (wired) return;
  wired = true;
  wirePopover();
  registerAction("thread.resolve", resolveOrReopen("thread.resolve"));
  registerAction("thread.reopen", resolveOrReopen("thread.reopen"));
  onEvent("comment", (event) => {
    onComment(event.data);
  });
  onEvent("thread.state", (event) => {
    onThreadState(event.data);
  });
  bindKeys(document.body, [
    { keys: "j", label: "Next comment, in the comments panel", run: () => hop(1) },
    { keys: "k", label: "Previous comment, in the comments panel", run: () => hop(-1) },
  ]);
  for (const type of ["mouseover", "focusin"]) {
    document.addEventListener(type, (event) => {
      highlight(event.target);
    });
  }
}

export class HexThread extends HexElement {
  protected override upgrade(): void {
    wire();
  }
}
