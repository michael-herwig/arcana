// S-3577, S-3565 as amended, S-3530 (C-3575 item 5, C-3506 item 5): a theme change swaps each
// image's `src` to its other variant with no message to the engine and no new `render`; images
// within one viewport height swap at once, the rest as each comes within it. Under forced colours
// the page opens "Diagram as text", also when they start after load, and keeps the image.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures.ts";

const SMALL = readFileSync(
  join(import.meta.dirname, "..", "..", "..", "hex", "tests", "fixtures", "t11", "frame", "small.mmd"),
  "utf8",
);

/** The record: a diagram, filler taller than two viewports, a second diagram. */
const record = (): string => {
  const block = (name: string): string => `## ${name}\n\n\`\`\`mermaid\n${SMALL.replace("Start", `Start ${name}`).trimEnd()}\n\`\`\`\n`;
  const filler = Array.from({ length: 90 }, (_, i) => `Filler line ${String(i)}.`).join("\n\n");
  return `# Theme\n\n${block("near")}\n${filler}\n\n${block("far")}`;
};

/** Counts the messages the engine frame receives (`__frameMessages`) and the `src` writes of the page's images (`__swaps`). */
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
    // Each `src` write on an image in the page; a write of the same string still counts.
    Reflect.set(window, "__swaps", 0);
    new MutationObserver((records) => {
      Reflect.set(window, "__swaps", Number(Reflect.get(window, "__swaps")) + records.length);
    }).observe(document, { subtree: true, attributes: true, attributeFilter: ["src"] });
    addEventListener("message", (event) => {
      const data: unknown = event.data;
      if (typeof data === "object" && data !== null && Reflect.has(data, "probe")) {
        (Reflect.get(window, "__frameMessages") as unknown[]).push(Reflect.get(data, "probe"));
      }
    });
  });
}

