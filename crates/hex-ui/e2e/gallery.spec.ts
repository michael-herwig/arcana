import type { Page } from "@playwright/test";
import { expect, expectAxeClean, test } from "./fixtures.ts";

const SCHEMES = ["light", "dark"];

// The Tab order is walked in this many chunks, one test each, so a walk stays well under the test timeout.
const CHUNKS = 12;

interface Tabbable {
  index: number;
  label: string;
}

interface Checked {
  label: string;
  reached: boolean;
  ring: boolean;
}

async function tabOrder(page: Page): Promise<Tabbable[]> {
  return page.evaluate((): Tabbable[] => {
    const all = [...document.getElementsByTagName("*")];
    const usable = (el: Element): el is HTMLElement =>
      el instanceof HTMLElement &&
      el.tabIndex >= 0 &&
      !el.matches(":disabled") &&
      el.checkVisibility({ checkVisibilityCSS: true });
    return all.flatMap((el, index) => {
      if (!usable(el)) return [];
      if (!el.matches("a[href], button, input, select, textarea, summary, [tabindex]")) return [];
      if (el instanceof HTMLInputElement && el.type === "radio" && el.name !== "") {
        const group = [...document.getElementsByName(el.name)].filter(
          (other): other is HTMLInputElement =>
            other instanceof HTMLInputElement && other.type === "radio" && other.form === el.form,
        );
        const entry = group.find((other) => other.checked) ?? group.find(usable);
        if (entry !== el) return [];
      }
      return [{ index, label: `${el.tagName.toLowerCase()}${el.id === "" ? "" : `#${el.id}`}` }];
    });
  });
}

function chunk(order: Tabbable[], k: number): Tabbable[] {
  const n = order.length;
  return order.slice(Math.floor((k * n) / CHUNKS), Math.floor(((k + 1) * n) / CHUNKS));
}

test.describe("gallery", () => {
  test("has a language, a title, one main, one h1 and a skip link first", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.locator("html")).toHaveAttribute("lang", /^[a-z]{2}/);
    await expect(page).toHaveTitle(/\S/);
    await expect(page.locator("main")).toHaveCount(1);
    await expect(page.locator("h1")).toHaveCount(1);
    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "Skip to content" })).toBeFocused();
  });

  test("loads with no console error and no CSP violation", async ({ page }) => {
    await page.goto("/gallery", { waitUntil: "load" });
    await expect(page.locator("h1")).toBeVisible();
  });

  test("has no axe violation or incomplete check in either scheme", async ({ page }, testInfo) => {
    test.skip(!SCHEMES.includes(testInfo.project.name), "axe runs in the light and dark schemes");
    await page.goto("/gallery");
    const dark = await page.evaluate(() => matchMedia("(prefers-color-scheme: dark)").matches);
    expect(dark ? "dark" : "light", "scheme the project emulates").toBe(testInfo.project.name);
    // The whole page in one viewport: text scrolled under the fixed status bar is reported incomplete.
    const height = await page.evaluate(() => document.documentElement.scrollHeight);
    await page.setViewportSize({ width: 1280, height });
    await expectAxeClean(page, "html");
  });


  test("the Tab walk chunks cover every control exactly once", async ({ page }) => {
    await page.goto("/gallery");
    const order = await tabOrder(page);
    expect(order.length, "tabbable controls on the page").toBeGreaterThan(0);
    expect(order.length, "at least one control per chunk").toBeGreaterThanOrEqual(CHUNKS);
    const chunks = Array.from({ length: CHUNKS }, (_, k) => chunk(order, k));
    expect(chunks.map((c) => c.length).filter((size) => size === 0), "empty chunks").toEqual([]);
    const sizes = chunks.map((c) => c.length);
    expect(Math.max(...sizes) - Math.min(...sizes), "chunk sizes differ by at most one").toBeLessThanOrEqual(1);
    expect(chunk(order, CHUNKS), "no chunk past the last").toEqual([]);
    expect(chunks.flat().map((control) => control.index), "every control once, in tab order").toEqual(order.map((control) => control.index));
  });

  test("every control shows a focus ring", async ({ page }) => {
    await page.goto("/gallery");
    const order = await tabOrder(page);
    // One real press puts the page in keyboard modality, so :focus-visible matches the focus() calls below.
    await page.keyboard.press("Tab");
    const checked = await page.evaluate((indexes): Checked[] => {
      const all = document.getElementsByTagName("*");
      return indexes.map((index) => {
        const el = all[index] as HTMLElement;
        el.focus();
        const style = getComputedStyle(el);
        const outline = style.outlineStyle !== "none" && parseFloat(style.outlineWidth) > 0;
        return {
          label: `${el.tagName.toLowerCase()}${el.id === "" ? "" : `#${el.id}`}`,
          reached: document.activeElement === el,
          ring: el.matches(":focus-visible") && (outline || style.boxShadow !== "none"),
        };
      });
    }, order.map((control) => control.index));
    expect(checked.filter((control) => !control.reached).map((control) => control.label), "unfocusable").toEqual([]);
    expect(checked.filter((control) => !control.ring).map((control) => control.label), "no ring").toEqual([]);
  });
});

test.describe("gallery Tab order", () => {
  test.describe.configure({ mode: "parallel" });

  for (let k = 0; k < CHUNKS; k++) {
    test(`real Tab presses walk chunk ${String(k + 1)} of ${String(CHUNKS)} and into the next`, async ({ page }) => {
      await page.goto("/gallery");
      const order = await tabOrder(page);
      expect(order.length, "at least one control per chunk").toBeGreaterThanOrEqual(CHUNKS);
      const mine = chunk(order, k);
      const first = mine[0];
      if (first === undefined) throw new Error(`chunk ${String(k)} is empty`);
      // Every press ends on the next control; the last one ends on the first control of the next chunk.
      const next = chunk(order, k + 1)[0];
      const wanted = next === undefined ? mine.slice(1) : [...mine.slice(1), next];

      if (k === 0) {
        await page.keyboard.press("Tab");
      } else {
        await page.evaluate((index) => {
          (document.getElementsByTagName("*")[index] as HTMLElement).focus();
        }, first.index);
      }
      const landed = [await activeIndex(page)];
      for (let step = 0; step < wanted.length; step++) {
        await page.keyboard.press("Tab");
        landed.push(await activeIndex(page));
      }
      const expected = [first, ...wanted];
      const wrong = expected.flatMap((control, i) => (landed[i] === control.index ? [] : [`step ${String(i)}: wanted ${control.label}`]));
      expect(wrong, "real Tab presses that missed the next control").toEqual([]);
    });
  }
});

async function activeIndex(page: Page): Promise<number> {
  return page.evaluate(() => [...document.getElementsByTagName("*")].indexOf(document.activeElement as Element));
}
