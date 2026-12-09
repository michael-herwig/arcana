import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { durationText, elapsedText, plainTime, toolClass } from "./agent-board.ts";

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

test("durationText shows milliseconds under a second", () => {
  assert.equal(durationText(420), "420ms");
  assert.equal(durationText(1500), "1s");
  assert.equal(durationText(65000), "1m 05s");
});

test("toolClass groups tools as the server does", () => {
  assert.equal(toolClass("Bash"), "shell");
  assert.equal(toolClass("Edit"), "write");
  assert.equal(toolClass("Grep"), "read");
  assert.equal(toolClass("mcp__hex__tool"), "mcp");
  assert.equal(toolClass("Agent"), "agent");
  assert.equal(toolClass("WebFetch"), "other");
});

test("plainTime keeps the minute and names UTC", () => {
  assert.equal(plainTime("2026-12-08T10:20:30Z"), "2026-12-08 10:20 UTC");
  assert.equal(plainTime("soon"), "soon");
});
