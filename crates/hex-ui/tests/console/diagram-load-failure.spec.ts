// The loader's failure path (`web/elements/hex-diagram-load.ts`): when `hex-diagram.js` does not
// load, the page says so once on the console, the block keeps the text the server wrote and no
// frame or image appears, and the module is not requested again, not even after a morph.

import { test as playwright } from "@playwright/test";
import { addDiagramRecord, examples } from "./diagram-fixtures.ts";
import { expect } from "./fixtures.ts";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";

const LINE = "hex-diagram.js did not load; diagrams stay as text";

// `fixtures.ts` fails a test on any console error, page error or CSP violation; this one expects the loader's own console error, so it carries its own guard with the same three.
const test = playwright.extend<{ hex: Console }>({
  hex: async ({}, use) => {
    const hex = await startConsole();
    try {
      await use(hex);
    } finally {
      await hex.stop();
    }
  },
  baseURL: async ({ hex }, use) => {
    await use(`${hex.origin}/`);
  },
});

test("a module that fails to load leaves the blocks as server text, says so once and is not requested again", async ({ hex, page }) => {
  const [source] = examples();
  if (source === undefined) throw new Error("no example record");
  const path = addDiagramRecord(hex, "docs/load-failure.md", [source]);

  const errors: string[] = [];
  const pageErrors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  page.on("pageerror", (error) => {
    pageErrors.push(error.message);
  });
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (event) => {
      console.error(`CSP violation: ${event.violatedDirective} ${event.blockedURI}`);
    });
  });
  let requests = 0;
  await page.route("**/hex-diagram.js", async (route) => {
    requests += 1;
    await route.fulfill({ status: 404, contentType: "text/plain", body: "gone" });
  });

  await hex.open(page, path);
  const block = page.locator("hex-diagram");
  await expect(block).toHaveCount(1);
  await expect.poll(() => errors.filter((text) => text.startsWith(LINE)).length).toBe(1);

  // The server's text is intact: source and rows, nothing drawn.
  await expect(block.locator("details.dg-src")).toContainText(source.src.split("\n")[0]?.trim() ?? "");
  expect(await block.locator("details.dg-text li[data-n]").count()).toBeGreaterThan(0);
  await expect(page.locator("iframe")).toHaveCount(0);
  await expect(block.locator(".pic img")).toHaveCount(0);
  expect(await page.evaluate(() => customElements.get("hex-diagram") !== undefined)).toBe(false);

  // A morph that rewrites the record does not ask again.
  hex.editRecord("docs/load-failure.md", `# Diagrams\n\nChanged.\n\n\`\`\`mermaid\n${source.src.trimEnd()}\n\`\`\`\n`);
  await expect(page.locator("p", { hasText: "Changed." })).toBeVisible({ timeout: 5_000 });
  await expect(block).toHaveCount(1);
  expect(requests, "hex-diagram.js is requested once").toBe(1);

  // Only the loader's line and the browser's own report of the failed request.
  const others = errors.filter((text) => !text.startsWith(LINE) && !/hex-diagram\.js|Failed to load|404|module/i.test(text));
  expect(others, "no other console error or CSP violation").toEqual([]);
  expect(pageErrors, "no page error").toEqual([]);
});
