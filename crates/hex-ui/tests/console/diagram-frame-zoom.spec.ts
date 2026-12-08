// S-3566 as amended, S-3532 as amended (C-3541, C-3575 items 6 and 7): Fit and the zoom buttons
// resize the image's CSS width and height from `drawn`'s size and send the engine nothing; the
// steps are 50% to 200% by 25% with `aria-disabled` at the limits; a side stays within 20,000 px
// and width x height within 16,000,000 px squared; no scrollbar appears inside the stage; the
// wheel only scrolls; Copy source puts the raw source on the clipboard.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Locator, Page } from "@playwright/test";
import { addDiagramRecord } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";

const SMALL = readFileSync(
  join(import.meta.dirname, "..", "..", "..", "hex", "tests", "fixtures", "t11", "frame", "small.mmd"),
  "utf8",
);

/** A sequence diagram: `messages` messages walking over `parts` participants, each label `label` plus a number. */
const sequence = (parts: number, messages: number, label: string): string => {
  const names = Array.from({ length: parts }, (_, i) => `P${String(i)}`);
  const lines = ["sequenceDiagram", ...names.map((name) => `  participant ${name}`)];
  for (let i = 0; i < messages; i += 1) {
    const from = i % (parts - 1);
    lines.push(`  ${names[from] ?? ""}->>${names[from + 1] ?? ""}: ${label} ${String(i)}`);
  }
  return lines.join("\n");
};

/** Wider than any column, short enough that a fitted image has no vertical scrollbar. */
const WIDE = sequence(20, 10, "a message label that is long enough to widen the gap");
/** Natural size under the area limit, twice its size over it. */
const CLAMP = sequence(12, 60, "a message label of some length");

const MAX_SIDE = 20_000;
const MAX_AREA = 16_000_000;

/** The image's CSS width and height, as the page set them. */
const sizeOf = (img: Locator): Promise<[number, number]> =>
  img.evaluate((el: HTMLElement): [number, number] => [Number.parseFloat(el.style.width), Number.parseFloat(el.style.height)]);

/** No scrollbar inside the stage: nothing of the image is out of reach of the page's own scroll. */
const unscrolled = (stage: Locator): Promise<boolean> =>
  stage.evaluate((el: HTMLElement) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight);

/** The `type` of every message the engine frame receives. */
async function countFrameMessages(page: Page): Promise<void> {
  await page.addInitScript(() => {
    if (window !== window.top) {
      addEventListener("message", (event) => {
        const data: unknown = event.data;
        if (typeof data === "object" && data !== null) {
          const type: unknown = Reflect.get(data, "type");
          parent.postMessage({ probe: type }, "*");
        }
      });
      return;
    }
    Reflect.set(window, "__frameMessages", [] as unknown[]);
    addEventListener("message", (event) => {
      const data: unknown = event.data;
      if (typeof data === "object" && data !== null && Reflect.has(data, "probe")) {
        (Reflect.get(window, "__frameMessages") as unknown[]).push(Reflect.get(data, "probe"));
      }
    });
  });
}

const messages = (page: Page): Promise<unknown[]> => page.evaluate(() => [...(Reflect.get(window, "__frameMessages") as unknown[])]);

async function drawAll(page: Page, count: number): Promise<Locator> {
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(count);
  for (let i = 0; i < count; i += 1) await blocks.nth(i).scrollIntoViewIfNeeded();
  await expect(page.locator("hex-diagram .pic img")).toHaveCount(count, { timeout: 90_000 });
  return blocks;
}

const button = (block: Locator, name: string): Locator => block.getByRole("button", { name, exact: true });
/** A button at its limit is `aria-disabled`, which Playwright will not click without `force`; the page must still ignore the press. */
const press = (block: Locator, name: string): Promise<void> => button(block, name).click({ force: true });
const round = (n: number): number => Math.round(n * 100) / 100;

test("Fit and the zoom steps resize the image and draw nothing again", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/zoom.md", [
    { name: "small", src: SMALL },
    { name: "wide", src: WIDE },
  ]);
  await countFrameMessages(page);
  await hex.open(page, path);
  const blocks = await drawAll(page, 2);

  // The toolbar comes with the drawing, in this order.
  const small = blocks.nth(0);
  await expect(small.locator(".tools")).toBeVisible();
  await expect(small.locator(".tools button")).toHaveText(["Full view", "Zoom out", "Zoom in", "Fit", "Copy source"]);

  const img = small.locator(".pic img");
  const stage = small.locator(".stage");
  const [w0, h0] = await sizeOf(img);
  expect(Number.isInteger(h0), "the height is rounded up").toBe(true);
  const factors = async (): Promise<number> => {
    const [w, h] = await sizeOf(img);
    expect(Number.isInteger(h), "the height is rounded up").toBe(true);
    expect(Math.abs(h - (w / w0) * h0), "the aspect ratio of the drawing").toBeLessThanOrEqual(w / w0 + 1);
    expect(await unscrolled(stage), "no scrollbar inside the stage").toBe(true);
    return round(w / w0);
  };

  const zoomIn = button(small, "Zoom in");
  const zoomOut = button(small, "Zoom out");
  const up: number[] = [];
  for (let i = 0; i < 5; i += 1) {
    await press(small, "Zoom in");
    up.push(await factors());
  }
  expect(up, "four steps up to 200%, then the limit").toEqual([1.25, 1.5, 1.75, 2, 2]);
  await expect(zoomIn).toHaveAttribute("aria-disabled", "true");
  await expect(zoomOut).not.toHaveAttribute("aria-disabled", "true");

  const down: number[] = [];
  for (let i = 0; i < 7; i += 1) {
    await press(small, "Zoom out");
    down.push(await factors());
  }
  expect(down, "six steps down to 50%, then the limit").toEqual([1.75, 1.5, 1.25, 1, 0.75, 0.5, 0.5]);
  await expect(zoomOut).toHaveAttribute("aria-disabled", "true");
  await expect(zoomIn).not.toHaveAttribute("aria-disabled", "true");

  // Fit never enlarges: a drawing narrower than the column stays at 100%.
  await button(small, "Fit").click();
  expect(await factors()).toBe(1);

  // A drawing wider than the column is scaled to it; the next step is from the nearest step.
  const wide = blocks.nth(1);
  const wideImg = wide.locator(".pic img");
  const wideStage = wide.locator(".stage");
  const [ww0] = await sizeOf(wideImg);
  const room = await wideStage.locator(".pic").evaluate((el: HTMLElement) => el.clientWidth - 2 * Number.parseFloat(getComputedStyle(el).paddingLeft));
  expect(ww0, "the wide drawing is wider than its column").toBeGreaterThan(room);
  await button(wide, "Fit").click();
  const [fitted] = await sizeOf(wideImg);
  expect(Math.abs(fitted - room), "Fit scales to the region's width").toBeLessThanOrEqual(1);
  expect(await unscrolled(wideStage), "no scrollbar inside the stage after Fit").toBe(true);
  await expect(button(wide, "Zoom out")).toHaveAttribute("aria-disabled", "true");
  await button(wide, "Zoom in").click();
  expect(round((await sizeOf(wideImg))[0] / ww0), "from the nearest step").toBe(0.5);

  expect(await messages(page), "one render per block, none for the sizing").toEqual(["render", "render"]);
});

