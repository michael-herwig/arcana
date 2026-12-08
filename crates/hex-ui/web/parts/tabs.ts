// Registers the tabs actions (arrow keys, Home and End over a tablist).
import { registerAction } from "../core/actions.ts";

function tabsOf(list: Element): HTMLElement[] {
  return [...list.querySelectorAll<HTMLElement>('[role="tab"]')];
}

// Selects one tab: roving tabindex, aria-selected and the panels it controls.
// A panel not shown is `until-found`, so find in page can reveal it.
function select(list: Element, tab: HTMLElement): void {
  for (const other of tabsOf(list)) {
    const on = other === tab;
    other.setAttribute("aria-selected", String(on));
    other.tabIndex = on ? 0 : -1;
    const panelId = other.getAttribute("aria-controls");
    const panel = panelId === null ? null : document.getElementById(panelId);
    if (panel !== null) {
      panel.hidden = on ? false : "until-found";
      // An until-found panel stays in the layout, so a tabindex it carries would leave it a Tab stop.
      if (panel.hasAttribute("tabindex")) panel.tabIndex = on ? 0 : -1;
    }
  }
  tab.dispatchEvent(new CustomEvent("tab-select", { bubbles: true }));
}

// A vertical list moves with Up and Down, a horizontal one with Left and Right.
function target(key: string, tabs: HTMLElement[], from: number, vertical: boolean): HTMLElement | undefined {
  if (key === (vertical ? "ArrowDown" : "ArrowRight")) return tabs[(from + 1) % tabs.length];
  if (key === (vertical ? "ArrowUp" : "ArrowLeft")) return tabs[(from - 1 + tabs.length) % tabs.length];
  if (key === "Home") return tabs[0];
  return key === "End" ? tabs.at(-1) : undefined;
}

// Without script every panel shows; the first run hides the unselected ones.
// A `hex-tabs` or `hex-formats` calls it for its own tablists when it connects,
// so a morph that inserts one needs no later click.
export function enhance(root: ParentNode = document): void {
  for (const list of root.querySelectorAll<HTMLElement>('[role="tablist"]')) {
    const tabs = tabsOf(list);
    const current = tabs.find((tab) => tab.getAttribute("aria-selected") === "true") ?? tabs[0];
    list.hidden = false;
    if (current !== undefined) select(list, current);
  }
}

// Shows tab `index` (0-based) of the tablist in or at `root`; the options
// explorer uses it for "digit n shows option n". It shows, it never picks.
export function showTab(root: Element, index: number): void {
  const list = root.matches('[role="tablist"]') ? root : root.querySelector('[role="tablist"]');
  const tab = list === null ? undefined : tabsOf(list)[index];
  if (list !== null && tab !== undefined) select(list, tab);
}

export function registerTabs(): void {
  // A match inside a hidden panel shows that panel and nothing else.
  document.addEventListener("beforematch", ({ target: panel }) => {
    if (!(panel instanceof Element) || panel.id === "") return;
    const tab = document.querySelector<HTMLElement>(`[role="tab"][aria-controls="${CSS.escape(panel.id)}"]`);
    const list = tab?.closest('[role="tablist"]');
    if (tab && list) select(list, tab);
  });
  // The part answers nothing: only arrows, Home and End are taken, so a digit passes through.
  registerAction("tab", ({ type, event, control }) => {
    const list = control.closest('[role="tablist"]');
    if (list === null) return;
    if (type === "click") {
      select(list, control);
      return;
    }
    if (type !== "keydown" || !(event instanceof KeyboardEvent)) return;
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const tabs = tabsOf(list);
    const vertical = list.getAttribute("aria-orientation") === "vertical";
    const next = target(event.key, tabs, tabs.indexOf(control), vertical);
    if (next === undefined) return;
    event.preventDefault();
    select(list, next);
    next.focus();
  });
  enhance();
}
