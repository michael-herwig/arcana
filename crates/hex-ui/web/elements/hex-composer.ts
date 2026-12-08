import { registerAction } from "../core/actions.ts";
import type { ActionContext } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import { HexElement, subscriptions } from "../core/element.ts";
import { blockProjection, selectionAnchor } from "../core/projection.ts";
import type { SelectionAnchor } from "../core/projection.ts";
import { onAck, send } from "../core/socket.ts";
import type { Ack } from "../core/socket.ts";
import { TARGET, byKey, commentData, keyOf, kindOf, labelOf, stops } from "../parts/comment-target.ts";

const PROJ_VERSION = 1;
const CONTEXT = 32;

const CONFLICT = "The text changed since you selected it. Your draft is kept. Select the text again, then send.";

interface Candidate {
  block: Element;
  anchor: SelectionAnchor;
  range: Range;
  // The quote is gone from the block after a record update.
  lost?: boolean;
}

// The element a comment is on, with the keys of its trail so a morph can find the nearest part that survives.
interface Aim {
  el: HTMLElement;
  stop?: Element;
  keys: string[];
}

// The current non-empty selection inside one data-block, if any.
let candidate: Candidate | undefined;

function blockOf(node: Node): Element | null {
  const element = node instanceof Element ? node : node.parentElement;
  return element?.closest("[data-block]") ?? null;
}

// The status bar's button shows while a selection can be commented on.
function readSelection(): void {
  candidate = undefined;
  const selection = document.getSelection();
  if (selection !== null && selection.rangeCount > 0 && !selection.isCollapsed) {
    const range = selection.getRangeAt(0);
    const block = blockOf(range.startContainer);
    if (block !== null && block === blockOf(range.endContainer)) {
      const anchor = selectionAnchor(block, range);
      if (anchor.exact.trim() !== "") candidate = { block, anchor, range: range.cloneRange() };
    }
  }
  for (const button of document.querySelectorAll<HTMLElement>('[data-act="comment.open"]')) {
    button.hidden = candidate === undefined;
  }
}

function field(root: Element, name: string): HTMLElement | null {
  const found = root.querySelector(`[data-field="${name}"]`);
  return found instanceof HTMLElement ? found : null;
}

const trailOf = (el: Element): Element[] => {
  const trail: Element[] = [];
  for (let at: Element | null = el; at !== null; at = at.parentElement?.closest(TARGET) ?? null) trail.unshift(at);
  return trail;
};

const linesError = (count: number): string =>
  count === 0 ? "This code has no lines to comment on." : `Enter one line (7) or a range (7-9), within 1 to ${String(count)}.`;

const NOT_ON_RECORD = "This part cannot take a comment. Select text in a record body, or pick another part.";

// The server's words as a sentence: a first capital and an end mark.
const sentence = (text: string): string => {
  const trimmed = text.trim();
  return trimmed === "" ? "" : `${trimmed.charAt(0).toUpperCase()}${trimmed.slice(1)}${/[.!?]$/.test(trimmed) ? "" : "."}`;
};

function onForm({ type, event, control }: ActionContext): void {
  if (type === "input") {
    const area = control.querySelector("textarea");
    if (area !== null) area.removeAttribute("aria-invalid");
    const composer = control.closest("hex-composer");
    if (composer instanceof HexComposer) composer.preview();
    return;
  }
  const submit = type === "submit";
  const send =
    type === "keydown" &&
    event instanceof KeyboardEvent &&
    event.key === "Enter" &&
    (event.ctrlKey || event.metaKey);
  if (!submit && !send) return;
  event.preventDefault();
  const composer = control.closest("hex-composer");
  if (composer instanceof HexComposer) composer.submit();
}

function onClick(run: (composer: HexComposer) => void) {
  return ({ type, control }: ActionContext): void => {
    const composer = control.closest("hex-composer");
    if (type === "click" && composer instanceof HexComposer) run(composer);
  };
}

let wired = false;

function wire(): void {
  if (wired) return;
  wired = true;
  document.addEventListener("selectionchange", readSelection);
  // A mouse press would collapse the selection before the click reads it.
  document.addEventListener("mousedown", (event) => {
    if (event.target instanceof Element && event.target.closest('[data-act="comment.open"]')) {
      event.preventDefault();
    }
  });
  registerAction("comment.open", ({ type }) => {
    if (type === "click") document.dispatchEvent(new CustomEvent("hex:comment-open", { detail: {} }));
  });
  registerAction("comment.close", onClick((composer) => {
    composer.close();
  }));
  registerAction("comment.create", onForm);
  registerAction("comment.reply", onForm);
}

