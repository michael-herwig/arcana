import { test as base } from "../../e2e/fixtures.ts";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";

export { expect } from "../../e2e/fixtures.ts";

// The gallery suite's `test` already fails a test on a console error, a page
// error or a CSP violation; this one adds a server of its own per test, so
// the ports differ between tests, and points the base URL at it.
export const test = base.extend<{ hex: Console }>({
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
