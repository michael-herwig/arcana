// S-3564, S-3584 and S-3589 (C-3575 items 2 to 4, C-3590): a silent or twice-ready engine, a source
// the boot refuses, a boot that fails every render, five failing blocks and a click after them, and
// drawn strings that do not decode. The test boots are T11R12's, served only to the test build.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Locator, Page } from "@playwright/test";
import { addDiagramRecord } from "./diagram-fixtures.ts";
import type { Source } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";

const HEX_UI = join(import.meta.dirname, "..", "..");
const FRAMES = join(HEX_UI, "..", "hex", "tests", "fixtures", "t11", "frame");
const SMALL = readFileSync(join(FRAMES, "small.mmd"), "utf8");
/** Over the flowchart budget: the server writes `data-draw="click"`. */
const HEAVY = readFileSync(join(FRAMES, "heavy.mmd"), "utf8");

const FAILED = "diagram failed to draw";
const RELOAD = "Reload to draw more diagrams";

const smalls = (n: number): Source[] =>
  Array.from({ length: n }, (_, i) => {
    const name = `d${String(i + 1).padStart(2, "0")}`;
    return { name, src: SMALL.replace("Start", `Start ${name}`) };
  });

/** The same test, with the engine frame set of the named test boot (or the real one for `undefined`). */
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

/** Engine frames the page held: the most at once, and how many were ever made. */
async function countFrames(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const seen = { maxFrames: 0, created: 0 };
    const known = new WeakSet<Element>();
    Reflect.set(window, "__frames", seen);
    new MutationObserver(() => {
      const frames = document.querySelectorAll("iframe");
      seen.maxFrames = Math.max(seen.maxFrames, frames.length);
      for (const frame of frames) {
        if (known.has(frame)) continue;
        known.add(frame);
        seen.created += 1;
      }
    }).observe(document, { childList: true, subtree: true });
  });
}

const framesOf = (page: Page): Promise<{ maxFrames: number; created: number }> =>
  page.evaluate(() => Reflect.get(window, "__frames") as { maxFrames: number; created: number });

const pill = (block: Locator): Locator => block.locator("hex-pill.dg-pill");

/** A failed block: the pill says `text`, no stage is left, the source is open, the text alternative stays. */
async function expectFailed(page: Page, block: Locator, text: string, announced = true): Promise<void> {
  await expect(pill(block)).toHaveText(text, { timeout: 40_000 });
  await expect(block.locator(".stage")).toHaveCount(0);
  await expect(block.locator(".pic img")).toHaveCount(0);
  await expect(block.locator("details.dg-src")).toHaveAttribute("open", "");
  await expect(block.locator("details.dg-text")).toHaveCount(1);
  // The one polite region says it (the latest pill wins there); the figure has none of its own.
  if (announced) await expect(page.locator("hex-status")).toHaveText(text, { timeout: 10_000 });
  await expect(block.locator('[aria-live], [role="status"], [role="alert"]')).toHaveCount(0);
}

withBoot(undefined)("a parse error says the diagram line, in the block's own caption (C-3590)", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/parse.md", smalls(1));
  // The server accepts the source; the hidden source is made unparsable before the draw starts.
  await page.addInitScript(() => {
    const watch = new MutationObserver(() => {
      const source = document.querySelector("pre.src");
      if (source === null) return;
      watch.disconnect();
      source.textContent = "flowchart TD\n  A --> B\n  C -->\n";
    });
    watch.observe(document, { childList: true, subtree: true });
  });
  await hex.open(page, path);
  const block = page.locator("hex-diagram");
  await expect(pill(block)).toHaveText(/^diagram error, diagram line [1-9]\d*: ./, { timeout: 40_000 });
  // The block has no caption of its own: the pill makes one in the figure, not in the source view's code block.
  await expect(block.locator("figure > figcaption hex-pill.dg-pill")).toHaveCount(1);
  await expect(block.locator("details.dg-src hex-pill")).toHaveCount(0);
});

