// S-3575 (browser half), S-3576, S-3585, S-3590 and the morph cases of S-3563 (C-3574, C-3575):
// which blocks draw and when, one `iframe` at most, one `img` per drawn block, the "Draw diagram"
// button, and what a `record.changed` morph keeps, redraws or drops. Frames are counted by a probe
// in the page and the engine's `render` messages by a probe in the frame, both added at load.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test as playwright } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import { addDiagramRecord, recordOf } from "./diagram-fixtures.ts";
import type { Source } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";

const HEX_UI = join(import.meta.dirname, "..", "..");
const FRAMES = join(HEX_UI, "..", "hex", "tests", "fixtures", "t11", "frame");
const SMALL = readFileSync(join(FRAMES, "small.mmd"), "utf8");
/** Weight 95 against the flowchart budget of 80: the server writes `data-draw="click"`. */
const HEAVY = readFileSync(join(FRAMES, "heavy.mmd"), "utf8");

/** `n` flowcharts of weight 3, each with a label of its own. */
const smalls = (n: number): Source[] =>
  Array.from({ length: n }, (_, i) => {
    const name = `d${String(i + 1).padStart(2, "0")}`;
    return { name, src: SMALL.replace("Start", `Start ${name}`) };
  });

/** What the page saw of its own frames, and the `render` messages the engine received. */
async function probe(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const isRender = (data: unknown): boolean => typeof data === "object" && data !== null && Reflect.get(data, "type") === "render";
    if (window !== window.top) {
      // In the engine frame: tell the page each `render` it receives.
      addEventListener("message", (event) => {
        if (isRender(event.data)) parent.postMessage({ probe: "render" }, "*");
      });
      return;
    }
    const seen = { renders: 0, maxFrames: 0, paintsAtFirstFrame: -1, order: [] as number[] };
    Reflect.set(window, "__seen", seen);
    addEventListener("message", (event) => {
      const data: unknown = event.data;
      if (typeof data === "object" && data !== null && Reflect.get(data, "probe") === "render") seen.renders += 1;
    });
    new MutationObserver(() => {
      const frames = document.querySelectorAll("iframe").length;
      if (frames > 0 && seen.paintsAtFirstFrame < 0) seen.paintsAtFirstFrame = performance.getEntriesByType("paint").length;
      seen.maxFrames = Math.max(seen.maxFrames, frames);
      document.querySelectorAll("hex-diagram").forEach((block, i) => {
        if (block.querySelector(".pic img") !== null && !seen.order.includes(i)) seen.order.push(i);
      });
    }).observe(document, { childList: true, subtree: true });
  });
}

interface Seen {
  renders: number;
  maxFrames: number;
  paintsAtFirstFrame: number;
  order: number[];
}

const seenOf = (page: Page): Promise<Seen> => page.evaluate(() => Reflect.get(window, "__seen") as Seen);

/** The page's clock stands still from the start: nothing the page times runs until `runFor`. */
async function freeze(page: Page): Promise<void> {
  const now = Date.now();
  await page.clock.install({ time: now });
  await page.clock.pauseAt(now + 1000);
}

/** Resolves once the browser has delivered the intersections of `block` to every observer made before this one: the page's own observers have then run. */
const delivered = (block: Locator): Promise<void> =>
  block.evaluate(
    (element) =>
      new Promise<void>((resolve) => {
        const watch = new IntersectionObserver(() => {
          watch.disconnect();
          resolve();
        });
        watch.observe(element);
      }),
  );

