import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

import { createBus } from "./socket.ts";
import {
  SETTLE_MS,
  SUBPROTOCOL,
  startConnection,
  type Clock,
  type Connect,
  type ConnectionState,
  type LinkHandlers,
} from "./connection.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

interface FakeLink {
  url: string;
  protocol: string;
  handlers: LinkHandlers;
  written: unknown[];
  open: boolean;
  closed: number;
}

function fakeSockets() {
  const links: FakeLink[] = [];
  const connect: Connect = (url, protocol, handlers) => {
    const entry: FakeLink = { url, protocol, handlers, written: [], open: false, closed: 0 };
    links.push(entry);
    return {
      send(frame) {
        if (!entry.open) return false;
        entry.written.push(JSON.parse(frame));
        return true;
      },
      close() {
        entry.closed++;
      },
    };
  };
  return {
    links,
    connect,
    last(): FakeLink {
      const link = links.at(-1);
      assert.ok(link, "no socket was opened");
      return link;
    },
  };
}

function fakeClock() {
  let now = 0;
  let next = 1;
  const timers = new Map<number, { at: number; run: () => void }>();
  const delays: number[] = [];
  const clock: Clock = {
    setTimeout(run, ms) {
      const id = next++;
      delays.push(ms);
      timers.set(id, { at: now + ms, run });
      return id;
    },
    clearTimeout(handle) {
      timers.delete(handle as number);
    },
  };
  return {
    clock,
    delays,
    active: () => timers.size,
    advance(ms: number) {
      const end = now + ms;
      for (;;) {
        const due = [...timers.entries()]
          .filter(([, timer]) => timer.at <= end)
          .sort((a, b) => a[1].at - b[1].at)[0];
        if (due === undefined) break;
        timers.delete(due[0]);
        now = due[1].at;
        due[1].run();
      }
      now = end;
    },
  };
}

const URL_WS = "ws://127.0.0.1:1/ws/v1";

function setup(
  overrides: {
    random?: () => number;
    subscriptions?: () => { topic: string; key: string | undefined; rev: string | undefined }[];
  } = {},
) {
  const sockets = fakeSockets();
  const time = fakeClock();
  const bus = createBus();
  const said: string[] = [];
  const states: ConnectionState[] = [];
  const reasons: (string | undefined)[] = [];
  const connection = startConnection(URL_WS, {
    connect: sockets.connect,
    bus,
    clock: time.clock,
    random: overrides.random ?? (() => 0.5),
    announce: (message) => said.push(message),
    onState: (state, reason) => {
      states.push(state);
      reasons.push(reason);
    },
    subscriptions:
      overrides.subscriptions ??
      (() => [{ topic: "record", key: "records/a.md", rev: "r1" }]),
  });
  assert.ok(connection);
  return { sockets, time, bus, said, states, reasons, connection };
}

type Fixture = ReturnType<typeof setup>;

function deliver(link: FakeLink, seq: number, type: string, data: unknown = {}): void {
  link.handlers.message(JSON.stringify({ schema_version: 1, seq, type, data }));
}

function welcome(link: FakeLink): void {
  link.open = true;
  link.handlers.open();
  deliver(link, 1, "welcome", { server: { version: "1", read_only: false } });
}

function hello(link: FakeLink): { subscriptions: unknown[]; pending_actions: string[] } {
  const frame = link.written.find((candidate) => (candidate as { type?: string }).type === "hello") as
    | { type: string; id: string; schema_version: number; data: { subscriptions: unknown[]; pending_actions: string[] } }
    | undefined;
  assert.ok(frame, "no hello was written");
  assert.equal(frame.schema_version, 1);
  assert.match(frame.id, /^[0-9A-HJKMNP-TV-Z]{26}$/);
  return frame.data;
}

function connected(): Fixture {
  const fixture = setup();
  welcome(fixture.sockets.last());
  return fixture;
}

test("no data-ws means no socket", () => {
  const { connect, links } = fakeSockets();
  assert.equal(startConnection(undefined, { connect, bus: createBus() }), undefined);
  assert.equal(links.length, 0);
});

test("the socket opens the given URL with the console subprotocol", () => {
  const { sockets } = setup();
  assert.equal(sockets.last().url, URL_WS);
  assert.equal(sockets.last().protocol, "hex.console.v1");
  assert.equal(SUBPROTOCOL, "hex.console.v1");
});

