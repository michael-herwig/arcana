import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

import { createBus, parseFrame, type Ack, type Busy, type ServerEvent } from "./socket.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

const SHAPE = /^[0-9A-HJKMNP-TV-Z]{26}$/;

function control(): Busy & { busy: string | undefined } {
  const el = {
    busy: undefined as string | undefined,
    setAttribute(name: string, value: string): void {
      if (name === "aria-busy") el.busy = value;
    },
    removeAttribute(name: string): void {
      if (name === "aria-busy") el.busy = undefined;
    },
  };
  return el;
}

function setup(accept = true) {
  const sent: unknown[] = [];
  const bus = createBus();
  bus.attach((frame) => {
    sent.push(JSON.parse(frame));
    return accept;
  });
  return { bus, sent };
}

test("send returns a ULID and writes the client envelope", () => {
  const { bus, sent } = setup();
  const id = bus.send("press", { path: "a.md", control: "go" });
  assert.match(id, SHAPE);
  assert.deepEqual(sent, [
    { schema_version: 1, id, type: "press", data: { path: "a.md", control: "go" } },
  ]);
});

test("the control is busy until its ack arrives", () => {
  const { bus } = setup();
  const el = control();
  const id = bus.send("press", {}, el);
  assert.equal(el.busy, "true");
  bus.receive(JSON.stringify({ type: "ack", re: id, ok: true, outcome: "applied" }));
  assert.equal(el.busy, undefined);
});

test("an ack reaches the listener of its id with the narrowed outcome", () => {
  const { bus } = setup();
  const id = bus.send("choose", {});
  const other = bus.send("choose", {});
  const seen: Ack[] = [];
  const unrelated: Ack[] = [];
  bus.onAck(id, (ack) => seen.push(ack));
  bus.onAck(other, (ack) => unrelated.push(ack));
  bus.receive(
    JSON.stringify({
      schema_version: 1,
      type: "ack",
      re: id,
      ok: false,
      outcome: "not_applied",
      error: { class: "policy", retryable: false, message: "no", extra: 1 },
      surprise: true,
    }),
  );
  assert.deepEqual(seen, [
    {
      re: id,
      ok: false,
      outcome: "not_applied",
      error: { class: "policy", retryable: false, message: "no" },
    },
  ]);
  assert.deepEqual(unrelated, []);
});

test("an ack fires its listener once", () => {
  const { bus } = setup();
  const id = bus.send("press", {});
  let calls = 0;
  bus.onAck(id, () => calls++);
  const frame = JSON.stringify({ type: "ack", re: id, ok: true, outcome: "applied" });
  bus.receive(frame);
  bus.receive(frame);
  assert.equal(calls, 1);
});

test("an ack for an id sent by an earlier page still reaches onAck", () => {
  const { bus } = setup();
  const seen: string[] = [];
  bus.onAck("01HZZZZZZZZZZZZZZZZZZZZZZZ", (ack) => seen.push(ack.outcome));
  bus.receive(
    JSON.stringify({
      type: "ack",
      re: "01HZZZZZZZZZZZZZZZZZZZZZZZ",
      ok: true,
      outcome: "unknown",
    }),
  );
  assert.deepEqual(seen, ["unknown"]);
});

test("an error hint is kept when it is text", () => {
  const frame = (hint: unknown): string =>
    JSON.stringify({ type: "ack", re: "a", ok: false, outcome: "not_applied", error: { class: "conflict", retryable: false, message: "m", hint } });
  const ack = (hint: unknown): unknown => {
    const parsed = parseFrame(frame(hint));
    return parsed.kind === "ack" ? parsed.ack.error : undefined;
  };
  assert.deepEqual(ack("Reload the record."), { class: "conflict", retryable: false, message: "m", hint: "Reload the record." });
  assert.deepEqual(ack(5), { class: "conflict", retryable: false, message: "m" });
});

test("a malformed error object is dropped, the ack is kept", () => {
  const { bus } = setup();
  const id = bus.send("press", {});
  const seen: Ack[] = [];
  bus.onAck(id, (ack) => seen.push(ack));
  bus.receive(
    JSON.stringify({
      type: "ack",
      re: id,
      ok: false,
      outcome: "not_applied",
      error: { class: 7, retryable: "yes" },
    }),
  );
  assert.equal(seen.length, 1);
  assert.equal(seen[0]?.error, undefined);
});

