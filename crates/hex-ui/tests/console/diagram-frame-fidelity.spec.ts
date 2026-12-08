// S-3588: the diagram drawn natively in a visible engine frame and shown as the serialised image
// (C-3506, C-3577) must look the same. The frame documents are served through `page.route` with
// the C-3583 headers on an origin of this spec's own (the `/d/<h>/` route lands in T11R13), so no
// hex server is started. The two screenshots are compared by a canvas diff carried here.

import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { BrowserContext, Frame, Page } from "@playwright/test";

const HEX_UI = join(import.meta.dirname, "..", "..");
const DIST = join(HEX_UI, "frame", "dist");
const NOTE_DIR = join(HEX_UI, "..", "hex", "tests", "fixtures", "diagrams", "note");

const ORIGIN = "http://127.0.0.1:47311";
const HASH = "0123456789abcdef";
const FRAME_URL = `${ORIGIN}/d/${HASH}/frame.html`;

/** A pixel differs when any colour channel differs by more than this (of 255). */
const CHANNEL_LIMIT = 64;
/** The share of differing pixels allowed under the best of nine alignments within one pixel. */
const DEFAULT_BOUND = 0.01;
/** Raised only for an engine whose over-bound pair a reviewer confirmed by eye as a sub-pixel shift, never above 0.03, and logged. */
// Reviewed 2026-12-06: flowchart-01 (all three) and class-01 (webkit) differ only by sub-pixel text and stroke offsets, 1.005% to 1.393%.
const ENGINE_BOUND: Readonly<Record<string, number>> = { chromium: 0.02, firefox: 0.02, webkit: 0.02 };

const FRAME_CSP = [
  "default-src 'none'",
  `script-src ${ORIGIN}/d/${HASH}/ http://localhost:47311/d/${HASH}/`,
  "style-src 'unsafe-inline'",
  "img-src data:",
  "font-src 'none'",
  "connect-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
  `frame-ancestors ${ORIGIN} http://localhost:47311`,
  "sandbox allow-scripts",
].join("; ");

const FLOOR = {
  "x-content-type-options": "nosniff",
  "referrer-policy": "no-referrer",
  "cache-control": "public, max-age=31536000, immutable",
};

const HOST_PAGE = "<!doctype html><meta charset=utf-8><title>host</title><body style=\"margin:0\"></body>";

/** Serves the host page and the three frame files of C-3583 for `context`; any other path, and any query, is a 404. */
async function serve(context: BrowserContext): Promise<void> {
  await context.route(`${ORIGIN}/**`, async (route) => {
    const url = new URL(route.request().url());
    if (url.pathname === "/host.html") {
      await route.fulfill({ status: 200, contentType: "text/html; charset=utf-8", body: HOST_PAGE });
      return;
    }
    const leaf = url.search === "" ? /^\/d\/[0-9a-f]{16}\/(frame\.html|boot\.js|mermaid\.js)$/.exec(url.pathname)?.[1] : undefined;
    if (leaf === undefined) {
      await route.fulfill({ status: 404, body: "not found" });
      return;
    }
    const html = leaf === "frame.html";
    await route.fulfill({
      status: 200,
      contentType: html ? "text/html; charset=utf-8" : "text/javascript; charset=utf-8",
      headers: html
        ? { ...FLOOR, "content-security-policy": FRAME_CSP, "cross-origin-resource-policy": "same-origin", "x-dns-prefetch-control": "off" }
        : { ...FLOOR, "cross-origin-resource-policy": "cross-origin" },
      body: readFileSync(join(DIST, leaf)),
    });
  });
}

/** The engine global the frame document defines; only the calls this spec makes. */
declare const mermaid: { run(options: { nodes: Element[] }): Promise<void> };

interface Drawn {
  type: string;
  kind?: string;
  w?: number;
  h?: number;
  light?: string;
  dark?: string;
}

interface HostWindow {
  frameMessages: { data: Drawn & { id?: number }; fromFrame: boolean }[];
}

/** Embeds the real frame as a sandboxed iframe in the host page and waits for its `ready`. */
async function mountFrame(page: Page): Promise<Frame> {
  await page.goto(`${ORIGIN}/host.html`);
  await page.evaluate((src) => {
    const host = window as unknown as HostWindow;
    host.frameMessages = [];
    const frame = document.createElement("iframe");
    frame.id = "engine";
    frame.setAttribute("sandbox", "allow-scripts");
    frame.style.cssText = "border:0;display:block;width:8px;height:8px";
    window.addEventListener("message", (event) => {
      host.frameMessages.push({ data: event.data as Drawn, fromFrame: event.source === frame.contentWindow });
    });
    frame.src = src;
    document.body.append(frame);
  }, FRAME_URL);
  await page.waitForFunction(() =>
    (window as unknown as HostWindow).frameMessages.some((m) => m.fromFrame && m.data.type === "ready"),
  );
  const frame = page.frames().find((f) => f.url() === FRAME_URL);
  if (!frame) throw new Error(`no frame at ${FRAME_URL}`);
  return frame;
}

