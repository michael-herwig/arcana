// S-3560, S-3580 (C-3576, C-3594): forged messages. Toward the page: from the engine's own window with
// a message that breaks one rule of the schema or the order, and from other windows with a well-formed one;
// each is dropped and the block does not change. Toward the engine: a `render` that breaks the schema or
// comes from a window other than its parent is never answered. Inside the frame the origin facts hold, and
// `frame.html` at top level runs no Mermaid. The page's schema rules are `web/frame/messages.ts`; this spec
// posts at the real client and the real `boot.js`.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { addDiagramRecord } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";
import type { Frame, Page } from "@playwright/test";

const HEX_UI = join(import.meta.dirname, "..", "..");
const SMALL = readFileSync(join(HEX_UI, "..", "hex", "tests", "fixtures", "t11", "frame", "small.mmd"), "utf8");
const FLOW = "flowchart TD\n  A-->B\n";

/** A boot that posts nothing, not even `ready`: the page's job stays outstanding, so only forged messages reach it. */
const silent = test.extend<{ hex: Console }>({
  hex: async ({}, use) => {
    const hex = await startConsole([], { HEX_TEST_FRAME_SET: join(HEX_UI, "frame", "dist", "test", "silent") });
    try {
      await use(hex);
    } finally {
      await hex.stop();
    }
  },
});

interface Reply {
  type: string;
  id?: number;
}

/** Kinds of forged message the engine's own window posts to its parent; each is built inside the frame. */
const FORGERIES = [
  "drawn: version 1",
  "drawn: an extra key",
  "drawn: id as a string",
  "drawn: id 0",
  "drawn: id not outstanding",
  "drawn: width NaN",
  "drawn: height Infinity",
  "drawn: width over 20,000",
  "drawn: a string over 2 MiB",
  "drawn: a string not starting <svg",
  "drawn: a missing key",
  "model: before any answer",
  "model: version 1",
  "error: version 1",
  "error: an unknown kind",
  "ready: an extra key",
] as const;

const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>';
const SVG_2 = '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"></svg>';

/** The engine frame the page made, once it exists. */
async function engineFrame(page: Page): Promise<Frame> {
  await expect.poll(() => page.frames().some((f) => f.url().endsWith("/frame.html")), { timeout: 60_000 }).toBe(true);
  const frame = page.frames().find((f) => f.url().endsWith("/frame.html"));
  if (!frame) throw new Error("no engine frame");
  return frame;
}

/** Collects every string message the page window hears, so a test can wait for its own marker (messages keep their order per source). */
const listenForMarks = async (page: Page): Promise<void> => {
  await page.addInitScript(() => {
    if (window !== window.top) return;
    const marks: string[] = [];
    Reflect.set(window, "__marks", marks);
    addEventListener("message", (event) => {
      if (typeof event.data === "string" && event.data.startsWith("__mark")) marks.push(event.data);
    });
  });
};

const marked = (page: Page, mark: string): Promise<unknown> =>
  page.waitForFunction((m) => (Reflect.get(window, "__marks") as string[]).includes(m), mark);

/** From inside the engine frame: each forged message to `parent`, then the marker. */
async function forgeFromEngine(page: Page, frame: Frame, kinds: readonly string[], mark: string): Promise<void> {
  await frame.evaluate(
    ({ kinds, mark, svg }) => {
      const base = { v: 2, type: "drawn", id: 1, w: 10, h: 10, light: svg, dark: svg };
      const build = (kind: string): unknown => {
        switch (kind) {
          case "drawn: version 1": return { ...base, v: 1 };
          case "drawn: an extra key": return { ...base, extra: 1 };
          case "drawn: id as a string": return { ...base, id: "1" };
          case "drawn: id 0": return { ...base, id: 0 };
          case "drawn: id not outstanding": return { ...base, id: 7 };
          case "drawn: width NaN": return { ...base, w: Number.NaN };
          case "drawn: height Infinity": return { ...base, h: Number.POSITIVE_INFINITY };
          case "drawn: width over 20,000": return { ...base, w: 25_000 };
          case "drawn: a string over 2 MiB": return { ...base, light: `<svg${"x".repeat(2_097_153 - 4)}` };
          case "drawn: a string not starting <svg": return { ...base, dark: `<!-- -->${svg}` };
          case "drawn: a missing key": return { v: 2, type: "drawn", id: 1, w: 10, h: 10, light: svg };
          case "model: before any answer": return { v: 2, type: "model", id: 1, nodes: 9_999, edges: 9_999 };
          case "model: version 1": return { v: 1, type: "model", id: 1, nodes: 9_999, edges: 9_999 };
          case "error: version 1": return { v: 1, type: "error", id: 1, kind: "render", line: null, message: "forged" };
          case "error: an unknown kind": return { v: 2, type: "error", id: 1, kind: "other", line: null, message: "forged" };
          case "ready: an extra key": return { v: 2, type: "ready", extra: 1 };
          default: throw new Error(`no forgery named ${kind}`);
        }
      };
      for (const kind of kinds) parent.postMessage(build(kind), "*");
      parent.postMessage(mark, "*");
    },
    { kinds, mark, svg: SVG },
  );
  await marked(page, mark);
}

