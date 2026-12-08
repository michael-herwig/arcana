import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

import { MISSING, nearestHeading } from "./anchor.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

const HEADINGS = ["plan", "decision-outcome", "decision-drivers", "more-information"];

test("the heading sharing the most leading words is the nearest", () => {
  assert.equal(nearestHeading("decision-outcome-removed", HEADINGS), "decision-outcome");
  assert.equal(nearestHeading("decision-gone", HEADINGS), "decision-outcome");
  assert.equal(nearestHeading("more-information-x", HEADINGS), "more-information");
});

test("an id sharing no word with a heading has no nearest one", () => {
  assert.equal(nearestHeading("removed-since-the-link-was-made", HEADINGS), undefined);
  assert.equal(nearestHeading("anything", []), undefined);
});

test("the notice is the sentence the contract names", () => {
  assert.match(MISSING, /^This item changed since the link was made\.$/);
});
