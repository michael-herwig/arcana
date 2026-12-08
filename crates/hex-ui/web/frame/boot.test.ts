import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

import { cleanDrawing, sizeFromViewBox, start, type Env, type MermaidLike, type MessageLike, type Surface } from "./boot.ts";
import { MAX_SVG_UNITS, isDrawn, isFrameError, isModel, isReady, isRender } from "./messages.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

// The 57 keys the probe locked (6 defaults, 3 set by the boot, 5 extras, 34 blocks, 9 scalars).
const PROBE_LIST = [
  "secure", "securityLevel", "startOnLoad", "maxTextSize", "suppressErrorRendering", "maxEdges",
  "theme", "themeVariables", "themeCSS", "dompurifyConfig", "htmlLabels", "fontFamily", "look", "layout",
  "flowchart", "swimlane", "agentflow", "sequence", "gantt", "journey", "class", "state", "er", "pie",
  "quadrantChart", "xyChart", "requirement", "mindmap", "ishikawa", "kanban", "timeline", "gitGraph", "c4",
  "sankey", "block", "packet", "treeView", "architecture", "eventmodeling", "radar", "usecase", "venn",
  "cynefin", "grid", "elk", "layered", "railroad", "treemap",
  "arrowMarkerAbsolute", "darkMode", "deterministicIds", "fontSize", "forceLegacyMathML", "handDrawnSeed",
  "legacyMathML", "logLevel", "markdownAutoWrap",
];
// What `getConfig()` reports at 12.4.1: 19 scalars, 35 object blocks and `deterministicIDSeed` (cost note 9).
const REPORTED = [
  "theme", "look", "handDrawnSeed", "layout", "maxTextSize", "maxEdges", "darkMode", "fontFamily", "logLevel",
  "securityLevel", "startOnLoad", "arrowMarkerAbsolute", "secure", "legacyMathML", "forceLegacyMathML",
  "deterministicIds", "fontSize", "markdownAutoWrap", "suppressErrorRendering", "themeVariables",
  "flowchart", "swimlane", "agentflow", "sequence", "gantt", "journey", "class", "state", "er", "pie",
  "quadrantChart", "xyChart", "requirement", "mindmap", "ishikawa", "kanban", "timeline", "gitGraph", "c4",
  "sankey", "block", "packet", "treeView", "architecture", "eventmodeling", "radar", "usecase", "venn",
  "cynefin", "grid", "elk", "layered", "railroad", "treemap", "deterministicIDSeed",
];

const ORIGIN = "http://127.0.0.1:7777";
const SVG = '<svg viewBox="0 0 640 480"></svg>';

interface Opts {
  config?: string[];
  detect?: (src: string) => string;
  parse?: (src: string) => Promise<{ diagramType: string; config?: Record<string, unknown> } | false>;
  render?: (id: string, src: string) => Promise<{ svg: string }>;
  diagram?: () => Promise<{ type: string; db: unknown }>;
  size?: { w: number; h: number } | null;
  copy?: (scheme: "light" | "dark") => string;
}

const harness = (opts: Opts = {}) => {
  const calls: string[] = [];
  const posted: unknown[] = [];
  const initialised: Record<string, unknown>[] = [];
  const cleared: number[] = [];
  const parent = { postMessage: (m: unknown) => posted.push(m) };
  let handler: ((e: MessageLike) => Promise<void>) | undefined;

  const mermaid: MermaidLike = {
    initialize: (cfg) => {
      calls.push("initialize");
      initialised.push(cfg);
    },
    detectType: (src) => {
      calls.push("detectType");
      return (opts.detect ?? (() => "flowchart-v2"))(src);
    },
    parse: (src) => {
      calls.push("parse");
      return (opts.parse ?? (() => Promise.resolve({ diagramType: "flowchart-v2" })))(src);
    },
    render: (id, src) => {
      calls.push("render");
      return (opts.render ?? (() => Promise.resolve({ svg: SVG })))(id, src);
    },
    mermaidAPI: {
      getConfig: () => Object.fromEntries((opts.config ?? REPORTED).map((k) => [k, null])),
      getDiagramFromText: () => {
        calls.push("model");
        return (opts.diagram ?? (() => Promise.resolve({ type: "flowchart-v2", db: flowDb(3, 2) })))();
      },
    },
  };
  const surface: Surface = {
    insert: () => (opts.size === undefined ? { w: 640, h: 480 } : opts.size),
    resolve: (tokens, scheme) => Object.fromEntries(tokens.map((t) => [t, scheme])),
    serialise: (vars) => {
      const scheme = Object.values(vars)[0] === "dark" ? "dark" : "light";
      return opts.copy?.(scheme) ?? `<svg data-scheme="${scheme}"></svg>`;
    },
    clear: () => cleared.push(calls.length),
  };
  const self = {};
  const env: Env = {
    self,
    parent,
    href: `${ORIGIN}/d/abc/frame.html`,
    mermaid,
    themeCss: ".node{fill:var(--panel)}",
    tokens: ["--ink", "--panel"],
    surface,
    listen: (h) => {
      handler = h;
    },
  };
  const send = async (data: unknown, over: Partial<MessageLike> = {}): Promise<void> => {
    assert.ok(handler, "no listener");
    await handler({ source: parent, origin: ORIGIN, data, ...over });
  };
  const render = (id: number, src: string) => send({ v: 2, type: "render", id, src });
  return { env, calls, posted, initialised, cleared, parent, self, send, render, listening: () => handler !== undefined };
};