test("hello goes out when welcome arrives, within 5 s, with one subscription per declared topic", () => {
  const fixture = setup({
    subscriptions: () => [
      { topic: "record", key: "records/a.md", rev: "r1" },
      { topic: "inbox", key: undefined, rev: "7" },
      { topic: "session", key: undefined, rev: undefined },
    ],
  });
  const link = fixture.sockets.last();
  link.open = true;
  link.handlers.open();
  assert.equal(link.written.length, 0, "the client sends nothing before welcome");
  deliver(link, 1, "welcome", { server: { version: "1", read_only: false } });
  assert.deepEqual(hello(link), {
    subscriptions: [
      { topic: "record", key: "records/a.md", rev: "r1" },
      { topic: "inbox", rev: "7" },
      { topic: "session" },
    ],
    pending_actions: [],
  });
  assert.deepEqual(fixture.states, ["connecting", "open"]);
});

test("welcome with a hello that cannot be written drops the socket and retries", () => {
  const fixture = setup();
  const link = fixture.sockets.last();
  deliver(link, 1, "welcome");
  assert.equal(link.closed, 1);
  assert.equal(fixture.sockets.links.length, 1);
  fixture.time.advance(10_000);
  assert.equal(fixture.sockets.links.length, 2);
});

test("an action is written only after hello and is not applied before it", async () => {
  const fixture = setup();
  const link = fixture.sockets.last();
  link.open = true;
  link.handlers.open();
  const early = fixture.bus.send("press", {});
  const outcomes: string[] = [];
  fixture.bus.onAck(early, (ack) => outcomes.push(ack.outcome));
  await Promise.resolve();
  assert.deepEqual(outcomes, ["not_applied"]);
  assert.equal(link.written.length, 0);

  deliver(link, 1, "welcome");
  const id = fixture.bus.send("press", { path: "p", control: "c" });
  const sent = link.written.at(-1) as { id: string; type: string };
  assert.equal(sent.type, "press");
  assert.equal(sent.id, id);
});

test("text frames reach the bus and binary frames are dropped", () => {
  const { bus, sockets } = connected();
  const types: string[] = [];
  bus.onEvent("notice", (event) => types.push(event.type));
  const link = sockets.last();
  deliver(link, 2, "notice");
  link.handlers.message(new ArrayBuffer(4));
  link.handlers.message(undefined);
  assert.deepEqual(types, ["notice"]);
});

test("an unknown event type and unknown fields are ignored without closing", () => {
  const { sockets } = connected();
  const link = sockets.last();
  link.handlers.message(JSON.stringify({ schema_version: 1, seq: 2, type: "from.the.future", data: 1, extra: true }));
  deliver(link, 3, "notice", { level: "info", message: "m", more: 1 });
  assert.equal(link.closed, 0);
  assert.equal(sockets.links.length, 1);
});

test("events at or below a snapshot's seq_head are dropped, later ones delivered", () => {
  const { sockets, bus } = connected();
  const link = sockets.last();
  const seen: number[] = [];
  bus.onEvent("record.changed", (event) => seen.push(event.seq));
  deliver(link, 2, "snapshot", { topic: "record", key: "records/a.md", rev: "r1", seq_head: 4, unchanged: true });
  deliver(link, 3, "record.changed", { path: "records/a.md", rev: "r2", order: [], blocks: [] });
  deliver(link, 4, "record.changed", { path: "records/a.md", rev: "r3", order: [], blocks: [] });
  deliver(link, 5, "record.changed", { path: "records/a.md", rev: "r4", order: [], blocks: [] });
  deliver(link, 6, "record.changed", { path: "records/other.md", rev: "x", order: [], blocks: [] });
  assert.deepEqual(seen, [5, 6]);
  assert.equal(link.closed, 0);
});

interface Snap {
  topic: string;
  key?: string;
  head: number;
}

