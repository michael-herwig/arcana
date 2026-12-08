import assert from "node:assert/strict";
import { mock, test as nodeTest } from "node:test";

// The watchdog's timers run on the test's clock, and none is left pending when the file ends.
mock.timers.enable({ apis: ["setTimeout"] });

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

// The element module extends HTMLElement at load; node has none, and only the pure parts are under test.
Reflect.set(globalThis, "HTMLElement", Object);
const { Engine, FrameFailure, createFrame, frameHash, pillText, placePill, schemeOf, svgUrl } = await import("./hex-diagram.ts");

const HASH = "0123456789abcdef";
const SVG = "<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'></svg>";

test("frameHash accepts exactly 16 lowercase hex digits", () => {
  assert.equal(frameHash(HASH), HASH);
  for (const bad of [null, undefined, "", "0123456789abcde", "0123456789abcdef0", "0123456789ABCDEF", "0123456789abcdeg", " 0123456789abcdef", "0123456789abcdef\n"]) {
    assert.equal(frameHash(bad), undefined, String(bad));
  }
});

/** The calls a frame element receives, in order, with the document it was made by. */
function fakeDocument(): { doc: Parameters<typeof createFrame>[0]; log: string[]; frame: Record<string, unknown> } {
  const log: string[] = [];
  const style: Record<string, string> = {};
  const frame: Record<string, unknown> = {
    setAttribute(name: string, value: string) {
      log.push(`${name}=${value}`);
    },
    style: new Proxy(style, {
      set(target, key, value: string) {
        target[String(key)] = value;
        log.push(`style.${String(key)}=${value}`);
        return true;
      },
    }),
  };
  const doc = {
    createElement(tag: string) {
      log.push(`create ${tag}`);
      return frame;
    },
    body: {
      append(node: unknown) {
        assert.equal(node, frame);
        log.push("append");
      },
    },
  };
  return { doc: doc as unknown as Parameters<typeof createFrame>[0], log, frame };
}

test("the engine frame sets sandbox before src and before it enters the page, with the listed attributes", () => {
  const { doc, log, frame } = fakeDocument();
  assert.equal(createFrame(doc, HASH), frame);
  const at = (entry: string): number => log.indexOf(entry);
  assert.equal(log[0], "create iframe");
  assert.ok(at("sandbox=allow-scripts") < at(`src=/d/${HASH}/frame.html`), "sandbox before src");
  assert.ok(at(`src=/d/${HASH}/frame.html`) < at("append"), "src before insertion");
  assert.equal(log.at(-1), "append");
  for (const attribute of ["referrerpolicy=no-referrer", "tabindex=-1", "aria-hidden=true", "inert=", "title=diagram engine"]) {
    assert.ok(at(attribute) >= 0 && at(attribute) < at("append"), attribute);
  }
  assert.ok(!log.some((entry) => /^(srcdoc|allow|name)=/.test(entry)), "no srcdoc, allow or name");
  assert.ok(!log.some((entry) => /(data|blob):/.test(entry)), "no data: or blob: URL");
});

test("the engine frame is placed off-screen at 1600 by 1200 through CSSOM properties", () => {
  const { doc, log } = fakeDocument();
  createFrame(doc, HASH);
  const styles = Object.fromEntries(log.filter((e) => e.startsWith("style.")).map((e) => [e.slice(6, e.indexOf("=")), e.slice(e.indexOf("=") + 1)]));
  assert.equal(styles["position"], "fixed");
  assert.equal(styles["width"], "1600px");
  assert.equal(styles["height"], "1200px");
  assert.match(styles["left"] ?? "", /^-\d+px$/);
  assert.ok(!log.some((entry) => entry.startsWith("style=")), "no style attribute, which the page's style-src blocks");
});

test("svgUrl is a data URL of the percent-encoded string, so markup never reaches the page's DOM", () => {
  const url = svgUrl(SVG);
  assert.equal(url, `data:image/svg+xml;charset=utf-8,${encodeURIComponent(SVG)}`);
  assert.ok(!url.includes("<") && !url.includes(" "));
});

