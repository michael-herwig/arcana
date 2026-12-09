import { readFileSync } from "node:fs";
import { join } from "node:path";
import { constants, zstdCompressSync } from "node:zlib";
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures.ts";
import { FIXTURE_DIR } from "./harness.ts";
import { signIn } from "./session.ts";

// C-3099: compressed bytes as served on a first load, per type. A KB is 1,024 bytes.
const KB = 1024;
const LIMITS = { js: 64 * KB, css: 20 * KB, font: 30 * KB, icon: 8 * KB, static: 100 * KB, html: 100 * KB } as const;
// Owner override 2026-12-08, per-page JS (as `tests/budget.rs`): a page that also loaded `hex-diagram.js` may carry 8 KB more.
const DIAGRAM_JS_ALLOWANCE = 8 * KB;
const MAX_REQUESTS = 8;
const LARGEST_PLAN = "/r/.agents/plans/plan_largest_real.md";
const REFERENCE_PLAN = "/r/.agents/plans/plan_reference_real.md";
const MAX_REFERENCE_MARKDOWN = 120 * KB;
const HTML_TO_SOURCE_RATIO = 1.25;
const DIAGRAM_BLOCK_ALLOWANCE = 2048;

/** The zstd level 3 size of a fixture record's Markdown, the base of the relative HTML bound. */
function markdownZstd3(plan: string): { readonly markdown: number; readonly packed: number } {
  const source = readFileSync(join(FIXTURE_DIR, plan.slice("/r/".length)));
  const params = { [constants.ZSTD_c_compressionLevel]: 3 };
  return { markdown: source.length, packed: zstdCompressSync(source, { params }).length };
}

type Kind = "html" | "js" | "css" | "font" | "icon" | "other";

interface Transfer {
  readonly url: string;
  readonly kind: Kind;
  readonly status: number;
  readonly encoding: string;
  /** The coding the server must pick: zstd when the engine's `Accept-Encoding` offered it, else gzip. */
  readonly expected: "zstd" | "gzip";
  readonly bytes: number;
}

function kindOf(url: string, resourceType: string): Kind {
  const path = new URL(url).pathname;
  if (resourceType === "document") return "html";
  if (/\.m?js$/.test(path)) return "js";
  if (/\.css$/.test(path)) return "css";
  if (/\.(woff2?|ttf|otf)$/.test(path)) return "font";
  if (/\.(svg|png|ico|gif|webp)$/.test(path)) return "icon";
  return "other";
}

interface Load {
  readonly requests: string[];
  readonly transfers: Transfer[];
  /** `<hex-diagram>` elements in the loaded page, and whether `template#hex-diagram-js` names the module. */
  readonly blocks: number;
  readonly named: boolean;
}

/** First load of `path` in a context that signed in without opening a page: nothing is cached. */
async function firstLoad(page: Page, path: string): Promise<Load> {
  const isModule = (url: string): boolean => new URL(url).pathname.endsWith("/hex-diagram.js");
  const requests: string[] = [];
  const settled: Array<Promise<Transfer>> = [];
  page.on("request", (request) => {
    requests.push(request.url());
  });
  const responded: string[] = [];
  page.on("response", (response) => {
    responded.push(response.url());
    settled.push(
      (async (): Promise<Transfer> => {
        const request = response.request();
        await response.finished();
        const { responseBodySize } = await request.sizes();
        const offered = ((await request.allHeaders())["accept-encoding"] ?? "").split(",").map((coding) => coding.split(";")[0]?.trim());
        return {
          expected: offered.includes("zstd") ? "zstd" : "gzip",
          url: response.url(),
          kind: kindOf(response.url(), request.resourceType()),
          status: response.status(),
          encoding: response.headers()["content-encoding"] ?? "",
          bytes: responseBodySize,
        };
      })(),
    );
  });
  await page.goto(path, { waitUntil: "networkidle" });
  // A busy main thread lets network idle pass before the parser reaches the block and before hex.js runs the loader. Wait for the
  // load event, then decide from the page's own markup as the product does: a block and a template naming the module owe the module.
  await page.waitForLoadState("load");
  const { blocks, named } = await page.evaluate(() => ({
    blocks: document.querySelectorAll("hex-diagram").length,
    named: document.querySelector("template#hex-diagram-js") !== null,
  }));
  const owed = blocks > 0 && named;
  if (owed) {
    await expect.poll(() => requests.some(isModule), { message: "the page holds a <hex-diagram> block, so hex-diagram.js is requested", timeout: 15_000 }).toBe(true);
    await expect.poll(() => responded.some(isModule), { message: "the module is answered", timeout: 15_000 }).toBe(true);
    await page.waitForLoadState("networkidle");
  } else {
    expect(requests.some(isModule), "a page without a block does not request the module").toBe(false);
  }
  return { requests, transfers: await Promise.all(settled), blocks, named };
}

