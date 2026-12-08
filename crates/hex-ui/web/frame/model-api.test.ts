// Pins the @internal Mermaid API the frame's `model` counts read, against the oracle package's
// Mermaid under jsdom. Skips without `oracle/node_modules`; HEX_T11_ORACLE_REQUIRED=1 turns a
// missing install into a failure, because a skip there would let a version bump go unchecked.

import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";

import { start, type Env, type MermaidLike, type MessageLike } from "./boot.ts";
import { isDrawn, isModel } from "./messages.ts";

const oracle = fileURLToPath(new URL("../../oracle/", import.meta.url));
const required = process.env.HEX_T11_ORACLE_REQUIRED === "1";
const skip = !required && !existsSync(`${oracle}node_modules`) ? "oracle/node_modules is absent" : false;

// family prefix, source, accessors, then the node and edge counts the fixture must give.
const FIXTURES = [
  ["flowchart", "flowchart TD\n  A[Start] --> B{Ok}\n  B -->|yes| C\n  B -->|no| D\n  C --> D", ["getVertices", "getEdges"], 4, 4],
  [
    "sequence",
    "sequenceDiagram\n  participant A\n  participant B\n  A->>B: hi\n  loop every\n    B-->>A: ok\n  end",
    ["getActors", "getMessages"],
    2,
    2,
  ],
  ["er", "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  ORDER ||--|{ LINE : contains", ["getEntities", "getRelationships"], 3, 2],
  ["state", "stateDiagram-v2\n  Idle --> Busy\n  Busy --> Done", ["getStates", "getRelations"], 3, 2],
  ["class", "classDiagram\n  Animal <|-- Dog\n  Animal <|-- Cat", ["getClasses", "getRelations"], 3, 2],
] as const;

const load = async (): Promise<MermaidLike> => {
  const { mermaid } = (await import(pathToFileURL(`${oracle}env.mjs`).href)) as { mermaid: MermaidLike };
  return mermaid;
};

for (const [family, src, accessors, nodes, edges] of FIXTURES) {
  void test(`mermaid ${family}: the accessors exist and the boot counts ${String(nodes)} nodes, ${String(edges)} edges`, { skip }, async () => {
    const mermaid = await load();
    assert.equal(typeof mermaid.mermaidAPI.getDiagramFromText, "function");
    const { type, db } = await mermaid.mermaidAPI.getDiagramFromText(src);
    assert.ok(type.startsWith(family), type);
    for (const name of accessors) assert.equal(typeof (db as Record<string, unknown>)[name], "function", name);

    // Real parse and model; only the drawing and its serialisation are stubbed.
    const posted: unknown[] = [];
    let modelPosted = (): void => undefined;
    const modelSeen = new Promise<void>((resolve) => {
      modelPosted = resolve;
    });
    const parent = {
      postMessage: (m: unknown) => {
        posted.push(m);
        if (isModel(m)) modelPosted();
      },
    };
    let handler: ((e: MessageLike) => Promise<void>) | undefined;
    const origin = "http://127.0.0.1:7777";
    const env: Env = {
      self: {},
      parent,
      href: `${origin}/d/x/frame.html`,
      mermaid: { ...mermaid, render: () => Promise.resolve({ svg: "<svg/>" }) },
      themeCss: "",
      tokens: [],
      surface: { insert: () => ({ w: 1, h: 1 }), resolve: () => ({}), serialise: () => "<svg/>", clear: () => undefined },
      listen: (h) => {
        handler = h;
      },
    };
    start(env);
    assert.ok(handler);
    posted.length = 0;
    await handler({ source: parent, origin, data: { v: 2, type: "render", id: 5, src } });
    // `model` follows `drawn` from a count the handler does not await (boot.ts `counting`).
    await Promise.race([modelSeen, new Promise((resolve) => setTimeout(resolve, 5_000).unref())]);
    const [drawn, model] = posted;
    assert.ok(isDrawn(drawn), JSON.stringify(drawn));
    assert.ok(isModel(model), JSON.stringify(model));
    assert.deepEqual([model.id, model.nodes, model.edges], [5, nodes, edges]);
  });
}
