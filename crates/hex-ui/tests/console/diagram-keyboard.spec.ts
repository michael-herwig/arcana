// S-3587 (C-3575 items 7 and 8): with the stage focused `+` and `=` zoom in, `-` zooms out and
// `0` fits; the keys are listed in the `?` sheet and go off with the shortcuts preference. "Full
// view" opens a modal dialog named by the caption with the same image URL; Escape closes it and
// focus returns to the button.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Locator, Page } from "@playwright/test";
import { expect, test } from "./fixtures.ts";
import type { Console } from "./harness.ts";

const SMALL = readFileSync(
  join(import.meta.dirname, "..", "..", "..", "hex", "tests", "fixtures", "t11", "frame", "small.mmd"),
  "utf8",
);

/** The record's one drawn block, its image and its stage; `title` is the caption of the block. */
async function drawn(hex: Console, page: Page, title?: string): Promise<{ block: Locator; img: Locator; stage: Locator }> {
  const attrs = title === undefined ? "" : ` {title="${title}"}`;
  hex.editRecord("docs/keys.md", `# Keys\n\n\`\`\`mermaid${attrs}\n${SMALL.trimEnd()}\n\`\`\`\n`);
  hex.commit("keys record");
  await hex.open(page, "/r/docs/keys.md");
  const block = page.locator("hex-diagram");
  await expect(block).toHaveCount(1);
  await block.scrollIntoViewIfNeeded();
  const img = block.locator(".pic img");
  await expect(img).toHaveCount(1, { timeout: 90_000 });
  await expect(block.locator(".tools")).toBeVisible();
  return { block, img, stage: block.locator(".stage") };
}

const width = (img: Locator): Promise<number> => img.evaluate((el: HTMLElement) => Number.parseFloat(el.style.width));
const round = (n: number): number => Math.round(n * 100) / 100;

test("the keys zoom in, out and fit while the stage has focus, and go off with the shortcuts", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const { img, stage } = await drawn(hex, page);
  const w0 = await width(img);
  const factor = async (): Promise<number> => round((await width(img)) / w0);

  await stage.focus();
  await page.keyboard.press("+");
  expect(await factor()).toBe(1.25);
  await page.keyboard.press("=");
  expect(await factor()).toBe(1.5);
  await page.keyboard.press("-");
  expect(await factor()).toBe(1.25);
  await page.keyboard.press("0");
  expect(await factor(), "Fit does not enlarge").toBe(1);
  await page.keyboard.press("-");
  expect(await factor()).toBe(0.75);
  await page.keyboard.press("0");
  expect(await factor()).toBe(1);

  // Outside the stage the keys belong to the page.
  await page.evaluate(() => { (document.activeElement as HTMLElement | null)?.blur(); });
  await page.keyboard.press("+");
  expect(await factor(), "the stage does not have focus").toBe(1);

  // A page that switched the shortcuts off keeps them off here too.
  await page.evaluate(() => { document.querySelector("hex-shell")?.setAttribute("data-prefs", JSON.stringify({ shortcuts: false })); });
  await stage.focus();
  await page.keyboard.press("+");
  await page.keyboard.press("-");
  expect(await factor(), "shortcuts off").toBe(1);
  await page.evaluate(() => { document.querySelector("hex-shell")?.removeAttribute("data-prefs"); });
  await page.keyboard.press("+");
  expect(await factor(), "shortcuts on again").toBe(1.25);
});

test("the ? sheet lists the diagram keys", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const { stage } = await drawn(hex, page);
  await stage.focus();
  await page.keyboard.press("?");
  const sheet = page.locator("dialog#keys");
  await expect(sheet).toBeVisible();
  const rows = sheet.locator("[data-keys-rows] tr");
  await expect(rows.filter({ hasText: "Zoom the diagram in" })).toHaveCount(1);
  await expect(rows.filter({ hasText: "Zoom the diagram out" })).toHaveCount(1);
  await expect(rows.filter({ hasText: "Fit the diagram" })).toHaveCount(1);
  const zoomIn = await rows.filter({ hasText: "Zoom the diagram in" }).textContent();
  expect(zoomIn, "both keys of a row").toContain("+");
  expect(zoomIn).toContain("=");
  await expect(rows.filter({ hasText: "Fit the diagram" })).toContainText("0");
  await page.keyboard.press("Escape");
  await expect(sheet).not.toBeVisible();
});

test("Full view opens a modal dialog with the same image and Escape returns focus to the button", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const { block, img, stage } = await drawn(hex, page, "Pairing flow");
  const opener = block.getByRole("button", { name: "Full view", exact: true });
  const src = await img.getAttribute("src");
  expect(src).toBeTruthy();
  const captionId = await block.locator("figcaption[id$=\"-cap\"]").getAttribute("id");
  expect(captionId, "the block has a caption").toBeTruthy();

  await opener.focus();
  await page.keyboard.press("Enter");
  const dialog = page.locator("dialog:modal");
  await expect(dialog, "a modal dialog").toHaveCount(1);
  await expect(dialog).toHaveAttribute("aria-labelledby", captionId ?? "");
  const caption = (await block.locator("figcaption[id$=\"-cap\"]").textContent()) ?? "";
  await expect(page.getByRole("dialog", { name: caption.trim() })).toHaveCount(1);
  await expect(dialog.locator("img")).toHaveCount(1);
  expect(await dialog.locator("img").getAttribute("src"), "the same image URL").toBe(src);
  await expect.poll(() => dialog.locator("img").evaluate((el: HTMLImageElement) => el.complete && el.naturalWidth > 0)).toBe(true);
  expect(await page.locator("hex-diagram .pic svg").count(), "no svg in the page").toBe(0);
  const w0 = await width(img);

  // The page behind the modal does not take the keys.
  await page.keyboard.press("+");
  expect(await width(img)).toBe(w0);

  await page.keyboard.press("Escape");
  await expect(page.locator("dialog:modal")).toHaveCount(0);
  await expect(page.locator("dialog.dg-full")).toHaveCount(0);
  await expect(opener).toBeFocused();

  // The same by a click, and the close button of the dialog.
  await opener.click();
  await expect(page.locator("dialog:modal")).toHaveCount(1);
  await page.locator("dialog:modal").getByRole("button", { name: "Close" }).click();
  await expect(page.locator("dialog:modal")).toHaveCount(0);
  await expect(opener).toBeFocused();
  await expect(stage).toBeVisible();
});

test("Full view of a block without a caption is still named", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const { block } = await drawn(hex, page);
  await block.getByRole("button", { name: "Full view", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "diagram" })).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(page.locator("dialog:modal")).toHaveCount(0);
});
