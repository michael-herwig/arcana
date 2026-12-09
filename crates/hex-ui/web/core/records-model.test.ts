import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import {
  active,
  apply,
  applyDecision,
  coalesce,
  emptyModel,
  homeLabel,
  notice,
  parseChange,
  ribbonText,
  seed,
  waiting,
  waitingNote,
} from "./records-model.ts";

const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

const SEED = JSON.stringify({
  recs: [
    [".agents/plans/p.md", "plan", "Plan P", "executing", 0, "2026-12-08T10:00:00Z", 1],
    [".agents/discussions/d.md", "discussion", "Disc D", "parked", 2, "2026-12-08T11:00:00Z", 0],
  ],
  decisions: [["d1", ".agents/adrs/a.md"]],
});

function seeded() {
  const model = emptyModel();
  seed(model, SEED);
  return model;
}

test("the seed fills the records and the waiting decisions", () => {
  const model = seeded();
  assert.equal(model.recs.size, 2);
  assert.deepEqual(active(model).map((r) => r.title), ["Plan P"]);
  assert.deepEqual(waiting(model).map((w) => [w.path, w.open, w.decisions]), [
    [".agents/discussions/d.md", 2, 0],
    [".agents/adrs/a.md", 0, 1],
  ]);
});

test("an unreadable seed leaves the model empty", () => {
  const model = emptyModel();
  seed(model, "{nope");
  assert.equal(model.recs.size, 0);
});

test("a change moves a record into and out of the lists", () => {
  const model = seeded();
  const change = parseChange({
    change: "changed",
    path: ".agents/plans/p.md",
    kind: "plan",
    title: "Plan P",
    state: "done",
    prev_state: "executing",
    open: 0,
    active: false,
    updated: "2026-12-08T12:00:00Z",
  });
  assert.ok(change);
  apply(model, change);
  assert.equal(active(model).length, 0);
  apply(model, { ...change, change: "removed", path: ".agents/discussions/d.md" });
  assert.equal(waiting(model).length, 1);
});

test("a decision item waits while pending or handed off and leaves when answered or withdrawn", () => {
  const model = emptyModel();
  assert.equal(applyDecision(model, { id: "x", kind: "decision_answer", state: "pending", record: "r.md" }), true);
  assert.equal(applyDecision(model, { id: "x", kind: "decision_answer", state: "handed_off", record: "r.md" }), false);
  assert.equal(waiting(model).length, 1);
  assert.equal(applyDecision(model, { id: "x", kind: "decision_answer", state: "acknowledged", record: "r.md" }), true);
  assert.equal(waiting(model).length, 0);
  assert.equal(applyDecision(model, { id: "c", kind: "comment", state: "pending", record: "r.md" }), false);
});

test("a created record and a state move earn a notice, a plain edit none", () => {
  const base = { path: "a/b c.md", kind: "adr", title: "Use X", state: "proposed", open: 0, active: false, updated: "" };
  assert.deepEqual(notice({ ...base, change: "created" }), { message: "New ADR: Use X", href: "/r/a/b%20c.md" });
  assert.deepEqual(notice({ ...base, change: "created", title: "ADR: Use X" })?.message, "New ADR: Use X");
  assert.equal(notice({ ...base, change: "changed" }), undefined);
  assert.equal(
    notice({ ...base, kind: "plan", title: "P", state: "review", prevState: "executing", change: "changed" })?.message,
    "Plan P: executing → review",
  );
  assert.equal(notice({ ...base, change: "removed" }), undefined);
});

test("more than three notices become one summary", () => {
  const one = { message: "m", href: "/r/x" };
  assert.equal(coalesce([one, one, one]).length, 3);
  assert.deepEqual(coalesce([one, one, one, one, one]), [{ message: "5 records changed", href: "/records" }]);
});

test("the words of the badge, the ribbon and the waiting note", () => {
  assert.equal(homeLabel(0), "");
  assert.equal(homeLabel(2), ", 2 waiting");
  const recs = active(seeded());
  assert.equal(ribbonText(recs, false), "1 active: Plan P");
  assert.equal(ribbonText(recs, true), "1 active");
  assert.equal(ribbonText([], false), "");
  assert.equal(waitingNote(2, 1), "2 to clarify, 1 decision");
});
