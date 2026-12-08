import { contrastRatio, requiredRatio } from "./contrast.ts";
import { expect, expectAxeClean, test } from "./fixtures.ts";

// A symbol-only element makes axe's colour-contrast check incomplete ("only non-text
// characters"); the helper measures it itself. `forced-color-adjust: none` keeps the
// author colours in the forced-colours project too.
const symbol = (ink: string): string =>
  `<main><p>Plain words for the page.</p><p><code style="color:${ink};background:#fff;forced-color-adjust:none">⊇</code></p></main>`;

test.describe("axe helper", () => {
  test("contrast ratio follows the WCAG formula", () => {
    expect(contrastRatio([0, 0, 0], [255, 255, 255])).toBeCloseTo(21, 5);
    expect(contrastRatio([255, 255, 255], [255, 255, 255])).toBeCloseTo(1, 5);
    expect(contrastRatio([118, 118, 118], [255, 255, 255])).toBeCloseTo(4.54, 2);
    expect(requiredRatio(16, 400)).toBe(4.5);
    expect(requiredRatio(24, 400)).toBe(3);
    expect(requiredRatio(18.67, 700)).toBe(3);
    expect(requiredRatio(18, 700)).toBe(4.5);
  });

  test("a symbol with enough contrast passes through the helper's own measurement", async ({ page }) => {
    await page.setContent(symbol("#333333"));
    await expectAxeClean(page, "main");
  });

  test("a low-contrast symbol still fails", async ({ page }) => {
    await page.setContent(symbol("#bbbbbb"));
    await expect(expectAxeClean(page, "main")).rejects.toThrow(/color-contrast/);
  });
});
