// S-3559 (C-3594, C-3577): a source whose `mermaid.parse` yields `config` (a directive mid-line,
// one inside a label, front matter after a blank line) is refused twice: through the page by the
// server's preflight, and raw to the real `boot.js` by its own scan, before `parse` is called.
// A source of 16,385 bytes is refused raw by the byte check and a `pie` source is `unsupported`.
// The matching pills come from the page's client, fed each source in place of a drawable one.

import { expect, test } from "./fixtures.ts";
import type { Frame, Page } from "@playwright/test";
import { addDiagramRecord } from "./diagram-fixtures.ts";

interface Reply {
  type: string;
  id?: number;
  kind?: string;
  message?: string;
}

interface Case {
  name: string;
  src: string;
  /** What the bare engine's `parse` does with it. */
  parse: "config" | "throws";
}

const DIRECTIVE = '%%{init: {"theme": "dark"}}%%';
const FLOW = "flowchart TD\n  A-->B\n";

/** Mermaid 12.4.1 reads the two directives as config; front matter after a blank line is no front matter to it and fails to parse. */
const CONFIG: Case[] = [
  { name: "a directive mid-line", src: `flowchart TD\n  A-->B ${DIRECTIVE}\n`, parse: "config" },
  { name: "a directive inside a label", src: `flowchart TD\n  A["x ${DIRECTIVE}"]\n  A-->B\n`, parse: "config" },
  { name: "front matter after a blank line", src: `\n---\nconfig:\n  theme: dark\n---\n${FLOW}`, parse: "throws" },
];

/** A flowchart of exactly 16,385 bytes, one over the frame's cap, padded with one comment line. */
const OVER_CAP = ((): string => {
  const head = `${FLOW}%% `;
  return `${head}${"x".repeat(16_385 - head.length - 1)}\n`;
})();

const PIE = 'pie title Pets\n  "Dogs" : 3\n  "Cats" : 2\n';

const CONFIG_PILL = "diagram refused: Mermaid found configuration in the source";

test.describe("a source with configuration", () => {
  for (const { name, src, parse } of CONFIG) {
    test(`${name}: what Mermaid's parse makes of it`, async ({ hex, page }) => {
      hex.editRecord("docs/plain.md", "# Plain\n\nNo diagram.\n");
      hex.commit("plain");
      await hex.open(page, "/r/docs/plain.md");
      const script = new URL(`/d/${await frameHash(page)}/mermaid.js`, page.url()).href;
      // A blank page: the console page's Trusted Types would refuse the script, and the frame's engine locks the keys.
      const bare = await page.context().newPage();
      await bare.setContent("<!doctype html><body></body>");
      await bare.addScriptTag({ url: script });
      const outcome = await bare.evaluate(async (text) => {
        const engine = Reflect.get(window, "mermaid") as {
          initialize(settings: Record<string, unknown>): void;
          parse(text: string): Promise<{ config?: Record<string, unknown> } | false>;
        };
        engine.initialize({ startOnLoad: false, securityLevel: "strict" });
        try {
          const result = await engine.parse(text);
          return { config: result === false ? null : Object.keys(result.config ?? {}) };
        } catch (e) {
          return { error: e instanceof Error ? e.message : String(e) };
        }
      }, src);
      if (parse === "config") {
        expect(outcome, "the engine reports the directive as config").toHaveProperty("config");
        expect(outcome.config?.length, "and the config is not empty").toBeGreaterThan(0);
      } else {
        expect(outcome.error, "the engine fails to parse it").toMatch(/Parse error/);
      }
    });

    test(`${name}: refused through the page by the preflight, with its pill`, async ({ hex, page }) => {
      const path = addDiagramRecord(hex, "docs/refused.md", [{ name: "refused", src }]);
      await hex.open(page, path);
      const off = page.locator("figure.dg-off");
      await expect(off).toHaveCount(1);
      await expect(page.locator("hex-diagram")).toHaveCount(0);
      await expect(page.locator("iframe")).toHaveCount(0);
      await expect(off.locator("hex-pill")).toHaveText(/^diagram refused, line \d+ \(diagram line \d+\): (`%%\{` directive|front matter.*) is not allowed$/);
    });

    test(`${name}: raw to the real boot, refused by its own scan before parse`, async ({ hex, page }) => {
      const frame = await rawFrame(hex, page);
      const reply = await render(page, 1, src);
      expect(reply).toMatchObject({ type: "error", kind: "refused", message: "Mermaid found configuration in the source" });
      expect(await parses(frame), "mermaid.parse was never called").toBe(0);
      // The same frame still draws: the refusal left it intact.
      expect((await render(page, 2, FLOW)).type).toBe("drawn");
      expect(await parses(frame), "the control reached parse").toBe(1);
    });

    test(`${name}: the page's client shows the matching pill`, async ({ hex, page }) => {
      await expectClientPill(hex, page, src, CONFIG_PILL);
    });
  }
});

test.describe("the byte check", () => {
  test("the source is 16,385 bytes", () => {
    expect(new TextEncoder().encode(OVER_CAP)).toHaveLength(16_385);
  });

  test("raw to the real boot: refused by the byte check before parse; one byte fewer draws", async ({ hex, page }) => {
    const frame = await rawFrame(hex, page);
    const reply = await render(page, 1, OVER_CAP);
    expect(reply).toMatchObject({ type: "error", kind: "refused", message: "the source is over 16,384 bytes" });
    expect(await parses(frame), "mermaid.parse was never called").toBe(0);
    const edge = OVER_CAP.replace("xx", "x");
    expect(new TextEncoder().encode(edge)).toHaveLength(16_384);
    expect((await render(page, 2, edge)).type, "16,384 bytes is within the cap").toBe("drawn");
  });

  test("the page's client shows the matching pill", async ({ hex, page }) => {
    await expectClientPill(hex, page, OVER_CAP, "diagram refused: the source is over 16,384 bytes");
  });
});