const flowDb = (nodes: number, edges: number) => ({
  getVertices: () => new Map(Array.from({ length: nodes }, (_, i) => [`n${String(i)}`, {}])),
  getEdges: () => Array.from({ length: edges }, () => ({})),
});

const idOf = (message: unknown): unknown => (message as { id?: unknown } | undefined)?.id;

const lastError =(posted: unknown[]) => {
  const m = posted.at(-1);
  assert.ok(isFrameError(m), JSON.stringify(m));
  return m;
};

test("a top-level document stops: no initialize, no listener, no message", () => {
  const h = harness();
  h.env.parent = h.self as Env["parent"];
  start(h.env);
  assert.deepEqual(h.calls, []);
  assert.deepEqual(h.posted, []);
  assert.ok(!h.listening());
});

test("boot initialises once with the settings, then posts ready", () => {
  const h = harness();
  start(h.env);
  assert.deepEqual(h.calls, ["initialize"]);
  const [cfg] = h.initialised;
  assert.ok(cfg);
  assert.equal(cfg.startOnLoad, false);
  assert.equal(cfg.securityLevel, "strict");
  assert.equal(cfg.theme, "base");
  assert.equal(cfg.maxTextSize, 16_384);
  assert.equal(cfg.maxEdges, 200);
  assert.equal(cfg.suppressErrorRendering, true);
  assert.equal(cfg.themeCSS, ".node{fill:var(--panel)}");
  const vars = cfg.themeVariables as Record<string, string>;
  assert.equal(vars.fontSize, "13px");
  assert.equal(vars.noteBkgColor, "var(--panel-2)");
  assert.equal(vars.noteBorderColor, "var(--edge)");
  assert.equal(vars.noteTextColor, "var(--ink)");
  assert.equal(vars.actorBorder, "var(--edge)");
  assert.equal(vars.textColor, "var(--ink)");
  assert.equal(h.posted.length, 1);
  assert.ok(isReady(h.posted[0]));
});

test("the locked list holds the probe's 57 and every reported key: 58 in all", () => {
  const h = harness();
  start(h.env);
  const secure = h.initialised[0]?.secure as string[];
  for (const key of [...PROBE_LIST, ...REPORTED]) assert.ok(secure.includes(key), key);
  assert.ok(secure.includes("deterministicIDSeed"));
  assert.equal(new Set(secure).size, secure.length);
  assert.equal(secure.length, 58);
});

test("a key the configuration gains locks without an edit", () => {
  const h = harness({ config: [...REPORTED, "newInMermaid13"] });
  start(h.env);
  assert.ok((h.initialised[0]?.secure as string[]).includes("newInMermaid13"));
});

test("messages from another source, another origin or another shape are dropped", async () => {
  const h = harness();
  start(h.env);
  h.posted.length = 0;
  await h.send({ v: 2, type: "render", id: 1, src: "flowchart TD" }, { source: {} });
  await h.send({ v: 2, type: "render", id: 1, src: "flowchart TD" }, { origin: "null" });
  await h.send({ v: 1, type: "render", id: 1, src: "flowchart TD" });
  await h.send({ v: 2, type: "render", id: 0, src: "flowchart TD" });
  await h.send({ v: 2, type: "render", id: 1, src: "flowchart TD", extra: 1 });
  assert.deepEqual(h.posted, []);
  assert.deepEqual(h.calls, ["initialize"]);
});