test("a theme change swaps the image src: near images at once, far images when they come near", async ({ hex, page }, testInfo) => {
  test.setTimeout(120_000);
  hex.editRecord("docs/theme.md", record());
  hex.commit("theme record");
  await countFrameMessages(page);
  await page.emulateMedia({ colorScheme: "light" });
  await hex.open(page, "/r/docs/theme.md");

  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(2);
  const src = (i: number): Promise<string | null> => blocks.nth(i).locator(".pic img").getAttribute("src");
  const swaps = (): Promise<number> => page.evaluate(() => Number(Reflect.get(window, "__swaps")));
  // Under forced colours the engine resolves both variants to the same system colours: the swap is then a write of one string.
  const forced = testInfo.project.name === "forced-colors";
  const messages = (): Promise<unknown[]> => page.evaluate(() => [...(Reflect.get(window, "__frameMessages") as unknown[])]);

  await expect(blocks.nth(0).locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
  await blocks.nth(1).scrollIntoViewIfNeeded();
  await expect(blocks.nth(1).locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
  await page.evaluate(() => { scrollTo(0, 0); });
  const light = [await src(0), await src(1)];
  expect(await messages(), "one render per block").toEqual(["render", "render"]);

  // The near image swaps at once; the far one keeps its light variant until it comes within a viewport height.
  await page.evaluate(() => { document.documentElement.setAttribute("data-theme", "dark"); });
  await expect.poll(swaps, { message: "the near image swaps" }).toBe(1);
  if (!forced) expect(await src(0)).not.toBe(light[0]);
  expect(await src(1), "the far image waits").toBe(light[1]);
  await blocks.nth(1).scrollIntoViewIfNeeded();
  await expect.poll(swaps, { message: "the far image swaps when it comes near" }).toBe(2);
  const dark1 = await src(1);
  if (!forced) expect(dark1).not.toBe(light[1]);

  // Without `data-theme` the page follows the media query, in both directions.
  await page.evaluate(() => { document.documentElement.removeAttribute("data-theme"); });
  await expect.poll(swaps, { message: "auto follows light" }).toBe(3);
  expect(await src(1)).toBe(light[1]);
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(swaps, { message: "auto follows dark" }).toBe(4);
  expect(await src(1)).toBe(dark1);

  expect(await messages(), "no message to the engine, no new render").toEqual(["render", "render"]);
  await expect(page.locator("iframe")).toHaveCount(1);
  await expect(page.locator("hex-diagram .pic svg")).toHaveCount(0);
});

test('forced colours open "Diagram as text" in every engine and keep the image', async ({ hex, page }, testInfo) => {
  test.setTimeout(120_000);
  hex.editRecord("docs/forced.md", record());
  hex.commit("forced record");
  await hex.open(page, "/r/docs/forced.md");

  const forced = await page.evaluate(() => matchMedia("(forced-colors: active)").matches);
  expect(forced, "the project's own setting").toBe(testInfo.project.name === "forced-colors");
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(2);
  await expect(blocks.nth(0).locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
  for (let i = 0; i < 2; i += 1) {
    const open = await blocks.nth(i).locator("details.dg-text").evaluate((el: HTMLDetailsElement) => el.open);
    expect(open, `"Diagram as text" of block ${String(i)}`).toBe(forced);
    // The copy a morph compares with is the markup as served, whatever the page opened since.
    const opened = await blocks.nth(i).evaluate((el) => (Reflect.get(el, "sig") as Element).querySelectorAll("details[open]").length);
    expect(opened, `served details of block ${String(i)} that carry open`).toBe(0);
  }
});

test('"Diagram as text" opens when forced colours start after load, and stays open when they end', async ({ hex, page }) => {
  test.setTimeout(120_000);
  hex.editRecord("docs/forced-later.md", record());
  hex.commit("forced later record");
  await page.emulateMedia({ forcedColors: "none" });
  await hex.open(page, "/r/docs/forced-later.md");
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(2);
  await expect(blocks.nth(0).locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
  const texts = page.locator("hex-diagram details.dg-text");
  await expect(texts.first()).not.toHaveAttribute("open", "");
  await page.emulateMedia({ forcedColors: "active" });
  for (let i = 0; i < 2; i += 1) await expect(texts.nth(i)).toHaveAttribute("open", "");
  // The page's own `change` listener ran before this one, which was added after it.
  const changed = page.evaluate(
    () => new Promise<void>((resolve) => { matchMedia("(forced-colors: active)").addEventListener("change", () => { resolve(); }, { once: true }); }),
  );
  await page.emulateMedia({ forcedColors: "none" });
  await changed;
  for (let i = 0; i < 2; i += 1) await expect(texts.nth(i)).toHaveAttribute("open", "");
});

/** Makes the engine's `drawn` message carry a dark variant that the page cannot show: the event's `data` is read as the changed copy by every listener after this one. */
async function spoilDark(page: Page, how: "surrogate" | "malformed"): Promise<void> {
  await page.addInitScript((mode) => {
    if (window !== window.top) return;
    addEventListener(
      "message",
      (event) => {
        const data: unknown = event.data;
        if (!event.isTrusted || typeof data !== "object" || data === null || Reflect.get(data, "type") !== "drawn") return;
        const dark = mode === "surrogate" ? `${String(Reflect.get(data, "dark"))}\ud800` : '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><g>';
        Object.defineProperty(event, "data", { value: { ...data, dark } });
      },
      true,
    );
  }, how);
}

for (const [how, why] of [["malformed", "does not decode"], ["surrogate", "cannot be encoded"]] as const) {
  test(`a dark variant that ${why} fails the block at the swap, with the pill and the source open (C-3575 item 4)`, async ({ hex, page }) => {
    test.setTimeout(120_000);
    hex.editRecord("docs/spoiled.md", record());
    hex.commit("spoiled record");
    await spoilDark(page, how);
    await page.emulateMedia({ colorScheme: "light" });
    await hex.open(page, "/r/docs/spoiled.md");
    const block = page.locator("hex-diagram").first();
    await expect(block.locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
    await page.evaluate(() => { document.documentElement.setAttribute("data-theme", "dark"); });
    await expect(block.locator("hex-pill.dg-pill")).toHaveText("diagram failed to draw", { timeout: 20_000 });
    await expect(block.locator(".stage")).toHaveCount(0);
    await expect(block.locator("details.dg-src")).toHaveAttribute("open", "");
    await expect(page.locator("hex-status")).toHaveText("diagram failed to draw");
  });
}

test("the Full view image follows a theme swap (C-3575 item 5)", async ({ hex, page }, testInfo) => {
  test.setTimeout(120_000);
  hex.editRecord("docs/full-theme.md", record());
  hex.commit("full view record");
  await page.emulateMedia({ colorScheme: "light" });
  await hex.open(page, "/r/docs/full-theme.md");
  const block = page.locator("hex-diagram").first();
  await expect(block.locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
  const light = await block.locator(".pic img").getAttribute("src");
  await block.getByRole("button", { name: "Full view" }).click();
  const dialog = page.locator("dialog.dg-full");
  await expect(dialog.locator("img")).toHaveAttribute("src", light ?? "");
  await page.evaluate(() => { document.documentElement.setAttribute("data-theme", "dark"); });
  const shown = (): Promise<string | null> => block.locator(".pic img").getAttribute("src");
  // Under forced colours both variants are one string.
  const forced = testInfo.project.name === "forced-colors";
  await expect.poll(async () => forced || (await shown()) !== light, { message: "the page's image swaps" }).toBe(true);
  await expect.poll(async () => (await dialog.locator("img").getAttribute("src")) === (await shown()), { message: "the dialog image is the page's image" }).toBe(true);
});