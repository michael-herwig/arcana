// S-3578, S-3579 (C-3594): the corpus fixtures of `fixtures/diagrams/{repo,note,docs}` (167 sources, the hostile
// set excluded), each drawn through the real page as an image with no CSP violation and no request outside the
// console and `/d/<h>/`; the engine's directory serves the frame set and no record text.

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { addDiagramRecord } from "./diagram-fixtures.ts";
import type { Source } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";

const DIAGRAMS = join(import.meta.dirname, "..", "..", "..", "hex", "tests", "fixtures", "diagrams");
const SETS = ["repo", "note", "docs"] as const;
const COUNTS: Record<(typeof SETS)[number], number> = { repo: 37, note: 7, docs: 123 };
const CHUNK = 8;
const IMAGE_PREFIX = "data:image/svg+xml";

const sourcesOf = (set: string): Source[] =>
  readdirSync(join(DIAGRAMS, set))
    .filter((file) => file.endsWith(".mmd"))
    .sort()
    .map((file) => ({ name: `${set}-${file}`, src: readFileSync(join(DIAGRAMS, set, file), "utf8") }));

for (const set of SETS) {
  test(`the ${set} corpus draws as images, with no violation and no request outside /d/<h>/`, async ({ hex, page }) => {
    const sources = sourcesOf(set);
    expect(sources, `the ${set} fixtures on disk`).toHaveLength(COUNTS[set]);
    test.setTimeout(900_000);

    const requests: string[] = [];
    page.on("request", (seen) => {
      const url = new URL(seen.url());
      if (url.protocol !== "data:" && url.protocol !== "blob:") requests.push(url.pathname);
    });
    // No CSP violation in the page or the engine's frame: the console guard's init script runs in every frame and fails the test on one.

    let hash = "";
    let drawn = 0;
    const pills: string[] = [];
    for (let at = 0; at < sources.length; at += CHUNK) {
      const chunk = sources.slice(at, at + CHUNK);
      const path = addDiagramRecord(hex, `docs/corpus-${set}-${String(at)}.md`, chunk);
      await hex.open(page, path);
      const blocks = page.locator("hex-diagram");
      await expect(blocks, `blocks of ${chunk[0]?.name ?? ""}`).toHaveCount(chunk.length);
      for (const [i, { name }] of chunk.entries()) {
        const block = blocks.nth(i);
        await block.scrollIntoViewIfNeeded();
        const draw = block.getByRole("button", { name: "Draw diagram" });
        await expect
          .poll(
            async () => {
              if ((await draw.count()) > 0) await draw.click();
              return block.locator(".pic img").count();
            },
            { message: `${name}: an image`, timeout: 90_000 },
          )
          .toBe(1);
        const img = block.locator(".pic img");
        expect((await img.getAttribute("src"))?.startsWith(IMAGE_PREFIX), `${name}: a data image`).toBe(true);
        expect(await img.evaluate((el: HTMLImageElement) => el.complete && el.naturalWidth > 0), `${name}: decoded`).toBe(true);
        // A pill after a drawn image is the page's own advisory (counts of the reader and the frame differ), not a failure of C-3594: recorded, not asserted.
        for (const text of await block.locator("hex-pill.dg-pill").allTextContents()) pills.push(`${name}: ${text}`);
        drawn += 1;
      }
      await expect(page.locator("hex-diagram svg, .pic svg"), "no svg in the page").toHaveCount(0);
      hash = (await page.locator('meta[name="hex-frame"]').getAttribute("content")) ?? "";
      expect(hash).toMatch(/^[0-9a-f]{16}$/);
    }
    expect(drawn, `every ${set} fixture drawn`).toBe(COUNTS[set]);
    test.info().annotations.push({ type: "pills", description: JSON.stringify(pills) });

    const own = (p: string): boolean => p === "/auth" || p === "/" || p.startsWith("/r/docs/corpus-") || p.startsWith("/assets/") || p === "/ws/v1" || p.startsWith(`/d/${hash}/`);
    expect(requests.filter((p) => !own(p)), "requests outside the console and the engine frame").toEqual([]);
    expect(requests.filter((p) => p.startsWith("/d/")).every((p) => p.startsWith(`/d/${hash}/`)), "every /d/ request is under /d/<h>/").toBe(true);

    // The engine's directory serves its own files and none of the record text: every fixture name and the first
    // line of every source (the record's own words) are absent from what `/d/<h>/` serves.
    const served = await Promise.all(["frame.html", "boot.js", "mermaid.js"].map((file) => page.request.get(`/d/${hash}/${file}`).then((r) => r.text())));
    for (const text of served) expect(text.length).toBeGreaterThan(0);
    for (const { name, src } of sources) {
      for (const text of served) expect(text.includes(name), `${name} is not served from /d/<h>/`).toBe(false);
      const marker = src.split("\n").map((l) => l.trim()).find((l) => /\w{6}/.test(l) && l.length >= 12);
      if (marker !== undefined && !/^(flowchart|graph|sequenceDiagram|stateDiagram|classDiagram|erDiagram)/.test(marker)) {
        for (const text of served) expect(text.includes(marker), `${name}: "${marker}" is not served from /d/<h>/`).toBe(false);
      }
    }
    for (const { name } of sources.slice(0, 5)) {
      const miss = await page.request.get(`/d/${hash}/${encodeURIComponent(name)}`);
      expect(miss.status(), `${name} is not a file of /d/<h>/`).toBeGreaterThanOrEqual(400);
    }
  });
}