test("the page's scheme is the root's data-theme, else the media query", () => {
  assert.equal(schemeOf("dark", false), "dark");
  assert.equal(schemeOf("light", true), "light");
  assert.equal(schemeOf(undefined, true), "dark");
  assert.equal(schemeOf(undefined, false), "light");
  assert.equal(schemeOf("sepia", true), "dark");
});

interface Sent {
  v: number;
  type: string;
  id: number;
  src: string;
}

/** An engine over a fake frame window; `answer` feeds it a message as the frame, or as anyone. */
function setup(): { engine: InstanceType<typeof Engine>; sent: Sent[]; win: object; say: (data: unknown, from?: unknown, origin?: string) => void; targets: string[]; gone: number[] } {
  // Timers of an earlier test must not fire into this one.
  mock.timers.reset();
  mock.timers.enable({ apis: ["setTimeout"] });
  const sent: Sent[] = [];
  const targets: string[] = [];
  const win = {
    postMessage(message: Sent, target: string) {
      sent.push(message);
      targets.push(target);
    },
  };
  const gone: number[] = [];
  const engine = new Engine({ contentWindow: win } as unknown as HTMLIFrameElement, () => gone.push(1));
  return { engine, sent, win, targets, gone, say: (data, from = win, origin = "null") => { engine.accept({ source: from, origin, data }); } };
}

const ready = { v: 2, type: "ready" };
const drawn = (id: number, over: Record<string, unknown> = {}): Record<string, unknown> => ({
  v: 2,
  type: "drawn",
  id,
  w: 100,
  h: 50,
  light: SVG,
  dark: SVG,
  ...over,
});

test("a render waits for ready, then goes out once with id 1, the source and target *", async () => {
  const { engine, sent, say, targets } = setup();
  const result = engine.draw("flowchart TD\n  A-->B");
  assert.deepEqual(sent, [], "nothing before ready");
  say(ready);
  assert.deepEqual(sent, [{ v: 2, type: "render", id: 1, src: "flowchart TD\n  A-->B" }]);
  assert.deepEqual(targets, ["*"]);
  say(drawn(1));
  assert.equal((await result).id, 1);
});

test("one render is outstanding: the next goes out after the answer, with a new id", async () => {
  const { engine, sent, say } = setup();
  const first = engine.draw("a");
  const second = engine.draw("b");
  say(ready);
  assert.deepEqual(sent.map((m) => m.id), [1]);
  say(drawn(1));
  await first;
  assert.deepEqual(sent.map((m) => m.id), [1, 2]);
  assert.equal(sent[1]?.src, "b");
  say(drawn(2));
  assert.equal((await second).id, 2);
});

test("a second ready does not release a render", () => {
  const { engine, sent, say } = setup();
  engine.draw("a").catch(() => undefined);
  say(ready);
  say(ready);
  assert.equal(sent.length, 1);
});

test("a message is dropped unless it comes from the engine's window with origin null", async () => {
  const { engine, sent, say } = setup();
  const result = engine.draw("a");
  say(ready, {});
  say(ready, null);
  say(ready, undefined, "http://127.0.0.1:1");
  say(ready, undefined, "");
  assert.equal(sent.length, 0, "ready from another window or another origin");
  say(ready);
  assert.equal(sent.length, 1);
  say(drawn(1), {}, "null");
  say(drawn(1), undefined, "http://127.0.0.1:1");
  let settled = false;
  void result.then(() => (settled = true));
  await Promise.resolve();
  assert.equal(settled, false);
  say(drawn(1));
  await result;
});