withBoot("silent")("an engine that never answers is removed after 10 s: the block in flight shows too slow, the next block gets a new engine (S-3564)", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/silent.md", smalls(2));
  await countFrames(page);
  // The page's clock stands still: the 10 s of the watchdog pass only when the test says so.
  const start = Date.now();
  await page.clock.install({ time: start });
  await page.clock.pauseAt(start + 1000);
  await hex.open(page, path);
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(2);
  // The 300 ms of quiet pass, the engine is made, and the frame says nothing.
  await page.clock.runFor(1000);
  await expect(page.locator("iframe")).toHaveCount(1);
  await page.clock.runFor(9_000);
  expect(await pill(blocks.first()).count(), "no pill before the 10 s are over").toBe(0);
  await page.clock.runFor(2_000);
  await page.clock.resume();

  await expectFailed(page, blocks.first(), "diagram too slow to draw");
  // The other block stayed queued, and now waits on a new frame document of its own.
  await expect(pill(blocks.last())).toHaveText("diagram too slow to draw", { timeout: 40_000 });
  const { maxFrames, created } = await framesOf(page);
  expect(maxFrames, "never two frames").toBe(1);
  expect(created, "one engine per block").toBe(2);
});

withBoot("twice")("a second ready shows diagram failed to draw and the engine is made again (S-3564)", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/twice.md", smalls(2));
  await countFrames(page);
  await hex.open(page, path);
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(2);
  await expectFailed(page, blocks.first(), FAILED);
  await expect(pill(blocks.last())).toHaveText(FAILED, { timeout: 40_000 });
  const { maxFrames, created } = await framesOf(page);
  expect(maxFrames).toBe(1);
  expect(created).toBe(2);
});

withBoot(undefined)("a source the boot refuses removes the engine; the next block draws on a new one (S-3584)", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/refused.md", smalls(2));
  // The server's own gate refuses a directive first, so the first block's hidden source is given
  // one after the server let the page through, before the 300 ms of quiet that start a draw.
  await page.addInitScript(() => {
    const watch = new MutationObserver(() => {
      const source = document.querySelector("pre.src");
      if (source === null) return;
      watch.disconnect();
      source.textContent = `%%{init: {"theme": "dark"}}%%\n${source.textContent}`;
    });
    watch.observe(document, { childList: true, subtree: true });
  });
  await countFrames(page);
  await hex.open(page, path);
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(2);
  await expectFailed(page, blocks.first(), "diagram refused: Mermaid found configuration in the source");
  await expect(blocks.last().locator(".pic img")).toHaveCount(1, { timeout: 60_000 });
  await expect(pill(blocks.last())).toHaveCount(0);
  await expect(page.locator("iframe")).toHaveCount(1);
  const { maxFrames, created } = await framesOf(page);
  expect(maxFrames, "never two frames").toBe(1);
  expect(created, "the refused block's engine was replaced").toBe(2);
});

withBoot("fails-render")("a boot that fails each render: five engines, then Reload to draw more diagrams, and a click still draws (S-3584)", async ({ hex, page }) => {
  test.setTimeout(180_000);
  const sources = [...smalls(7), { name: "heavy", src: HEAVY }];
  const path = addDiagramRecord(hex, "docs/fails.md", sources);
  await countFrames(page);
  await hex.open(page, path);
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(8);

  for (let i = 0; i < 7; i += 1) {
    const block = blocks.nth(i);
    await block.scrollIntoViewIfNeeded();
    if (i < 5) await expectFailed(page, block, FAILED, false);
    else {
      // Waiting blocks keep their stage and offer the press.
      await expect(pill(block)).toHaveText(RELOAD, { timeout: 40_000 });
      await expect(block.locator(".stage")).toHaveCount(1);
      await expect(block.getByRole("button", { name: "Draw diagram" })).toBeVisible();
    }
  }
  let seen = await framesOf(page);
  expect(seen.maxFrames, "never two frames").toBe(1);
  expect(seen.created, "the first engine and four replacements").toBe(5);

  // A click draws with a fresh engine, which fails again.
  const heavy = blocks.last();
  await heavy.scrollIntoViewIfNeeded();
  await heavy.getByRole("button", { name: "Draw diagram" }).click();
  await expectFailed(page, heavy, FAILED);
  seen = await framesOf(page);
  expect(seen.created, "a fresh engine for the click").toBe(6);
  expect(seen.maxFrames).toBe(1);
  // The press on a waiting auto block draws too, and its failure replaces the Reload note.
  const waiting = blocks.nth(5);
  await waiting.scrollIntoViewIfNeeded();
  await waiting.getByRole("button", { name: "Draw diagram" }).click();
  await expect(pill(waiting)).toHaveText(FAILED, { timeout: 40_000 });
  await expect(waiting.locator(".stage")).toHaveCount(0);
  expect((await framesOf(page)).created).toBe(7);
});