test("the own scan refuses %%{ anywhere, before the byte check, detectType and parse", async () => {
  const h = harness();
  start(h.env);
  await h.render(1, `flowchart TD\n  A[x] --> B[y %%{init: {}}%% ]\n${"a".repeat(20_000)}`);
  assert.equal(lastError(h.posted).kind, "refused");
  assert.equal(lastError(h.posted).id, 1);
  assert.equal(lastError(h.posted).message, "Mermaid found configuration in the source");
  assert.deepEqual(h.calls, ["initialize"]);
  await h.render(2, `flowchart TD\n${"a".repeat(20_000)}`);
  assert.equal(lastError(h.posted).message, "the source is over 16,384 bytes");
  assert.equal(lastError(h.posted).id, 2);
  assert.deepEqual(h.calls, ["initialize"]);
});

test("the own scan treats a lone CR, CRLF and LF alike as the end of a line before ---", async () => {
  for (const nl of ["\r", "\r\n", "\n"]) {
    const h = harness();
    start(h.env);
    await h.render(1, ["---", "config:", "  theme: dark", "---", "flowchart TD"].join(nl));
    assert.equal(lastError(h.posted).kind, "refused", JSON.stringify(nl));
    assert.deepEqual(h.calls, ["initialize"]);
  }
});

test("the own scan refuses front matter after leading blank lines, not a later --- line", async () => {
  const h = harness();
  start(h.env);
  await h.render(1, "\n\n---\ntitle: x\n---\nflowchart TD\n");
  assert.equal(lastError(h.posted).kind, "refused");
  assert.deepEqual(h.calls, ["initialize"]);
  await h.render(2, "flowchart TD\n  A --> B\n---\n");
  assert.deepEqual(h.calls, ["initialize", "detectType", "parse", "render", "model"]);
});

test("the byte check counts bytes, before detectType", async () => {
  const h = harness();
  start(h.env);
  const twoByte = "é".repeat(8_200); // 8,200 characters, 16,400 bytes
  await h.render(1, twoByte);
  assert.equal(lastError(h.posted).kind, "refused");
  assert.deepEqual(h.calls, ["initialize"]);
  await h.render(2, "a".repeat(16_384));
  assert.ok(h.calls.includes("detectType"), "16,384 bytes pass the check");
});

test("a type outside the set is unsupported before parse; a throwing detectType is too", async () => {
  const h = harness({ detect: () => "pie" });
  start(h.env);
  await h.render(1, "pie\n  \"a\": 1");
  assert.equal(lastError(h.posted).kind, "unsupported");
  assert.deepEqual(h.calls, ["initialize", "detectType"]);
  const t = harness({
    detect: () => {
      throw new Error("No diagram type detected");
    },
  });
  start(t.env);
  await t.render(1, "nonsense");
  assert.equal(lastError(t.posted).kind, "unsupported");
  assert.deepEqual(t.calls, ["initialize", "detectType"]);
});

test("each of the five release 1 types passes detectType", async () => {
  for (const type of ["flowchart-v2", "sequence", "stateDiagram", "classDiagram", "er"]) {
    const h = harness({ detect: () => type, parse: () => Promise.resolve({ diagramType: type }) });
    start(h.env);
    await h.render(1, "x");
    assert.ok(isDrawn(h.posted.at(-2)), type);
  }
});

test("a parse failure is kind parse with the line, the message cut to 120 characters", async () => {
  const h = harness({
    parse: () => Promise.reject(new Error(`Parse error on line 3:\n${"expecting ".repeat(30)}`)),
  });
  start(h.env);
  await h.render(4, "flowchart TD\n  A -->");
  const e = lastError(h.posted);
  assert.equal(e.kind, "parse");
  assert.equal(e.line, 3);
  assert.equal(e.id, 4);
  assert.equal(e.message.length, 120);
  assert.deepEqual(h.calls, ["initialize", "detectType", "parse"]);
});