test("a drawn for another id, or with a bad string, size or key set, is dropped", async () => {
  const { engine, say } = setup();
  let settled = false;
  const result = engine.draw("a").then((d) => ((settled = true), d));
  say(ready);
  const bad: unknown[] = [
    drawn(2),
    drawn(1, { light: "<div></div>" }),
    drawn(1, { dark: " <svg></svg>" }),
    drawn(1, { light: `<svg${"x".repeat(2_097_152)}` }),
    drawn(1, { w: 0 }),
    drawn(1, { h: 20_001 }),
    drawn(1, { w: Number.NaN }),
    drawn(1, { v: 1 }),
    drawn(1, { extra: 1 }),
    { ...drawn(1), light: undefined },
    Object.assign(Object.create({ inherited: 1 }) as object, drawn(1)),
    "drawn",
    null,
  ];
  for (const data of bad) say(data);
  await Promise.resolve();
  assert.equal(settled, false, "none of them answered");
  say(drawn(1));
  assert.equal((await result).light, SVG);
});

test("an answer for an id already answered is dropped", async () => {
  const { engine, sent, say } = setup();
  const first = engine.draw("a");
  const second = engine.draw("b");
  say(ready);
  say(drawn(1));
  await first;
  say(drawn(1, { w: 7 }));
  let settled = false;
  void second.then(() => (settled = true));
  await Promise.resolve();
  assert.equal(settled, false);
  assert.equal(sent.length, 2);
  say(drawn(2));
  assert.equal((await second).w, 100);
});

test("an error for the outstanding id rejects that draw and releases the next", async () => {
  const { engine, sent, say } = setup();
  const first = engine.draw("a");
  const second = engine.draw("b");
  say(ready);
  say({ v: 2, type: "error", id: 1, kind: "parse", line: 3, message: "bad" });
  await assert.rejects(first, { kind: "parse", line: 3, message: "bad" });
  assert.deepEqual(sent.map((m) => m.id), [1, 2]);
  say(drawn(2));
  await second;
});

const err = (id: number, over: Record<string, unknown> = {}): Record<string, unknown> => ({
  v: 2,
  type: "error",
  id,
  kind: "parse",
  line: 3,
  message: "bad",
  ...over,
});
const model = (id: number, over: Record<string, unknown> = {}): Record<string, unknown> => ({ v: 2, type: "model", id, nodes: 3, edges: 2, ...over });

/** A draw whose outcome is watched: `state()` is `pending`, `drawn` or `failed`. */
function watch(promise: Promise<unknown>): () => string {
  let state = "pending";
  promise.then(
    () => (state = "drawn"),
    () => (state = "failed"),
  );
  return () => state;
}

test("a forged answer of any shape leaves the outstanding draw open", async () => {
  const { engine, say } = setup();
  const state = watch(engine.draw("a"));
  say(ready);
  class Forged {
    v = 2;
    type = "drawn";
  }
  const forged: unknown[] = [
    ...[{ v: 1 }, { v: "2" }, { v: undefined }].flatMap((o) => [drawn(1, o), err(1, o)]),
    ...[{ id: "1" }, { id: 1.5 }, { id: 0 }, { id: -1 }, { id: Number.NaN }, { id: undefined }].flatMap((o) => [drawn(1, o), err(1, o)]),
    ...[{ w: Number.POSITIVE_INFINITY }, { h: Number.NEGATIVE_INFINITY }, { w: "100" }, { h: 0.5 }, { w: 20_000.5 }].map((o) => drawn(1, o)),
    ...[{ light: 1 }, { dark: null }, { dark: "svg" }, { light: "<svg".padEnd(2_097_153, "x") }].map((o) => drawn(1, o)),
    ...[{ kind: "boom" }, { kind: 1 }, { line: 0 }, { line: 301 }, { line: 1.5 }, { line: "3" }, { message: 1 }, { message: "x".repeat(121) }, { extra: 1 }].map((o) => err(1, o)),
    { ...ready, extra: 1 },
    { v: 2 },
    { type: "drawn" },
    [],
    [drawn(1)],
    new Forged(),
    () => drawn(1),
    42,
    true,
    "",
    undefined,
    // a render or a model-less message of another type is not the frame's to send here
    { v: 2, type: "render", id: 1, src: "a" },
    { v: 2, type: "unknown", id: 1 },
  ];
  for (const data of forged) say(data);
  await Promise.resolve();
  assert.equal(state(), "pending");
  say(drawn(1));
  await Promise.resolve();
  assert.equal(state(), "drawn");
});

