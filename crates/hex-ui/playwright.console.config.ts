import { defineConfig, devices } from "@playwright/test";

// The console suite: every test starts its own `hex mcp` (tests/console/harness.ts),
// so there is no webServer. Run it through `task console:e2e`, which builds the
// binary and runs this config in the pinned Playwright image (all three
// engines are installed there, the host has none).
const container = process.env["HEX_UI_CONTAINER"] === "1";

const chrome = devices["Desktop Chrome"];
const T10 = "**/t10.spec.ts";

export default defineConfig({
  testDir: "tests/console",
  testMatch: "**/*.spec.ts",
  // Output stays under the folders eslint and git already ignore.
  outputDir: "test-results/console",
  fullyParallel: true,
  forbidOnly: container || process.env["CI"] !== undefined,
  reporter: [["list"], ["html", { open: "never", outputFolder: "playwright-report/console" }]],
  use: {
    trace: "retain-on-failure",
  },
  projects: [
    { name: "chromium", use: { ...chrome }, testIgnore: T10 },
    { name: "firefox", use: { ...devices["Desktop Firefox"] }, testIgnore: T10 },
    { name: "webkit", use: { ...devices["Desktop Safari"] }, testIgnore: T10 },
    { name: "forced-colors", use: { ...chrome, colorScheme: "light", forcedColors: "active" }, testIgnore: T10 },
    { name: "reduced-motion", use: { ...chrome, colorScheme: "light", reducedMotion: "reduce" }, testIgnore: T10 },
    // The component-set-II definition of done: its own projects, one per colour scheme.
    { name: "light", use: { ...chrome, colorScheme: "light" }, testMatch: T10 },
    { name: "dark", use: { ...chrome, colorScheme: "dark" }, testMatch: T10 },
  ],
});
