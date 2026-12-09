import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { badgeLabel, idsOfPane, unreadIds, withState } from "./unread.ts";
import type { Signal } from "./unread.ts";

const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

const signals = new Map<string, Signal>([
  ["a", { thread: "t1", sig: "acknowledged/c9" }],
  ["b", { thread: "t1", sig: "pending/" }],
  ["c", { thread: "", sig: "pending/" }],
]);

test("an item never opened is unread", () => {
  assert.deepEqual(unreadIds(signals, {}), ["a", "b", "c"]);
});

test("a seen signature reads; a new one unreads", () => {
  assert.deepEqual(unreadIds(signals, { a: "acknowledged/c9", b: "pending/", c: "open/" }), ["c"]);
  assert.deepEqual(unreadIds(signals, { a: "acknowledged/c8", b: "pending/", c: "pending/" }), ["a"]);
});

test("a pane is an item id or a thread", () => {
  assert.deepEqual(idsOfPane(signals, "t1"), ["a", "b"]);
  assert.deepEqual(idsOfPane(signals, "c"), ["c"]);
});

test("a state event keeps the agent part and the thread", () => {
  assert.deepEqual(withState({ thread: "t1", sig: "pending/c9" }, "acknowledged", ""), { thread: "t1", sig: "acknowledged/c9" });
  assert.deepEqual(withState(undefined, "pending", "t2"), { thread: "t2", sig: "pending/" });
});

test("the badge name carries the count", () => {
  assert.equal(badgeLabel(0), "");
  assert.equal(badgeLabel(3), ", 3 unread");
});