test("events reach the listeners of their type only", () => {
  const { bus } = setup();
  const notices: ServerEvent[] = [];
  const sessions: ServerEvent[] = [];
  bus.onEvent("notice", (e) => notices.push(e));
  bus.onEvent("session", (e) => sessions.push(e));
  bus.receive(
    JSON.stringify({ schema_version: 1, seq: 4, type: "notice", data: { message: "hi" }, x: 1 }),
  );
  assert.deepEqual(notices, [{ seq: 4, type: "notice", data: { message: "hi" } }]);
  assert.deepEqual(sessions, []);
});

test("an unsubscribed listener stops receiving", () => {
  const { bus } = setup();
  let calls = 0;
  const stop = bus.onEvent("notice", () => calls++);
  const frame = JSON.stringify({ seq: 1, type: "notice", data: {} });
  bus.receive(frame);
  stop();
  bus.receive(frame);
  assert.equal(calls, 1);
});

test("unknown event types are ignored", () => {
  const { bus } = setup();
  assert.doesNotThrow(() => {
    bus.receive(JSON.stringify({ seq: 2, type: "from.the.future", data: { a: 1 } }));
  });
});

test("malformed frames are ignored", () => {
  const { bus } = setup();
  let calls = 0;
  bus.onEvent("notice", () => calls++);
  for (const raw of [
    "not json",
    "null",
    "[]",
    "7",
    JSON.stringify({ seq: 1 }),
    JSON.stringify({ seq: "1", type: "notice" }),
    JSON.stringify({ seq: 1, type: 5 }),
    JSON.stringify({ type: "ack", re: 5, ok: true, outcome: "applied" }),
    JSON.stringify({ type: "ack", re: "x", ok: "yes", outcome: "applied" }),
    JSON.stringify({ type: "ack", re: "x", ok: true, outcome: "maybe" }),
  ]) {
    assert.doesNotThrow(() => {
      bus.receive(raw);
    });
  }
  assert.equal(calls, 0);
});

test("parseFrame tells acks from events and rejects the rest", () => {
  assert.equal(parseFrame("{").kind, "ignored");
  assert.equal(parseFrame(JSON.stringify({ seq: 1, type: "welcome", data: {} })).kind, "event");
  assert.equal(
    parseFrame(JSON.stringify({ type: "ack", re: "a", ok: true, outcome: "applied" })).kind,
    "ack",
  );
});

test("a throwing listener does not stop the others", () => {
  const { bus } = setup();
  const seen: string[] = [];
  const log = console.error;
  console.error = () => undefined;
  try {
    bus.onEvent("notice", () => {
      throw new Error("boom");
    });
    bus.onEvent("notice", (e) => seen.push(e.type));
    bus.receive(JSON.stringify({ seq: 1, type: "notice", data: {} }));
  } finally {
    console.error = log;
  }
  assert.deepEqual(seen, ["notice"]);
});

test("with no open link the action is not applied and the control is released", async () => {
  const { bus, sent } = setup(false);
  const el = control();
  const id = bus.send("press", {}, el);
  const seen: Ack[] = [];
  bus.onAck(id, (ack) => seen.push(ack));
  await Promise.resolve();
  assert.equal(sent.length, 1);
  assert.equal(el.busy, undefined);
  const [ack] = seen;
  assert.ok(ack);
  assert.equal(ack.outcome, "not_applied");
  assert.equal(ack.error?.retryable, true);
});

test("with no link attached at all the action is not applied", async () => {
  const bus = createBus();
  const id = bus.send("press", {});
  const seen: Ack[] = [];
  bus.onAck(id, (ack) => seen.push(ack));
  await Promise.resolve();
  assert.equal(seen[0]?.outcome, "not_applied");
});

test("pendingIds lists actions that are still waiting for an ack", () => {
  const { bus } = setup();
  const a = bus.send("press", {});
  const b = bus.send("press", {});
  bus.receive(JSON.stringify({ type: "ack", re: a, ok: true, outcome: "applied" }));
  assert.deepEqual(bus.pendingIds(), [b]);
});