test.describe("a type outside the release", () => {
  test("a pie source raw to the real boot is unsupported", async ({ hex, page }) => {
    await rawFrame(hex, page);
    const reply = await render(page, 1, PIE);
    expect(reply).toMatchObject({ type: "error", kind: "unsupported" });
    expect(reply.message, "the message names the type").toMatch(/\S/);
  });

  test("through the page it is a preflight refusal with its pill", async ({ hex, page }) => {
    const path = addDiagramRecord(hex, "docs/pie.md", [{ name: "pie", src: PIE }]);
    await hex.open(page, path);
    await expect(page.locator("figure.dg-off hex-pill")).toHaveText(/^diagram not rendered: .*pie.* is not supported/);
    await expect(page.locator("iframe")).toHaveCount(0);
  });

  test("the page's client shows the matching pill", async ({ hex, page }) => {
    await expectClientPill(hex, page, PIE, /^diagram not rendered: /);
  });
});

/** The frame hash the page names in its `hex-frame` meta. */
async function frameHash(page: Page): Promise<string> {
  const hash = await page.locator('meta[name="hex-frame"]').getAttribute("content");
  if (!hash) throw new Error("the page names no frame set");
  return hash;
}

/** Opens a page with no diagram, embeds the real `frame.html` as the page's own client would, and resolves once the engine said `ready`. */
async function rawFrame(hex: Parameters<typeof addDiagramRecord>[0], page: Page): Promise<Frame> {
  hex.editRecord("docs/plain.md", "# Plain\n\nNo diagram.\n");
  hex.commit("plain");
  await hex.open(page, "/r/docs/plain.md");
  const url = new URL(`/d/${await frameHash(page)}/frame.html`, page.url()).href;
  await page.evaluate((src) => {
    const seen: Reply[] = [];
    Reflect.set(window, "__replies", seen);
    const frame = document.createElement("iframe");
    frame.id = "engine";
    frame.setAttribute("sandbox", "allow-scripts");
    addEventListener("message", (event) => {
      if (event.source === frame.contentWindow) seen.push(event.data as Reply);
    });
    frame.src = src;
    document.body.append(frame);
  }, url);
  await page.waitForFunction(() => (Reflect.get(window, "__replies") as Reply[]).some((m) => m.type === "ready"));
  const frame = page.frames().find((f) => f.url() === url);
  if (!frame) throw new Error(`no frame at ${url}`);
  // Count the calls to the engine's `parse`, to tell the boot's own scan from the engine's refusal.
  await frame.evaluate(() => {
    const engine = Reflect.get(window, "mermaid") as { parse: (...args: unknown[]) => unknown };
    const parse = engine.parse.bind(engine);
    Reflect.set(window, "__parses", 0);
    engine.parse = (...args: unknown[]) => {
      Reflect.set(window, "__parses", Number(Reflect.get(window, "__parses")) + 1);
      return parse(...args);
    };
  });
  return frame;
}

const parses = (frame: Frame): Promise<number> => frame.evaluate(() => Number(Reflect.get(window, "__parses")));

/** Posts one version 2 `render` to the engine frame and resolves to its `drawn` or `error` for `id`. */
function render(page: Page, id: number, src: string): Promise<Reply> {
  return page.evaluate(
    ({ id, src }) =>
      new Promise<Reply>((resolve, reject) => {
        const seen = Reflect.get(window, "__replies") as Reply[];
        const timer = setTimeout(() => {
          clearInterval(poll);
          reject(new Error(`no answer for render ${String(id)}`));
        }, 30_000);
        const poll = setInterval(() => {
          const found = seen.find((m) => m.id === id && (m.type === "drawn" || m.type === "error"));
          if (!found) return;
          clearTimeout(timer);
          clearInterval(poll);
          resolve(found);
        }, 20);
        const frame = document.getElementById("engine") as HTMLIFrameElement;
        frame.contentWindow?.postMessage({ v: 2, type: "render", id, src }, "*");
      }),
    { id, src },
  );
}

/**
 * The server lets a drawable block through; the hidden source is swapped for `src` before the draw starts, so the
 * page's client sends it to the real engine and says the pill the answer earns.
 */
async function expectClientPill(hex: Parameters<typeof addDiagramRecord>[0], page: Page, src: string, pill: string | RegExp): Promise<void> {
  test.setTimeout(120_000);
  const path = addDiagramRecord(hex, "docs/swapped.md", [{ name: "swapped", src: FLOW }]);
  await page.addInitScript((text) => {
    const watch = new MutationObserver(() => {
      const source = document.querySelector("pre.src");
      if (source === null) return;
      watch.disconnect();
      source.textContent = text;
    });
    watch.observe(document, { childList: true, subtree: true });
  }, src);
  await hex.open(page, path);
  const block = page.locator("hex-diagram");
  await expect(block.locator("hex-pill.dg-pill")).toHaveText(pill, { timeout: 60_000 });
  await expect(block.locator(".pic img")).toHaveCount(0);
  await expect(block.locator("details.dg-src")).toHaveAttribute("open", "");
}
