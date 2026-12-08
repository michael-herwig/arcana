import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

// The element module extends HTMLElement at load; node has none, and only the pure filter is under test.
Reflect.set(globalThis, "HTMLElement", Object);
const { filterEntries, registerPaletteCommand, registeredCommands, RECORD_GROUP } = await import("./hex-palette.ts");

type Entry = Parameters<typeof filterEntries>[0][number];

const entry = (id: string, label: string): Entry => ({ id, label, kind: "Heading", run: () => undefined });
const many = (count: number): Entry[] =>
  Array.from({ length: count }, (_, i) => entry(`id-${String(i)}`, `Entry ${String(i)}`));
const labels = (entries: readonly Entry[]): string[] => entries.map((e) => e.label);

test("an empty or whitespace-only query keeps every entry in order", () => {
  const all = [entry("a", "Alpha"), entry("b", "Beta")];
  assert.deepEqual(labels(filterEntries(all, "")), ["Alpha", "Beta"]);
  assert.deepEqual(labels(filterEntries(all, "   ")), ["Alpha", "Beta"]);
});

test("matching ignores case and reads the label and the id", () => {
  const all = [entry("sec-one", "First"), entry("x", "Second")];
  assert.deepEqual(labels(filterEntries(all, "SEC-ONE")), ["First"]);
  assert.deepEqual(labels(filterEntries(all, "second")), ["Second"]);
  assert.deepEqual(labels(filterEntries(all, "ond")), ["Second"]);
});

test("an id-only prefix and an id-only substring both match", () => {
  const all = [entry("alpha-1", "One"), entry("zz-alpha", "Two"), entry("other", "Three")];
  assert.deepEqual(labels(filterEntries(all, "alpha")), ["One", "Two"]);
});

test("prefix matches come before substring matches, each in the order given", () => {
  const all = [entry("p", "Inside zzq"), entry("q", "zzq start"), entry("r", "Also zzq inside"), entry("s", "zzq second")];
  assert.deepEqual(labels(filterEntries(all, "zzq")), ["zzq start", "zzq second", "Inside zzq", "Also zzq inside"]);
});

test("a query that matches nothing returns nothing", () => {
  assert.deepEqual(filterEntries([entry("a", "Alpha")], "zzz"), []);
  assert.deepEqual(filterEntries([], "a"), []);
  assert.deepEqual(filterEntries([], ""), []);
});

test("at most 50 entries come back, with or without a query", () => {
  for (const count of [0, 50, 51]) {
    const expected = Math.min(count, 50);
    assert.equal(filterEntries(many(count), "").length, expected);
    assert.equal(filterEntries(many(count), "entry").length, expected);
  }
});

test("the cap applies after prefix-first ordering", () => {
  const inside = Array.from({ length: 50 }, (_, i) => entry(`i${String(i)}`, `has zzq ${String(i)}`));
  const prefix = entry("late", "zzq late");
  const shown = filterEntries([...inside, prefix], "zzq");
  assert.equal(shown.length, 50);
  assert.equal(shown[0], prefix);
  assert.equal(shown.at(-1)?.label, "has zzq 48");
});

const recordEntry = (id: string, label: string): Entry => ({ ...entry(id, label), group: RECORD_GROUP });

test("an open limited to the record group lists only its entries, filtered by the query", () => {
  const all = [entry("cmd.theme", "Cycle the theme"), recordEntry("c-1", "C-1 Theme rules"), recordEntry("c-2", "C-2 Keys")];
  assert.deepEqual(labels(filterEntries(all, "", RECORD_GROUP)), ["C-1 Theme rules", "C-2 Keys"]);
  assert.deepEqual(labels(filterEntries(all, "theme", RECORD_GROUP)), ["C-1 Theme rules"]);
  assert.deepEqual(labels(filterEntries(all, "theme")), ["Cycle the theme", "C-1 Theme rules"]);
});

test("a registered command is listed as a Command and is replaced by the same id", () => {
  const ran: string[] = [];
  const drop = registerPaletteCommand("cmd.mode", "Comment mode", () => ran.push("first"));
  registerPaletteCommand("cmd.mode", "Comment mode on", () => ran.push("second"));
  const found = registeredCommands().filter((command) => command.id === "cmd.mode");
  assert.equal(found.length, 1);
  assert.equal(found.at(0)?.label, "Comment mode on");
  assert.equal(found.at(0)?.kind, "Command");
  found.at(0)?.run();
  assert.deepEqual(ran, ["second"]);
  drop();
  assert.equal(registeredCommands().some((command) => command.id === "cmd.mode"), true, "the dropped one was replaced, so its drop leaves the newer one");
});

test("dropping a registered command removes it", () => {
  const drop = registerPaletteCommand("cmd.once", "Once", () => undefined);
  assert.equal(registeredCommands().some((command) => command.id === "cmd.once"), true);
  drop();
  assert.equal(registeredCommands().some((command) => command.id === "cmd.once"), false);
});