// Snapshots take seq 2.., then each event takes the next seq; `delivered` lists
// the event seqs the bus must still see.
const COVERED_CASES: { name: string; snaps: Snap[]; events: [string, unknown][]; delivered: number[] }[] = [
  {
    name: "a keyless snapshot covers its topic up to seq_head",
    snaps: [{ topic: "inbox", head: 4 }],
    events: [["inbox.item", {}], ["inbox.item", {}], ["inbox.item", {}]],
    delivered: [5],
  },
  {
    name: "a keyed snapshot does not cover another key",
    snaps: [{ topic: "record", key: "records/a.md", head: 4 }],
    events: [["record.changed", { path: "records/b.md", rev: "x" }], ["record.changed", { path: "records/a.md", rev: "y" }]],
    delivered: [3],
  },
  {
    name: "an event of another topic is never covered",
    snaps: [{ topic: "record", key: "records/a.md", head: 9 }],
    events: [["notice", {}], ["inbox.item", {}]],
    delivered: [3, 4],
  },
  {
    name: "an event two snapshots could match is dropped only when both cover it",
    snaps: [{ topic: "plan", key: "plans/p.md", head: 4 }, { topic: "activity", head: 6 }],
    events: [["agent", { path: "plans/p.md" }], ["agent", { path: "plans/p.md" }], ["agent", { path: "plans/p.md" }]],
    delivered: [5, 6],
  },
  {
    name: "a plan.state is covered by the plan snapshot of its path",
    snaps: [{ topic: "plan", key: "plans/p.md", head: 4 }],
    events: [["plan.state", { path: "plans/p.md", rev: "z" }], ["plan.state", { path: "plans/p.md", rev: "z" }], ["plan.state", { path: "plans/p.md", rev: "z" }]],
    delivered: [5],
  },
];

for (const { name, snaps, events, delivered } of COVERED_CASES) {
  test(`covered: ${name}`, () => {
    const { sockets, bus } = connected();
    const link = sockets.last();
    const seen: number[] = [];
    for (const type of new Set(events.map(([type]) => type))) bus.onEvent(type, (event) => seen.push(event.seq));
    let seq = 1;
    for (const snap of snaps) {
      deliver(link, ++seq, "snapshot", { topic: snap.topic, key: snap.key, rev: "r0", seq_head: snap.head, unchanged: true });
    }
    for (const [type, data] of events) deliver(link, ++seq, type, data);
    assert.deepEqual(seen, delivered);
    assert.equal(link.closed, 0);
  });
}

test("an event a snapshot already covers does not move the rev the next hello advertises", () => {
  const { sockets, time } = setup();
  const first = sockets.last();
  welcome(first);
  deliver(first, 2, "snapshot", { topic: "record", key: "records/a.md", rev: "r5", seq_head: 4, unchanged: true });
  deliver(first, 3, "record.changed", { path: "records/a.md", rev: "r2", order: [], blocks: [] });
  first.handlers.close(1006);
  time.advance(250);
  const second = sockets.last();
  welcome(second);
  assert.deepEqual(hello(second).subscriptions, [{ topic: "record", key: "records/a.md", rev: "r5" }]);
});

test("hello sends the applied rev after a held or unreadable record.changed", () => {
  const { sockets, time } = setup();
  const first = sockets.last();
  welcome(first);
  deliver(first, 2, "snapshot", { topic: "record", key: "records/a.md", rev: "r5", seq_head: 2, unchanged: true });
  deliver(first, 3, "record.changed", { path: "records/a.md", rev: "r6", order: [], blocks: [] });
  first.handlers.close(1006);
  time.advance(250);
  const second = sockets.last();
  welcome(second);
  assert.deepEqual(hello(second).subscriptions, [{ topic: "record", key: "records/a.md", rev: "r5" }]);
});

test("a record snapshot that carries state leaves the rev to the morph", () => {
  const { sockets, time } = setup();
  const first = sockets.last();
  welcome(first);
  const state = { path: "records/a.md", rev: "r9", order: [], blocks: [] };
  deliver(first, 2, "snapshot", { topic: "record", key: "records/a.md", rev: "r9", seq_head: 2, state });
  first.handlers.close(1006);
  time.advance(250);
  const second = sockets.last();
  welcome(second);
  assert.deepEqual(hello(second).subscriptions, [{ topic: "record", key: "records/a.md", rev: "r1" }]);
});

test("a plan snapshot that carries state reaches the plan.state listeners", () => {
  const { sockets, bus } = setup({ subscriptions: () => [{ topic: "plan", key: "plans/p.md", rev: "r1" }] });
  const link = sockets.last();
  const seen: unknown[] = [];
  bus.onEvent("plan.state", (event) => seen.push(event.data));
  welcome(link);
  const state = { path: "plans/p.md", rev: "r2", steps: { "P1.2": { state: "done" } } };
  deliver(link, 2, "snapshot", { topic: "plan", key: "plans/p.md", rev: "r2", seq_head: 2, state });
  deliver(link, 3, "snapshot", { topic: "plan", key: "plans/q.md", rev: "r2", seq_head: 3, unchanged: true });
  assert.deepEqual(seen, [state]);
});