test("the image stays within 20,000 px a side and 16,000,000 px squared", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/clamp.md", [{ name: "clamp", src: CLAMP }]);
  await countFrameMessages(page);
  await hex.open(page, path);
  const blocks = await drawAll(page, 1);
  const block = blocks.first();
  const img = block.locator(".pic img");
  const [w0, h0] = await sizeOf(img);
  expect(w0 * h0 * 4, "the fixture is big enough for the area limit to clamp 200%").toBeGreaterThan(MAX_AREA);
  expect(w0 * h0, "the fixture fits at 100%").toBeLessThanOrEqual(MAX_AREA);

  const zoomIn = button(block, "Zoom in");
  let last = w0;
  for (let i = 0; i < 4; i += 1) {
    await press(block, "Zoom in");
    const [w, h] = await sizeOf(img);
    expect(w, "a side").toBeLessThanOrEqual(MAX_SIDE);
    expect(h, "a side").toBeLessThanOrEqual(MAX_SIDE);
    expect(w * h, "the area").toBeLessThanOrEqual(MAX_AREA);
    expect(Math.abs(h - (w / w0) * h0), "the aspect ratio of the drawing").toBeLessThanOrEqual(w / w0 + 2);
    expect(w, "never smaller after Zoom in").toBeGreaterThanOrEqual(last);
    last = w;
  }
  const [w, h] = await sizeOf(img);
  expect(round(w / w0), "a larger request clamps the zoom").toBeLessThan(2);
  expect(w * h, "the clamped image fills the area").toBeGreaterThan(MAX_AREA * 0.98);
  await expect(zoomIn).toHaveAttribute("aria-disabled", "true");
  await button(block, "Zoom out").click();
  expect((await sizeOf(img))[0], "a step down from the clamp").toBeLessThan(w);
  expect(await messages(page), "nothing drawn again").toEqual(["render"]);
});

test("Copy source copies the raw source and the wheel only scrolls", async ({ hex, page }) => {
  test.setTimeout(120_000);
  // The clipboard of a test browser is not readable in every engine: the page's own write is caught.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        writeText: (text: string): Promise<void> => {
          Reflect.set(window, "__copied", text);
          return Promise.resolve();
        },
      },
    });
  });
  const path = addDiagramRecord(hex, "docs/copy.md", [{ name: "small", src: SMALL }]);
  await hex.open(page, path);
  const block = (await drawAll(page, 1)).first();
  const img = block.locator(".pic img");

  await button(block, "Copy source").click();
  await expect.poll(() => page.evaluate(() => Reflect.get(window, "__copied") as unknown)).toEqual(expect.any(String));
  const copied = (await page.evaluate(() => Reflect.get(window, "__copied") as string));
  // The source view's own text (the element its Copy button copies), not `pre.src`, which holds lines the server lifted out.
  const viewed = await block
    .locator("details.dg-src figure.code")
    .evaluate((fig) => document.getElementById(fig.querySelector<HTMLElement>('[data-act="copy"]')?.dataset["copy"] ?? "")?.textContent ?? null);
  expect(copied, "the source view's own text").toBe(viewed);
  expect(copied.trimEnd(), "the source as written").toBe(SMALL.trimEnd());

  const before = await sizeOf(img);
  await block.locator(".stage").hover();
  await page.mouse.wheel(0, 300);
  await page.mouse.wheel(0, -300);
  expect(await sizeOf(img), "the wheel does not zoom").toEqual(before);
});

test("Copy source says Copy failed where the page has no clipboard (an insecure origin)", async ({ hex, page }) => {
  test.setTimeout(120_000);
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: undefined });
  });
  const path = addDiagramRecord(hex, "docs/no-clipboard.md", [{ name: "small", src: SMALL }]);
  await hex.open(page, path);
  const block = (await drawAll(page, 1)).first();
  await button(block, "Copy source").click();
  // Copy source presses the source view's own Copy button, so the failure is that button's sentence.
  await expect(page.locator("hex-status")).toHaveText("Copy failed. Select the text and copy it by hand.", { timeout: 10_000 });
});
