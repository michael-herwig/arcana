// S-3570, S-3533 (C-3544, C-3592): a diagram record read with script off. No `iframe`, no `img` in
// a stage, the toolbar and the stage hidden, and the caption, the takeaway, the legend, both
// `details` and every row of "Diagram as text" usable by pointer and by keyboard.

import type { Locator } from "@playwright/test";
import { addDiagramRecord, examples } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";

test.use({ javaScriptEnabled: false });

const sources = examples();

test("a diagram record read without script keeps the page's reading parts and draws nothing", async ({ hex, page }) => {
  test.setTimeout(120_000);
  await hex.open(page, addDiagramRecord(hex, "docs/no-js.md", sources));
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(sources.length);

  // Nothing is drawn and nothing is loaded for drawing.
  await expect(page.locator("iframe")).toHaveCount(0);
  await expect(page.locator("hex-diagram .stage img")).toHaveCount(0);
  await expect(page.locator("hex-diagram img")).toHaveCount(0);
  await expect(page.locator("hex-diagram .labels")).toHaveCount(0);
  await expect(page.locator("hex-diagram .pic svg")).toHaveCount(0);

  let legends = 0;
  for (const [i, { name, src }] of sources.entries()) {
    const block = blocks.nth(i);
    const at = (what: string): string => `${name}: ${what}`;

    // The toolbar and the stage need script: hidden, so neither takes a tab stop.
    await expect(block.locator(".tools"), at("the toolbar is hidden")).toBeHidden();
    await expect(block.locator(".tools button"), at("every toolbar button is hidden")).toHaveCount(5);
    for (const button of await block.locator(".tools button").all()) await expect(button).toBeHidden();
    await expect(block.locator(".stage"), at("the stage is hidden")).toBeHidden();

    // The reading parts are all there.
    await expect(block.locator(":scope > figure > figcaption"), at("caption")).toBeVisible();
    await expect(block.locator(":scope > figure > figcaption")).not.toBeEmpty();
    await expect(block.locator(":scope > figure > p"), at("takeaway")).toBeVisible();
    await expect(block.locator(":scope > figure > p")).not.toBeEmpty();
    const legend = block.locator("ul.legend");
    if ((await legend.count()) > 0) {
      legends += 1;
      await expect(legend, at("legend")).toBeVisible();
      await expect(legend.locator("li").first()).toBeVisible();
    }

    // "Diagram source": closed, opens with the pointer, shows the source as written.
    const source = block.locator("details.dg-src");
    await expect(source, at("source is closed")).not.toHaveAttribute("open", /.*/);
    await source.locator("summary").click();
    await expect(source, at("source opens")).toHaveAttribute("open", /.*/);
    await expect(source.locator(":scope > :not(summary)").first(), at("source body is visible")).toBeVisible();
    await expect(source, at("source holds the first line")).toContainText(src.split("\n")[0]?.trim() ?? "");

    // "Diagram as text": closed, opens with the pointer, every row is there and has its comment mark.
    const text = block.locator("details.dg-text");
    await expect(text, at("text is closed")).not.toHaveAttribute("open", /.*/);
    await text.locator("summary").click();
    await expect(text, at("text opens")).toHaveAttribute("open", /.*/);
    const rows = text.locator("li[data-n]");
    expect(await rows.count(), at("rows")).toBeGreaterThan(0);
    for (const row of await rows.all()) {
      await expect(row, at("row is visible")).toBeVisible();
      await expect(row).not.toBeEmpty();
      const mark = row.locator("a.cm");
      await expect(mark, at("row has its comment mark")).toBeVisible();
      await expect(mark).toHaveAccessibleName(/^Comment on node ".+" in diagram ".+"$/);
    }
  }
  expect(legends, "a legend is written for the flowcharts that use colour").toBeGreaterThan(0);
});

test("the keyboard reaches the source summary, the text summary and every row, and a comment mark follows its row", async ({ hex, page }) => {
  test.setTimeout(120_000);
  await hex.open(page, addDiagramRecord(hex, "docs/no-js-keys.md", sources.slice(0, 1)));
  const block = page.locator("hex-diagram");
  await expect(block).toHaveCount(1);

  // Tab in from the top of the page: the block's first stop must be the source summary, never a hidden toolbar button or the stage.
  const inside = (): Promise<boolean> => block.evaluate((el) => el.contains(document.activeElement));
  for (let n = 0; n < 60 && !(await inside()); n += 1) await page.keyboard.press("Tab");
  expect(await inside(), "Tab reaches the block").toBe(true);
  await expect(block.locator("details.dg-src > summary"), "first stop of the block").toBeFocused();
  await page.keyboard.press("Tab");
  await expect(block.locator("details.dg-text > summary"), "second stop").toBeFocused();
  await page.keyboard.press("Enter");
  await expect(block.locator("details.dg-text")).toHaveAttribute("open", /.*/);

  const links: Locator = block.locator("details.dg-text li[data-n] a[href]");
  const count = await links.count();
  expect(count, "every row has at least its comment mark").toBeGreaterThanOrEqual(await block.locator("details.dg-text li[data-n]").count());
  for (let i = 0; i < count; i += 1) {
    await page.keyboard.press("Tab");
    await expect(links.nth(i), `row stop ${String(i)}`).toBeFocused();
  }

  // A comment mark is a link to its own row: Enter moves the address to it and the row is the target.
  const mark = block.locator("details.dg-text li[data-n] a.cm").first();
  const row = block.locator("details.dg-text li[data-n]").first();
  await mark.focus();
  await page.keyboard.press("Enter");
  const id = await row.getAttribute("id");
  expect(id, "the row has an id").toBeTruthy();
  await expect.poll(() => new URL(page.url()).hash).toBe(`#${id ?? ""}`);
  await expect(row).toBeVisible();
});
