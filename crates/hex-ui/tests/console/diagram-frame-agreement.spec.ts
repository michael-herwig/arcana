// S-3569 (C-3589, C-3590): the frame's `model` counts against the block's `data-nodes` and
// `data-edges`. A boot that posts other counts gets the "may differ" pill, announced through the
// page's one live region, with the drawing kept and nothing sent to the server; the real boot's
// counts agree with the reader's on the seven release 1 examples.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { addDiagramRecord, examples } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";

const HEX_UI = join(import.meta.dirname, "..", "..");
const SMALL = readFileSync(join(HEX_UI, "..", "hex", "tests", "fixtures", "t11", "frame", "small.mmd"), "utf8");

const MAY_DIFFER = "Diagram as text may differ from the drawing";

const withBoot = (name: string | undefined) =>
  test.extend<{ hex: Console }>({
    hex: async ({}, use) => {
      const env: Record<string, string> = name === undefined ? {} : { HEX_TEST_FRAME_SET: join(HEX_UI, "frame", "dist", "test", name) };
      const hex = await startConsole([], env);
      try {
        await use(hex);
      } finally {
        await hex.stop();
      }
    },
  });

withBoot("wrong-counts")("counts unlike the block's show the may-differ pill; the drawing stays and nothing is sent (S-3569)", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/wrong-counts.md", [{ name: "small", src: SMALL }]);
  const sent: string[] = [];
  page.on("request", (request) => {
    if (request.method() !== "GET") sent.push(`${request.method()} ${request.url()}`);
  });
  // The page's socket says hello and subscribes; any other frame it sends is a message the drawing caused.
  page.on("websocket", (socket) => {
    socket.on("framesent", (frame) => {
      const body: unknown = JSON.parse(String(frame.payload));
      const type: unknown = typeof body === "object" && body !== null ? Reflect.get(body, "type") : undefined;
      if (type !== "hello" && type !== "subscribe") sent.push(`websocket ${String(type)}`);
    });
  });
  await hex.open(page, path);
  const block = page.locator("hex-diagram");
  await expect(block.locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
  const pill = block.locator("hex-pill.dg-pill");
  await expect(pill).toHaveText(MAY_DIFFER);
  await expect(page.locator("hex-status")).toHaveText(MAY_DIFFER, { timeout: 10_000 });
  await expect(block.locator('[aria-live], [role="status"], [role="alert"]')).toHaveCount(0);
  // The drawing is kept, with its stage; the text alternative is there to be compared.
  await expect(block.locator(".stage")).toHaveCount(1);
  await expect(block.locator("details.dg-text")).toHaveCount(1);
  expect(sent, "nothing posted to the server").toEqual([]);
});

withBoot(undefined)("the real boot's counts agree with the reader's on the seven examples: no pill", async ({ hex, page }) => {
  test.setTimeout(180_000);
  const sources = examples();
  const path = addDiagramRecord(hex, "docs/agree.md", sources);
  // Each `model` the frame posts reaches the page's own listener, which runs after this one.
  await page.addInitScript(() => {
    if (window !== window.top) return;
    Reflect.set(window, "__models", 0);
    addEventListener("message", (event) => {
      const data: unknown = event.data;
      if (typeof data === "object" && data !== null && Reflect.get(data, "type") === "model") Reflect.set(window, "__models", Number(Reflect.get(window, "__models")) + 1);
    });
  });
  await hex.open(page, path);
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(7);
  for (let i = 0; i < 7; i += 1) await blocks.nth(i).scrollIntoViewIfNeeded();
  await expect(page.locator("hex-diagram .pic img")).toHaveCount(7, { timeout: 120_000 });
  // `model` follows `drawn` by a message: every block has had its answer before the pill count counts.
  await expect.poll(() => page.evaluate(() => Number(Reflect.get(window, "__models")))).toBe(7);
  await expect(page.locator("hex-pill.dg-pill")).toHaveCount(0);
});
