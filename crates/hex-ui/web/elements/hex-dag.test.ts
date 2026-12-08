import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

import { edgeKind } from "./edge-kind.ts";
import type { EdgeKind } from "./edge-kind.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

const STATES = ["pending", "active", "merged", "done", "failed", "parked", undefined] as const;

function expected(from: string | undefined, to: string | undefined): EdgeKind {
  if (from === "failed") return "block";
  if (from !== "merged" && from !== "done") return "wait";
  if (to === "active") return "feed";
  if (to === "pending" || to === "parked") return "wait";
  return "done";
}

test("a failed source blocks whatever the target is", () => {
  for (const to of STATES) assert.equal(edgeKind("failed", to), "block");
});

test("a source that is not merged waits", () => {
  for (const from of ["pending", "active", "parked", undefined]) {
    for (const to of STATES) assert.equal(edgeKind(from, to), "wait", `${String(from)} to ${String(to)}`);
  }
});

test("a merged source feeds an active target and waits for a pending or parked one", () => {
  for (const from of ["merged", "done"]) {
    assert.equal(edgeKind(from, "active"), "feed");
    assert.equal(edgeKind(from, "pending"), "wait");
    assert.equal(edgeKind(from, "parked"), "wait");
    for (const to of ["merged", "done", "failed", undefined]) assert.equal(edgeKind(from, to), "done");
  }
});

test("every pair of states agrees with the contract's rule", () => {
  for (const from of STATES) {
    for (const to of STATES) assert.equal(edgeKind(from, to), expected(from, to), `${String(from)} to ${String(to)}`);
  }
});
