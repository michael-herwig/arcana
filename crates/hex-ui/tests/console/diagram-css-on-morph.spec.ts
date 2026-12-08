// S-3543 (C-3556 client half, T11R15 amendment 3): a page served without a diagram block gets one
// through a `record.changed` morph; `hex.js` appends the stylesheet link once and requests the
// `hex-diagram.js` module once. A plain page requests neither asset; a page served with a block
// links the stylesheet in the head and requests the module once.

import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures.ts";

const PATH = "docs/morph.md";
const SRC = "flowchart LR\n  A --> B";
const fence = (title: string): string => `\`\`\`mermaid {title="${title}"}\n${SRC}\n\`\`\`\n`;
const record = (...diagrams: string[]): string => `# Morph\n\nWords before.\n\n${diagrams.join("\n")}`;

/** The assets `page` asks for from now on, by file name. */
function watch(page: Page): { css: () => number; js: () => number } {
  const seen: string[] = [];
  page.on("request", (request) => {
    seen.push(new URL(request.url()).pathname);
  });
  const count = (file: string): number => seen.filter((path) => path.endsWith(`/${file}`)).length;
  return { css: () => count("hex-diagram.css"), js: () => count("hex-diagram.js") };
}

const links = (page: Page): Promise<number> =>
  page.locator('link[rel="stylesheet"][href$="/hex-diagram.css"]').count();

test("a plain page requests neither the diagram stylesheet nor the module", async ({ hex, page }) => {
  hex.editRecord(PATH, record());
  hex.commit("plain record");
  const assets = watch(page);
  await hex.open(page, `/r/${PATH}`);
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  expect(await links(page)).toBe(0);
  expect(assets.css()).toBe(0);
  expect(assets.js()).toBe(0);
});

test("a morph that brings the first block appends the stylesheet link once and loads the module once", async ({ hex, page }) => {
  hex.editRecord(PATH, record());
  hex.commit("plain record");
  const assets = watch(page);
  await hex.open(page, `/r/${PATH}`);
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  expect(await links(page)).toBe(0);

  hex.editRecord(PATH, record(fence("First")));
  await expect(page.locator("hex-diagram")).toHaveCount(1, { timeout: 5_000 });
  await expect.poll(() => links(page)).toBe(1);
  await expect.poll(() => page.evaluate(() => customElements.get("hex-diagram") !== undefined)).toBe(true);

  // A second block changes neither the link nor the module request.
  hex.editRecord(PATH, record(fence("First"), fence("Second")));
  await expect(page.locator("hex-diagram")).toHaveCount(2, { timeout: 5_000 });
  expect(await links(page)).toBe(1);
  expect(assets.css(), "the stylesheet is requested once").toBe(1);
  expect(assets.js(), "the module is requested once").toBe(1);
});

test("a page served with a block links the stylesheet in the head and loads the module once", async ({ hex, page }) => {
  hex.editRecord(PATH, record(fence("First")));
  hex.commit("drawn record");
  const assets = watch(page);
  await hex.open(page, `/r/${PATH}`);
  await expect(page.locator("hex-diagram")).toHaveCount(1);
  await expect.poll(() => page.evaluate(() => customElements.get("hex-diagram") !== undefined)).toBe(true);
  expect(await page.locator('head link[rel="stylesheet"][href$="/hex-diagram.css"]').count()).toBe(1);
  expect(await links(page)).toBe(1);
  expect(assets.css()).toBe(1);
  expect(assets.js()).toBe(1);
});

test("the loader stops watching the body once the module is requested", async ({ hex, page }) => {
  // Body observers that are still connected, counted by a wrapper that sees `observe` and `disconnect`.
  await page.context().addInitScript(() => {
    const live = new Set<object>();
    Reflect.set(window, "__bodyWatchers", live);
    const observe = Reflect.get(MutationObserver.prototype, "observe");
    const disconnect = Reflect.get(MutationObserver.prototype, "disconnect");
    MutationObserver.prototype.observe = function (this: MutationObserver, target: Node, options?: MutationObserverInit): void {
      if (target === document.body) live.add(this);
      observe.call(this, target, options);
    };
    MutationObserver.prototype.disconnect = function (this: MutationObserver): void {
      live.delete(this);
      disconnect.call(this);
    };
  });
  const watchers = (at: Page): Promise<number> => at.evaluate(() => (Reflect.get(window, "__bodyWatchers") as Set<object>).size);

  hex.editRecord("docs/plain.md", record());
  hex.editRecord(PATH, record(fence("First")));
  hex.commit("plain and drawn records");
  await hex.open(page, "/r/docs/plain.md");
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const plain = await watchers(page);
  expect(plain, "a page without a block waits for one").toBeGreaterThan(0);

  const drawn = await page.context().newPage();
  await hex.open(drawn, `/r/${PATH}`);
  await expect.poll(() => drawn.evaluate(() => customElements.get("hex-diagram") !== undefined)).toBe(true);
  expect(await watchers(drawn), "the loader's observer is gone").toBe(plain - 1);

  // The same after a morph brought the first block.
  hex.editRecord("docs/plain.md", record(fence("First")));
  await expect(page.locator("hex-diagram")).toHaveCount(1, { timeout: 5_000 });
  await expect.poll(() => page.evaluate(() => customElements.get("hex-diagram") !== undefined)).toBe(true);
  expect(await watchers(page)).toBe(plain - 1);
});