test("a seq gap closes the socket and reconnects with the last snapshot rev per topic", () => {
  const { sockets, time } = setup({ random: () => 0.5 });
  const first = sockets.last();
  welcome(first);
  deliver(first, 2, "snapshot", { topic: "record", key: "records/a.md", rev: "r1", seq_head: 2, unchanged: true });
  deliver(first, 3, "record.changed", { path: "records/a.md", rev: "r2", order: [], blocks: [] });
  deliver(first, 5, "record.changed", { path: "records/a.md", rev: "r3", order: [], blocks: [] });
  assert.equal(first.closed, 1);
  assert.equal(sockets.links.length, 1, "the retry waits for the backoff");
  time.advance(250);
  assert.equal(sockets.links.length, 2);
  const second = sockets.last();
  welcome(second);
  assert.deepEqual(hello(second).subscriptions, [{ topic: "record", key: "records/a.md", rev: "r1" }]);
  // The late close of the abandoned socket must not start a second retry.
  first.handlers.close(1006);
  time.advance(60_000);
  assert.equal(sockets.links.length, 2);
});

test("a duplicate seq is ignored", () => {
  const { sockets, bus } = connected();
  const link = sockets.last();
  const seen: number[] = [];
  bus.onEvent("notice", (event) => seen.push(event.seq));
  deliver(link, 2, "notice");
  deliver(link, 2, "notice");
  assert.deepEqual(seen, [2]);
  assert.equal(link.closed, 0);
});

test("backoff is full jitter: uniform below base times two to the attempt, capped at 10 s", () => {
  const high = setup({ random: () => 1 - Number.EPSILON });
  const caps: number[] = [];
  for (let attempt = 0; attempt < 9; attempt++) {
    const before = high.time.delays.length;
    high.sockets.last().handlers.close(1006);
    const delay = high.time.delays[before];
    assert.ok(delay !== undefined);
    caps.push(Math.ceil(delay));
    high.time.advance(10_000);
  }
  assert.deepEqual(caps, [250, 500, 1000, 2000, 4000, 8000, 10_000, 10_000, 10_000]);

  const low = setup({ random: () => 0 });
  low.sockets.last().handlers.close(1006);
  assert.equal(low.time.delays.at(-1), 0);
});

test("a link that stays open for the settle period resets the backoff", () => {
  const { sockets, time } = setup({ random: () => 0.999 });
  for (let i = 0; i < 4; i++) {
    sockets.last().handlers.close(1006);
    time.advance(10_000);
  }
  welcome(sockets.last());
  time.advance(SETTLE_MS);
  const before = time.delays.length;
  sockets.last().handlers.close(1006);
  const delay = time.delays[before];
  assert.ok(delay !== undefined && delay < 250);
});

test("a server that welcomes and then drops the socket keeps backing off", () => {
  const { sockets, time } = setup({ random: () => 1 - Number.EPSILON });
  const waits: number[] = [];
  for (let i = 0; i < 5; i++) {
    welcome(sockets.last());
    time.advance(SETTLE_MS - 1);
    const before = time.delays.length;
    sockets.last().handlers.close(1006);
    waits.push(Math.ceil(time.delays[before] ?? 0));
    time.advance(10_000);
  }
  assert.deepEqual(waits, [250, 500, 1000, 2000, 4000]);
});

test("announces the outage once, then the return", () => {
  const { sockets, time, said, states } = setup();
  welcome(sockets.last());
  sockets.last().handlers.close(1006);
  time.advance(10_000);
  sockets.last().handlers.close(1006);
  time.advance(10_000);
  welcome(sockets.last());
  assert.deepEqual(said, ["Connection lost. Reconnecting.", "Reconnected."]);
  assert.deepEqual(states, ["connecting", "open", "reconnecting", "open"]);
});

test("a late message from an abandoned socket is ignored", () => {
  const { sockets, time, bus } = setup();
  const first = sockets.last();
  welcome(first);
  first.handlers.close(1006);
  time.advance(250);
  const seen: number[] = [];
  bus.onEvent("notice", (event) => seen.push(event.seq));
  deliver(first, 2, "notice");
  assert.deepEqual(seen, []);
  welcome(sockets.last());
  deliver(sockets.last(), 2, "notice");
  assert.deepEqual(seen, [2]);
});

test("a first frame whose seq is not 1 closes the socket and retries", () => {
  const { sockets, time } = setup();
  const link = sockets.last();
  link.open = true;
  deliver(link, 3, "welcome");
  assert.equal(link.closed, 1);
  assert.equal(link.written.length, 0, "no hello follows a bad first frame");
  time.advance(250);
  assert.equal(sockets.links.length, 2);
});

