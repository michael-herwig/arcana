import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

import { installMorph } from "./morph.ts";
import type { Bus } from "./socket.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

type Handler = (event: { data: unknown }) => void;

// A bus that only keeps the handlers, and a page that holds one record root with no blocks.
function page(path: string): { snapshot: (data: unknown) => void; writes: string[] } {
  const handlers = new Map<string, Handler>();
  const writes: string[] = [];
  const root = {
    getAttribute: (name: string) => (name === "data-key" ? path : null),
    setAttribute: (name: string, value: string) => writes.push(`${name}=${value}`),
    querySelector: () => null,
    querySelectorAll: () => [],
    lastElementChild: null,
  };
  Reflect.set(globalThis, "document", {
    addEventListener: () => undefined,
    querySelectorAll: () => [root],
    activeElement: null,
  });
  installMorph({ bus: { onEvent: (type: string, handler: Handler) => handlers.set(type, handler) } as unknown as Bus });
  return { snapshot: (data) => handlers.get("snapshot")?.({ data }), writes };
}

const state = { path: "records/a.md", rev: "r2", order: [], blocks: [] };

test("a record snapshot that carries state is applied like record.changed", () => {
  const { snapshot, writes } = page("records/a.md");
  snapshot({ topic: "record", key: "records/a.md", rev: "r2", state });
  assert.deepEqual(writes, ["data-rev=r2"]);
});

test("a snapshot with no state, or of another topic, changes nothing", () => {
  const { snapshot, writes } = page("records/a.md");
  snapshot({ topic: "record", key: "records/a.md", rev: "r2", unchanged: true });
  snapshot({ topic: "inbox", key: "", rev: "r2", state });
  assert.deepEqual(writes, []);
});

test("a snapshot of a record the page does not show changes nothing", () => {
  const { snapshot, writes } = page("records/b.md");
  snapshot({ topic: "record", key: "records/a.md", rev: "r2", state });
  assert.deepEqual(writes, []);
});