/** One valid message of version 2 from the engine's window. */
const post = (frame: Frame, message: object): Promise<void> =>
  frame.evaluate((m) => { parent.postMessage(m, "*"); }, message);

const popupOf = async (page: Page, url: string): Promise<Page> => {
  const [popup] = await Promise.all([
    page.waitForEvent("popup"),
    page.evaluate((u) => { window.open(u); }, url),
  ]);
  return popup;
};

silent("toward the page: forged messages change nothing; the engine's valid ones still do (S-3560, S-3580)", async ({ hex, page }) => {
  test.setTimeout(180_000);
  const path = addDiagramRecord(hex, "docs/forged.md", [{ name: "small", src: SMALL }]);
  await listenForMarks(page);
  await hex.open(page, path);
  const block = page.locator("hex-diagram");
  const frame = await engineFrame(page);
  // The frame hears the page's renders, so the test knows which id is outstanding.
  await frame.evaluate(() => {
    const seen: unknown[] = [];
    Reflect.set(window, "__renders", seen);
    addEventListener("message", (event) => { if (event.source === parent) seen.push(event.data); });
  });
  await post(frame, { v: 2, type: "ready" });
  await frame.waitForFunction(() => (Reflect.get(window, "__renders") as { id?: number }[]).some((m) => m.id === 1));

  await forgeFromEngine(page, frame, FORGERIES, "__mark-engine");
  // Well-formed messages from windows that are not the engine: the page's own and a same-origin popup (`frame.html` at top level has no opener).
  const valid = { v: 2, type: "drawn", id: 1, w: 10, h: 10, light: SVG, dark: SVG };
  await page.evaluate((m) => { window.postMessage(m, "*"); window.postMessage("__mark-self", "*"); }, valid);
  await marked(page, "__mark-self");
  const plain = await popupOf(page, "about:blank");
  await plain.evaluate((m) => { const top = window.opener as Window; top.postMessage(m, "*"); top.postMessage("__mark-popup", "*"); }, valid);
  await marked(page, "__mark-popup");

  await expect(block.locator(".pic img"), "no forged drawn made an image").toHaveCount(0);
  await expect(page.locator("hex-pill.dg-pill"), "no forged error or model said anything").toHaveCount(0);
  await expect(block.locator(".stage")).toHaveCount(1);

  // The engine's own valid `drawn` is the control: the listener was alive all along, and a second one changes nothing.
  await post(frame, valid);
  const img = block.locator(".pic img");
  await expect(img).toHaveCount(1);
  const first = await img.getAttribute("src");
  expect(first).toContain(encodeURIComponent("<svg"));
  await post(frame, { ...valid, light: SVG_2, dark: SVG_2 });
  await post(frame, { v: 2, type: "model", id: 7, nodes: 9_999, edges: 9_999 });
  await post(frame, "__mark-second" as unknown as object);
  await marked(page, "__mark-second");
  expect(await img.getAttribute("src"), "a second drawn for the same id is dropped").toBe(first);
  await expect(page.locator("hex-pill.dg-pill"), "a model for another id is dropped").toHaveCount(0);
  // The model of the answered id is heard once: counts as the block's say nothing; a second one with other counts is dropped.
  const pic = block.locator(".pic");
  const nodes = Number(await pic.getAttribute("data-nodes"));
  const edges = Number(await pic.getAttribute("data-edges"));
  await post(frame, { v: 2, type: "model", id: 1, nodes, edges });
  await post(frame, { v: 2, type: "model", id: 1, nodes: nodes + 1, edges });
  await post(frame, "__mark-model" as unknown as object);
  await marked(page, "__mark-model");
  await expect(page.locator("hex-pill.dg-pill"), "a second model is dropped").toHaveCount(0);
  expect(await page.locator("iframe").count()).toBe(1);
});

