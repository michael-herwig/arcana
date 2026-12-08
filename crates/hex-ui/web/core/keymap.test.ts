import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

import {
  GLOBAL_KEYS,
  SEQ_IDLE,
  SEQ_TIMEOUT_MS,
  bindKeys,
  isTextTarget,
  listKeys,
  matchKey,
  orderRegistrations,
  parseKeys,
  resolveGlobal,
  resolveScoped,
  type KeyLike,
  type SeqState,
} from "./keymap.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

const key = (k: string, mods: Partial<KeyLike> = {}): KeyLike => ({
  key: k,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

const ctx = (over: Partial<{ text: boolean; shortcuts: boolean; modal: boolean; now: number }> = {}) => ({
  text: false,
  shortcuts: true,
  modal: false,
  now: 0,
  ...over,
});

const handlerOf = (state: SeqState, k: KeyLike, c = ctx()): string | undefined =>
  resolveGlobal(state, k, c).entry?.handler;

test("matchKey compares the key and the modifiers", () => {
  const [ctrlK] = parseKeys("Ctrl+K");
  assert.ok(ctrlK);
  assert.ok(matchKey(key("k", { ctrlKey: true }), ctrlK));
  assert.ok(matchKey(key("K", { ctrlKey: true, shiftKey: true }), ctrlK));
  assert.ok(!matchKey(key("k"), ctrlK));
  assert.ok(!matchKey(key("k", { metaKey: true }), ctrlK));
  const [t] = parseKeys("t");
  assert.ok(t);
  assert.ok(matchKey(key("t"), t));
  assert.ok(!matchKey(key("T"), t));
  assert.ok(!matchKey(key("t", { ctrlKey: true }), t));
  assert.ok(!matchKey(key("t", { altKey: true }), t));
});

test("a shifted character matches by the character it produces", () => {
  const [help] = parseKeys("?");
  assert.ok(help);
  assert.ok(matchKey(key("?", { shiftKey: true }), help));
});

test("parseKeys reads combos and sequences and rejects empty input", () => {
  assert.equal(parseKeys("g i").length, 2);
  assert.deepEqual(parseKeys("Cmd+K"), [{ key: "k", ctrl: false, meta: true }]);
  assert.throws(() => parseKeys(""), /empty/);
});

test("the global table maps every key of the contract to a handler name", () => {
  const all = (k: KeyLike, now = 0): string | undefined =>
    handlerOf(SEQ_IDLE, k, ctx({ now }));
  assert.equal(all(key("k", { ctrlKey: true })), "palette.open");
  assert.equal(all(key("k", { metaKey: true })), "palette.open");
  assert.equal(all(key("/")), "palette.open");
  assert.equal(all(key("?", { shiftKey: true })), "keys.show");
  assert.equal(all(key("n")), "next.pending");
  assert.equal(all(key("t")), "theme.cycle");
  assert.equal(all(key("Escape")), "layer.close");
  assert.deepEqual(
    new Set(GLOBAL_KEYS.map((entry) => entry.handler)),
    new Set([
      "palette.open",
      "keys.show",
      "nav.inbox",
      "nav.home",
      "nav.records",
      "nav.decisions",
      "next.pending",
      "theme.cycle",
      "layer.close",
    ]),
  );
});

test("g o goes to the records overview, g d to the decisions overview", () => {
  const first = resolveGlobal(SEQ_IDLE, key("g"), ctx({ now: 100 }));
  assert.equal(handlerOf(first.next, key("o"), ctx({ now: 200 })), "nav.records");
  assert.equal(handlerOf(first.next, key("d"), ctx({ now: 200 })), "nav.decisions");
  const off = ctx({ now: 200, shortcuts: false });
  assert.equal(handlerOf(first.next, key("o"), off), undefined);
  assert.equal(handlerOf(first.next, key("d"), off), undefined);
});

test("no global key takes c, v, [ or ]", () => {
  const taken = new Set(GLOBAL_KEYS.flatMap((entry) => parseKeys(entry.keys).map((step) => step.key)));
  for (const k of ["c", "v", "[", "]"]) assert.ok(!taken.has(k), `${k} is a global key`);
});

test("an ungated entry acts in a text field and with shortcuts off", () => {
  const entries = [{ bindings: parseKeys("ArrowDown"), label: "Down", ungated: true, run: () => undefined }];
  const off = ctx({ text: true, shortcuts: false, modal: true });
  assert.equal(resolveScoped(entries, key("ArrowDown"), off)?.label, "Down");
});

test("the switch still gates an entry that is not ungated", () => {
  const entries = [
    { bindings: parseKeys("ArrowDown"), label: "Next inbox row", run: () => undefined },
    { bindings: parseKeys("Enter"), label: "Open the focused node", run: () => undefined },
  ];
  const off = ctx({ shortcuts: false });
  assert.equal(resolveScoped(entries, key("ArrowDown"), off), undefined);
  assert.equal(resolveScoped(entries, key("Enter"), off), undefined);
  assert.equal(resolveScoped(entries, key("ArrowDown"), ctx())?.label, "Next inbox row");
});

test("ungated bindKeys refuses a character key", () => {
  const scope = {} as Element;
  const run = () => undefined;
  assert.throws(() => bindKeys(scope, [{ keys: "c", label: "Comment", run }], { ungated: true }), /character key/);
  const off = bindKeys(scope, [{ keys: "ArrowDown", label: "Down", run }, { keys: "Escape", label: "Leave", run }], {
    ungated: true,
  });
  off();
});

test("comment mode asks the comment layer first and skips other scoped bindings", () => {
  const content = { name: "content", modeExempt: false };
  const exempt = { name: "slots", modeExempt: true };
  const layer = { name: "comment", layer: "comment" as const };
  const all = [content, exempt, layer];
  assert.deepEqual(
    orderRegistrations(all, true).map((r) => r.name),
    ["comment", "slots"],
  );
  assert.deepEqual(
    orderRegistrations(all, false).map((r) => r.name),
    ["slots", "content"],
  );
});

test("the key sheet leaves out unlisted keys and shows the comment layer only in comment mode", () => {
  let commenting = false;
  Reflect.set(globalThis, "document", { body: { classList: { contains: () => commenting } } });
  const scope = { isConnected: true } as Element;
  const run = () => undefined;
  const offs = [
    bindKeys(scope, [{ keys: "j", label: "Next row", run }]),
    bindKeys(scope, [{ keys: "Escape", label: "Leave comment mode", run }], { unlisted: true }),
    bindKeys(scope, [{ keys: "ArrowDown", label: "Next target", run }], { layer: "comment", ungated: true }),
  ];
  const page = (): string[] => listKeys().filter((entry) => entry.group === "page").map((entry) => entry.label);
  assert.deepEqual(page(), ["Next row"]);
  commenting = true;
  assert.deepEqual(page(), ["Next row", "Next target"]);
  for (const off of offs) off();
  Reflect.deleteProperty(globalThis, "document");
});

test("g then i goes to the inbox, g then h home", () => {
  const first = resolveGlobal(SEQ_IDLE, key("g"), ctx({ now: 100 }));
  assert.equal(first.entry, undefined);
  assert.notEqual(first.next, SEQ_IDLE);
  assert.equal(handlerOf(first.next, key("i"), ctx({ now: 600 })), "nav.inbox");
  assert.equal(handlerOf(first.next, key("h"), ctx({ now: 600 })), "nav.home");
});

test("the second key of a sequence must arrive within one second", () => {
  const first = resolveGlobal(SEQ_IDLE, key("g"), ctx({ now: 100 }));
  assert.equal(handlerOf(first.next, key("i"), ctx({ now: 100 + SEQ_TIMEOUT_MS })), "nav.inbox");
  assert.equal(
    handlerOf(first.next, key("i"), ctx({ now: 100 + SEQ_TIMEOUT_MS + 1 })),
    undefined,
  );
});

test("a sequence resets on a key that does not complete it", () => {
  const first = resolveGlobal(SEQ_IDLE, key("g"), ctx({ now: 0 }));
  const miss = resolveGlobal(first.next, key("x"), ctx({ now: 10 }));
  assert.equal(miss.entry, undefined);
  assert.equal(miss.next, SEQ_IDLE);
  assert.equal(handlerOf(miss.next, key("i"), ctx({ now: 20 })), undefined);
});

test("a key that breaks a sequence still acts as itself", () => {
  const first = resolveGlobal(SEQ_IDLE, key("g"), ctx({ now: 0 }));
  assert.equal(handlerOf(first.next, key("t"), ctx({ now: 10 })), "theme.cycle");
});

test("single keys and sequences are ignored inside text fields", () => {
  const text = ctx({ text: true });
  assert.equal(handlerOf(SEQ_IDLE, key("t"), text), undefined);
  assert.equal(handlerOf(SEQ_IDLE, key("/"), text), undefined);
  assert.equal(handlerOf(SEQ_IDLE, key("?"), text), undefined);
  assert.equal(resolveGlobal(SEQ_IDLE, key("g"), text).next, SEQ_IDLE);
  assert.equal(handlerOf(SEQ_IDLE, key("k", { ctrlKey: true }), text), "palette.open");
  assert.equal(handlerOf(SEQ_IDLE, key("Escape"), text), "layer.close");
});

test("a pending sequence does not complete inside a text field", () => {
  const first = resolveGlobal(SEQ_IDLE, key("g"), ctx({ now: 0 }));
  assert.equal(handlerOf(first.next, key("i"), ctx({ now: 10, text: true })), undefined);
});

test("with shortcuts off only Ctrl+K, Cmd+K and Escape remain", () => {
  const off = ctx({ shortcuts: false });
  for (const k of ["t", "n", "/", "?"]) assert.equal(handlerOf(SEQ_IDLE, key(k), off), undefined);
  assert.equal(resolveGlobal(SEQ_IDLE, key("g"), off).next, SEQ_IDLE);
  assert.equal(handlerOf(SEQ_IDLE, key("k", { ctrlKey: true }), off), "palette.open");
  assert.equal(handlerOf(SEQ_IDLE, key("k", { metaKey: true }), off), "palette.open");
  assert.equal(handlerOf(SEQ_IDLE, key("Escape"), off), "layer.close");
});

test("while a modal dialog is open only Ctrl+K, Cmd+K and Escape act", () => {
  const modal = ctx({ modal: true });
  for (const k of ["t", "n", "/", "?"]) assert.equal(handlerOf(SEQ_IDLE, key(k), modal), undefined);
  assert.equal(resolveGlobal(SEQ_IDLE, key("g"), modal).next, SEQ_IDLE);
  const first = resolveGlobal(SEQ_IDLE, key("g"), ctx({ now: 0 }));
  assert.equal(handlerOf(first.next, key("i"), ctx({ now: 10, modal: true })), undefined);
  assert.equal(handlerOf(SEQ_IDLE, key("k", { ctrlKey: true }), modal), "palette.open");
  assert.equal(handlerOf(SEQ_IDLE, key("Escape"), modal), "layer.close");
});

test("scoped keys follow the same text and preference rules", () => {
  const entries = [
    { bindings: parseKeys("j"), label: "Next", run: () => undefined },
    { bindings: parseKeys("Ctrl+Enter"), label: "Send", run: () => undefined },
  ];
  assert.equal(resolveScoped(entries, key("j"), ctx())?.label, "Next");
  assert.equal(resolveScoped(entries, key("j"), ctx({ text: true })), undefined);
  assert.equal(resolveScoped(entries, key("j"), ctx({ shortcuts: false })), undefined);
  assert.equal(resolveScoped(entries, key("j"), ctx({ modal: true })), undefined);
  assert.equal(resolveScoped(entries, key("Enter", { ctrlKey: true }), ctx({ modal: true }))?.label, "Send");
  assert.equal(
    resolveScoped(entries, key("Enter", { ctrlKey: true }), ctx({ text: true }))?.label,
    "Send",
  );
  assert.equal(resolveScoped(entries, key("x"), ctx()), undefined);
});

test("isTextTarget flags fields that take typed text", () => {
  assert.ok(isTextTarget({ tagName: "TEXTAREA" }));
  assert.ok(isTextTarget({ tagName: "SELECT" }));
  assert.ok(isTextTarget({ tagName: "INPUT", type: "text" }));
  assert.ok(isTextTarget({ tagName: "INPUT", type: "search" }));
  assert.ok(isTextTarget({ tagName: "DIV", isContentEditable: true }));
  assert.ok(!isTextTarget({ tagName: "INPUT", type: "radio" }));
  assert.ok(!isTextTarget({ tagName: "INPUT", type: "checkbox" }));
  assert.ok(!isTextTarget({ tagName: "BUTTON" }));
  assert.ok(!isTextTarget(null));
});
