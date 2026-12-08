// S-3571 as amended, S-3542's browser half (C-3099b, C-3578 item 4): a plain page loads no `/d/` file, no
// `hex-diagram.css` and no `hex-diagram.js`; a diagram page loads the frame set only after first paint, in at most
// 3 requests counted apart from the 8 others (the module counted among them), and the frame set's transferred bytes
// fit 900 KB in the coding the engine offers (zstd in Chromium and Firefox, gzip in WebKit). The 10-diagram plan
// stays within C-3099c's HTML clause.

import { constants, zstdCompressSync } from "node:zlib";
import { addDiagramRecord, examples, recordOf } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";
import { signIn } from "./session.ts";

const FRAME_SET_MAX = 921_600;
const MAX_FRAME_REQUESTS = 3;
const MAX_OTHER_REQUESTS = 8;
const HTML_TO_SOURCE_RATIO = 1.25;
const DIAGRAM_BLOCK_ALLOWANCE = 2048;
const DIAGRAMS = 10;

const isFrame = (url: string): boolean => new URL(url).pathname.startsWith("/d/");
const fileOf = (url: string): string => new URL(url).pathname.split("/").pop() ?? "";

test("a plain page loads no frame file, no diagram stylesheet and no diagram module", async ({ hex, page }) => {
  hex.editRecord("docs/plain.md", "# Plain\n\nNo diagram here.\n");
  hex.commit("plain record");
  await signIn(hex, page.context());
  const urls: string[] = [];
  page.on("request", (request) => urls.push(request.url()));
  await page.goto(`${hex.origin}/r/docs/plain.md`, { waitUntil: "networkidle" });
  await page.waitForLoadState("load");
  expect(urls.filter(isFrame), "frame files").toEqual([]);
  expect(urls.map(fileOf).filter((name) => name === "hex-diagram.css" || name === "hex-diagram.js"), "diagram assets").toEqual([]);
});

test("a diagram page loads the frame set after first paint, inside the request and byte budgets", async ({ hex, page }) => {
  test.setTimeout(180_000);
  const sources = Array.from({ length: DIAGRAMS }, (_, index) => {
    const all = examples();
    const source = all[index % all.length];
    if (source === undefined) throw new Error("no release 1 examples");
    return { name: `d${String(index)}`, src: source.src };
  });
  const path = addDiagramRecord(hex, "docs/ten.md", sources);
  await signIn(hex, page.context());

  const started: Array<{ url: string }> = [];
  const transfers: Array<{ url: string; type: string; encoding: string; expected: string; bytes: number }> = [];
  const settled: Array<Promise<void>> = [];
  page.on("request", (request) => started.push({ url: request.url() }));
  page.on("response", (response) => {
    settled.push(
      (async (): Promise<void> => {
        const request = response.request();
        await response.finished();
        const { responseBodySize } = await request.sizes();
        const offered = ((await request.allHeaders())["accept-encoding"] ?? "").split(",").map((coding) => coding.split(";")[0]?.trim());
        transfers.push({
          url: response.url(),
          type: request.resourceType(),
          encoding: response.headers()["content-encoding"] ?? "",
          expected: offered.includes("zstd") ? "zstd" : "gzip",
          bytes: responseBodySize,
        });
      })(),
    );
  });

  await page.goto(`${hex.origin}${path}`, { waitUntil: "load" });
  // The client draws the blocks near the viewport first, so one drawing proves the frame set loaded.
  await expect(page.locator("hex-diagram .pic img").first()).toBeAttached({ timeout: 120_000 });
  await expect(page.locator("hex-diagram")).toHaveCount(DIAGRAMS);
  await page.waitForLoadState("networkidle");
  await Promise.all(settled);

  // One clock: the frame's navigation entry and the first paint are both the page's own performance entries.
  const { paint, frameStarts } = await page.evaluate(() => ({
    paint: performance.getEntriesByName("first-contentful-paint")[0]?.startTime ?? null,
    frameStarts: performance.getEntriesByType("resource").filter((entry) => new URL(entry.name).pathname.startsWith("/d/")).map((entry) => entry.startTime),
  }));
  expect(paint, "the page reports a first paint").not.toBeNull();
  expect(frameStarts.length, "the page's own timeline holds the frame navigation").toBeGreaterThan(0);

  const net = started.filter((seen) => /^https?:/.test(seen.url));
  const frame = net.filter((seen) => isFrame(seen.url));
  const other = net.filter((seen) => !isFrame(seen.url));
  expect(frame.length, `frame requests: ${frame.map((seen) => seen.url).join(", ")}`).toBeGreaterThan(0);
  expect(frame.length, "frame requests, counted apart").toBeLessThanOrEqual(MAX_FRAME_REQUESTS);
  expect(other.length, `other requests: ${other.map((seen) => seen.url).join(", ")}`).toBeLessThanOrEqual(MAX_OTHER_REQUESTS);
  expect(other.map((seen) => fileOf(seen.url)), "the module is among the others").toContain("hex-diagram.js");
  for (const start of frameStarts) expect(start, "the frame navigation starts after first paint").toBeGreaterThanOrEqual(paint ?? Infinity);

  const frameTransfers = transfers.filter((transfer) => isFrame(transfer.url));
  for (const transfer of frameTransfers) {
    expect(transfer.encoding, `${transfer.url} is sent ${transfer.expected}-compressed`).toBe(transfer.expected);
  }
  const total = frameTransfers.reduce((sum, transfer) => sum + transfer.bytes, 0);
  const html = transfers.filter((transfer) => transfer.type === "document" && !isFrame(transfer.url)).reduce((sum, transfer) => sum + transfer.bytes, 0);
  const markdown = Buffer.from(recordOf(sources));
  const packed = zstdCompressSync(markdown, { params: { [constants.ZSTD_c_compressionLevel]: 3 } }).length;
  const limit = HTML_TO_SOURCE_RATIO * packed + DIAGRAMS * DIAGRAM_BLOCK_ALLOWANCE;
  console.log(
    `budget ${test.info().project.name}: frame ${String(frame.length)} requests, ${String(total)} B ${frameTransfers[0]?.encoding ?? ""}; other ${String(other.length)}; html ${String(html)} B, limit ${String(limit)} B`,
  );
  expect(total, "frame set transferred bytes").toBeLessThanOrEqual(FRAME_SET_MAX);
  expect(html, `HTML of the ${String(DIAGRAMS)}-diagram plan against zstd-3 Markdown ${String(packed)} B`).toBeLessThanOrEqual(limit);
});