withBoot(undefined)("after four replacements no automatic draw starts for the page life, even on a fresh engine a click made (S-3584)", async ({ hex, page }) => {
  test.setTimeout(240_000);
  const fence = ({ name, src }: Source): string => `## ${name}\n\n\`\`\`mermaid\n${src.trimEnd()}\n\`\`\`\n`;
  const filler = Array.from({ length: 90 }, (_, i) => `Filler line ${String(i)}.`).join("\n\n");
  const [late] = smalls(1).map(({ src }) => ({ name: "late", src }));
  if (late === undefined) throw new Error("one source");
  // Five refused blocks use up the first engine and four replacements; the click block and the late block come after.
  hex.editRecord("docs/spent.md", `# Spent\n\n${[...smalls(5), { name: "heavy", src: HEAVY }].map(fence).join("\n")}\n${filler}\n\n${fence(late)}`);
  hex.commit("spent record");
  // The server accepts the sources; each of the first five is given a configuration line before the draw starts.
  await page.addInitScript(() => {
    const done = new WeakSet<Element>();
    let count = 0;
    new MutationObserver(() => {
      for (const source of document.querySelectorAll("pre.src")) {
        if (count >= 5 || done.has(source)) continue;
        done.add(source);
        count += 1;
        source.textContent = `%%{init: {"theme": "dark"}}%%\n${source.textContent}`;
      }
    }).observe(document, { childList: true, subtree: true });
  });
  await countFrames(page);
  await hex.open(page, "/r/docs/spent.md");
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(7);
  for (let i = 0; i < 5; i += 1) {
    await blocks.nth(i).scrollIntoViewIfNeeded();
    await expectFailed(page, blocks.nth(i), "diagram refused: Mermaid found configuration in the source", false);
  }
  expect((await framesOf(page)).created, "the first engine and four replacements").toBe(5);

  // A click draws on a fresh, healthy engine.
  const heavy = blocks.nth(5);
  await heavy.scrollIntoViewIfNeeded();
  await heavy.getByRole("button", { name: "Draw diagram" }).click();
  await expect(heavy.locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
  expect((await framesOf(page)).created, "a fresh engine for the click").toBe(6);

  // A block that comes into view afterwards is not drawn on it; it offers the press instead.
  const last = blocks.last();
  await last.scrollIntoViewIfNeeded();
  await expect(pill(last)).toHaveText(RELOAD, { timeout: 40_000 });
  await expect(last.locator(".pic img")).toHaveCount(0);
  await last.getByRole("button", { name: "Draw diagram" }).click();
  await expect(last.locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
});

withBoot("bad-image")("drawn strings that do not decode as an image show diagram failed to draw and open the source (S-3589)", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/bad-image.md", smalls(2));
  await countFrames(page);
  await hex.open(page, path);
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(2);
  await expectFailed(page, blocks.first(), FAILED);
  await expect(pill(blocks.last())).toHaveText(FAILED, { timeout: 40_000 });
  // An answered render keeps the engine: both blocks went through the one frame.
  const { maxFrames, created } = await framesOf(page);
  expect(maxFrames).toBe(1);
  expect(created).toBe(1);
});
