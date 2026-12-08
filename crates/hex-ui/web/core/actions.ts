// One delegated listener per event type for the whole page. A control names
// its behaviour with data-act; elements register handlers, never listeners,
// except where an event cannot be delegated (contracts/runtime.md, Listeners).
import { actionPath, readPrefs } from "./element.ts";
import { handleKeydown } from "./keymap.ts";

export type ActionEventType = "click" | "submit" | "keydown" | "input";

export interface ActionContext {
  type: ActionEventType;
  event: Event;
  control: HTMLElement;
  // The nearest `[data-path]` above the control.
  path: string | undefined;
}

export type ActionHandler = (context: ActionContext) => void;

const actions = new Map<string, ActionHandler>();

// A handler is called for all four event types; it checks `context.type`.
export function registerAction(name: string, handler: ActionHandler): void {
  if (actions.has(name)) throw new Error(`action "${name}" is already registered`);
  actions.set(name, handler);
}

let commentClick: ((from: Element) => boolean) | undefined;

// Comment mode (C-3435) answers a click before any `[data-act]` does: when it
// takes the click, no `choose`, `press` or `decision.answer` is sent.
export function onCommentClick(handler: (from: Element) => boolean): void {
  commentClick = handler;
}

function dispatch(type: ActionEventType, event: Event): void {
  if (!(event.target instanceof Element)) return;
  if (type === "click" && commentClick?.(event.target) === true) {
    event.preventDefault();
    return;
  }
  const control = event.target.closest<HTMLElement>("[data-act]");
  if (control === null) return;
  const name = control.dataset["act"];
  if (name === undefined) return;
  actions.get(name)?.({ type, event, control, path: actionPath(control) });
}

// Returns a function that removes the listeners again.
export function installDelegation(doc: Document): () => void {
  const controller = new AbortController();
  const { signal } = controller;
  for (const type of ["click", "submit", "input"] as const) {
    doc.addEventListener(type, (event) => {
      dispatch(type, event);
    }, { signal });
  }
  doc.addEventListener(
    "keydown",
    (event) => {
      if (handleKeydown(event, readPrefs(doc).shortcuts)) return;
      dispatch("keydown", event);
    },
    { signal },
  );
  return () => {
    controller.abort();
  };
}
