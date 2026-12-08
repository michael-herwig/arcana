import { expect, expectAxeClean, test } from "./fixtures.ts";

test.describe("review parts", () => {
  test("the grid prints words and no score", async ({ page }) => {
    await page.goto("/gallery");
    const grid = page.locator("#ex-grid");
    await expect(grid.locator("tbody tr")).toHaveCount(2);
    await expect(grid.locator("td").first()).toHaveText("none");
    await expect(grid).not.toContainText(/%|score|total/i);
  });

  test("a pseudo example is dashed and says it was not run", async ({ page }) => {
    await page.goto("/gallery");
    const pseudo = page.locator("#ex-pseudo");
    await expect(pseudo).toContainText("illustrative, not run");
    await expect(pseudo).toHaveCSS("border-top-style", "dashed");
  });

  test("a breaking card carries the word breaking", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.locator("#ex-ic")).toContainText("breaking");
  });

  test("has no axe violation", async ({ page }) => {
    await page.goto("/gallery");
    for (const id of ["g-hex-interface-change", "g-hex-example", "g-hex-evidence", "g-hex-not-verified", "g-confidence"]) {
      await expectAxeClean(page, `#${id}`);
    }
  });
});
