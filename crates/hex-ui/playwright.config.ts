import { defineConfig, devices } from "@playwright/test";
import { galleryCommand, galleryEnv, isExternal, storageStatePath } from "./tests/console/gallery.ts";

// With HEX_UI_BASE_URL set the server is already running (the container run
// starts it on the host); otherwise Playwright starts `hex mcp --gallery` and
// takes its port from the stderr line, because the server binds port 0.
const external = isExternal();

// Pixel baselines come only from the pinned Playwright image.
const container = process.env["HEX_UI_CONTAINER"] === "1";

const desktop = devices["Desktop Chrome"];

export default defineConfig({
  testDir: "e2e",
  testMatch: "**/*.spec.ts",
  fullyParallel: true,
  forbidOnly: container || process.env["CI"] !== undefined,
  reporter: [["list"], ["html", { open: "never" }]],
  ignoreSnapshots: !container,
  snapshotPathTemplate: "e2e/__snapshots__/{testFilePath}/{arg}-{projectName}{ext}",
  // The real binary guards the gallery with a cookie; the global setup trades
  // the first-hop link for it.
  globalSetup: "./tests/console/gallery.ts",
  use: {
    trace: "retain-on-failure",
    storageState: external ? undefined : storageStatePath(),
  },
  projects: [
    { name: "light", use: { ...desktop, colorScheme: "light" } },
    { name: "dark", use: { ...desktop, colorScheme: "dark" } },
    {
      name: "forced-colors",
      use: { ...desktop, colorScheme: "light", forcedColors: "active" },
    },
    {
      name: "reduced-motion",
      use: { ...desktop, colorScheme: "light", reducedMotion: "reduce" },
    },
  ],
  // The capture group becomes process.env.HEX_UI_PORT in the runner before
  // any worker starts; e2e/fixtures.ts turns it into the baseURL.
  webServer: external
    ? undefined
    : {
        command: galleryCommand(),
        env: galleryEnv(),
        // The server ends on stdin EOF; the runner keeps that pipe open.
        wait: {
          stderr: /hex console: listening on http:\/\/127\.0\.0\.1:(?<hex_ui_port>\d+)\//,
        },
        timeout: 300_000,
        reuseExistingServer: false,
      },
});
