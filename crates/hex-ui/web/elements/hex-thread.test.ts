import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

// The element module extends HTMLElement at load; node has none, and only the pure reading is under test.
Reflect.set(globalThis, "HTMLElement", Object);
const { newThreadOf } = await import("./hex-thread.ts");

const root = {
  id: "c1",
  thread: "t1",
  kind: "comment",
  author: "human",
  body: "Why?",
  anchor: { quote: { exact: "every record", prefix: "", suffix: "" } },
  anchor_state: "fuzzy",
};

test("a root comment opens a thread numbered after the existing ones", () => {
  assert.deepEqual(newThreadOf(root, 2), { id: "t1", number: "3", quote: "every record", anchor: "fuzzy" });
});

test("a reply opens no thread", () => {
  assert.equal(newThreadOf({ ...root, kind: "reply", anchor: null }, 0), null);
});

test("a missing or unknown anchor state reads as anchored, a missing quote as empty", () => {
  assert.deepEqual(newThreadOf({ ...root, anchor: null, anchor_state: "lost" }, 0), {
    id: "t1",
    number: "1",
    quote: "",
    anchor: "anchored",
  });
});

test("an event without a thread id opens nothing", () => {
  assert.equal(newThreadOf({ kind: "comment" }, 0), null);
  assert.equal(newThreadOf("comment", 0), null);
});