test("a forged error never rejects a draw", async () => {
  const { engine, say } = setup();
  const state = watch(engine.draw("a"));
  say(ready);
  for (const data of [err(2), err(1, { kind: "x" }), err(1, { v: 1 }), err(1, { extra: 1 }), err(1, { line: undefined })]) say(data);
  say(err(1), {});
  say(err(1), undefined, "http://127.0.0.1:1");
  await Promise.resolve();
  assert.equal(state(), "pending");
});

test("per id at most one of drawn or error: the second answer, of either kind, is dropped", async () => {
  const { engine, sent, say } = setup();
  const first = engine.draw("a");
  const second = engine.draw("b");
  const state = watch(second);
  say(ready);
  say(drawn(1));
  await first;
  say(err(1));
  say(drawn(1));
  say(err(1, { kind: "render" }));
  await Promise.resolve();
  assert.equal(state(), "pending");
  assert.equal(sent.length, 2);
  say(err(2));
  await Promise.resolve();
  assert.equal(state(), "failed");
  say(drawn(2));
  assert.equal(sent.length, 2);
});

test("an answer when nothing is outstanding is dropped", () => {
  const { engine, sent, say } = setup();
  say(drawn(1));
  say(err(1));
  say(ready);
  say(drawn(1));
  void engine.draw("a");
  assert.equal(sent.length, 1);
  assert.equal(sent[0]?.id, 1);
});

/** One draw answered with `drawn`, its models reported to `got`. */
async function answered(): Promise<{ say: ReturnType<typeof setup>["say"]; got: unknown[]; engine: InstanceType<typeof Engine>; sent: Sent[] }> {
  const { engine, sent, say } = setup();
  const got: unknown[] = [];
  const first = engine.draw("a", (m) => got.push(m));
  say(ready);
  say(drawn(1));
  await first;
  return { say, got, engine, sent };
}

test("a model before any answer is dropped", () => {
  const { engine, say } = setup();
  const got: unknown[] = [];
  void engine.draw("a", (m) => got.push(m));
  say(model(1));
  say(ready);
  say(model(1));
  assert.deepEqual(got, []);
});

test("one model for the id answered last reaches its draw, once", async () => {
  const { say, got } = await answered();
  say(model(1));
  say(model(1));
  assert.deepEqual(got, [model(1)]);
});

test("a model for another id, or of another shape, is dropped", async () => {
  const { say, got } = await answered();
  const bad: unknown[] = [
    model(2),
    model(0),
    model(1, { v: 1 }),
    model(1, { extra: 1 }),
    model(1, { nodes: -1 }),
    model(1, { nodes: 1.5 }),
    model(1, { edges: 10_001 }),
    model(1, { edges: "2" }),
    model(1, { nodes: Number.NaN }),
    { ...model(1), edges: undefined },
    { v: 2, type: "model", id: 1, nodes: 3 },
  ];
  for (const data of bad) say(data);
  say(model(1), {});
  say(model(1), undefined, "http://127.0.0.1:1");
  assert.deepEqual(got, []);
  say(model(1));
  assert.equal(got.length, 1);
});

test("a model is accepted until the next answer, and not after it", async () => {
  const { engine, sent, say } = setup();
  const got: unknown[] = [];
  const first = engine.draw("a", (m) => got.push([1, m]));
  const second = engine.draw("b", (m) => got.push([2, m]));
  say(ready);
  say(drawn(1));
  await first;
  assert.equal(sent.length, 2, "the next render is out");
  say(model(1));
  say(drawn(2));
  await second;
  say(model(1));
  say(model(2));
  assert.deepEqual(got, [[1, model(1)], [2, model(2)]]);
});

