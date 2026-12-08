// Key matching and dispatch. The pure functions take plain objects so node
// can test them; handleKeydown is the only part that touches the DOM.

export interface KeyLike {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export interface Binding {
  key: string;
  ctrl: boolean;
  meta: boolean;
}

export interface TargetLike {
  tagName?: string;
  type?: string;
  isContentEditable?: boolean;
}

export interface GlobalKey {
  keys: string;
  handler: string;
  label: string;
}

export interface ScopedKey {
  keys: string;
  label: string;
  // Returning false means the key was not handled and keeps its default.
  run: (event: KeyboardEvent) => boolean | undefined;
}

export interface KeyInfo {
  keys: string;
  label: string;
  group: "global" | "page";
}

export const SEQ_TIMEOUT_MS = 1000;

// Handler names are registered by the elements that own the behaviour.
export const GLOBAL_KEYS: readonly GlobalKey[] = [
  { keys: "Ctrl+K", handler: "palette.open", label: "Command palette" },
  { keys: "Cmd+K", handler: "palette.open", label: "Command palette" },
  { keys: "/", handler: "palette.open", label: "Command palette" },
  { keys: "?", handler: "keys.show", label: "Keyboard shortcuts" },
  { keys: "g i", handler: "nav.inbox", label: "Go to the inbox" },
  { keys: "g h", handler: "nav.home", label: "Go home" },
  { keys: "g o", handler: "nav.records", label: "Go to the records overview" },
  // Registered only by a page that has a decisions overview; elsewhere it does nothing.
  { keys: "g d", handler: "nav.decisions", label: "Go to the decisions overview" },
  { keys: "n", handler: "next.pending", label: "Next item that needs you" },
  { keys: "t", handler: "theme.cycle", label: "Cycle the theme" },
  { keys: "Escape", handler: "layer.close", label: "Close the topmost layer" },
];

export function parseKeys(spec: string): Binding[] {
  const steps = spec.split(" ").filter((step) => step !== "");
  if (steps.length === 0) throw new Error("empty key binding");
  return steps.map((step) => {
    let rest = step;
    let ctrl = false;
    let meta = false;
    for (;;) {
      if (rest.startsWith("Ctrl+")) ctrl = true;
      else if (rest.startsWith("Meta+") || rest.startsWith("Cmd+")) meta = true;
      else break;
      rest = rest.slice(rest.indexOf("+") + 1);
    }
    if (rest === "") throw new Error(`key binding "${spec}" names no key`);
    return { key: ctrl || meta ? rest.toLowerCase() : rest, ctrl, meta };
  });
}

export function matchKey(event: KeyLike, binding: Binding): boolean {
  if (event.ctrlKey !== binding.ctrl || event.metaKey !== binding.meta || event.altKey) {
    return false;
  }
  return binding.ctrl || binding.meta ? event.key.toLowerCase() === binding.key : event.key === binding.key;
}

// A gated binding is a single or sequenced key the shortcuts preference and
// text fields switch off; modifier combos and Escape stay on (WCAG 2.1.4).
function isGated(steps: readonly Binding[]): boolean {
  const first = steps[0];
  if (steps.length > 1 || first === undefined) return true;
  return !first.ctrl && !first.meta && first.key !== "Escape";
}

const NON_TEXT_INPUTS = new Set([
  "button",
  "checkbox",
  "color",
  "file",
  "image",
  "radio",
  "range",
  "reset",
  "submit",
]);

export function isTextTarget(target: TargetLike | null): boolean {
  if (target === null) return false;
  if (target.isContentEditable === true) return true;
  switch (target.tagName?.toUpperCase()) {
    case "TEXTAREA":
    case "SELECT":
      return true;
    case "INPUT":
      return !NON_TEXT_INPUTS.has((target.type ?? "text").toLowerCase());
    default:
      return false;
  }
}

export interface SeqState {
  readonly prefix: string | undefined;
  readonly at: number;
}

export const SEQ_IDLE: SeqState = { prefix: undefined, at: 0 };

interface CompiledGlobal {
  handler: string;
  first: Binding;
  second: Binding | undefined;
  gated: boolean;
}

const COMPILED: readonly CompiledGlobal[] = GLOBAL_KEYS.map((entry) => {
  const [first, second] = parseKeys(entry.keys);
  if (first === undefined) throw new Error(`global key "${entry.keys}" is empty`);
  return { handler: entry.handler, first, second, gated: isGated(parseKeys(entry.keys)) };
});

export interface KeyContext {
  text: boolean;
  shortcuts: boolean;
  // A modal dialog is open: the page behind it must not react to single keys.
  modal: boolean;
  now: number;
}

export interface Resolution {
  next: SeqState;
  entry: CompiledGlobal | undefined;
}

export function resolveGlobal(
  state: SeqState,
  event: KeyLike,
  context: KeyContext,
  table: readonly CompiledGlobal[] = COMPILED,
): Resolution {
  const live = (gated: boolean): boolean => !gated || (!context.text && !context.modal && context.shortcuts);
  const idle: Resolution = { next: SEQ_IDLE, entry: undefined };

  if (state.prefix !== undefined && context.now - state.at <= SEQ_TIMEOUT_MS) {
    const done = table.find(
      (entry) =>
        entry.second !== undefined &&
        entry.first.key === state.prefix &&
        live(entry.gated) &&
        matchKey(event, entry.second),
    );
    if (done) return { next: SEQ_IDLE, entry: done };
  }

  const single = table.find(
    (entry) => entry.second === undefined && live(entry.gated) && matchKey(event, entry.first),
  );
  if (single) return { next: SEQ_IDLE, entry: single };

  const starts = table.some(
    (entry) => entry.second !== undefined && live(entry.gated) && matchKey(event, entry.first),
  );
  if (starts) return { next: { prefix: event.key, at: context.now }, entry: undefined };
  return idle;
}

interface CompiledScoped {
  bindings: readonly Binding[];
  label: string;
  ungated: boolean;
  run: (event: KeyboardEvent) => boolean | undefined;
}

export function resolveScoped<T extends Pick<CompiledScoped, "bindings"> & { ungated?: boolean }>(
  entries: readonly T[],
  event: KeyLike,
  context: Pick<KeyContext, "text" | "shortcuts" | "modal">,
): T | undefined {
  return entries.find(
    (entry) =>
      (entry.ungated === true || !isGated(entry.bindings) || (!context.text && !context.modal && context.shortcuts)) &&
      entry.bindings.some((binding) => matchKey(event, binding)),
  );
}

// Keys that type no character: the `ungated` option may cover only these.
const NON_CHARACTER_KEYS = new Set([
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  "Home",
  "End",
  "PageUp",
  "PageDown",
  "Enter",
  "Escape",
]);

export interface BindOptions {
  // Exempts the entries from the shortcuts switch, text fields and modals; every key must be a non-character key.
  ungated?: boolean;
  // A "comment" registration is asked first while the page is in comment mode, and only then.
  layer?: "comment";
  // Stays live in comment mode, which skips every other scoped registration.
  modeExempt?: boolean;
  // Left off the key sheet: the key repeats a row the sheet already shows.
  unlisted?: boolean;
}

export interface Layered {
  layer?: "comment";
  modeExempt?: boolean;
}

// The registrations to ask, in order, newest first: in comment mode the
// comment layer, then the exempt ones; otherwise everything but the layer.
export function orderRegistrations<T extends Layered>(registrations: readonly T[], commenting: boolean): T[] {
  const newest = [...registrations].reverse();
  if (!commenting) return newest.filter((registration) => registration.layer !== "comment");
  return [
    ...newest.filter((registration) => registration.layer === "comment"),
    ...newest.filter((registration) => registration.layer !== "comment" && registration.modeExempt === true),
  ];
}

const handlers = new Map<string, () => void>();

export function registerKeyHandler(name: string, run: () => void): () => void {
  handlers.set(name, run);
  return () => {
    if (handlers.get(name) === run) handlers.delete(name);
  };
}

interface Registration extends Layered {
  scope: Element;
  entries: readonly CompiledScoped[];
  infos: readonly ScopedKey[];
  unlisted?: true;
}

const registrations: Registration[] = [];

// Scoped keys act when the event target is inside `scope`; the newest
// registration is asked first. Sequences are global only.
export function bindKeys(scope: Element, entries: readonly ScopedKey[], options: BindOptions = {}): () => void {
  const ungated = options.ungated === true;
  const compiled = entries.map((entry) => {
    const bindings = parseKeys(entry.keys);
    if (bindings.length !== 1) throw new Error(`scoped key "${entry.keys}" is a sequence`);
    if (ungated && !NON_CHARACTER_KEYS.has(bindings[0]?.key ?? "")) {
      throw new Error(`ungated key "${entry.keys}" is a character key`);
    }
    return { bindings, label: entry.label, ungated, run: entry.run };
  });
  const registration: Registration = { scope, entries: compiled, infos: entries };
  if (options.layer !== undefined) registration.layer = options.layer;
  if (options.modeExempt === true) registration.modeExempt = true;
  if (options.unlisted === true) registration.unlisted = true;
  registrations.push(registration);
  return () => {
    const index = registrations.indexOf(registration);
    if (index >= 0) registrations.splice(index, 1);
  };
}

export function listKeys(): KeyInfo[] {
  const global = GLOBAL_KEYS.map((entry) => ({
    keys: entry.keys,
    label: entry.label,
    group: "global" as const,
  }));
  // The comment layer's cursor keys do nothing with the mode off, and a sheet that lists them grows past its screen.
  const commenting = document.body.classList.contains("commenting");
  const page = registrations
    .filter((registration) => registration.scope.isConnected && registration.unlisted !== true && (commenting || registration.layer !== "comment"))
    .flatMap((registration) =>
      registration.infos.map((entry) => ({
        keys: entry.keys,
        label: entry.label,
        group: "page" as const,
      })),
    );
  return [...global, ...page];
}

let sequence = SEQ_IDLE;

function targetLike(target: EventTarget | null): TargetLike | null {
  if (!(target instanceof HTMLElement)) return null;
  return {
    tagName: target.tagName,
    type: target instanceof HTMLInputElement ? target.type : undefined,
    isContentEditable: target.isContentEditable,
  };
}

// Returns true when a binding handled the key; the caller stops there.
export function handleKeydown(event: KeyboardEvent, shortcuts: boolean): boolean {
  if (event.defaultPrevented) return false;
  const text = isTextTarget(targetLike(event.target));
  const modal = document.querySelector("dialog:modal") !== null;
  const target = event.target;

  if (target instanceof Node) {
    const commenting = document.body.classList.contains("commenting");
    for (const registration of orderRegistrations(registrations, commenting)) {
      if (!registration.scope.contains(target)) continue;
      const hit = resolveScoped(registration.entries, event, { text, shortcuts, modal });
      if (hit && hit.run(event) !== false) {
        event.preventDefault();
        sequence = SEQ_IDLE;
        return true;
      }
    }
  }

  const { next, entry } = resolveGlobal(sequence, event, { text, shortcuts, modal, now: event.timeStamp });
  sequence = next;
  if (entry === undefined) return next !== SEQ_IDLE;
  const run = handlers.get(entry.handler);
  if (run === undefined) return false;
  event.preventDefault();
  run();
  return true;
}
