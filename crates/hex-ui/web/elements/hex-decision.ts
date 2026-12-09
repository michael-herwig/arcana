import { registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import { lightDismiss } from "../core/dismiss.ts";
import { HexElement } from "../core/element.ts";
import { bindKeys } from "../core/keymap.ts";
import { onAck, onEvent, send } from "../core/socket.ts";
import type { Ack } from "../core/socket.ts";

const MAX_KEYS = 9;
const OPTION_BUTTON = '[data-act="decision.answer"]';

// The prototype's approval gate is a decision record: awaiting is open, a verdict is answered.
const STATE_MAP: Readonly<Record<string, string>> = {
  open: "open",
  proceeded: "proceeded",
  answered: "answered",
  expired: "expired",
  awaiting: "open",
  approved: "answered",
  rejected: "answered",
};

// Why a one-way decision has no consent path, as the one line the card shows.
const FALLBACK_LINES: Readonly<Record<string, string>> = {
  not_running: "Answer in the session. hex-gate is not running.",
  not_paired: "Answer in the session. This browser is not paired with hex-gate.",
  key_missing: "Answer in the session. hex-gate's key is missing; answers cannot be verified.",
};

function titleCase(word: string): string {
  return word.slice(0, 1).toUpperCase() + word.slice(1);
}

// The button's visible text without its key hint and recommended mark.
function labelOf(button: HTMLElement): string {
  const copy = button.cloneNode(true);
  if (!(copy instanceof HTMLElement)) return button.dataset["option"] ?? "";
  for (const extra of copy.querySelectorAll("kbd, .rec")) extra.remove();
  return copy.textContent.trim();
}

export class HexDecision extends HexElement {
  static readonly observedAttributes = ["data-fallback"];

  #unbind: (() => void) | undefined;

  override connectedCallback(): void {
    super.connectedCallback();
    // A morph move disconnects and reconnects; the key bindings must follow.
    this.#unbind ??= this.#bind();
  }

  protected override upgrade(): void {
    this.#syncFallback();
    this.#addComment();
  }

  // "Something else?" is a comment, never an answer: it leaves the decision open.
  #addComment(): void {
    if (this.dataset["s"] !== "open" || this.#gated() || this.hasAttribute("data-fallback")) return;
    if (this.querySelector("[data-field=other]") !== null) return;
    const box = document.createElement("div");
    box.dataset["field"] = "other";
    const label = document.createElement("label");
    label.textContent = "Something else? Send as a comment";
    const area = document.createElement("textarea");
    area.maxLength = 2000;
    area.rows = 2;
    label.append(" ", area);
    const send = document.createElement("button");
    send.type = "button";
    send.className = "btn";
    send.dataset["act"] = "decision.comment";
    send.textContent = "Send as comment";
    box.append(label, " ", send);
    this.append(box);
  }

  comment(control: HTMLElement): void {
    const area = control.closest("[data-field=other]")?.querySelector("textarea");
    const text = area?.value.trim() ?? "";
    if (area === null || area === undefined || text === "") return;
    control.dispatchEvent(
      new CustomEvent("hex:comment-request", { bubbles: true, detail: { text, key: this.getAttribute("ref") } }),
    );
    area.value = "";
  }

  attributeChangedCallback(): void {
    // Before the first connect the upgrade reads the attribute itself.
    if (this.isConnected) this.#syncFallback();
  }

  // With a cause set, the gate link is hidden (no click path) and one line says where to answer.
  #syncFallback(): void {
    const cause = this.getAttribute("data-fallback");
    const link = this.querySelector<HTMLElement>("[data-field=gate-link]");
    let line = this.querySelector<HTMLElement>("[data-field=fallback]");
    if (cause === null) {
      line?.remove();
      if (link !== null) link.hidden = false;
      return;
    }
    if (link !== null) link.hidden = true;
    if (line === null) {
      line = document.createElement("p");
      line.className = "note";
      line.dataset["field"] = "fallback";
      this.append(line);
    }
    // An unknown cause still offers no path, so it says the gate is out of reach.
    line.textContent = FALLBACK_LINES[cause] ?? FALLBACK_LINES["not_running"] ?? "";
  }

  disconnectedCallback(): void {
    this.#unbind?.();
    this.#unbind = undefined;
  }

  #bind(): () => void {
    const count = Math.min(this.querySelectorAll(OPTION_BUTTON).length, MAX_KEYS);
    return bindKeys(this, [
      { keys: "a", label: "Accept: the recommended option, or confirm what the agent did", run: () => this.#accept() },
      { keys: "x", label: "Reverse what the agent did", run: () => this.#reverse() },
      ...Array.from({ length: count }, (_, index) => ({
        keys: String(index + 1),
        label: `Answer with option ${String(index + 1)}`,
        run: () => this.#press(this.querySelectorAll<HTMLButtonElement>(OPTION_BUTTON)[index]),
      })),
    ]);
  }

  #press(button: HTMLButtonElement | null | undefined): boolean {
    if (button === null || button === undefined || button.disabled || this.#gated()) return false;
    // A committed answer cannot be withdrawn, so a key asks first; a click is already deliberate.
    if (this.closest("[data-hex-gate]") !== null) this.#confirm(button);
    else button.click();
    return true;
  }

  #confirm(button: HTMLButtonElement): void {
    const dialog = document.createElement("dialog");
    dialog.setAttribute("aria-label", `Confirm answer to ${this.getAttribute("ref") ?? "decision"}`);
    const label = labelOf(button);
    const verb = button.dataset["act"] === "decision.answer" ? `Answer with ${label}` : label;
    const text = document.createElement("p");
    text.textContent = `Decision ${this.getAttribute("ref") ?? ""}: ${verb}. A committed answer cannot be withdrawn.`;
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn";
    cancel.textContent = "Cancel";
    const ok = document.createElement("button");
    ok.type = "button";
    ok.className = "btn btn-p";
    ok.textContent = verb;
    const done = (go: boolean): void => {
      dialog.close();
      dialog.remove();
      if (go) button.click();
    };
    cancel.addEventListener("click", () => {
      done(false);
    });
    ok.addEventListener("click", () => {
      done(true);
    });
    // Focus starts on Cancel, yet Enter confirms.
    dialog.addEventListener("keydown", (event) => {
      if (event.key !== "Enter") return;
      event.preventDefault();
      done(true);
    });
    dialog.addEventListener("cancel", () => {
      dialog.remove();
    });
    lightDismiss(dialog, () => {
      done(false);
    });
    dialog.append(text, cancel, ok);
    this.append(dialog);
    dialog.showModal();
    cancel.focus();
  }

  #accept(): boolean {
    if (this.#gated()) return false;
    const state = this.dataset["s"];
    if (state === "proceeded") return this.#press(this.querySelector('[data-act="decision.confirm"]'));
    if (state !== "open") return false;
    const recommended = [...this.querySelectorAll<HTMLButtonElement>(OPTION_BUTTON)].find(
      (button) => button.querySelector(".rec") !== null,
    );
    if (recommended === undefined) {
      this.#note("No option is recommended. Pick one.");
      return true;
    }
    return this.#press(recommended);
  }

  #reverse(): boolean {
    if (this.dataset["s"] !== "proceeded" || this.#gated()) return false;
    const targets = this.querySelectorAll<HTMLButtonElement>('[data-act="decision.reverse"]');
    if (targets.length === 0) {
      this.#note("There is no different option to reverse to.");
      return true;
    }
    if (targets.length > 1) {
      this.#note("Pick the option to reverse to.");
      return true;
    }
    return this.#press(targets[0]);
  }

  // A one-way decision is ratified on the gate's own page; no answer leaves from any page here.
  #gated(): boolean {
    return this.dataset["class"] === "one_way";
  }

  // Sends decision.answer for the pressed control; called by the delegated click action.
  answer(button: HTMLElement): void {
    const option = button.dataset["option"];
    const decision = this.getAttribute("ref");
    if (option === undefined || decision === null || this.#gated()) return;
    if (button.getAttribute("aria-busy") === "true") return;
    const state = this.dataset["s"];
    if (state !== "open" && state !== "proceeded") return;
    this.#note(undefined);
    const label = labelOf(button);
    const id = send("decision.answer", { decision, option }, button);
    onAck(id, (ack) => {
      this.#settle(ack, label, id);
    });
  }

  #settle(ack: Ack, label: string, id: string): void {
    if (ack.ok && ack.outcome === "applied") {
      if (this.closest('[data-hex-credential="link"]') !== null) {
        // A link-credential answer is a proposal: nothing is answered until the agent applies it.
        this.#note(`Decision ${this.getAttribute("ref") ?? ""}: "${label}" was sent as a proposal. It stays open.`, id);
        return;
      }
      this.patch("answered", label);
      announce(`Answered: ${label}`);
      return;
    }
    const error = ack.error;
    if (error?.class === "policy") {
      this.#note("This decision is one-way: ratify through hex-gate. It stays open.");
      return;
    }
    // An unknown outcome may have been applied, so it never says to try again.
    this.#note(
      ack.outcome === "unknown"
        ? "The answer may not have arrived. Check the decision before you answer again."
        : (error?.message ?? "Not sent. Send it again."),
    );
  }

  // Withdraws the proposal the notice offers; called by the delegated click action.
  withdraw(button: HTMLElement): void {
    const key = button.dataset["key"];
    if (key === undefined || button.getAttribute("aria-busy") === "true") return;
    const id = send("inbox.withdraw", { id: key }, button);
    onAck(id, (ack) => {
      if (ack.ok && ack.outcome === "applied") {
        this.#note(undefined);
        announce("Proposal withdrawn");
        return;
      }
      this.#note(
        ack.outcome === "unknown"
          ? "The withdrawal may have arrived. Check the inbox before you withdraw again."
          : `Not withdrawn. ${ack.error?.message ?? ""}`.trim(),
        key,
      );
    });
  }

  // Patches the state, its word and the answer text; nothing else is rebuilt.
  patch(state: string, answer: string | undefined): void {
    const mapped = STATE_MAP[state];
    if (mapped === undefined) return;
    const hadFocus = this.contains(document.activeElement);
    this.dataset["s"] = mapped;
    const glyph = this.querySelector<HTMLElement>(".glyph");
    if (glyph !== null) {
      glyph.dataset["s"] = mapped;
      glyph.textContent = titleCase(mapped);
    }
    const text = answer ?? (state === "approved" || state === "rejected" ? state : undefined);
    let field = this.querySelector<HTMLElement>("[data-field=answer]");
    if (text === undefined) {
      // A record moved back out of answered keeps no stale answer line.
      if (mapped !== "answered" && field !== null) {
        field.remove();
        field = null;
      }
    } else {
      if (field === null) {
        field = document.createElement("p");
        field.dataset["field"] = "answer";
        const group = this.querySelector("[role=group]");
        if (group === null) this.append(field);
        else group.before(field);
      }
      field.textContent = `Answer: ${text}`;
    }
    const closed = mapped === "answered" || mapped === "expired";
    const other = this.querySelector<HTMLElement>("[data-field=other]");
    if (other !== null) other.hidden = closed;
    for (const button of this.querySelectorAll<HTMLButtonElement>("[role=group] button")) {
      button.disabled = closed;
    }
    if (closed) this.#note(undefined);
    // The focused button is now disabled or hidden; without a target focus falls to the page.
    const target = field ?? glyph?.closest("p");
    if (closed && hadFocus && target instanceof HTMLElement) {
      target.tabIndex = -1;
      target.focus();
    }
  }

  // Tied to the group by aria-describedby, so the message is never only a toast.
  #note(message: string | undefined, withdrawKey?: string): void {
    const group = this.querySelector("[role=group]");
    let note = this.querySelector<HTMLElement>("[data-field=note]");
    if (message === undefined) {
      note?.remove();
      group?.removeAttribute("aria-describedby");
      return;
    }
    if (note === null) {
      note = document.createElement("p");
      note.className = "note";
      note.id = `${this.id}-note`;
      note.dataset["field"] = "note";
      if (group === null) this.append(note);
      else group.after(note);
    }
    note.textContent = message;
    if (withdrawKey !== undefined) {
      const withdraw = document.createElement("button");
      withdraw.type = "button";
      withdraw.className = "btn";
      withdraw.dataset["act"] = "decision.withdraw";
      withdraw.dataset["key"] = withdrawKey;
      withdraw.textContent = "Withdraw";
      note.append(" ", withdraw);
    }
    group?.setAttribute("aria-describedby", note.id);
    announce(message);
  }
}

