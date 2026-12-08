import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { elapsedText } from "./agent-board.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

test("elapsedText counts seconds, minutes and hours", () => {
  assert.equal(elapsedText(-5), "0s");
  assert.equal(elapsedText(4999), "4s");
  assert.equal(elapsedText(125_000), "2m 05s");
  assert.equal(elapsedText(3_780_000), "1h 03m");
});