/** Posts one `render` and resolves to the frame's `drawn` or `error`. */
function render(page: Page, src: string): Promise<Drawn> {
  return page.evaluate(
    (src) =>
      new Promise<Drawn>((resolve, reject) => {
        const frame = document.getElementById("engine") as HTMLIFrameElement;
        const timer = setTimeout(() => {
          reject(new Error("no answer from the frame"));
        }, 30_000);
        const on = (event: MessageEvent): void => {
          const data = event.data as Drawn & { id?: number };
          if (event.source !== frame.contentWindow || data.id !== 1 || (data.type !== "drawn" && data.type !== "error")) return;
          clearTimeout(timer);
          window.removeEventListener("message", on);
          resolve(data);
        };
        window.addEventListener("message", on);
        frame.contentWindow?.postMessage({ v: 2, type: "render", id: 1, src }, "*");
      }),
    src,
  );
}

/** Draws `src` natively in the frame document under `scheme`, on that scheme's `--bg`; the iframe is sized to the drawing. */
async function drawVisible(page: Page, frame: Frame, src: string, scheme: "light" | "dark"): Promise<{ width: number; height: number; bg: string }> {
  const box = await frame.evaluate(
    async ({ src, scheme }) => {
      document.documentElement.setAttribute("data-theme", scheme);
      const probe = document.createElement("span");
      probe.style.color = "var(--bg)";
      document.body.append(probe);
      const bg = getComputedStyle(probe).color;
      probe.remove();
      document.body.style.background = bg;
      const holder = document.createElement("div");
      holder.textContent = src;
      document.body.append(holder);
      await mermaid.run({ nodes: [holder] });
      const svg = holder.querySelector("svg");
      const [, , w, h] = (svg?.getAttribute("viewBox") ?? "").split(/[\s,]+/).map(Number);
      if (!svg || !w || !h) throw new Error("no drawing with a viewBox");
      svg.setAttribute("width", String(w));
      svg.setAttribute("height", String(h));
      return { width: Math.ceil(w), height: Math.ceil(h), bg };
    },
    { src, scheme },
  );
  await page.evaluate(({ width, height }) => {
    const frameEl = document.getElementById("engine") as HTMLIFrameElement;
    frameEl.style.width = `${String(width)}px`;
    frameEl.style.height = `${String(height)}px`;
  }, box);
  return box;
}

interface Comparison {
  width: number;
  height: number;
  ratios: number[];
  best: number;
  /** PNG, base64: the differing pixels in red over the frame drawing, under the best of the nine alignments. */
  mask: string;
}

/** Where a reviewer finds the screenshots and the mask of a pair over its bound; unset writes none. */
const REVIEW_DIR = process.env["FIDELITY_REVIEW_DIR"];

/** The share of pixels differing by more than `limit` in any channel, for each of nine offsets of `b` against `a`, over the inner region. */
function compare(page: Page, a: Buffer, b: Buffer): Promise<Comparison> {
  return page.evaluate(
    async ({ a, b, limit }) => {
      const load = (base64: string): Promise<ImageData> =>
        new Promise((resolve, reject) => {
          const img = new Image();
          img.onload = () => {
            const canvas = document.createElement("canvas");
            canvas.width = img.width;
            canvas.height = img.height;
            const context = canvas.getContext("2d");
            if (!context) {
              reject(new Error("no 2d context"));
              return;
            }
            context.drawImage(img, 0, 0);
            resolve(context.getImageData(0, 0, img.width, img.height));
          };
          img.onerror = () => {
            reject(new Error("screenshot does not decode"));
          };
          img.src = `data:image/png;base64,${base64}`;
        });
      const [first, second] = await Promise.all([load(a), load(b)]);
      const { width, height } = first;
      if (second.width !== width || second.height !== height) {
        throw new Error(`size differs: ${String(width)}x${String(height)} against ${String(second.width)}x${String(second.height)}`);
      }
      const ratios: number[] = [];
      for (let dy = -1; dy <= 1; dy += 1) {
        for (let dx = -1; dx <= 1; dx += 1) {
          let differing = 0;
          for (let y = 1; y < height - 1; y += 1) {
            for (let x = 1; x < width - 1; x += 1) {
              const i = (y * width + x) * 4;
              const j = ((y + dy) * width + (x + dx)) * 4;
              for (let c = 0; c < 3; c += 1) {
                if (Math.abs((first.data[i + c] ?? 0) - (second.data[j + c] ?? 0)) > limit) {
                  differing += 1;
                  break;
                }
              }
            }
          }
          ratios.push(differing / Math.max(1, (width - 2) * (height - 2)));
        }
      }
      const best = Math.min(...ratios);
      const at = ratios.indexOf(best);
      const [bx, by] = [(at % 3) - 1, Math.floor(at / 3) - 1];
      const out = new ImageData(width, height);
      for (let y = 0; y < height; y += 1) {
        for (let x = 0; x < width; x += 1) {
          const i = (y * width + x) * 4;
          const j = ((y + by) * width + (x + bx)) * 4;
          const inside = y >= 1 && y < height - 1 && x >= 1 && x < width - 1;
          let differs = false;
          for (let c = 0; c < 3 && inside; c += 1) {
            if (Math.abs((first.data[i + c] ?? 0) - (second.data[j + c] ?? 0)) > limit) differs = true;
          }
          const grey = Math.round(((first.data[i] ?? 0) + (first.data[i + 1] ?? 0) + (first.data[i + 2] ?? 0)) / 3 / 2 + 127);
          out.data.set(differs ? [255, 0, 0, 255] : [grey, grey, grey, 255], i);
        }
      }
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      canvas.getContext("2d")?.putImageData(out, 0, 0);
      return { width, height, ratios, best, mask: canvas.toDataURL("image/png").split(",")[1] ?? "" };
    },
    { a: a.toString("base64"), b: b.toString("base64"), limit: CHANNEL_LIMIT },
  );
}