test("a model that comes after the next answer is dropped", async () => {
  const { engine, say } = setup();
  const got: unknown[] = [];
  const first = engine.draw("a", (m) => got.push(m));
  const second = engine.draw("b");
  say(ready);
  say(drawn(1));
  await first;
  say(drawn(2));
  await second;
  say(model(1));
  say(model(2));
  assert.deepEqual(got, []);
});

test("an error answer opens no model window, and closes the one before it", async () => {
  const { engine, say } = setup();
  const got: unknown[] = [];
  const first = engine.draw("a", (m) => got.push(m));
  const second = engine.draw("b", (m) => got.push(m));
  say(ready);
  say(drawn(1));
  await first;
  say(err(2));
  await assert.rejects(second);
  say(model(1));
  say(model(2));
  assert.deepEqual(got, []);
});

test("a render sent to the page is no message the page acts on", () => {
  const { engine, sent, say } = setup();
  void engine.draw("a");
  say({ v: 2, type: "render", id: 1, src: "x" });
  assert.equal(sent.length, 0, "a render is not a ready");
  say(ready);
  say({ v: 2, type: "render", id: 1, src: "x" });
  assert.equal(sent.length, 1);
});

const TEN = 10_000;

/** What a draw was rejected with, or `undefined` while it is open. */
function outcome(promise: Promise<unknown>): () => unknown {
  let seen: unknown;
  promise.catch((error: unknown) => (seen = error));
  return () => seen;
}

test("no ready within 10 s removes the engine; the draw waiting shows too slow", async () => {
  const { engine, gone } = setup();
  const result = engine.draw("a");
  const seen = outcome(result);
  mock.timers.tick(TEN - 1);
  assert.equal(gone.length, 0);
  mock.timers.tick(1);
  mock.timers.tick(2);
  await assert.rejects(result, { kind: "slow" });
  assert.ok(seen() instanceof FrameFailure);
  assert.equal(gone.length, 1);
});

test("no answer within 10 s of a render removes the engine; ready alone did not stop the clock for the render", async () => {
  const { engine, say, gone } = setup();
  const result = engine.draw("a");
  const seen = outcome(result);
  mock.timers.tick(TEN - 1);
  say(ready);
  mock.timers.tick(TEN - 1);
  assert.equal(seen(), undefined, "the render's clock started at the render");
  mock.timers.tick(2);
  mock.timers.tick(2);
  await assert.rejects(result, { kind: "slow" });
  assert.equal(gone.length, 1);
});

test("an answer in the turn the watchdog fired is not a failure", async () => {
  const { engine, say, gone } = setup();
  const result = engine.draw("a");
  say(ready);
  mock.timers.tick(TEN);
  say(drawn(1));
  mock.timers.tick(1);
  assert.equal((await result).id, 1);
  assert.equal(gone.length, 0);
  mock.timers.tick(TEN * 3);
  assert.equal(gone.length, 0, "an idle engine has no clock");
});

test("a second ready, or a second load, removes the engine; the draw shows failed", async () => {
  const first = setup();
  const one = first.engine.draw("a");
  first.say(ready);
  first.say(ready);
  await assert.rejects(one, { kind: "failed" });
  assert.equal(first.gone.length, 1);
  const second = setup();
  const two = second.engine.draw("a");
  second.engine.loaded();
  assert.equal(second.gone.length, 0, "one load is the frame's own");
  second.engine.loaded();
  await assert.rejects(two, { kind: "failed" });
  assert.equal(second.gone.length, 1);
});

test("an error of kind refused or render removes the engine, one of kind parse or unsupported does not", async () => {
  for (const [kind, removed] of [["refused", 1], ["render", 1], ["parse", 0], ["unsupported", 0]] as const) {
    const { engine, say, gone } = setup();
    const result = engine.draw("a");
    say(ready);
    say(err(1, { kind }));
    await assert.rejects(result, { kind });
    assert.equal(gone.length, removed, kind);
  }
});

