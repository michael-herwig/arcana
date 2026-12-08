import { defineConfig, devices } from "@playwright/test";

// The fixtures start the page server or the daemon per test, so there is no
// webServer. The three engines run only here: T3's config and its snapshot
// baselines stay Chromium-only. Pages are reached through the *.localhost
// names, so the browsers need no hosts entry.
export default defineConfig({
  testDir: ".",
  testMatch: "*.gate.ts",
  fullyParallel: false,
  workers: 1,
  forbidOnly: process.env["CI"] !== undefined,
  reporter: [["list"]],
  use: {
    baseURL: "http://hex-gate.localhost:7741",
    trace: "retain-on-failure",
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "firefox", use: { ...devices["Desktop Firefox"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
});
