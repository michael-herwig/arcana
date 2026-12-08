// Record navigation (C-3443, C-3445, C-3446): `g d`, `j` and `k` in the overview, `[` and `]` between the slots of an
// ADR page, and a closed contract group or scenario fold that opens when a fragment or the palette names a part in it.
import { registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";
import { bindKeys, registerKeyHandler } from "../core/keymap.ts";

const OVERVIEW = ".overview";
const SLOTS = "h2[id], .slot-ph[id]";

function focusable(element: HTMLElement): void {
  if (!element.hasAttribute("tabindex") && !element.matches("a[href], button, input, textarea, select")) {
    element.setAttribute("tabindex", "-1");
  }
  element.focus();
}

// The jump target of an explorer is its fieldset; any other target takes focus itself.
export function focusTarget(target: HTMLElement): void {
  const fieldset = target.matches("hex-choice") ? target.querySelector("fieldset") : null;
  focusable(fieldset ?? target);
}

// "Alpha group (2 contracts)" is the group "Alpha group"; the scenario fold has no name of its own.
function foldName(details: HTMLDetailsElement): string {
  if (!details.classList.contains("group")) return "Scenarios";
  return (details.querySelector(":scope > summary")?.textContent ?? "").replace(/\s*\(\d+ contracts?\)\s*$/, "").trim();
}

// The fragment target whose opening was already announced, so the fold's own toggle event does not say it twice.
let announcedFor = "";

// Opens the closed folds around `target` and says which one opened.
export function revealGroup(target: Element): void {
  const closed: HTMLDetailsElement[] = [];
  for (let at = target.parentElement?.closest("details") ?? null; at !== null; at = at.parentElement?.closest("details") ?? null) {
    if (!at.open) closed.push(at);
  }
  for (const details of closed) details.open = true;
  const outer = closed.at(-1);
  if (outer !== undefined) {
    announcedFor = target.id;
    announce(`${foldName(outer)} opened.`);
  }
}

function fragmentTarget(): HTMLElement | null {
  let id = window.location.hash.slice(1);
  try {
    id = decodeURIComponent(id);
  } catch {
    // an id that is not valid percent-encoding is read as it stands
  }
  return id === "" ? null : document.getElementById(id);
}

// Runs before the anchor part lands on the fragment, so the fold is open when focus goes in; an explorer's focus
// moves to its fieldset once the anchor part is done.
function land(): void {
  announcedFor = "";
  const target = fragmentTarget();
  if (target === null) return;
  revealGroup(target);
  if (target.matches("hex-choice")) {
    setTimeout(() => {
      focusTarget(target);
    }, 0);
  }
}

const recordOf = (node: Element | null): ParentNode => node?.closest("[data-path]") ?? document;

function goToOverview(): void {
  const heading = recordOf(document.activeElement).querySelector<HTMLElement>(`${OVERVIEW} h2`) ?? document.querySelector<HTMLElement>(`${OVERVIEW} h2`);
  if (heading === null) return;
  focusable(heading);
  heading.scrollIntoView({ block: "start" });
}

// `j` and `k` step the question links of the overview; at either end the key stays handled and focus stays put.
function stepRows(event: KeyboardEvent, by: 1 | -1): boolean {
  const overview = event.target instanceof Element ? event.target.closest(OVERVIEW) : null;
  if (overview === null) return false;
  const links = [...overview.querySelectorAll<HTMLElement>("tbody th a")].filter((link) => link.checkVisibility());
  const at = links.findIndex((link) => link === document.activeElement);
  links.at(by > 0 ? at + 1 : at - 1)?.focus();
  return true;
}

function slotsOf(page: Element): HTMLElement[] {
  return [...page.children].filter((child): child is HTMLElement => child instanceof HTMLElement && child.matches(SLOTS));
}

// `[` and `]` step the slot headings of an ADR page: the slot holding focus, else the last one above the viewport.
function stepSlots(event: KeyboardEvent, by: 1 | -1): boolean {
  const page = (event.target instanceof Element ? event.target.closest(".adr-page") : null) ?? document.querySelector(".adr-page");
  if (page === null) return false;
  const slots = slotsOf(page);
  if (slots.length === 0) return false;
  const held = document.activeElement !== null && page.contains(document.activeElement) ? document.activeElement : null;
  const above = (slot: HTMLElement): boolean =>
    held === null ? slot.getBoundingClientRect().top <= 1 : slot === held || (slot.compareDocumentPosition(held) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
  const here = slots.findLastIndex(above);
  const to = by > 0 ? here + 1 : slots[here] === held ? here - 1 : here;
  const slot = slots[Math.min(Math.max(to, 0), slots.length - 1)];
  if (slot === undefined) return true;
  focusable(slot);
  slot.scrollIntoView({ block: "start" });
  announce(`${slot.querySelector("h2, h3")?.textContent ?? slot.textContent}, slot ${String(slots.indexOf(slot) + 1)} of ${String(slots.length)}`);
  return true;
}

export function registerRecordNav(): void {
  if (document.querySelector(OVERVIEW) !== null) {
    registerKeyHandler("nav.decisions", goToOverview);
    bindKeys(document.body, [
      { keys: "j", label: "Next question in the decisions overview", run: (event) => stepRows(event, 1) },
      { keys: "k", label: "Previous question in the decisions overview", run: (event) => stepRows(event, -1) },
    ]);
  }
  if (document.querySelector(".adr-page") !== null) {
    bindKeys(
      document.body,
      [
        { keys: "]", label: "Next slot", run: (event) => stepSlots(event, 1) },
        { keys: "[", label: "Previous slot", run: (event) => stepSlots(event, -1) },
      ],
      { modeExempt: true },
    );
  }
  registerAction("groups.open-all", ({ type, control }) => {
    if (type !== "click") return;
    for (const group of recordOf(control).querySelectorAll<HTMLDetailsElement>("details.group")) group.open = true;
    announce("All groups opened.");
  });
  land();
  window.addEventListener("hashchange", land);
  // The browser opens a fold around a fragment target by itself, before `hashchange`; `toggle` does not bubble.
  document.addEventListener(
    "toggle",
    ({ target }) => {
      const found = fragmentTarget();
      if (!(target instanceof HTMLDetailsElement) || !target.open || found === null || announcedFor === found.id) return;
      if (target.contains(found)) {
        announcedFor = found.id;
        announce(`${foldName(target)} opened.`);
      }
    },
    true,
  );
}
