import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

// The element modules extend HTMLElement at load; node has none, and only the pure reading is under test.
Reflect.set(globalThis, "HTMLElement", Object);
const { commentData, recordOf } = await import("./comment-target.ts");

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

test("a part of a record page outside any block, its title, names the record's top", () => {
  onPage([{ "data-topic": "record", "data-key": "records/a.md", "data-rev": "r7" }]);
  const title = fake({ id: "record-top", "data-c": "" }, { "[data-path]": record });
  assert.deepEqual(
    { block: data(title)?.["block"], part: data(title)?.["part"], rev: data(title)?.["rev"] },
    { block: "record-top", part: "record-top", rev: "" },
  );
});

test("a part in a block of a page that does not follow its record names the record's top", () => {
  onPage([]);
  const block = fake({ "data-block": "b1" }, { "[data-path]": record });
  const part = fake({ id: "x", "data-c": "" }, { "[data-block]": block });
  assert.deepEqual(
    { block: data(part)?.["block"], part: data(part)?.["part"], rev: data(part)?.["rev"] },
    { block: "record-top", part: "record-top", rev: "" },
  );
});

test("a part with no record around it, such as an inbox row, cannot take a comment", () => {
  onPage([]);
  const row = fake({ id: "inbox-row-1", "data-c": "" });
  assert.equal(recordOf(row as unknown as Element), undefined);
  assert.equal(data(row), undefined);
});

test("a part inside a block takes the record of the block, not of a row it holds", () => {
  onPage([{ "data-topic": "record", "data-key": "records/a.md", "data-rev": "r7" }]);
  const other = fake({ "data-path": "records/other.md" });
  const block = fake({ "data-block": "b1" }, { "[data-path]": record });
  const row = fake({ id: "rec-x", "data-c": "" }, { "[data-path]": other, "[data-block]": block });
  assert.deepEqual(recordOf(row as unknown as Element), { path: "records/a.md", block: "b1" });
});

test("a part in a block of a subscribed record sends its block, revision and key", () => {
  onPage([{ "data-topic": "record", "data-key": "records/a.md", "data-rev": "r7" }]);
  const block = fake({ "data-block": "b1" }, { "[data-path]": record });
  const part = fake({ id: "x", "data-c": "" }, { "[data-block]": block });
  assert.deepEqual(
    { block: data(part)?.["block"], part: data(part)?.["part"], rev: data(part)?.["rev"] },
    { block: "b1", part: "x", rev: "r7" },
  );
});
