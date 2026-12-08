import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { nextDelay, relativeTime } from "./reltime.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

const NOW = Date.UTC(2026, 11, 8, 12, 0, 0);

for (const [name, ageSeconds, want] of [
  ["zero is now", 0, "now"],
  ["seconds", 5, "5 seconds ago"],
  ["one minute", 61, "1 minute ago"],
  ["hours", 3 * 3600 + 10, "3 hours ago"],
  ["yesterday", 86_400, "yesterday"],
  ["days", 5 * 86_400, "5 days ago"],
  ["months", 70 * 86_400, "2 months ago"],
  ["years", 800 * 86_400, "2 years ago"],
  ["the future clamps to now", -30, "now"],
] as const) {
  test(`relativeTime: ${name}`, () => {
    assert.equal(relativeTime(NOW - ageSeconds * 1000, NOW), want);
  });
}

test("nextDelay grows with age", () => {
  assert.deepEqual([10, 120, 7200, 200_000].map((s) => nextDelay(s * 1000)), [5000, 30_000, 300_000, 3_600_000]);
});