export class HexComposer extends HexElement {
  // The selection the open composer quotes; it outlives the selection itself.
  #quoted: Candidate | undefined;
  #aim: Aim | undefined;
  #unbind: (() => void) | undefined;
  #watch: MutationObserver | undefined;

  override connectedCallback(): void {
    super.connectedCallback();
    // A morph move disconnects and reconnects; the listener must follow, once.
    if (this.#unbind !== undefined || this.hasAttribute("data-thread")) return;
    // `c`, the palette, a click in comment mode and the status-bar button reach the composer by this event.
    const onOpen = (event: Event): void => {
      const detail: unknown = event instanceof CustomEvent ? event.detail : undefined;
      const get = (key: string): unknown => (typeof detail === "object" && detail !== null ? Reflect.get(detail, key) : undefined);
      const el = get("el");
      const stop = get("stop");
      if (get("pick") === true) this.#pick();
      else if (el instanceof HTMLElement) this.aimAt(el, stop instanceof Element ? stop : undefined);
      else if (stop === undefined) this.open();
    };
    document.addEventListener("hex:comment-open", onOpen);
    this.#unbind = () => {
      document.removeEventListener("hex:comment-open", onOpen);
    };
  }

  disconnectedCallback(): void {
    this.#unbind?.();
    this.#unbind = undefined;
    this.#watch?.disconnect();
  }

  protected override upgrade(): void {
    wire();
    if (!this.hasAttribute("data-thread")) return;
    this.#sendsTo();
    // The page's list can change after the thread rendered: a session ends, or the gate shows its peers.
    this.addEventListener("focusin", () => {
      this.#sendsTo();
    });
  }

