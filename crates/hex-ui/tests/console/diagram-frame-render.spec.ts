// S-3555 as amended: the seven release 1 examples in three engines. One engine frame, one `img`
// per block once `drawn`, no `svg` in a picture, no CSP violation (the console guard fails the
// test on one) and no request outside `/d/<h>/` beyond the console's own assets.

import { addDiagramRecord, examples } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";

const IMAGE_PREFIX = "data:image/svg+xml;charset=utf-8,";

test("the seven release 1 examples draw as images through one engine frame", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const sources = examples();
  expect(sources, "the release 1 examples").toHaveLength(7);
  const path = addDiagramRecord(hex, "docs/diagram-examples.md", sources);

  const requests: string[] = [];
  page.on("request", (seen) => {
    requests.push(new URL(seen.url()).pathname);
  });
  // The most iframes the page ever held, sampled on every DOM change.
  await page.addInitScript(() => {
    const seen = window as unknown as { maxFrames: number };
    seen.maxFrames = 0;
    new MutationObserver(() => {
      seen.maxFrames = Math.max(seen.maxFrames, document.querySelectorAll("iframe").length);
    }).observe(document, { childList: true, subtree: true });
  });

  await hex.open(page, path);
  const blocks = page.locator("hex-diagram");
  await expect(blocks).toHaveCount(7);
  for (let i = 0; i < 7; i += 1) await blocks.nth(i).scrollIntoViewIfNeeded();
  await expect(page.locator("hex-diagram .pic img")).toHaveCount(7, { timeout: 90_000 });

  for (let i = 0; i < 7; i += 1) {
    const block = blocks.nth(i);
    await expect(block.locator(".pic img"), `the image of block ${String(i)}`).toHaveCount(1);
    const img = block.locator(".pic img");
    expect(await img.getAttribute("alt")).toBe("");
    expect((await img.getAttribute("src"))?.startsWith(`${IMAGE_PREFIX}%3Csvg`)).toBe(true);
    // A decoded image has a size: the browser parsed the string as an SVG document.
    expect(await img.evaluate((el: HTMLImageElement) => el.complete && el.naturalWidth > 0)).toBe(true);
  }
  await expect(page.locator("hex-diagram .pic svg")).toHaveCount(0);

  const hash = await page.locator('meta[name="hex-frame"]').getAttribute("content");
  expect(hash).toMatch(/^[0-9a-f]{16}$/);
  const frames = page.locator("iframe");
  await expect(frames, "one engine frame").toHaveCount(1);
  const frame = frames.first();
  expect(await frame.getAttribute("src")).toBe(`/d/${hash ?? ""}/frame.html`);
  expect(await frame.getAttribute("sandbox")).toBe("allow-scripts");
  expect(await frame.getAttribute("referrerpolicy")).toBe("no-referrer");
  expect(await frame.getAttribute("title")).toBe("diagram engine");
  expect(await frame.getAttribute("srcdoc")).toBeNull();
  expect(await frame.evaluate((el) => el.parentElement === document.body)).toBe(true);
  expect(await frame.evaluate((el) => [el.hasAttribute("inert"), el.getAttribute("aria-hidden"), el.getAttribute("tabindex")])).toEqual([true, "true", "-1"]);
  expect(await frame.evaluate((el) => ({ ...el.getBoundingClientRect().toJSON() as Record<string, number> }))).toMatchObject({ width: 1600, height: 1200 });

  // Everything the page asked for is the first hop (`/auth`, `/`), the record, the console's own assets and socket, or the engine frame's own files.
  const own = (p: string): boolean =>
    p === "/auth" || p === "/" || p === path || p.startsWith("/assets/") || p === "/ws/v1" || p.startsWith(`/d/${hash ?? ""}/`);
  expect(requests.filter((p) => !own(p)), "requests outside the console and the engine frame").toEqual([]);
  const engineRequests = requests.filter((p) => p.startsWith("/d/"));
  expect(engineRequests.length, "the frame's own requests").toBeGreaterThan(0);
  for (const p of engineRequests) expect(p.startsWith(`/d/${hash ?? ""}/`), p).toBe(true);
  expect(await page.evaluate(() => (window as unknown as { maxFrames: number }).maxFrames)).toBe(1);
});
