import { expect, test } from "./fixtures.ts";

const MAX_REQUESTS = 8;

test.describe("request budget", () => {
  test("the gallery loads in at most 8 requests, none off-origin", async ({ page }) => {
    const urls: string[] = [];
    page.on("request", (request) => {
      urls.push(request.url());
    });
    await page.goto("/gallery", { waitUntil: "networkidle" });

    const network = urls.filter((url) => /^https?:/.test(url));
    expect(network.length, `requests: ${network.join(", ")}`).toBeLessThanOrEqual(MAX_REQUESTS);
    const origin = new URL(page.url()).origin;
    const offOrigin = network.filter((url) => new URL(url).origin !== origin);
    expect(offOrigin, "requests to another origin").toEqual([]);
  });
});