test("a parse config with a key outside the locked list is refused, a locked key is not", async () => {
  const h = harness({
    parse: () => Promise.resolve({ diagramType: "flowchart-v2", config: { brandNewKey: 1 } }),
  });
  start(h.env);
  await h.render(1, "flowchart TD");
  assert.equal(lastError(h.posted).kind, "refused");
  assert.ok(!h.calls.includes("render"));

  const ok = harness({
    parse: () => Promise.resolve({ diagramType: "flowchart-v2", config: { theme: "dark" } }),
  });
  start(ok.env);
  await ok.render(1, "flowchart TD");
  assert.ok(ok.calls.includes("render"));

  const empty = harness({ parse: () => Promise.resolve({ diagramType: "flowchart-v2", config: {} }) });
  start(empty.env);
  await empty.render(1, "flowchart TD");
  assert.ok(empty.calls.includes("render"));
});

test("the type is checked again on the parse result", async () => {
  const h = harness({ parse: () => Promise.resolve({ diagramType: "pie" }) });
  start(h.env);
  await h.render(1, "flowchart TD");
  assert.equal(lastError(h.posted).kind, "unsupported");
  assert.ok(!h.calls.includes("render"));
});

test("a render failure is kind render and clears the container", async () => {
  const h = harness({ render: () => Promise.reject(new Error("boom")) });
  start(h.env);
  await h.render(2, "flowchart TD");
  const e = lastError(h.posted);
  assert.equal(e.kind, "render");
  assert.equal(e.line, null);
  assert.equal(h.cleared.length, 1);
});

test("a drawing without a usable viewBox is kind render", async () => {
  const h = harness({ size: null });
  start(h.env);
  await h.render(2, "flowchart TD");
  assert.equal(lastError(h.posted).kind, "render");
});

test("drawn echoes the id, carries both copies clamped, then model; the container is cleared first", async () => {
  const h = harness({ size: { w: 50_000.5, h: 0.2 } });
  start(h.env);
  h.posted.length = 0;
  await h.render(9, "flowchart TD\n  A --> B");
  assert.equal(h.posted.length, 2);
  const [drawn, model] = h.posted;
  assert.ok(isDrawn(drawn));
  assert.ok(isModel(model));
  assert.equal(drawn.id, 9);
  assert.equal(drawn.w, 20_000);
  assert.equal(drawn.h, 1);
  assert.notEqual(drawn.light, drawn.dark);
  assert.match(drawn.light, /light/);
  assert.match(drawn.dark, /dark/);
  assert.deepEqual([model.id, model.nodes, model.edges], [9, 3, 2]);
  assert.equal(h.cleared.length, 1);
});

test("a copy over 2 MiB is kind render, one at exactly 2 MiB is drawn", async () => {
  const pad = (n: number) => `<svg>${"x".repeat(n - "<svg></svg>".length)}</svg>`;
  const over = harness({ copy: (s) => (s === "dark" ? pad(MAX_SVG_UNITS + 1) : "<svg/>") });
  start(over.env);
  over.posted.length = 0;
  await over.render(1, "flowchart TD");
  assert.equal(over.posted.length, 1);
  assert.equal(lastError(over.posted).kind, "render");
  assert.equal(over.cleared.length, 1);

  const light = harness({ copy: (s) => (s === "light" ? pad(MAX_SVG_UNITS + 1) : "<svg/>") });
  start(light.env);
  light.posted.length = 0;
  await light.render(1, "flowchart TD");
  assert.equal(light.posted.length, 1);
  assert.equal(lastError(light.posted).kind, "render");

  const at = harness({ copy: () => pad(MAX_SVG_UNITS) });
  start(at.env);
  at.posted.length = 0;
  await at.render(1, "flowchart TD");
  assert.ok(isDrawn(at.posted[0]));
});

test("model is omitted when Mermaid's model is not reachable", async () => {
  const h = harness({ diagram: () => Promise.reject(new Error("gone")) });
  start(h.env);
  h.posted.length = 0;
  await h.render(1, "flowchart TD");
  assert.equal(h.posted.length, 1);
  assert.ok(isDrawn(h.posted[0]));
});

test("a count that throws omits model: drawn stands and no error follows", async () => {
  const h = harness({ diagram: () => Promise.resolve({ type: undefined as unknown as string, db: {} }) });
  start(h.env);
  h.posted.length = 0;
  await h.render(1, "flowchart TD");
  assert.equal(h.posted.length, 1);
  assert.ok(isDrawn(h.posted[0]));
});

