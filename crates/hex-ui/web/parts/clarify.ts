// Clarification markers (C-3442): each marker is a small `hex-choice` that `hex-choice.ts` drives. This part
// adds "Accept all <n> recommendations" with its confirmation (no key), and the three states in the
// overview: open, answered, and stale (the marker text changed after the answer).
import { registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import { lightDismiss } from "../core/dismiss.ts";
import { HexChoice } from "../elements/hex-choice.ts";

const CHOICES = "hex-choice.clarify";
const STATES = {
  open: { mark: "◆", word: "Needs you" },
  answered: { mark: "✓", word: "Answered" },
  stale: { mark: "◇", word: "Stale" },
} as const;

type State = keyof typeof STATES;

// The signature of each question the reader answered, by question; a later marker with the same question and
// another signature is a stale answer. A reworded question reads as a new question (shortcut: no fuzzy match).
const answered = new Map<string, string>();
// The overview cells of a row before this part changed them, so Undo can put them back.
const saved = new WeakMap<HTMLElement, [HTMLElement, HTMLElement]>();

function copyOf(cell: HTMLElement): HTMLElement {
  return cell.cloneNode(true) as HTMLElement;
}

function el(tag: string, className: string, ...kids: (Node | string)[]): HTMLElement {
  const node = document.createElement(tag);
  node.className = className;
  node.append(...kids);
  return node;
}

// The record that holds `node`; a page may show more than one.
const recordOf = (node: Element): ParentNode => node.closest("[data-path]") ?? document;

// The markers of `root` that can still be answered with their recommendation.
function open(root: ParentNode): HexChoice[] {
  return [...root.querySelectorAll(`${CHOICES}:not([data-s="answered"])`)].filter(
    (choice): choice is HexChoice => choice instanceof HexChoice && choice.querySelector('[data-act="accept"]') !== null,
  );
}

function rowOf(choice: HTMLElement): HTMLElement | null {
  return recordOf(choice).querySelector(`.overview a[href="#${CSS.escape(choice.id)}"]`)?.closest("tr") ?? null;
}

// The overview row of a marker shows its state word and mark.
function mark(choice: HTMLElement, state: State, label = ""): void {
  const row = rowOf(choice);
  const cells = row?.querySelectorAll("td");
  const [stateCell, answerCell] = [cells?.[0], cells?.[1]];
  if (row === null || stateCell === undefined || answerCell === undefined) return;
  if (!saved.has(row)) saved.set(row, [copyOf(stateCell), copyOf(answerCell)]);
  const original = saved.get(row);
  if (state === "open" && original !== undefined) {
    stateCell.replaceChildren(...copyOf(original[0]).childNodes);
    answerCell.replaceChildren(...copyOf(original[1]).childNodes);
  } else {
    const glyph = el("span", "", STATES[state].mark);
    glyph.setAttribute("aria-hidden", "true");
    stateCell.replaceChildren(el("span", "state", glyph, ` ${STATES[state].word}`));
    if (state === "answered") answerCell.textContent = label;
  }
  row.dataset["s"] = state;
}

// "Accept all <n>" shows for 2 or more answerable markers and names the count it will send.
function footer(): void {
  for (const button of document.querySelectorAll<HTMLElement>('[data-act="clarify.accept-all"]')) {
    const root = recordOf(button);
    const count = open(root).length;
    button.dataset["count"] = String(count);
    // Only a change writes: a write is itself a mutation this observer sees, and an unconditional one loops for ever.
    const text = `Accept all ${String(count)} recommendations`;
    if (button.textContent !== text) button.textContent = text;
    if (count < 2 && !button.hidden && button.contains(document.activeElement)) {
      root.querySelector<HTMLElement>(".overview h2")?.focus();
    }
    button.hidden = count < 2;
  }
}

function answeredLabel(choice: HTMLElement): string {
  return (choice.querySelector(".answer")?.firstChild?.textContent ?? "").replace(/^Answered: /, "").replace(/ · $/, "");
}

function settle(choice: HTMLElement): void {
  const state = choice.dataset["s"];
  const question = choice.dataset["q"] ?? "";
  if (state === "answered") {
    answered.set(question, choice.dataset["sig"] ?? "");
    mark(choice, "answered", answeredLabel(choice));
  } else if (state !== "stale") {
    mark(choice, "open");
  }
}

// A marker that came back changed after its answer asks again and says why.
function stale(choice: HTMLElement): void {
  const before = answered.get(choice.dataset["q"] ?? "");
  if (before === undefined || before === choice.dataset["sig"]) return;
  choice.dataset["s"] = "stale";
  const note = el("p", "note", "The question changed after you answered it. Check it and answer again.");
  note.dataset["field"] = "stale";
  note.dataset["proj"] = "skip";
  choice.querySelector("fieldset")?.after(note);
  mark(choice, "stale");
  announce(`The question "${choice.querySelector("legend")?.textContent ?? ""}" changed after you answered it.`);
}

function confirmAll(button: HTMLElement): void {
  const targets = open(recordOf(button));
  if (targets.length === 0) return;
  const dialog = document.createElement("dialog");
  dialog.setAttribute("aria-label", `Accept all ${String(targets.length)} recommendations`);
  const list = document.createElement("ul");
  for (const choice of targets) {
    const question = choice.querySelector("legend")?.textContent.replace(/^Clarify: /, "") ?? "";
    const accept = choice.querySelector(".ttl")?.textContent.replace(/^Accept recommendation: /, "") ?? "";
    list.append(el("li", "", `${question} → ${accept}`));
  }
  const cancel = el("button", "btn", "Cancel");
  const ok = el("button", "btn btn-p", `Accept all ${String(targets.length)} recommendations`);
  for (const control of [cancel, ok]) control.setAttribute("type", "button");
  const done = (go: boolean): void => {
    dialog.close();
    dialog.remove();
    if (go) for (const choice of targets) choice.accept();
    else button.focus();
  };
  cancel.addEventListener("click", () => {
    done(false);
  });
  ok.addEventListener("click", () => {
    done(true);
  });
  // Focus starts on Cancel, yet Enter confirms.
  dialog.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.target === cancel) return;
    event.preventDefault();
    done(true);
  });
  dialog.addEventListener("cancel", () => {
    dialog.remove();
    button.focus();
  });
  lightDismiss(dialog, () => {
    done(false);
  });
  dialog.append(
    el("p", "", `Send the recommended answer for ${String(targets.length)} questions? Each is sent as its own answer.`),
    list,
    cancel,
    ok,
  );
  (button.closest("section") ?? document.body).append(dialog);
  dialog.showModal();
  cancel.focus();
}

export function registerClarify(): void {
  registerAction("clarify.accept-all", ({ type, control }) => {
    if (type === "click") confirmAll(control);
  });
  new MutationObserver((records) => {
    for (const record of records) {
      if (record.type === "attributes" && record.target instanceof HTMLElement && record.target.matches(CHOICES)) {
        settle(record.target);
      }
      for (const node of record.addedNodes) {
        if (!(node instanceof Element)) continue;
        for (const choice of node.matches(CHOICES) ? [node] : node.querySelectorAll(CHOICES)) {
          if (choice instanceof HTMLElement) stale(choice);
        }
      }
    }
    footer();
  }).observe(document.documentElement, {
    subtree: true,
    childList: true,
    attributes: true,
    attributeFilter: ["data-s"],
  });
}
