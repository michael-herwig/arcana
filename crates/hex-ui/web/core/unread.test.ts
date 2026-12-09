import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { badgeLabel, idsOfPane, seenOnArrival, unreadIds, withAgent, withState } from "./unread.ts";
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

// The inbox holds only human input; the agent's side arrives as state changes and thread messages.
const arrive = (seen: Record<string, string>, id: string, state: string, thread: string, map: Map<string, Signal>) => {
  const next = withState(map.get(id), state, thread);
  const marked = seenOnArrival(map.get(id), seen, id, next);
  map.set(id, next);
  return marked;
};

test("the human's own new comment is not unread", () => {
  const map = new Map<string, Signal>();
  assert.deepEqual(unreadIds(map, arrive({}, "n", "pending", "t9", map)), []);
});

test("the human's own reply is not unread", () => {
  const map = new Map<string, Signal>([["a", { thread: "t1", sig: "acknowledged/c9" }]]);
  const seen = arrive({ a: "acknowledged/c9" }, "r", "pending", "t1", map);
  assert.deepEqual(unreadIds(map, seen), []);
});

test("an agent reply is unread, also on the human's own item", () => {
  const map = new Map<string, Signal>([["n", { thread: "t9", sig: "pending/" }]]);
  const seen = { n: "pending/" };
  map.set("n", withAgent(map.get("n") as Signal, "c10"));
  assert.deepEqual(unreadIds(map, seen), ["n"]);
});

test("an agent's state change on a seen item is unread", () => {
  const map = new Map<string, Signal>([["n", { thread: "t9", sig: "pending/" }]]);
  const seen = arrive({ n: "pending/" }, "n", "acknowledged", "", map);
  assert.deepEqual(unreadIds(map, seen), ["n"]);
});

test("an item the page learns from the server list, with no seen mark, is unread", () => {
  assert.deepEqual(unreadIds(new Map([["q", { thread: "", sig: "open/" }]]), {}), ["q"]);
});
