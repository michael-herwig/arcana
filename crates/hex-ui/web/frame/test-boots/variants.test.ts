import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test as nodeTest } from "node:test";
import { fileURLToPath } from "node:url";

import { build } from "esbuild";

import type { Env, MessageLike } from "../boot.ts";
import { isDrawn, isFrameError, isModel, isReady } from "../messages.ts";
import { VARIANTS, variantSource } from "./variants.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void | Promise<void>): void => {
  void nodeTest(name, run);
};

const NAMES = [
  "silent", "twice", "wrong-counts", "navigates", "no-guard", "fails-render", "bad-image", "focus-steal", "hostile-drawn",
];
const BOOT = readFileSync(new URL("../boot.ts", import.meta.url), "utf8");
const ORIGIN = "http://127.0.0.1:7777";

test("test_boots_differ_only_as_named", () => {
  assert.deepEqual(Object.keys(VARIANTS).sort(), [...NAMES].sort());
  for (const name of NAMES) {
    const variant = VARIANTS[name];
    assert.ok(variant && variant.named.length > 0, `${name} names its behaviour`);
    assert.ok(variant.patches.length <= 2, `${name} is a small variant`);
    const source = variantSource(BOOT, name);
    assert.notEqual(source, BOOT, `${name} changes boot.ts`);
    // Undoing the named patches gives boot.ts back byte for byte: nothing else differs.
    const undone = variant.patches.reduce((text, { from, to }) => {
      assert.equal(text.split(to).length - 1, 1, `${name}: patch text occurs once in the variant`);
      return text.replace(to, () => from);
    }, source);
    assert.equal(undone, BOOT, `${name} differs from boot.ts beyond its patches`);
  }
});

test("a patch that no longer matches boot.ts exactly once throws", () => {
  assert.throws(() => variantSource(BOOT.replace("await answer(id, src);", ""), "navigates"), /not found exactly once/);
  assert.throws(() => variantSource(BOOT, "no-such-boot"), /no test boot named/);
});

type Handler = (event: MessageLike) => Promise<void>;

/** The variant bundled as ESM and run through `start` with a fake Mermaid, like boot.test.ts does for boot.ts. */
async function run(
  name: string,
  src = "flowchart TD\nA-->B",
  globals: Record<string, unknown> = {},
): Promise<{ posted: unknown[]; calls: string[] }> {
  const result = await build({
    stdin: {
      contents: variantSource(BOOT, name),
      resolveDir: fileURLToPath(new URL("..", import.meta.url)),
      loader: "ts",
      sourcefile: "boot.ts",
    },
    bundle: true,
    format: "esm",
    platform: "neutral",
    write: false,
    logLevel: "silent",
  });
  const code = result.outputFiles[0]?.text ?? "";
  const loaded = (await import(`data:text/javascript;base64,${Buffer.from(code).toString("base64")}`)) as {
    start: (env: Env) => void;
  };

  const posted: unknown[] = [];
  const calls: string[] = [];
  const parent = { postMessage: (m: unknown) => posted.push(m) };
  let handler: Handler | undefined;
  loaded.start({
    self: {},
    parent,
    href: `${ORIGIN}/d/h/frame.html`,
    mermaid: {
      initialize: () => calls.push("initialize"),
      detectType: () => {
        calls.push("detectType");
        return "flowchart-v2";
      },
      // Only a directive carries config, as in Mermaid; the real boot refuses it.
      parse: (text: string) =>
        Promise.resolve({ diagramType: "flowchart-v2", ...(text.includes("%%{") ? { config: { foreign: true } } : {}) }),
      render: () => Promise.resolve({ svg: "<svg/>" }),
      mermaidAPI: {
        getConfig: () => ({}),
        getDiagramFromText: () =>
          Promise.resolve({ type: "flowchart-v2", db: { getVertices: () => new Map([[1, 1], [2, 2], [3, 3]]), getEdges: () => [1, 2] } }),
      },
    },
    themeCss: "",
    tokens: [],
    surface: { insert: () => ({ w: 640, h: 480 }), resolve: () => ({}), serialise: () => "<svg></svg>", clear: () => undefined },
    listen: (h) => {
      handler = h;
    },
  });
  // Stubbed only now: a `window` while the module loads would make its bundle start itself.
  Object.assign(globalThis, globals);
  try {
    await handler?.({ source: parent, origin: ORIGIN, data: { v: 2, type: "render", id: 7, src } });
  } finally {
    for (const key of Object.keys(globals)) Reflect.deleteProperty(globalThis, key);
  }
  return { posted, calls };
}

test("silent posts nothing", async () => {
  assert.deepEqual((await run("silent")).posted, []);
});

test("twice posts ready twice", async () => {
  const { posted } = await run("twice");
  assert.equal(posted.filter(isReady).length, 2);
});

test("wrong-counts posts counts unlike the model's", async () => {
  const model = (await run("wrong-counts")).posted.find(isModel);
  assert.ok(model, "a model message");
  assert.notDeepEqual([model.nodes, model.edges], [3, 2]);
});

test("navigates sends its window to the render's src", async () => {
  const assigned: string[] = [];
  await run("navigates", "http://example.invalid/", { window: { location: { assign: (url: string) => assigned.push(url) } } });
  assert.deepEqual(assigned, ["http://example.invalid/"]);
});

test("no-guard sends a directive and a foreign config on to Mermaid", async () => {
  const { posted, calls } = await run("no-guard", '%%{init:{"dompurifyConfig":{"SAFE_FOR_TEMPLATES":true}}}%%\nflowchart TD\nA-->B');
  assert.ok(calls.includes("detectType"), "the source reached Mermaid");
  assert.ok(posted.some(isDrawn), "and was drawn");
});

test("fails-render answers a render with error kind render", async () => {
  const error = (await run("fails-render")).posted.find(isFrameError);
  assert.ok(error, "an error message");
  assert.equal(error.kind, "render");
  assert.equal(error.id, 7);
});

test("bad-image posts drawn strings the schema accepts", async () => {
  const drawn = (await run("bad-image")).posted.find(isDrawn);
  assert.ok(drawn, "a schema-valid drawn message");
  assert.equal(drawn.id, 7);
});

test("focus-steal focuses its document element during a render, then answers", async () => {
  const focused: string[] = [];
  const documentElement = { setAttribute: () => undefined, focus: () => focused.push("focus") };
  const { posted } = await run("focus-steal", undefined, { document: { documentElement } });
  assert.ok(posted.some(isDrawn), "the render is still answered");
  assert.deepEqual(focused, ["focus"]);
});

test("hostile-drawn posts strings carrying every hostile construct", async () => {
  const drawn = (await run("hostile-drawn")).posted.find(isDrawn);
  assert.ok(drawn, "a schema-valid drawn message");
  for (const part of ["<script>", "onload=", '<image href="http://', "<a href=", "<style>@import", "<use href="]) {
    assert.ok(drawn.light.includes(part) && drawn.dark.includes(part), `both copies hold ${part}`);
  }
});
