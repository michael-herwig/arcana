import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { successor } from "./successor.ts";

const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

test("successor takes the next row, else the previous, else none", () => {
  assert.equal(successor(3, 0), 1);
  assert.equal(successor(3, 2), 1);
  assert.equal(successor(1, 0), undefined);
  assert.equal(successor(3, -1), undefined);
  assert.equal(successor(3, 3), undefined);
});
