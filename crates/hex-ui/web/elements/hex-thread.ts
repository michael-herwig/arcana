import { registerAction } from "../core/actions.ts";
import { announce, clearFailure, reportFailure } from "../core/announce.ts";
import { HexElement } from "../core/element.ts";
import { bindKeys } from "../core/keymap.ts";
import { onAck, onEvent, send } from "../core/socket.ts";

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
  announce(agent ? "The agent replied in a comment thread." : "Comment added.");
}

// A thread that lost its anchor moves to Unanchored, one that found it again to Open; both counts follow.
function regroup(thread: HexThread, orphaned: boolean): void {
  const home = document.querySelector(orphaned ? "#comments-orphans" : 'aside#margin[data-topic="comments"]');
  if (home !== null && thread.parentElement !== home) home.append(thread);
  for (const [heading, group] of [
    ["comments-open-h", "#margin"],
    ["comments-orphans-h", "#comments-orphans"],
  ]) {
    const title = document.getElementById(heading ?? "");
    const n = document.querySelectorAll(`${group ?? ""} > hex-thread:not([data-s="resolved"])`).length;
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
    regroup(thread, anchorState === "orphaned");
  }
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
  for (const marked of stale) marked?.removeAttribute("data-focus");
  for (const element of pairOf(id)) element?.setAttribute("data-focus", "");
  lit = id;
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
