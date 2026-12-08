import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

import { createUlid, ulid } from "./ulid.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

const SHAPE = /^[0-9A-HJKMNP-TV-Z]{26}$/;

const zeros = (bytes: Uint8Array): void => {
  bytes.fill(0);
};

test("a ULID is 26 Crockford base32 characters", () => {
  for (let i = 0; i < 50; i++) assert.match(ulid(), SHAPE);
});

test("the timestamp fills the first ten characters", () => {
  const next = createUlid(() => 0, zeros);
  assert.equal(next(), "0".repeat(26));
  const later = createUlid(() => 31, zeros);
  assert.equal(later(), `${"0".repeat(9)}Z${"0".repeat(16)}`);
});

test("ids sort by the clock", () => {
  let now = 1_700_000_000_000;
  const next = createUlid(() => now, zeros);
  const ids: string[] = [];
  for (let i = 0; i < 5; i++) {
    ids.push(next());
    now += 1;
  }
  assert.deepEqual(ids, [...ids].sort());
  assert.equal(new Set(ids).size, ids.length);
});

test("ids within one millisecond are strictly increasing", () => {
  const next = createUlid(() => 5, (bytes) => crypto.getRandomValues(bytes));
  const ids = Array.from({ length: 200 }, () => next());
  for (let i = 1; i < ids.length; i++) assert.ok((ids[i] ?? "") > (ids[i - 1] ?? ""));
});

test("the increment carries across digits", () => {
  const next = createUlid(() => 9, (bytes) => {
    bytes.fill(0);
    bytes[bytes.length - 1] = 31;
  });
  const first = next();
  const second = next();
  assert.ok(first.endsWith("0000000000000Z"));
  assert.ok(second.endsWith("00000000000010"));
});

test("a clock that steps back never produces a smaller id", () => {
  let now = 100;
  const next = createUlid(() => now, zeros);
  const a = next();
  now = 50;
  const b = next();
  assert.ok(b > a);
});

test("an exhausted millisecond throws instead of repeating an id", () => {
  const next = createUlid(() => 1, (bytes) => {
    bytes.fill(31);
  });
  next();
  assert.throws(() => next(), /exhausted/);
});