test("model counts follow each family's accessors", async () => {
  const sequence = {
    getActors: () => new Map([["a", {}], ["b", {}]]),
    getMessages: () => [{ from: "a", to: "b" }, { from: "b", to: "a" }, { message: "loop" }],
  };
  const h = harness({ diagram: () => Promise.resolve({ type: "sequence", db: sequence }) });
  start(h.env);
  h.posted.length = 0;
  await h.render(1, "sequenceDiagram");
  const model = h.posted[1];
  assert.ok(isModel(model));
  assert.deepEqual([model.nodes, model.edges], [2, 2]);
});

test("model is omitted when a family's accessor is missing or throws, never posted as zero", async () => {
  const dbs: Record<string, unknown>[] = [
    { getVertices: () => new Map([["a", {}]]) },
    { getEdges: () => [{}] },
    { getVertices: () => new Map([["a", {}]]), getEdges: "not a function" },
    {
      getVertices: () => new Map([["a", {}]]),
      getEdges: () => {
        throw new Error("moved");
      },
    },
  ];
  for (const db of dbs) {
    const h = harness({ diagram: () => Promise.resolve({ type: "flowchart-v2", db }) });
    start(h.env);
    h.posted.length = 0;
    await h.render(1, "flowchart TD");
    assert.equal(h.posted.length, 1);
    assert.ok(isDrawn(h.posted[0]));
  }
});

test("one render at a time: a second is dropped until the first answers", async () => {
  let release: (() => void) | undefined;
  let held = false;
  const h = harness({
    parse: () =>
      held
        ? Promise.resolve({ diagramType: "flowchart-v2" })
        : new Promise((resolve) => {
            held = true;
            release = () => {
              resolve({ diagramType: "flowchart-v2" });
            };
          }),
  });
  start(h.env);
  h.posted.length = 0;
  const first = h.render(1, "flowchart TD");
  await h.render(2, "flowchart TD");
  assert.deepEqual(h.posted, []);
  assert.ok(release);
  release();
  await first;
  assert.deepEqual(h.posted.map(idOf), [1, 1]);
  await h.render(3, "flowchart TD");
  assert.deepEqual(h.posted.slice(-1).map(idOf), [3]);
});

test("a render sent after drawn while model is pending is answered, each model with its own id", async () => {
  let release: (() => void) | undefined;
  let held = false;
  const h = harness({
    diagram: () =>
      held
        ? Promise.resolve({ type: "flowchart-v2", db: flowDb(1, 0) })
        : new Promise((resolve) => {
            held = true;
            release = () => {
              resolve({ type: "flowchart-v2", db: flowDb(3, 2) });
            };
          }),
  });
  start(h.env);
  h.posted.length = 0;
  const first = h.render(1, "flowchart TD");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.deepEqual(h.posted.map(idOf), [1]);
  const second = h.render(2, "flowchart TD");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.ok(release);
  release();
  await Promise.all([first, second]);
  assert.deepEqual(
    h.posted.map((m) => [(m as { type: string }).type, idOf(m)]),
    [["drawn", 1], ["model", 1], ["drawn", 2], ["model", 2]],
  );
});

test("a failed render does not wedge the engine", async () => {
  let fail = true;
  const h = harness({
    render: () => (fail ? Promise.reject(new Error("x")) : Promise.resolve({ svg: SVG })),
  });
  start(h.env);
  await h.render(1, "flowchart TD");
  fail = false;
  h.posted.length = 0;
  await h.render(2, "flowchart TD");
  assert.ok(isDrawn(h.posted[0]));
});

test("validators accept exactly the listed keys", () => {
  assert.ok(isRender({ v: 2, type: "render", id: 1, src: "" }));
  assert.ok(!isRender({ v: 2, type: "render", id: 1, src: "", x: 1 }));
  assert.ok(!isRender({ v: 2, type: "render", id: 1.5, src: "" }));
  assert.ok(!isRender({ v: 2, type: "render", id: 1e21, src: "" }));
  assert.ok(!isRender(Object.create({ v: 2, type: "render", id: 1, src: "" })));
  const drawn = { v: 2, type: "drawn", id: 1, w: 10, h: 10, light: "<svg/>", dark: "<svg/>" };
  assert.ok(isDrawn(drawn));
  assert.ok(!isDrawn({ ...drawn, light: "<div/>" }));
  assert.ok(!isDrawn({ ...drawn, w: 0 }));
  assert.ok(!isDrawn({ ...drawn, dark: `<svg${"x".repeat(MAX_SVG_UNITS)}` }));
  assert.ok(!isFrameError({ v: 2, type: "error", id: 1, kind: "other", line: null, message: "" }));
  assert.ok(!isFrameError({ v: 2, type: "error", id: 1, kind: "parse", line: 301, message: "" }));
  assert.ok(!isModel({ v: 2, type: "model", id: 1, nodes: 10_001, edges: 0 }));
});

