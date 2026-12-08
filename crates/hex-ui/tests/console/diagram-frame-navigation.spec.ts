// S-3561 (C-3594): an engine that navigates its own window to a render's `src` is held by the page's
// `frame-src`, which names `/d/<hash>/frame.html` alone. The `navigates` test boot does exactly that; each
// target is refused with a violation on the page, the frame does not reach the target (it stays on `frame.html`;
// Chromium swaps in its error document), and no request leaves it.

import { join } from "node:path";
import { expect, test as base } from "./fixtures.ts";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";
import type { Page, Request } from "@playwright/test";

const HEX_UI = join(import.meta.dirname, "..", "..");

// The shared console guard fails a test on a CSP violation; here the violation is the subject, so each test
// asserts the exact set itself.
const test = base.extend<{ hex: Console }>({
  consoleGuard: async ({}, use) => { await use(undefined); },
  hex: async ({}, use) => {
    const hex = await startConsole([], { HEX_TEST_FRAME_SET: join(HEX_UI, "frame", "dist", "test", "navigates") });
    try {
      await use(hex);
    } finally {
      await hex.stop();
    }
  },
});

interface Violation {
  blocked: string;
  directive: string;
}

for (const target of ["/d/{hash}/x", "/r/docs/plain.md", "http://example.invalid/"]) {
  test(`navigating the frame to ${target} is refused by frame-src, with no request`, async ({ hex, page, browserName }) => {
    hex.editRecord("docs/plain.md", "# Plain\n\nNo diagram.\n");
    hex.commit("plain");
    await hex.open(page, "/r/docs/plain.md");
    const hash = await page.locator('meta[name="hex-frame"]').getAttribute("content");
    if (!hash) throw new Error("the page names no frame set");
    const frameUrl = new URL(`/d/${hash}/frame.html`, page.url()).href;
    const src = target.replace("{hash}", hash);
    // The event strips a cross-origin target to its origin.
    const resolved = new URL(src, page.url());
    const blocked = resolved.origin === new URL(page.url()).origin ? resolved.href : resolved.origin;

    await page.evaluate((url) => {
      Reflect.set(window, "__violations", []);
      addEventListener("securitypolicyviolation", (e) => {
        (Reflect.get(window, "__violations") as Violation[]).push({ blocked: e.blockedURI, directive: e.effectiveDirective });
      });
      const frame = document.createElement("iframe");
      frame.id = "engine";
      frame.setAttribute("sandbox", "allow-scripts");
      Reflect.set(window, "__ready", false);
      addEventListener("message", (e) => {
        if (e.source === frame.contentWindow && (e.data as { type?: string }).type === "ready") Reflect.set(window, "__ready", true);
      });
      frame.src = url;
      document.body.append(frame);
    }, frameUrl);
    await page.waitForFunction(() => Reflect.get(window, "__ready") === true);

    const requests: Request[] = [];
    page.on("request", (r) => requests.push(r));
    await page.evaluate((text) => {
      (document.getElementById("engine") as HTMLIFrameElement).contentWindow?.postMessage({ v: 2, type: "render", id: 1, src: text }, "*");
    }, src);

    await page.waitForFunction(() => (Reflect.get(window, "__violations") as unknown[]).length > 0);
    const seen = await violations(page);
    expect(seen.map((v) => v.directive)).toEqual(["frame-src"]);
    expect(seen[0]?.blocked).toBe(blocked);

    // Control: a request the page itself makes must reach the listener, so an empty list is not a blind one. It does not
    // bound the engine's requests (page and sandboxed-frame requests are not ordered against each other); the settle
    // window below gives a stray one time to show, and one issued after it is not seen.
    const control = new URL("/healthz?control", page.url()).href;
    const answered = page.waitForResponse(control);
    await page.evaluate((url) => fetch(url).then(() => true), control);
    await answered;

    // The target never loads: Firefox and WebKit leave the frame on `frame.html`; Chromium replaces the blocked
    // frame with its own error document (`chrome-error://chromewebdata/`), which it commits after the violation fires,
    // so the frame is polled until it holds that document. Then it is sampled across a settle window: every
    // frame URL seen in it is the held one, so a later navigation shows up on all three engines.
    const held = browserName === "chromium" ? "chrome-error://chromewebdata/" : frameUrl;
    const frameUrls = (): string[] => page.frames().filter((f) => f !== page.mainFrame()).map((f) => f.url());
    await expect.poll(frameUrls, { message: "the frame never reached the target", timeout: 5_000 }).toEqual([held]);
    const seenUrls = new Set<string>();
    const end = Date.now() + 1_000;
    do {
      frameUrls().forEach((u) => seenUrls.add(u));
      await page.waitForTimeout(50);
    } while (Date.now() < end);
    expect([...seenUrls], "the frame stayed put across the settle window").toEqual([held]);

    expect(requests.map((r) => r.url()), "no request left the frame; the control is the only one").toEqual([control]);
  });
}

const violations = (page: Page): Promise<Violation[]> => page.evaluate(() => Reflect.get(window, "__violations") as Violation[]);