  #form(): HTMLFormElement | null {
    return this.querySelector("form");
  }

  #area(): HTMLTextAreaElement | null {
    return this.querySelector("textarea");
  }

  // The notice is tied to the textarea, so a refused send is named to assistive tech too.
  #notice(text: string | undefined): void {
    const notice = field(this, "notice");
    if (notice === null) return;
    notice.hidden = text === undefined;
    notice.textContent = text ?? "";
    const area = this.#area();
    if (area === null) return;
    if (text === undefined) {
      area.removeAttribute("aria-invalid");
      area.removeAttribute("aria-describedby");
      return;
    }
    notice.id ||= `${area.id || "composer"}-notice`;
    area.setAttribute("aria-invalid", "true");
    area.setAttribute("aria-describedby", notice.id);
  }

  // Opens on the current selection; typed text is kept, never reset.
  open(): void {
    if (candidate === undefined || this.#form() === null) return;
    this.#quoted = candidate;
    this.#aim = undefined;
    this.#show();
  }

  // Opens on an element: the cursor target, a clicked target, or a code figure.
  aimAt(el: HTMLElement, stop?: Element): void {
    if (this.#form() === null) return;
    this.#quoted = undefined;
    this.#aim = { el, stop, keys: trailOf(el).map(keyOf) };
    this.#show();
  }

  // The palette's "Comment on…": a Target select of up to 60 stops.
  #pick(): void {
    const form = this.#form();
    const all = stops().slice(0, 60);
    const first = all[0];
    if (form === null || first === undefined) return;
    let row = field(this, "pick");
    if (row === null) {
      row = document.createElement("div");
      row.dataset["field"] = "pick";
      const label = document.createElement("label");
      label.htmlFor = "composer-pick";
      label.textContent = "Target";
      const select = document.createElement("select");
      select.id = "composer-pick";
      row.append(label, select);
      form.prepend(row);
      select.addEventListener("change", () => {
        const next = byKey(select.value);
        if (next !== undefined) this.aimAt(next);
      });
    }
    const select = row.querySelector("select");
    select?.replaceChildren(...all.map((el) => new Option(`${kindOf(el)} ${labelOf(el)}`, keyOf(el))));
    row.hidden = false;
    this.aimAt(first);
  }

  // Fills the breadcrumb, the quote, the line field and the preview from the current aim.
  #fill(): void {
    const aim = this.#aim;
    const quoted = this.#quoted;
    const base = aim?.el ?? quoted?.block;
    const crumbs = base === undefined ? [] : trailOf(base);
    field(this, "target")
      ?.querySelector("ol")
      ?.replaceChildren(
        ...crumbs.map((el) => {
          const item = document.createElement("li");
          item.textContent = `${kindOf(el)} ${labelOf(el)}`;
          return item;
        }),
      );
    const quote = field(this, "quote");
    if (quote !== null) {
      quote.textContent = quoted === undefined ? "" : quoted.lost === true ? `Not found in ${labelOf(quoted.block)}` : quoted.anchor.exact;
    }
    const code = aim?.el.matches("figure.code") === true;
    for (const name of ["lines", "lines-label"]) {
      const part = field(this, name);
      if (part !== null) part.hidden = !code;
    }
    this.preview();
  }

  // "What the agent gets": the target, the page and the receiver, as the agent will read them.
  preview(): void {
    const aim = this.#aim;
    const target = aim?.el ?? this.#quoted?.block;
    const to = this.querySelector("select[data-field='to']");
    const text = field(this, "preview");
    if (text === null || target === undefined) return;
    const receiver = to instanceof HTMLSelectElement ? (to.selectedOptions[0]?.text ?? "") : "";
    text.textContent = `A comment on ${kindOf(target)} "${labelOf(target)}" at ${location.pathname}. Sent to: ${receiver}.`;
  }

  #show(): void {
    const form = this.#form();
    if (form === null) return;
    this.#fill();
    form.hidden = false;
    this.#notice(undefined);
    this.#watch ??= new MutationObserver(() => {
      this.#follow();
    });
    this.#watch.observe(document.body, { childList: true, subtree: true });
    (this.#aim?.el ?? this.#quoted?.block)?.scrollIntoView({ block: "nearest" });
    this.#area()?.focus();
  }

  // After a morph: the same key, else the nearest part of the trail that survives, else the quote searched in the block.
  #follow(): void {
    const aim = this.#aim;
    if (aim?.el.isConnected === false) {
      const at = aim.keys.findLastIndex((key) => byKey(key) !== undefined);
      const next = byKey(aim.keys[at] ?? "");
      if (next !== undefined) {
        aim.el = next;
        if (at < aim.keys.length - 1) {
          aim.keys = aim.keys.slice(0, at + 1);
          this.#fill();
          this.#notice(`That part changed. The comment now attaches to ${kindOf(next)} "${labelOf(next)}".`);
        }
      }
    }
    const quoted = this.#quoted;
    if (quoted?.block.isConnected === false) {
      const next = document.querySelector(`[data-block="${CSS.escape(quoted.block.getAttribute("data-block") ?? "")}"]`);
      if (next !== null) {
        const text = blockProjection(next);
        const start = text.indexOf(quoted.anchor.exact);
        quoted.block = next;
        if (start < 0) {
          quoted.lost = true;
          this.#notice(`The quote is not in "${labelOf(next)}" any more. Send attaches the comment to that part.`);
        } else {
          const end = start + quoted.anchor.exact.length;
          quoted.anchor = {
            start,
            end,
            exact: quoted.anchor.exact,
            prefix: text.slice(Math.max(0, start - CONTEXT), start),
            suffix: text.slice(end, end + CONTEXT),
          };
        }
        this.#fill();
      }
    }
  }

  close(): void {
    const form = this.#form();
    if (form !== null) form.hidden = true;
    this.#watch?.disconnect();
    this.#aim = undefined;
    readSelection();
  }

  // The whole lines a "7" or "7-9" names in a code figure, as a selection anchor; a string is the notice.
  #lines(el: HTMLElement): SelectionAnchor | string | undefined {
    const input = field(this, "lines");
    const text = input instanceof HTMLInputElement ? input.value.trim() : "";
    if (text === "") return undefined;
    const rows = [...el.querySelectorAll(".l")];
    const match = /^(\d+)(?:\s*-\s*(\d+))?$/.exec(text);
    const from = Number(match?.[1] ?? 0);
    const to = Number(match?.[2] ?? match?.[1] ?? 0);
    const first = rows[from - 1];
    const last = rows[to - 1];
    const block = el.closest("[data-block]");
    if (match === null || from < 1 || to < from || first === undefined || last === undefined || block === null) {
      return linesError(rows.length);
    }
    const range = document.createRange();
    range.setStartBefore(first);
    range.setEndAfter(last);
    return selectionAnchor(block, range);
  }

  // The `comment.create` data of the current aim, or the notice that says why there is none.
  #create(body: string): Record<string, unknown> | string {
    const aim = this.#aim;
    const quoted = this.#quoted;
    if (aim !== undefined) {
      if (!aim.el.isConnected) return CONFLICT;
      const data = commentData(aim.el, body, aim.stop);
      if (data === undefined) return NOT_ON_RECORD;
      const lines = this.#lines(aim.el);
      if (typeof lines === "string") return lines;
      return lines === undefined ? data : { ...data, ...lines };
    }
    // Focus in the textarea released the selection hold, so a record update may have replaced the block.
    if (quoted === undefined) return "Select the text to comment on first.";
    if (!quoted.block.isConnected) return CONFLICT;
    if (quoted.lost === true && quoted.block instanceof HTMLElement) {
      return commentData(quoted.block, body) ?? NOT_ON_RECORD;
    }
    const path = quoted.block.closest("[data-path]")?.getAttribute("data-path");
    const block = quoted.block.getAttribute("data-block");
    const rev = subscriptions().find((s) => s.topic === "record" && s.key === path)?.rev;
    if (path == null || block == null || rev === undefined) return "Select the text to comment on first.";
    const { start, end, exact, prefix, suffix } = quoted.anchor;
    return { path, rev, proj_version: PROJ_VERSION, block, exact, prefix, suffix, start, end, body };
  }

  // A reply goes to the thread's last receiver when the page's list shows it enabled, else to the list's default; with no list the server's default (this session) applies.
  // An option hidden in markup but `data-gate-only` is shown by CSS on a gate page, so it counts there.
  #replyOption(): HTMLOptionElement | undefined {
    const list = document.querySelector<HTMLSelectElement>("#composer select[data-field='to']");
    const gate = list?.closest("[data-hex-gate]") != null;
    const options = [...(list?.options ?? [])].filter(
      (o) => (!o.hidden || (gate && o.hasAttribute("data-gate-only"))) && !o.disabled,
    );
    const last = this.getAttribute("data-to");
    return options.find((o) => o.value === last) ?? options.find((o) => o.defaultSelected);
  }

  // Names the receiver under the reply field, so a reply is never sent blind.
  #sendsTo(): void {
    const area = this.#area();
    if (area === null) return;
    let note = field(this, "sends-to");
    if (note === null) {
      note = document.createElement("p");
      note.dataset["field"] = "sends-to";
      area.after(note);
    }
    note.textContent = `Sends to: ${this.#replyOption()?.text ?? "this session"}`;
  }

  submit(): void {
    const form = this.#form();
    const area = this.#area();
    if (form === null || area === null || form.hasAttribute("aria-busy")) return;
    const body = area.value.trim();
    if (body === "") {
      this.#notice("Write a comment first.");
      area.focus();
      return;
    }
    const thread = this.getAttribute("data-thread");
    let id: string;
    if (thread !== null) {
      const to = this.#replyOption()?.value;
      id = send("comment.reply", to === undefined ? { thread, body } : { thread, body, to }, form);
    } else {
      const data = this.#create(body);
      if (typeof data === "string") {
        this.#notice(data);
        return;
      }
      const to = this.querySelector("select[data-field='to']");
      id = send("comment.create", to instanceof HTMLSelectElement ? { ...data, to: to.value } : data, form);
    }
    onAck(id, (ack) => {
      this.#settle(ack, thread === null);
    });
  }

  #settle(ack: Ack, creating: boolean): void {
    if (ack.ok && ack.outcome === "applied") {
      const area = this.#area();
      if (area !== null) area.value = "";
      this.#notice(undefined);
      announce("Comment sent.");
      document.querySelector("hex-composer:not([data-thread]) [data-field='hint']")?.remove();
      if (creating) this.close();
      return;
    }
    if (ack.outcome === "unknown") {
      this.#notice("The comment may have arrived. Check the thread before you send it again. Your draft is kept.");
      return;
    }
    const error = ack.error;
    this.#notice(
      error?.class === "conflict"
        ? CONFLICT
        : `Not sent. Your draft is kept. ${sentence(error?.message ?? "")} ${sentence(error?.hint ?? "")}`.trim().replace(/ {2,}/g, " "),
    );
  }
}
