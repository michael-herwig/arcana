// The overview and the way into a session origin, in each engine, against the
// page server. The page server holds no registered session and no paired
// browser behind the overview, so these checks cover what a browser meets
// without a pairing: the refusal page with no list and only the pairing script, the API and
// `/open` answering 401, and a session origin turning away a ticket it never
// issued without setting a cookie. The paired list, the stream and the
// `enter` proof run in the daemon's end-to-end suite once the daemon mounts
// the overview.
import { expect, test } from "./fixtures.ts";

test("an unpaired browser is told how to pair and sees no list and only the pairing script", async ({ page, launch }) => {
  await launch.pages();
  const response = await page.goto("/");
  expect(response?.status()).toBe(401);
  await expect(page.getByRole("heading", { name: "This browser is not paired" })).toBeVisible();
  await expect(page.locator("[data-sessions]")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Pair this browser" })).toBeVisible();
  const scripts = page.locator("script");
  await expect(scripts).toHaveCount(1);
  expect(await scripts.getAttribute("src")).toMatch(/^\/assets\/[0-9a-f]{16}\/gate-pair\.js$/);
});

test("the sessions API and /open refuse an unpaired browser", async ({ page, launch }) => {
  await launch.pages();
  await page.goto("/pair");
  const api = await page.evaluate(async () => {
    const reply = await fetch("/api/v1/sessions", { signal: AbortSignal.timeout(10_000) });
    return { status: reply.status, body: JSON.stringify(await reply.json().catch(() => null)) };
  });
  expect(api.status).toBe(401);
  expect(api.body).toContain("unauthorized");

  const open = await page.goto("/open/srv-a?path=/inbox");
  expect(open?.status()).toBe(401);
  await expect(page.locator("meta[name=hex-server]")).toHaveCount(0);
});

test("a session origin turns away a ticket it never issued and sets no cookie", async ({ page, launch, baseURL }) => {
  await launch.pages();
  const port = new URL(baseURL ?? "http://hex-gate.localhost:7741").port;
  const response = await page.goto(`http://s-srv-a.hex-gate.localhost:${port}/_gate/enter?t=${"0".repeat(64)}&next=/inbox`);
  expect(response?.status()).toBe(401);
  expect((await page.context().cookies()).filter((cookie) => cookie.name === "hex_gs")).toEqual([]);
});
