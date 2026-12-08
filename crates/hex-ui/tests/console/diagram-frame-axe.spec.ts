// S-3573, S-3534 (C-3573, C-3592, C-3544, C-012): every diagram fixture drawn on a console page, with
// its image present, passes axe with 0 violations and 0 incomplete in both schemes, at 360 px and at
// 400% zoom (320 CSS px), under reduced motion and forced colours (the console projects), and with
// the Full view dialog open. The focus order is the one of C-3544, and nothing animates.

import type { Locator, Page } from "@playwright/test";
import { addDiagramRecord, examples } from "./diagram-fixtures.ts";
import { expectAxeClean as axe, settle } from "../../e2e/fixtures.ts";
import { expect, test } from "./fixtures.ts";
import type { Console } from "./harness.ts";

const sources = examples();

const VIEWPORTS = [
  { name: "desktop", size: { width: 1280, height: 900 } },
  { name: "360 px", size: { width: 360, height: 800 } },
  // 400% zoom of a 1280 by 1024 window is 320 by 256 CSS px.
  { name: "400% zoom", size: { width: 320, height: 256 } },
] as const;

/** Opens the record of every fixture and draws every block: each is scrolled to, pressed when it waits for a click, and awaited until its image decoded. */
async function openDrawn(hex: Console, page: Page): Promise<Locator> {
  await hex.open(page, addDiagramRecord(hex, "docs/axe.md", sources));
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(sources.length);
  for (const block of await blocks.all()) {
    await block.scrollIntoViewIfNeeded();
    await expect(block.locator(".stage")).toBeVisible();
    const press = block.getByRole("button", { name: "Draw diagram", exact: true });
    if ((await press.count()) > 0) await press.click();
    await expect(block.locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
    await expect(block.locator(".tools")).toBeVisible();
  }
  await settled(page);
  return blocks;
}

/**
 * axe over `scope` with the shell's sticky top and status bars in flow: axe cannot decide the colour of a
 * node that bar covers at the scroll position, which says nothing about the block. Every rule stays on.
 * The bars are set through the CSSOM because the page's CSP blocks an injected style sheet.
 */
async function expectAxeClean(page: Page, scope: string): Promise<void> {
  await page.evaluate(() => {
    for (const el of document.querySelectorAll<HTMLElement>(".top, .bar")) el.style.setProperty("position", "static");
  });
  try {
    await axe(page, scope);
  } finally {
    await page.evaluate(() => {
      for (const el of document.querySelectorAll<HTMLElement>(".top, .bar")) el.removeAttribute("style");
    });
  }
}

/** Every image has decoded and no draw is pending; waited for without a retried assertion, because an axe run follows. */
function settled(page: Page): Promise<void> {
  return settle(
    page,
    () =>
      document.querySelectorAll("hex-diagram [aria-busy=true]").length === 0 &&
      [...document.querySelectorAll<HTMLImageElement>("hex-diagram .pic img")].every((img) => img.complete && img.naturalWidth > 0),
  );
}

const sourcesOf = (blocks: Locator): Promise<string[]> =>
  blocks.locator(".pic img").evaluateAll((imgs) => imgs.map((img) => (img as HTMLImageElement).src));

/** Emulates `scheme` and scrolls through the record until every image shows that scheme's variant. */
async function useScheme(page: Page, blocks: Locator, scheme: "light" | "dark", before: readonly string[]): Promise<string[]> {
  await page.emulateMedia({ colorScheme: scheme });
  const dark = await page.evaluate(() => matchMedia("(prefers-color-scheme: dark)").matches);
  expect(dark ? "dark" : "light", "colour scheme the page renders in").toBe(scheme);
  // Forced colours paint both variants from the same system colours: the two images are the same string.
  const forced = await page.evaluate(() => matchMedia("(forced-colors: active)").matches);
  for (const [at, block] of (await blocks.all()).entries()) {
    await block.scrollIntoViewIfNeeded();
    // The first scheme has nothing to differ from.
    if (before.length === 0 || forced) continue;
    await expect.poll(async () => (await sourcesOf(blocks))[at], { message: `block ${String(at)} swaps its image` }).not.toBe(before[at]);
  }
  await settled(page);
  return sourcesOf(blocks);
}

for (const { name, size } of VIEWPORTS) {
  test(`axe is clean with the image present, both schemes, ${name}`, async ({ hex, page }) => {
    test.setTimeout(240_000);
    await page.setViewportSize(size);
    await page.emulateMedia({ colorScheme: "light" });
    const blocks = await openDrawn(hex, page);

    const light = await useScheme(page, blocks, "light", []);
    expect(light.length).toBe(sources.length);
    await expectAxeClean(page, "hex-diagram");

    const dark = await useScheme(page, blocks, "dark", light);
    if (!(await page.evaluate(() => matchMedia("(forced-colors: active)").matches))) {
      expect(dark, "a different image per block in dark").not.toEqual(light);
    }
    await expectAxeClean(page, "hex-diagram");

    if (name === "desktop") return;

    // Reflow: the block fits the window, the stage scrolls, the text keeps its size.
    const fit = await page.evaluate(() => ({
      page: document.documentElement.scrollWidth - innerWidth,
      blocks: [...document.querySelectorAll("hex-diagram")].map((el) => el.getBoundingClientRect().right - innerWidth),
      scrolls: [...document.querySelectorAll<HTMLElement>("hex-diagram .stage")].map((el) => ({
        overflow: getComputedStyle(el).overflowX,
        wide: el.scrollWidth > el.clientWidth,
      })),
      sizes: ["figcaption", "figure > p", "summary"].map((selector) => {
        const el = document.querySelector(`hex-diagram ${selector}`);
        return el === null ? "" : getComputedStyle(el).fontSize;
      }),
      images: [...document.querySelectorAll<HTMLImageElement>("hex-diagram .pic img")].map((img) => img.getBoundingClientRect().width - Number.parseFloat(img.style.width)),
    }));
    expect(fit.page, "the page does not scroll sideways").toBeLessThanOrEqual(1);
    for (const right of fit.blocks) expect(right, "a block ends inside the window").toBeLessThanOrEqual(1);
    for (const stage of fit.scrolls) expect(stage.overflow, "the stage scrolls on its own").toMatch(/auto|scroll/);
    expect(fit.scrolls.some((stage) => stage.wide), "a wide drawing scrolls inside its stage").toBe(true);
    for (const delta of fit.images) expect(Math.abs(delta), "the image keeps its size, it is not squeezed to fit").toBeLessThanOrEqual(1);
    await page.setViewportSize(VIEWPORTS[0].size);
    const wide = await page.evaluate(() =>
      ["figcaption", "figure > p", "summary"].map((selector) => {
        const el = document.querySelector(`hex-diagram ${selector}`);
        return el === null ? "" : getComputedStyle(el).fontSize;
      }),
    );
    expect(fit.sizes, "text keeps its size in CSS px").toEqual(wide);
  });
}

test("the Full view dialog open passes axe, in both schemes", async ({ hex, page }) => {
  test.setTimeout(240_000);
  await page.emulateMedia({ colorScheme: "light" });
  const blocks = await openDrawn(hex, page);
  const first = blocks.first();
  await first.scrollIntoViewIfNeeded();
  await first.getByRole("button", { name: "Full view", exact: true }).click();
  const dialog = page.locator("dialog.dg-full:modal");
  await expect(dialog).toHaveCount(1);
  await settle(page, () => {
    const img = document.querySelector<HTMLImageElement>("dialog.dg-full img");
    return img !== null && img.complete && img.naturalWidth > 0;
  });
  await expectAxeClean(page, "dialog.dg-full");
  await page.emulateMedia({ colorScheme: "dark" });
  await expectAxeClean(page, "dialog.dg-full");
  await page.keyboard.press("Escape");
  await expect(page.locator("dialog.dg-full")).toHaveCount(0);
  await expect(first.getByRole("button", { name: "Full view", exact: true })).toBeFocused();
});

test("the focus order of each block is C-3544: toolbar, stage, source summary, text summary, then each row", async ({ hex, page }) => {
  test.setTimeout(240_000);
  const blocks = await openDrawn(hex, page);
  for (const [i, { name }] of sources.entries()) {
    const block = blocks.nth(i);
    const at = (what: string): string => `${name}: ${what}`;
    await block.scrollIntoViewIfNeeded();
    // The caption is the starting point of sequential focus: the next stop is the block's first.
    await block.locator(":scope > figure > figcaption").evaluate((el: HTMLElement) => {
      el.tabIndex = -1;
      el.focus();
    });
    const tools = block.locator(".tools button");
    expect(await tools.count(), at("toolbar buttons")).toBe(5);
    const order: Locator[] = [
      ...(await tools.all()),
      block.locator(".stage"),
      block.locator("details.dg-src > summary"),
      block.locator("details.dg-text > summary"),
    ];
    for (const [stop, target] of order.entries()) {
      await page.keyboard.press("Tab");
      await expect(target, at(`stop ${String(stop)}`)).toBeFocused();
    }
    // The text alternative opens with the keyboard; forced colours open it already.
    const text = block.locator("details.dg-text");
    if (!(await text.evaluate((el: HTMLDetailsElement) => el.open))) await page.keyboard.press("Enter");
    await expect(text).toHaveAttribute("open", /.*/);
    const rows = text.locator("li[data-n]");
    const links = text.locator("li[data-n] a[href]");
    expect(await rows.count(), at("rows")).toBeGreaterThan(0);
    expect(await links.count(), at("every row has its comment mark")).toBeGreaterThanOrEqual(await rows.count());
    for (const row of await rows.all()) {
      await expect(row.locator("a.cm"), at("the comment mark ends its row")).toHaveCount(1);
      expect(await row.locator("a[href]").last().evaluate((el) => el.classList.contains("cm")), at("the mark is the last stop of its row")).toBe(true);
    }
    for (let n = 0; n < (await links.count()); n += 1) {
      await page.keyboard.press("Tab");
      await expect(links.nth(n), at(`row stop ${String(n)}`)).toBeFocused();
    }
    // The next stop is outside the block.
    await page.keyboard.press("Tab");
    expect(await block.evaluate((el) => el.contains(document.activeElement)), at("the next stop leaves the block")).toBe(false);
  }
});

test("nothing animates: no running animation, no animation name, and under reduced motion no transition time", async ({ hex, page }) => {
  test.setTimeout(240_000);
  const blocks = await openDrawn(hex, page);
  const probe = (): Promise<{ running: string[]; named: string[]; slow: string[]; reduced: boolean; smooth: string[] }> =>
    page.evaluate(() => {
      const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
      const parts = [...document.querySelectorAll("hex-diagram, hex-diagram *, dialog.dg-full, dialog.dg-full *")];
      const seconds = (list: string): number[] => list.split(",").map((t) => (t.trim().endsWith("ms") ? Number.parseFloat(t) / 1000 : Number.parseFloat(t)));
      return {
        reduced,
        // A script or CSS animation; a transition that a hover started is judged by its time below.
        running: document.getAnimations().filter((a) => !(a instanceof CSSTransition)).map((a) => a.id || a.constructor.name),
        named: parts.filter((el) => getComputedStyle(el).animationName !== "none").map((el) => el.tagName.toLowerCase()),
        slow: parts
          .filter((el) => {
            const style = getComputedStyle(el);
            return seconds(style.transitionDuration).some((d) => d > 0.0001) || seconds(style.animationDuration).some((d) => d > 0.0001);
          })
          .map((el) => el.tagName.toLowerCase()),
        smooth: [document.documentElement, ...document.querySelectorAll<HTMLElement>("hex-diagram .stage")]
          .filter((el) => getComputedStyle(el).scrollBehavior !== "auto")
          .map((el) => el.tagName.toLowerCase()),
      };
    });

  const check = async (when: string): Promise<void> => {
    const now = await probe();
    expect(now.running, `${when}: running animations`).toEqual([]);
    expect(now.named, `${when}: elements with an animation`).toEqual([]);
    if (now.reduced) {
      expect(now.slow, `${when}: transitions or animations with time under reduced motion`).toEqual([]);
      expect(now.smooth, `${when}: smooth scrolling under reduced motion`).toEqual([]);
    }
  };

  await check("drawn");
  const first = blocks.first();
  await first.scrollIntoViewIfNeeded();
  await first.getByRole("button", { name: "Zoom in", exact: true }).click();
  await check("after Zoom in");
  await first.getByRole("button", { name: "Full view", exact: true }).click();
  await expect(page.locator("dialog.dg-full:modal")).toHaveCount(1);
  await check("Full view open");
});