test("a terminal close before welcome stops without a retry", () => {
  const { sockets, time, said, states } = setup();
  sockets.last().handlers.close(4009);
  time.advance(600_000);
  assert.equal(sockets.links.length, 1);
  assert.equal(time.active(), 0);
  assert.equal(states.at(-1), "stopped");
  assert.deepEqual(said, ["This page does not match the console version. Reload the page."]);
});

for (const [code, why] of [
  [4001, "Console access was revoked. Open the console again from your terminal."],
  [4009, "This page does not match the console version. Reload the page."],
  [4010, "Console stopped."],
  [4101, "This session has ended. Return to the overview."],
  [4103, "This browser is no longer paired. Pair it again from the overview."],
  [4104, "Your access to this session expired. Return to the overview."],
] as const) {
  test(`close ${code.toString()} is terminal: it announces why and never reconnects`, async () => {
    const { sockets, time, said, states, reasons, bus } = setup();
    welcome(sockets.last());
    sockets.last().handlers.close(code);
    time.advance(600_000);
    assert.equal(sockets.links.length, 1);
    assert.equal(time.active(), 0);
    assert.deepEqual(said, [why]);
    assert.equal(states.at(-1), "stopped");
    assert.equal(reasons.at(-1), why);
    const id = bus.send("press", {});
    const outcomes: string[] = [];
    bus.onAck(id, (ack) => outcomes.push(ack.outcome));
    await Promise.resolve();
    assert.deepEqual(outcomes, ["not_applied"]);
  });
}

for (const code of [1000, 1006, 4002, 4008]) {
  test(`close ${code.toString()} reconnects after a backoff`, () => {
    const { sockets, time, said } = setup();
    welcome(sockets.last());
    sockets.last().handlers.close(code);
    time.advance(250);
    assert.equal(sockets.links.length, 2);
    assert.deepEqual(said, ["Connection lost. Reconnecting."]);
  });
}

test("nothing is resent: the unacknowledged id rides in hello and the outcome comes back as an ack", async () => {
  const { sockets, time, bus } = setup();
  const first = sockets.last();
  welcome(first);
  const id = bus.send("press", { path: "p", control: "c" });
  const outcomes: string[] = [];
  bus.onAck(id, (ack) => outcomes.push(ack.outcome));
  assert.equal(first.written.filter((frame) => (frame as { type: string }).type === "press").length, 1);

  first.handlers.close(1006);
  time.advance(250);
  const second = sockets.last();
  welcome(second);
  assert.deepEqual(hello(second).pending_actions, [id]);
  assert.equal(
    second.written.filter((frame) => (frame as { type: string }).type === "press").length,
    0,
    "no press is written on the new socket",
  );

  second.handlers.message(
    JSON.stringify({ schema_version: 1, type: "ack", re: id, ok: false, outcome: "not_applied" }),
  );
  await Promise.resolve();
  assert.deepEqual(outcomes, ["not_applied"]);
  assert.equal(
    second.written.filter((frame) => (frame as { type: string }).type === "press").length,
    0,
    "not_applied offers a resend; the connection never resends",
  );
});

test("a socket that never sends welcome is dropped at the deadline and retried", () => {
  const { sockets, time } = setup({ random: () => 0 });
  sockets.last().open = true;
  sockets.last().handlers.open();
  time.advance(9_999);
  assert.equal(sockets.last().closed, 0);
  time.advance(1);
  assert.equal(sockets.links[0]?.closed, 1);
  assert.equal(sockets.links.length, 2);
});

test("after the socket closes the bus stops writing to it", async () => {
  const { sockets, bus } = connected();
  const link = sockets.last();
  link.handlers.close(1006);
  const id = bus.send("press", {});
  const outcomes: string[] = [];
  bus.onAck(id, (ack) => outcomes.push(ack.outcome));
  await Promise.resolve();
  assert.equal(link.written.filter((frame) => (frame as { type: string }).type === "press").length, 0);
  assert.deepEqual(outcomes, ["not_applied"]);
});

test("stop closes the socket and leaves no timer behind", () => {
  const { sockets, time, connection } = setup();
  welcome(sockets.last());
  sockets.last().handlers.close(1006);
  assert.equal(time.active(), 1);
  connection.stop();
  assert.equal(time.active(), 0);
  time.advance(60_000);
  assert.equal(sockets.links.length, 1);

  const running = setup();
  welcome(running.sockets.last());
  running.connection.stop();
  assert.equal(running.sockets.last().closed, 1);
  assert.equal(running.time.active(), 0);
  running.sockets.last().handlers.close(1000);
  assert.equal(running.time.active(), 0);
});