test.describe("toward the engine", () => {
  test("inside the frame: the console origin in its URL, an opaque origin, no parent document", async ({ hex, page }) => {
    const frame = await rawFrame(hex, page);
    const facts = await frame.evaluate(() => {
      let reads: string;
      try {
        reads = parent.document.title;
      } catch (e) {
        reads = e instanceof Error ? e.name : "threw";
      }
      // `location.origin` is the URL's origin; the document's own origin is `origin`.
      return { href: new URL(location.href).origin, own: origin, parentDocument: reads };
    });
    expect(facts.href, "the URL's origin is the console's").toBe(new URL(page.url()).origin);
    expect(facts.own, "the frame's own origin is opaque").toBe("null");
    expect(facts.parentDocument, "reading parent.document throws").toBe("SecurityError");
  });

  test("a render that breaks the schema, or comes from another window, is never answered", async ({ hex, page }) => {
    test.setTimeout(120_000);
    const frame = await rawFrame(hex, page);
    const engine = (message: unknown): Promise<void> =>
      page.evaluate((m) => { (document.getElementById("engine") as HTMLIFrameElement).contentWindow?.postMessage(m, "*"); }, message);
    const good = { v: 2, type: "render", id: 2, src: FLOW };
    // From the parent: a message that breaks one rule each.
    await engine({ ...good, v: 1 });
    await engine({ ...good, extra: 1 });
    await engine({ ...good, id: "2" });
    await engine({ ...good, id: 0 });
    await engine({ ...good, id: 1.5 });
    await engine({ ...good, src: 2 });
    await engine({ v: 2, type: "render", id: 2 });
    await engine("render");
    await engine(null);
    // From other windows, well formed: the engine's own, and a same-origin popup that reaches it through the opener.
    await frame.evaluate((m) => { postMessage(m, "*"); }, good);
    const popup = await popupOf(page, "about:blank");
    await popup.evaluate((m) => {
      ((window.opener as Window).document.getElementById("engine") as HTMLIFrameElement).contentWindow?.postMessage(m, "*");
    }, good);
    // The control, from the parent: answered, and the first answer is this one, so nothing before it was drawn or refused.
    await engine({ ...good, id: 9 });
    await page.waitForFunction(() => (Reflect.get(window, "__replies") as Reply[]).some((m) => m.type === "drawn"));
    const replies = await page.evaluate(() => Reflect.get(window, "__replies") as Reply[]);
    expect(replies.filter((m) => m.type !== "ready" && m.type !== "model").map((m) => `${m.type} ${String(m.id)}`)).toEqual(["drawn 9"]);
  });

  test("frame.html at top level runs no Mermaid", async ({ hex, page }) => {
    hex.editRecord("docs/plain.md", "# Plain\n\nNo diagram.\n");
    hex.commit("plain");
    await hex.open(page, "/r/docs/plain.md");
    const hash = await page.locator('meta[name="hex-frame"]').getAttribute("content");
    const top = await page.context().newPage();
    await top.goto(new URL(`/d/${hash ?? ""}/frame.html`, page.url()).href);
    const facts = await top.evaluate(async () => {
      const engine = Reflect.get(window, "mermaid") as { mermaidAPI: { getConfig(): { maxTextSize?: number } } } | undefined;
      const heard: unknown[] = [];
      addEventListener("message", (event) => { heard.push(event.data); });
      postMessage({ v: 2, type: "render", id: 1, src: "flowchart TD\n  A-->B\n" }, "*");
      await new Promise((resolve) => setTimeout(resolve, 1_500));
      return { top: window === window.parent, size: engine?.mermaidAPI.getConfig().maxTextSize, heard: heard.length };
    });
    expect(facts.top).toBe(true);
    expect(facts.size, "initialize was never called: the engine's own cap is not set").not.toBe(16_384);
    expect(facts.heard, "its own message is all it hears: no answer to the render").toBe(1);
    await expect(top.locator("svg")).toHaveCount(0);
  });
});

/** Opens a page with no diagram, embeds the real `frame.html` as the page's own client would, and resolves once the engine said `ready`. */
async function rawFrame(hex: Console, page: Page): Promise<Frame> {
  hex.editRecord("docs/plain.md", "# Plain\n\nNo diagram.\n");
  hex.commit("plain");
  await hex.open(page, "/r/docs/plain.md");
  const hash = await page.locator('meta[name="hex-frame"]').getAttribute("content");
  if (!hash) throw new Error("the page names no frame set");
  const url = new URL(`/d/${hash}/frame.html`, page.url()).href;
  await page.evaluate((src) => {
    const seen: Reply[] = [];
    Reflect.set(window, "__replies", seen);
    const frame = document.createElement("iframe");
    frame.id = "engine";
    frame.setAttribute("sandbox", "allow-scripts");
    addEventListener("message", (event) => {
      if (event.source === frame.contentWindow) seen.push(event.data as Reply);
    });
    frame.src = src;
    document.body.append(frame);
  }, url);
  await page.waitForFunction(() => (Reflect.get(window, "__replies") as Reply[]).some((m) => m.type === "ready"));
  const frame = page.frames().find((f) => f.url() === url);
  if (!frame) throw new Error(`no frame at ${url}`);
  return frame;
}