test("sizeFromViewBox reads width and height, refusing anything else", () => {
  assert.deepEqual(sizeFromViewBox("0 0 640 480"), { w: 640, h: 480 });
  assert.deepEqual(sizeFromViewBox("-8,-8,100.5,40"), { w: 100.5, h: 40 });
  assert.equal(sizeFromViewBox(null), null);
  assert.equal(sizeFromViewBox("0 0 640"), null);
  assert.equal(sizeFromViewBox("0 0 0 480"), null);
  assert.equal(sizeFromViewBox("0 0 x 480"), null);
});

test("sizeFromViewBox clamps to the size drawn carries, so the width and height attributes agree", () => {
  assert.deepEqual(sizeFromViewBox("0 0 50000.5 0.2"), { w: 20_000, h: 1 });
});

// A stand-in for the few members the cleaning reads: no DOM runs under `node --test`.
const fakeElement = (tag: string, attrs: Record<string, string> = {}, kids: unknown[] = []) => {
  const el = {
    tag,
    attrs: new Map(Object.entries(attrs)),
    kids,
    get attributes() {
      return [...el.attrs].map(([name, value]) => ({ name, value }));
    },
    childNodes: kids as Node[],
    removeAttribute: (name: string) => void el.attrs.delete(name),
    replaceWith: (...nodes: Node[]) => void (replaced.set(el, nodes)),
    remove: () => void removed.add(el),
  };
  return el;
};
const replaced = new Map<unknown, Node[]>();
const removed = new Set<unknown>();

test("the link cleaning drops every href and xlink:href that is not a fragment and keeps the fragments", () => {
  const a = fakeElement("a", { href: "http://example.invalid/x", target: "_blank" });
  const use = fakeElement("use", { "xlink:href": "https://example.invalid/u.svg", href: "#g1" });
  const js = fakeElement("a", { href: "javascript:alert(1)" });
  const spaced = fakeElement("a", { href: " #g1" });
  const all = [a, use, js, spaced];
  cleanDrawing({ querySelectorAll: (selector) => (selector === "*" ? all : []) });
  assert.deepEqual([...a.attrs.keys()], ["target"]);
  assert.deepEqual([...use.attrs], [["href", "#g1"]]);
  assert.deepEqual([...js.attrs.keys()], []);
  assert.deepEqual([...spaced.attrs.keys()], []);
});

test("the link cleaning forbids form: the element goes and its children stay", () => {
  const child = { child: true } as unknown as Node;
  const form = fakeElement("form", { action: "http://example.invalid/f" }, [child]);
  cleanDrawing({ querySelectorAll: (selector) => (selector === "form" ? [form] : []) });
  assert.deepEqual(replaced.get(form), [child]);
});

test("the link cleaning removes a template: querySelectorAll does not enter its content, so its links would stay", () => {
  const template = fakeElement("template", {});
  cleanDrawing({ querySelectorAll: (selector) => (selector === "template" ? [template] : []) });
  assert.ok(removed.has(template));
});

test("the link cleaning drops a src that does not start with data: on any element and keeps a data: src", () => {
  const img = fakeElement("img", { src: "x", alt: "a" });
  const remote = fakeElement("image", { src: "http://example.invalid/i.png" });
  const inline = fakeElement("img", { src: "data:image/png;base64,AAAA" });
  const all = [img, remote, inline];
  cleanDrawing({ querySelectorAll: (selector) => (selector === "*" ? all : []) });
  assert.deepEqual([...img.attrs.keys()], ["alt"]);
  assert.deepEqual([...remote.attrs.keys()], []);
  assert.deepEqual([...inline.attrs], [["src", "data:image/png;base64,AAAA"]]);
});
