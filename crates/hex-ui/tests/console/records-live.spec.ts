// The records overview follows the records topic: the Active and Waiting lists, the Home badge, the ribbon, the
// Records table and the notices, all without a reload.
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures.ts";

const connected = (page: Page) => expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
const plan = (state: string, extra = "") => `# Plan: Alpha\n\n## Status\n\n- State:   ${state}\n\n${extra}\n`;
const PLAN = ".agents/plans/plan_alpha.md";
const toasts = (page: Page) => page.locator("[data-toasts] .toast");

test("a plan that starts, waits and ends moves through Active, Waiting, the badge and the ribbon", async ({ hex, page }) => {
  await hex.open(page, "/");
  await connected(page);
  await page.evaluate(() => Reflect.set(window, "__marker", "no reload"));
  const active = page.locator('[data-ov="active"] li[data-path$="plan_alpha.md"]');
  const waiting = page.locator('[data-ov="waiting"] li[data-path$="plan_alpha.md"]');
  const badge = page.locator('a[data-nav="home"] [data-waiting-badge]');
  const ribbon = page.locator("[data-ribbon]");
  const before = await page.locator('[data-ov="waiting"] li').count();

  hex.editRecord(PLAN, plan("executing"));
  await expect(active).toHaveCount(1);
  await expect(ribbon).toBeVisible();
  await expect(ribbon.locator(".rb-count")).toContainText("active");
  await expect(ribbon.locator(".rb-list a", { hasText: "Plan: Alpha" })).toHaveAttribute("href", /plan_alpha\.md$/);
  await expect(toasts(page).filter({ hasText: /New Plan: .*Alpha/ })).toHaveCount(1);
  await expect(toasts(page).first().locator("a")).toHaveAttribute("href", /^\/r\/.*plan_alpha\.md$/);

  hex.editRecord(PLAN, plan("review", "[NEEDS CLARIFICATION: which?] Recommended: a."));
  await expect(toasts(page).filter({ hasText: "executing → review" })).toHaveCount(1);
  await expect(waiting).toContainText("1 to clarify");
  await expect(badge).toHaveText(String(before + 1));
  await expect(page.locator('a[data-nav="home"] [data-waiting-name]')).toHaveText(`, ${String(before + 1)} waiting`);

  hex.editRecord(PLAN, plan("done"));
  await expect(active).toHaveCount(0);
  await expect(waiting).toHaveCount(0);
  expect(await page.evaluate(() => Reflect.get(window, "__marker") as unknown)).toBe("no reload");
});

test("the ribbon is on every page and a burst of changes is one notice", async ({ hex, page }) => {
  await hex.open(page, "/inbox");
  await connected(page);
  for (let n = 0; n < 5; n += 1) {
    hex.editRecord(`.agents/discussions/burst_${String(n)}.md`, `# Discussion: Burst ${String(n)}\n\nState: active\n`);
  }
  await expect(page.locator("[data-ribbon] .rb-count")).toHaveText(/^\d+ active$/);
  await expect(toasts(page)).toHaveCount(1);
  await expect(toasts(page).first()).toContainText("5 records changed");
  await expect(toasts(page).first().locator("a")).toHaveAttribute("href", "/records");
  // It dismisses itself.
  await expect(toasts(page)).toHaveCount(0, { timeout: 10_000 });
});

test("the Records page filters by type from the link, keeps the URL in step and gains rows live", async ({ hex, page }) => {
  hex.editRecord(".agents/discussions/one.md", "# Discussion: One\n\nState: active\n");
  hex.commit("discussion");
  await hex.open(page, "/records?type=discussion");
  await connected(page);
  const chip = (kind: string) => page.locator(`.ro-chip[data-type="${kind}"]`);
  await expect(chip("discussion")).toHaveAttribute("aria-pressed", "true");
  await expect(chip("plan")).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator('[data-ro-rows] tr:not([hidden])')).not.toHaveCount(0);
  await expect(page.locator('[data-ro-rows] tr[data-type="plan"]:not([hidden])')).toHaveCount(0);
  await expect(page.locator('a[data-nav="records"]')).toHaveAttribute("aria-current", "page");

  await chip("plan").click();
  await expect(page).toHaveURL(/type=discussion%2Cplan|type=discussion,plan/);
  await chip("discussion").click();
  await chip("plan").click();
  expect(new URL(page.url()).searchParams.has("type")).toBe(false);

  const count = await chip("discussion").locator("[data-ro-n]").innerText();
  hex.editRecord(".agents/discussions/two.md", "# Discussion: Two\n\nState: active\n");
  await expect(page.locator('[data-ro-rows] tr[data-path$="two.md"]')).toHaveCount(1);
  await expect(chip("discussion").locator("[data-ro-n]")).toHaveText(String(Number(count) + 1));
  await expect(page.locator('[data-ro-rows] tr[data-path$="two.md"] hex-time')).toHaveCount(1);
});
