import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

// The element modules extend HTMLElement at load; node has none, and only the pure reading is under test.
Reflect.set(globalThis, "HTMLElement", Object);
const { commentData } = await import("./comment-target.ts");

type Attrs = Record<string, string>;
interface Fake {
  id: string;
  getAttribute: (name: string) => string | null;
  closest: (selector: string) => Fake | null;
  parentElement: null;
}

const fake = (attrs: Attrs, near: Record<string, Fake> = {}): Fake => ({
  id: attrs["id"] ?? "",
  getAttribute: (name) => attrs[name] ?? null,
  closest: (selector) => near[selector] ?? null,
  parentElement: null,
});

// A page whose `data-topic` elements are `topics`, at the records overview.
function onPage(topics: Attrs[]): void {
  Reflect.set(globalThis, "location", { pathname: "/records", search: "" });
  Reflect.set(globalThis, "document", {
    querySelectorAll: () => topics.map((attrs) => fake(attrs)),
  });
}

const record = fake({ "data-path": "records/a.md" });
const data = (el: Fake): Record<string, unknown> | undefined => commentData(el as unknown as Element, "Why?");

test("a row of the records overview names its record's top and leaves the revision to the server", () => {
  onPage([]);
  const row = fake({ id: "rec-plan-a", "data-c": "" }, { "[data-path]": record });
  assert.deepEqual(
    { block: data(row)?.["block"], part: data(row)?.["part"], rev: data(row)?.["rev"] },
    { block: "record-top", part: "record-top", rev: "" },
  );
});

test("a part inside a record page with no block or revision is refused", () => {
  onPage([]);
  const inPage = fake({ "data-topic": "record" });
  const part = fake({ id: "x", "data-c": "" }, { "[data-path]": record, "[data-topic]": inPage });
  assert.equal(data(part), undefined);
});

test("a part in a block of a subscribed record sends its block, revision and key", () => {
  onPage([{ "data-topic": "record", "data-key": "records/a.md", "data-rev": "r7" }]);
  const block = fake({ "data-block": "b1" });
  const part = fake({ id: "x", "data-c": "" }, { "[data-path]": record, "[data-block]": block, "[data-topic]": fake({}) });
  assert.deepEqual(
    { block: data(part)?.["block"], part: data(part)?.["part"], rev: data(part)?.["rev"] },
    { block: "b1", part: "x", rev: "r7" },
  );
});