function sum(transfers: readonly Transfer[], ...kinds: readonly Kind[]): number {
  return transfers.filter((transfer) => kinds.includes(transfer.kind)).reduce((total, transfer) => total + transfer.bytes, 0);
}

for (const [name, path] of [
  ["the gallery", "/gallery"],
  ["the session home", "/"],
  ["the largest fixture plan", LARGEST_PLAN],
  ["the reference fixture plan", REFERENCE_PLAN],
] as const) {
  test(`${name} loads within the page-weight budget and stays on its origin`, async ({ hex, page }) => {
    await signIn(hex, page.context());
    const { requests, transfers, blocks, named } = await firstLoad(page, `${hex.origin}${path}`);

    const measured = {
      js: sum(transfers, "js"),
      css: sum(transfers, "css"),
      font: sum(transfers, "font"),
      icon: sum(transfers, "icon"),
      static: sum(transfers, "js", "css", "font", "icon"),
      html: sum(transfers, "html"),
    };
    const line = `${path}: ${Object.entries(measured)
      .map(([key, bytes]) => `${key} ${String(bytes)} B`)
      .join(", ")}; ${String(requests.length)} requests`;
    test.info().annotations.push({ type: "measured", description: line });
    console.log(`weight ${test.info().project.name} ${line}`);

    const network = requests.filter((url) => /^https?:/.test(url));
    expect(network.length, `requests: ${network.join(", ")}`).toBeLessThanOrEqual(MAX_REQUESTS);
    const host = new URL(hex.origin).host;
    expect(
      network.filter((url) => new URL(url).host !== host),
      "requests to another origin",
    ).toEqual([]);

    for (const transfer of transfers.filter((seen) => seen.status === 200 && seen.kind !== "other")) {
      expect(transfer.encoding, `${transfer.url} is sent ${transfer.expected}-compressed`).toBe(transfer.expected);
    }
    // A served record that holds a block names the module and loads it; the gallery's static specimens do not (T11R21 gives its shell the template).
    if (path.startsWith("/r/") && blocks > 0) {
      expect(named, `${path} holds ${String(blocks)} <hex-diagram> blocks and names the module in template#hex-diagram-js`).toBe(true);
    }
    const diagramPage = transfers.some((transfer) => new URL(transfer.url).pathname.endsWith("/hex-diagram.js"));
    expect(measured.js, `JavaScript (${line})`).toBeLessThanOrEqual(LIMITS.js + (diagramPage ? DIAGRAM_JS_ALLOWANCE : 0));
    expect(measured.css, `CSS (${line})`).toBeLessThanOrEqual(LIMITS.css);
    expect(measured.font, `fonts (${line})`).toBeLessThanOrEqual(LIMITS.font);
    expect(measured.icon, `icons (${line})`).toBeLessThanOrEqual(LIMITS.icon);
    expect(measured.static, `total static (${line})`).toBeLessThanOrEqual(LIMITS.static);
    // C-3099 and C-3099c, "Amendment 2026-12-05: page-weight budget on real plans": absolute on the reference plan, relative on both size fixtures.
    if (path === REFERENCE_PLAN) {
      const { markdown } = markdownZstd3(path);
      expect(markdown, "the reference plan's Markdown").toBeLessThanOrEqual(MAX_REFERENCE_MARKDOWN);
      expect(measured.html, `HTML of the reference fixture plan (${line})`).toBeLessThanOrEqual(LIMITS.html);
    }
    if (path === REFERENCE_PLAN || path === LARGEST_PLAN) {
      // C-3099c (meta ruling 2026-12-06): 1.25 x source + 2,048 B per diagram block, N counted from the served page.
      const { packed } = markdownZstd3(path);
      const limit = HTML_TO_SOURCE_RATIO * packed + blocks * DIAGRAM_BLOCK_ALLOWANCE;
      expect(measured.html, `HTML of ${path} against zstd-3 Markdown ${String(packed)} B, ${String(blocks)} diagram blocks (${line})`).toBeLessThanOrEqual(
        limit,
      );
      console.log(`weight-relative ${test.info().project.name} ${path}: html ${String(measured.html)} B, limit ${String(limit)} B, N ${String(blocks)}`);
    }
  });
}

test("a starved CPU does not hide the diagram module from the first-load count", async ({ hex, page, browserName }) => {
  test.skip(browserName !== "chromium", "CPU throttling is a Chromium protocol call");
  await signIn(hex, page.context());
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: 12 });
  const { transfers, blocks } = await firstLoad(page, `${hex.origin}${LARGEST_PLAN}`);
  expect(blocks).toBeGreaterThan(0);
  const files = transfers.map((transfer) => new URL(transfer.url).pathname.split("/").pop());
  expect(files, "the page holds a diagram block, so its module is part of the load").toContain("hex-diagram.js");
});
