import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { clampSpot, placeBeside } from "./place.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

const view = { width: 1000, height: 600 };
const size = { width: 300, height: 200 };

test("opens below the anchor, aligned to its left edge", () => {
  assert.deepEqual(placeBeside({ left: 100, top: 100, width: 20, height: 20 }, size, view), { left: 100, top: 128 });
});

test("flips above when below does not fit", () => {
  assert.deepEqual(placeBeside({ left: 100, top: 500, width: 20, height: 20 }, size, view), { left: 100, top: 292 });
});

test("clamps to the right edge and to the view when neither side fits", () => {
  assert.deepEqual(placeBeside({ left: 900, top: 250, width: 20, height: 20 }, size, view), { left: 692, top: 278 });
  assert.deepEqual(clampSpot({ left: -50, top: 900 }, size, view), { left: 8, top: 392 });
  assert.deepEqual(clampSpot({ left: 0, top: 0 }, { width: 2000, height: 2000 }, view), { left: 8, top: 8 });
});
