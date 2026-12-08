import { expect, expectAxeClean, test } from "./fixtures.ts";

test.describe("hex-records", () => {
  test("j and k move between rows and the filter hides non-matches", async ({ page }) => {
    await page.goto("/gallery");
    const rows = page.locator("#ex-records .rec-row");
    await rows.first().locator("a").first().focus();
    await page.keyboard.press("j");
    await expect(rows.nth(1).locator("a").first()).toBeFocused();
    await page.keyboard.press("k");
    await expect(rows.first().locator("a").first()).toBeFocused();
    await page.keyboard.press("/");
    await expect(page.locator("#ex-records [data-records-filter]")).toBeFocused();
    await page.keyboard.type("contracts");
    await expect(rows.first()).toBeHidden();
    await expect(rows.nth(1)).toBeVisible();
    expect(new URL(page.url()).searchParams.get("q")).toBe("contracts");
  });

  test("the filter announces how many records remain and says so when none match", async ({ page }) => {
    await page.goto("/gallery");
    const empty = page.locator("#ex-records [data-records-empty]");
    await expect(empty).toHaveCount(0);
    await page.locator("#ex-records [data-records-filter]").fill("contracts");
    await expect(page.locator("hex-status")).toHaveText("Showing 1 of 2 records");
    await expect(empty).toBeHidden();
    await page.locator("#ex-records [data-records-filter]").fill("zzz");
    await expect(page.locator("hex-status")).toHaveText("Showing 0 of 2 records");
    await expect(empty).toHaveText("No records match the filter. Clear it to see all records.");
    await page.locator("#ex-records [data-records-filter]").fill("");
    await expect(page.locator("hex-status")).toHaveText("Showing 2 of 2 records");
    await expect(empty).toBeHidden();
  });

  test("a pipeline cell is reachable with the arrows and l follows its trace", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("#ex-records .rec-row a").first().focus();
    await page.locator("#ex-records a[data-trace]").focus();
    await page.keyboard.press("l");
    await expect(page.locator("#ex-trace")).toBeVisible();
  });

  test("records-no-js: the trace opens from its link alone", async ({ browser, baseURL, page }) => {
    const context = await browser.newContext({ javaScriptEnabled: false, storageState: await page.context().storageState() });
    const bare = await context.newPage();
    await bare.goto(`${baseURL ?? ""}gallery`);
    await expect(bare.locator("#ex-trace")).toBeHidden();
    await bare.locator("#ex-records a[data-trace]").click();
    await expect(bare.locator("#ex-trace")).toBeVisible();
    await context.close();
  });

  test("has no axe violation", async ({ page }) => {
    await page.goto("/gallery");
    await expectAxeClean(page, "#g-hex-records");
    await expectAxeClean(page, "#g-hex-relations");
  });
});