test.describe("the draw queue", () => {
  for (const count of [12, 32]) {
    test(`${String(count)} diagrams: no frame before first paint, one at most, one image each, no svg`, async ({ hex, page }) => {
      test.setTimeout(240_000);
      const path = addDiagramRecord(hex, "docs/many.md", smalls(count));
      await probe(page);
      await hex.open(page, path);
      const blocks = page.locator("hex-diagram");
      await expect(blocks).toHaveCount(count);

      // The nearest block draws first and the last one, below the fold, waits.
      await expect(blocks.first().locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
      await expect(blocks.last().locator(".pic img")).toHaveCount(0);
      const first = await seenOf(page);
      expect(first.paintsAtFirstFrame, "the page had painted when the engine frame was added").toBeGreaterThan(0);

      // Scrolling brings each block within one viewport height in turn.
      for (let i = 0; i < count; i += 1) await blocks.nth(i).scrollIntoViewIfNeeded();
      await expect(page.locator("hex-diagram .pic img")).toHaveCount(count, { timeout: 200_000 });
      await blocks.first().scrollIntoViewIfNeeded();

      for (let i = 0; i < count; i += 1) await expect(blocks.nth(i).locator(".pic img"), `block ${String(i)}`).toHaveCount(1);
      await expect(page.locator("hex-diagram .pic svg")).toHaveCount(0);
      await expect(page.locator("iframe")).toHaveCount(1);
      expect((await seenOf(page)).maxFrames, "the most frames the page held").toBe(1);
      expect((await seenOf(page)).renders, "one render per block").toBe(count);
    });
  }

  test("the block nearest the visible area draws first", async ({ hex, page }) => {
    test.setTimeout(180_000);
    const path = addDiagramRecord(hex, "docs/nearest.md", smalls(12));
    await probe(page);
    await freeze(page);
    await hex.open(page, path);
    const blocks = page.locator("hex-diagram");
    await expect(blocks).toHaveCount(12);
    // The top blocks were queued by the first intersection; the page then moves to the end before the wait is over.
    await blocks.last().scrollIntoViewIfNeeded();
    await delivered(blocks.last());
    await page.clock.runFor(1000);
    await page.clock.resume();
    await expect(blocks.last().locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
    const { order } = await seenOf(page);
    expect(order[0], "the first drawn block, by its place in the record").toBeGreaterThanOrEqual(8);
  });
});

test.describe("the Draw diagram button", () => {
  test("is on each click block and on no auto block; a click block's stage shows before any draw", async ({ hex, page }) => {
    test.setTimeout(120_000);
    const path = addDiagramRecord(hex, "docs/mixed.md", [
      { name: "small", src: SMALL },
      { name: "heavy", src: HEAVY },
      { name: "second-heavy", src: HEAVY.replace("a1", "q1") },
    ]);
    await hex.open(page, path);
    const blocks = page.locator("hex-diagram");
    await expect(blocks).toHaveCount(3);
    await expect(blocks.nth(0).locator(".pic")).toHaveAttribute("data-draw", "auto");
    for (const i of [1, 2]) {
      const block = blocks.nth(i);
      await expect(block.locator(".pic")).toHaveAttribute("data-draw", "click");
      await expect(block.locator(".stage")).toBeVisible();
      await expect(block.locator(".stage").getByRole("button", { name: "Draw diagram" })).toBeVisible();
      await expect(block.locator(".stage").getByRole("button", { name: "Draw diagram" })).toHaveAttribute("type", "button");
    }
    await expect(blocks.nth(0).getByRole("button", { name: "Draw diagram" })).toHaveCount(0);
    // The auto block draws on its own, the click blocks wait for a press.
    await expect(blocks.nth(0).locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
    await expect(blocks.nth(1).locator(".pic img")).toHaveCount(0);
    await expect(blocks.nth(2).locator(".pic img")).toHaveCount(0);
  });

  test("a page of click blocks has no engine until a press, which draws at once", async ({ hex, page }) => {
    test.setTimeout(120_000);
    const path = addDiagramRecord(hex, "docs/click-only.md", [{ name: "heavy", src: HEAVY }]);
    await probe(page);
    await freeze(page);
    await hex.open(page, path);
    // The 300 ms of quiet and more pass on the page's clock: a block that wanted an engine would have made one.
    await page.clock.runFor(2000);
    await expect(page.locator("iframe")).toHaveCount(0);
    await page.clock.resume();
    const block = page.locator("hex-diagram");
    await block.getByRole("button", { name: "Draw diagram" }).click();
    await expect(block.locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
    await expect(page.locator("iframe")).toHaveCount(1);
    await expect(block.getByRole("button", { name: /Draw|Drawing/ })).toHaveCount(0);
  });

  test("a press shows Drawing and aria-busy, waits one frame to post, and a morph that removes the stage moves focus to the source summary (S-3585)", async ({ hex, page }) => {
    test.setTimeout(120_000);
    const path = addDiagramRecord(hex, "docs/press.md", [{ name: "heavy", src: HEAVY }]);
    await probe(page);
    await freeze(page);
    await hex.open(page, path);
    const block = page.locator("hex-diagram");
    const stage = block.locator(".stage");
    const button = stage.getByRole("button", { name: "Draw diagram" });
    await expect(button).toBeVisible();
    await button.focus();
    await page.keyboard.press("Enter");

    await expect(stage.getByRole("button")).toHaveText("Drawing…");
    await expect(stage).toHaveAttribute("aria-busy", "true");
    // The animation frame has not come: nothing was posted, not even an engine made.
    expect((await seenOf(page)).renders).toBe(0);
    await expect(page.locator("iframe")).toHaveCount(0);

    await page.clock.runFor(100);
    await page.clock.resume();
    await expect(block.locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
    await expect(stage).not.toHaveAttribute("aria-busy", /.*/);
    expect((await seenOf(page)).renders).toBe(1);
    // The pressed button went with its focus to the stage.
    await expect(stage).toBeFocused();

    // Same lines, one changed node name: the block keeps its key and gets new markup.
    hex.editRecord(path.slice(3), recordOf([{ name: "heavy", src: HEAVY.replace("a1", "z1") }]));
    hex.commit("edit the heavy source");
    await expect(block.locator("pre.src")).toHaveText(/z1/);
    await expect(block.locator("details.dg-src > summary")).toBeFocused();
    // A changed source queues no draw by itself, but the new block waits for its own press.
    await expect(block.locator(".pic img")).toHaveCount(0);
    await expect(block.getByRole("button", { name: "Draw diagram" })).toBeVisible();
  });
});

test.describe("focus after a draw", () => {
  test("focus the reader moved during the draw stays where it is (S-3585)", async ({ hex, page }) => {
    test.setTimeout(120_000);
    const path = addDiagramRecord(hex, "docs/moved.md", [{ name: "heavy", src: HEAVY }]);
    await probe(page);
    await freeze(page);
    await hex.open(page, path);
    const block = page.locator("hex-diagram");
    const button = block.locator(".stage button");
    await button.focus();
    await page.keyboard.press("Enter");
    await expect(button).toHaveText("Drawing…");
    // The press waited one frame; the engine then boots, which takes far longer than this click-away.
    await page.clock.runFor(100);
    await page.clock.resume();
    await page.evaluate(() => { (document.activeElement as HTMLElement).blur(); });
    await expect(block.locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
    expect(await page.evaluate(() => document.activeElement === document.body), "focus was not pulled back").toBe(true);
  });
});

/** A record of three named diagrams, each with an id so a text edit above leaves its markup alone. */
function directives(intro: string, sources: readonly Source[]): string {
  const blocks = sources.map(({ name, src }) => `:::diagram{#${name} caption="${name}"}\n${src.trimEnd()}\n:::\n`);
  return `# Diagrams\n\n${intro}\n\n${blocks.join("\n")}`;
}

test.describe("morph", () => {
  test("a text edit keeps every image, a changed source draws that block again, a removed block goes", async ({ hex, page }) => {
    test.setTimeout(180_000);
    const [a, b, c] = smalls(3).map(({ name, src }) => ({ name: name.replace("d0", "x"), src }));
    if (a === undefined || b === undefined || c === undefined) throw new Error("three sources");
    const path = "docs/morph.md";
    hex.editRecord(path, directives("First text.", [a, b, c]));
    hex.commit("morph record");
    await probe(page);
    await hex.open(page, `/r/${path}`);
    const blocks = page.locator("hex-diagram");
    await expect(blocks).toHaveCount(3);
    await expect(page.locator("hex-diagram .pic img")).toHaveCount(3, { timeout: 120_000 });
    expect((await seenOf(page)).renders).toBe(3);

    // The nodes themselves are the witnesses: a replaced node loses its mark.
    await page.evaluate(() => {
      document.querySelectorAll("hex-diagram").forEach((block, i) => {
        Reflect.set(block, "__mark", i);
        Reflect.set(block.querySelector(".pic img") ?? {}, "__mark", i);
      });
    });
    const marks = (): Promise<string> =>
      page.evaluate(() =>
        [...document.querySelectorAll("hex-diagram")]
          .map((block) => `${String(Reflect.get(block, "__mark"))}/${String(Reflect.get(block.querySelector(".pic img") ?? {}, "__mark"))}`)
          .join(" "),
      );
    expect(await marks()).toBe("0/0 1/1 2/2");

    // The reader opens or closes the block's details: that is no change to the server's markup.
    await page.evaluate(() => {
      for (const details of document.querySelectorAll<HTMLDetailsElement>("hex-diagram details")) details.open = !details.open;
    });
    hex.editRecord(path, directives("First text, edited.", [a, b, c]));
    hex.commit("edit the text");
    await expect(page.getByText("First text, edited.")).toBeVisible();
    expect(await marks(), "no block and no image replaced").toBe("0/0 1/1 2/2");
    expect((await seenOf(page)).renders).toBe(3);

    hex.editRecord(path, directives("First text, edited.", [a, { name: b.name, src: b.src.replace("Stop", "Halt") }, c]));
    hex.commit("change the source of the second");
    await expect(blocks.nth(1).locator("pre.src")).toHaveText(/Halt/);
    await expect(blocks.nth(1).locator(".pic img")).toHaveCount(1, { timeout: 90_000 });
    expect(await marks(), "only the second block is new").toBe("0/0 undefined/undefined 2/2");
    expect((await seenOf(page)).renders).toBe(4);

    hex.editRecord(path, directives("First text, edited.", [a, { name: b.name, src: b.src.replace("Stop", "Halt") }]));
    hex.commit("remove the third");
    await expect(blocks).toHaveCount(2);
    expect(await marks()).toBe("0/0 undefined/undefined");
    await expect(page.locator("iframe")).toHaveCount(1);
    expect((await seenOf(page)).maxFrames).toBe(1);
    expect((await seenOf(page)).renders).toBe(4);
  });
});

test.describe("a removed block", () => {
  test("is dropped by the observers that watch a drawn block (C-3575 item 10)", async ({ hex, page }) => {
    test.setTimeout(180_000);
    const [a, b, c] = smalls(3).map(({ name, src }) => ({ name: name.replace("d0", "x"), src }));
    if (a === undefined || b === undefined || c === undefined) throw new Error("three sources");
    const path = "docs/dropped.md";
    hex.editRecord(path, directives("Text.", [a, b, c]));
    hex.commit("dropped record");
    // What each IntersectionObserver of the page observes now.
    await page.addInitScript(() => {
      if (window !== window.top) return;
      const watched = new Map<IntersectionObserver, Set<Element>>();
      Reflect.set(window, "__watched", watched);
      const observe = Reflect.get(IntersectionObserver.prototype, "observe");
      const unobserve = Reflect.get(IntersectionObserver.prototype, "unobserve");
      IntersectionObserver.prototype.observe = function (this: IntersectionObserver, target: Element): void {
        watched.set(this, (watched.get(this) ?? new Set()).add(target));
        observe.call(this, target);
      };
      IntersectionObserver.prototype.unobserve = function (this: IntersectionObserver, target: Element): void {
        watched.get(this)?.delete(target);
        unobserve.call(this, target);
      };
    });
    await hex.open(page, `/r/${path}`);
    await expect(page.locator("hex-diagram .pic img")).toHaveCount(3, { timeout: 120_000 });
    // A theme change puts every drawn block under the repaint observer.
    await page.evaluate(() => { document.documentElement.setAttribute("data-theme", "dark"); });
    const stale = (): Promise<{ held: number; detached: number }> =>
      page.evaluate(() => {
        const sets = [...(Reflect.get(window, "__watched") as Map<IntersectionObserver, Set<Element>>).values()];
        const all = sets.flatMap((set) => [...set]).filter((element) => element.localName === "hex-diagram");
        return { held: all.length, detached: all.filter((element) => !element.isConnected).length };
      });
    await expect.poll(async () => (await stale()).held).toBe(3);

    hex.editRecord(path, directives("Text.", [a, b]));
    hex.commit("remove the third");
    await expect(page.locator("hex-diagram")).toHaveCount(2);
    await expect.poll(async () => stale()).toEqual({ held: 2, detached: 0 });
  });
});

/**
 * A server whose engine frame set is the `focus-steal` test boot. Chromium reports the boot's
 * `focus()` on the page's console, which the console guard of `fixtures.ts` would fail, so this
 * test carries a guard of its own that lets that one message through.
 */
const steal = playwright.extend<{ hex: Console; guard: undefined }>({
  hex: async ({}, use) => {
    const hex = await startConsole([], { HEX_TEST_FRAME_SET: join(HEX_UI, "frame", "dist", "test", "focus-steal") });
    try {
      await use(hex);
    } finally {
      await hex.stop();
    }
  },
  baseURL: async ({ hex }, use) => {
    await use(`${hex.origin}/`);
  },
  guard: [
    async ({ page }, use) => {
      const problems: string[] = [];
      page.on("console", (message) => {
        if (message.type() === "error" && !message.text().includes("focus-without-user-activation")) problems.push(message.text());
      });
      page.on("pageerror", (error) => {
        problems.push(error.message);
      });
      await use(undefined);
      expect(problems, "console or page errors").toEqual([]);
    },
    { auto: true },
  ],
});

steal("an engine that focuses its own document during a render does not move the page's focus (S-3590)", async ({ hex, page }) => {
  steal.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/steal.md", smalls(2));
  await hex.open(page, path);
  const control = page.getByRole("link").first();
  await control.focus();
  await expect(control).toBeFocused();
  await expect(page.locator("hex-diagram .pic img")).toHaveCount(2, { timeout: 90_000 });
  await expect(page.locator("iframe")).toHaveCount(1);
  await expect(control).toBeFocused();
});