function press({ type, control }: { type: string; control: HTMLElement }): void {
  if (type !== "click") return;
  const decision = control.closest("hex-decision");
  if (decision instanceof HexDecision) decision.answer(control);
}

registerAction("decision.answer", press);
registerAction("decision.confirm", press);
registerAction("decision.reverse", press);
registerAction("decision.comment", ({ type, control }) => {
  if (type !== "click") return;
  const decision = control.closest("hex-decision");
  if (decision instanceof HexDecision) decision.comment(control);
});
registerAction("decision.withdraw", ({ type, control }) => {
  if (type !== "click") return;
  const decision = control.closest("hex-decision");
  if (decision instanceof HexDecision) decision.withdraw(control);
});

onEvent("decision", ({ data }) => {
  if (typeof data !== "object" || data === null) return;
  const id: unknown = Reflect.get(data, "id");
  const state: unknown = Reflect.get(data, "state");
  const answer: unknown = Reflect.get(data, "answer");
  const decision: unknown = Reflect.get(data, "decision");
  if (typeof id !== "string" || typeof state !== "string") return;
  for (const element of document.querySelectorAll("hex-decision")) {
    // `id` names the inbox item; a widget's `ref` is the decision the item answers.
    const ref = element.getAttribute("ref");
    if (element instanceof HexDecision && ref !== null && (ref === id || ref === decision)) {
      element.patch(state, typeof answer === "string" ? answer : undefined);
    }
  }
});