test("a removed engine hears nothing and its clock is gone", async () => {
  const { engine, say, sent, gone } = setup();
  const result = engine.draw("a");
  say(ready);
  say(err(1, { kind: "render" }));
  await assert.rejects(result);
  say(ready);
  say(drawn(1));
  mock.timers.tick(TEN * 2);
  assert.equal(gone.length, 1);
  assert.equal(sent.length, 1);
});

test("each failure has its page-owned pill text, the frame's message only after the fixed prefix", () => {
  const f = (kind: string, line: number | null, message: string): unknown => new FrameFailure(kind as never, line, message);
  assert.equal(pillText(f("slow", null, "")), "diagram too slow to draw");
  assert.equal(pillText(f("failed", null, "")), "diagram failed to draw");
  assert.equal(pillText(f("render", null, "boom")), "diagram failed to draw");
  assert.equal(pillText(f("parse", 3, "bad arrow")), "diagram error, diagram line 3: bad arrow");
  assert.equal(pillText(f("parse", null, "bad arrow")), "diagram error: bad arrow");
  assert.equal(pillText(f("refused", null, "Mermaid found configuration in the source")), "diagram refused: Mermaid found configuration in the source");
  assert.equal(pillText(f("unsupported", null, "this Mermaid type is not supported")), "diagram not rendered: this Mermaid type is not supported");
  assert.equal(pillText(new Error("x")), "diagram failed to draw");
  assert.equal(pillText("x"), "diagram failed to draw");
});

interface Bit {
  tag: string;
  className: string;
  textContent: string;
  attrs: Record<string, string>;
  kids: unknown[];
  setAttribute(name: string, value: string): void;
  append(...nodes: unknown[]): void;
  prepend(node: unknown): void;
}

/** A block of one `figure`, with the server's caption when `captioned`; just enough DOM for `placePill`. */
function fakeBlock(captioned: boolean): { block: Parameters<typeof placePill>[0]; figure: Bit; caption: Bit | null } {
  const bit = (tag: string): Bit => {
    const self: Bit = {
      tag,
      className: "",
      textContent: "",
      attrs: {},
      kids: [],
      setAttribute: (name, value) => { self.attrs[name] = value; },
      append: (...nodes) => { self.kids.push(...nodes); },
      prepend: (node) => { self.kids.unshift(node); },
    };
    return self;
  };
  const figure = bit("figure");
  const caption = captioned ? bit("figcaption") : null;
  if (caption) figure.kids.push(caption);
  const block = {
    ownerDocument: { createElement: bit },
    querySelector(selector: string): unknown {
      const pill = [...figure.kids, ...(caption?.kids ?? [])].find((kid) => (kid as Bit).tag === "hex-pill");
      if (selector === "hex-pill.dg-pill") return pill ?? null;
      if (selector === "figcaption[id$=-cap]") return caption;
      return selector === "figure" ? figure : null;
    },
  };
  return { block: block as unknown as Parameters<typeof placePill>[0], figure, caption };
}

test("a caption the client makes for a pill is skipped by the text projection; the server's own caption is only joined", () => {
  const bare = fakeBlock(false);
  placePill(bare.block, "diagram error: x");
  const made = bare.figure.kids[0] as Bit;
  assert.equal(made.tag, "figcaption");
  assert.equal(made.attrs["data-proj"], "skip");
  const pill = made.kids.find((kid) => (kid as Bit).tag === "hex-pill") as Bit | undefined;
  assert.equal(pill?.textContent, "diagram error: x");
  assert.equal(pill.attrs["state"], "info");

  const titled = fakeBlock(true);
  placePill(titled.block, "diagram too slow to draw");
  assert.equal(titled.caption?.attrs["data-proj"], undefined, "the server's caption carries its own marker");
  assert.equal(titled.figure.kids.length, 1, "no second caption");
  placePill(titled.block, "diagram failed to draw");
  assert.equal(titled.caption?.kids.filter((kid) => (kid as Bit).tag === "hex-pill").length, 1, "one pill, reworded");
});
