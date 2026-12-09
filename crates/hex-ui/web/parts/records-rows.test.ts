import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { countText, firstDir, matches, sortRows, type Row } from "./records-rows.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

const row = (over: Partial<Row>): Row => ({ type: "plan", title: "T", path: "p", state: "", open: "", updated: "", ...over });

test("matches filters by title or path and by type", () => {
  const r = row({ title: "Console Home", path: ".agents/plans/x.md" });
  assert.ok(matches(r, "", new Set()));
  assert.ok(matches(r, " home ", new Set()));
  assert.ok(matches(r, "PLANS/X", new Set()));
  assert.ok(!matches(r, "nope", new Set()));
  assert.ok(matches(r, "", new Set(["plan", "adr"])));
  assert.ok(!matches(r, "", new Set(["adr"])));
});

test("sortRows sorts by key, keeps empty values last, and breaks ties by path", () => {
  const rows = [row({ path: "b", updated: "2026-01-01" }), row({ path: "a", updated: "" }), row({ path: "c", updated: "2026-02-01" })];
  assert.deepEqual(sortRows(rows, "updated", "descending").map((r) => r.path), ["c", "b", "a"]);
  assert.deepEqual(sortRows(rows, "updated", "ascending").map((r) => r.path), ["b", "c", "a"]);
  const nums = [row({ path: "a", open: "10" }), row({ path: "b", open: "2" })];
  assert.deepEqual(sortRows(nums, "open", "ascending").map((r) => r.path), ["b", "a"]);
});

test("countText and firstDir", () => {
  assert.equal(countText(12, 87), "12 of 87 records");
  assert.equal(countText(1, 1), "1 record");
  assert.equal(countText(3, 3), "3 records");
  assert.equal(firstDir("updated"), "descending");
  assert.equal(firstDir("title"), "ascending");
});