const examples = readdirSync(NOTE_DIR)
  .filter((f) => f.endsWith(".mmd"))
  .sort()
  .map((f) => ({ name: f.replace(/\.mmd$/, ""), src: readFileSync(join(NOTE_DIR, f), "utf8") }));

test.describe("diagram-frame-fidelity", () => {
  test("the seven release 1 examples are there", () => {
    expect(examples).toHaveLength(7);
  });

  for (const scheme of ["light", "dark"] as const) {
    for (const { name, src } of examples) {
      test(`${name} ${scheme}: frame drawing and image match`, async ({ page, context, browserName }, testInfo) => {
        // An <img> SVG is never forced-colour adjusted, and under forced colours the page opens "Diagram as text" instead of the image.
        test.skip(testInfo.project.use.forcedColors === "active", "the image is not the forced-colours view");
        await serve(context);
        const frame = await mountFrame(page);
        const drawn = await render(page, src);
        const svg = drawn[scheme];
        expect(drawn.type, "the frame draws the example").toBe("drawn");
        expect(svg, "the frame posts the variant").toBeTruthy();

        const { width, height, bg } = await drawVisible(page, frame, src, scheme);
        const visible = await page.locator("#engine").screenshot();

        const shown = await context.newPage();
        await shown.setViewportSize({ width: Math.max(width, 64), height: Math.max(height, 64) });
        await shown.setContent(
          `<!doctype html><html style="color-scheme:${scheme}"><body style="margin:0"><div style="width:${String(width)}px;height:${String(height)}px;overflow:hidden;background:${bg}">` +
            `<img src="data:image/svg+xml;base64,${Buffer.from(svg ?? "").toString("base64")}" style="display:block"></div></body></html>`,
        );
        await shown.waitForFunction(() => {
          const img = document.querySelector("img");
          return img !== null && img.complete && img.naturalWidth > 0;
        });
        const image = await shown.locator("div").screenshot();

        const diff = await context.newPage();
        await diff.goto(`${ORIGIN}/host.html`);
        const result = await compare(diff, visible, image);

        const bound = ENGINE_BOUND[browserName] ?? DEFAULT_BOUND;
        const line = `${browserName} ${scheme} ${name} ${String(result.width)}x${String(result.height)} best ${(result.best * 100).toFixed(3)}% aligned ${(result.ratios[4] ?? 0) * 100 < 0 ? "" : ((result.ratios[4] ?? 0) * 100).toFixed(3)}% bound ${(bound * 100).toFixed(1)}%`;
        console.log(`fidelity ${line}`);
        testInfo.annotations.push({ type: "fidelity", description: line });
        if (result.best > bound && REVIEW_DIR) {
          mkdirSync(REVIEW_DIR, { recursive: true });
          const stem = join(REVIEW_DIR, `${browserName}-${name}-${scheme}`);
          writeFileSync(`${stem}-frame.png`, visible);
          writeFileSync(`${stem}-image.png`, image);
          writeFileSync(`${stem}-diff.png`, Buffer.from(result.mask, "base64"));
        }
        expect(result.best, line).toBeLessThanOrEqual(bound);
      });
    }
  }
});
