import { expect, expectAxeClean, test } from "./fixtures.ts";

const SCHEMES = ["light", "dark"];

test.describe("blocks", () => {
  test("a horizontal tablist moves with the arrows, Home and End and hides the other panels", async ({ page }) => {
    await page.goto("/gallery");
    const tabs = page.locator("#x-gt");
    await expect(tabs.locator("#gt-p2")).toHaveAttribute("hidden", "until-found");
    await tabs.getByRole("tab", { name: "First" }).focus();
    await page.keyboard.press("ArrowRight");
    await expect(tabs.getByRole("tab", { name: "Second" })).toBeFocused();
    await expect(tabs.locator("#gt-p2")).toBeVisible();
    await expect(tabs.locator("#gt-p1")).toHaveAttribute("hidden", "until-found");
    await page.keyboard.press("End");
    await expect(tabs.getByRole("tab", { name: "Third" })).toBeFocused();
    await page.keyboard.press("Home");
    await expect(tabs.getByRole("tab", { name: "First" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(tabs.getByRole("tab", { name: "First" })).toBeFocused();
  });

  test("a vertical tablist moves with Up and Down and ignores Left and Right", async ({ page }) => {
    await page.goto("/gallery");
    const tabs = page.locator("#x-gv");
    await tabs.getByRole("tab", { name: "Alpha" }).focus();
    await page.keyboard.press("ArrowRight");
    await expect(tabs.getByRole("tab", { name: "Alpha" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(tabs.getByRole("tab", { name: "Beta" })).toBeFocused();
    await expect(tabs.locator("#gv-p2")).toBeVisible();
    await page.keyboard.press("ArrowUp");
    await expect(tabs.getByRole("tab", { name: "Alpha" })).toBeFocused();
  });

  test("a digit passes through the tabs part", async ({ page }) => {
    await page.goto("/gallery");
    const tabs = page.locator("#x-gt");
    await tabs.getByRole("tab", { name: "First" }).focus();
    await page.keyboard.press("2");
    await expect(tabs.getByRole("tab", { name: "First" })).toHaveAttribute("aria-selected", "true");
  });

  test("beforematch shows the panel that holds the match and picks nothing", async ({ page }) => {
    await page.goto("/gallery");
    const tabs = page.locator("#x-gt");
    await tabs.locator("#gt-p2").dispatchEvent("beforematch");
    await expect(tabs.getByRole("tab", { name: "Second" })).toHaveAttribute("aria-selected", "true");
    await expect(tabs.locator("#gt-p2")).toBeVisible();
  });

  test("tabs-morph: a tablist inserted later is enhanced on its own", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      const make = (tag: string, attrs: Record<string, string>, text = ""): HTMLElement => {
        const el = document.createElement(tag);
        for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
        el.textContent = text;
        return el;
      };
      const host = make("hex-tabs", { id: "x-late" });
      const list = make("div", { role: "tablist", "aria-label": "Late" });
      list.append(
        make("button", { type: "button", role: "tab", id: "lt1", "aria-selected": "true", "aria-controls": "lp1", "data-act": "tab" }, "One"),
        make("button", { type: "button", role: "tab", id: "lt2", "aria-selected": "false", "aria-controls": "lp2", "data-act": "tab" }, "Two"),
      );
      host.append(
        list,
        make("div", { role: "tabpanel", id: "lp1", "aria-labelledby": "lt1", tabindex: "0" }, "a"),
        make("div", { role: "tabpanel", id: "lp2", "aria-labelledby": "lt2", tabindex: "0" }, "b"),
      );
      document.querySelector("#g-hex-tabs")?.append(host);
    });
    await expect(page.locator("#lp2")).toHaveAttribute("hidden", "until-found");
    await expect(page.locator("#lt2")).toHaveAttribute("tabindex", "-1");
  });

  test("show only differences hides the equal rows and says how many remain", async ({ page }) => {
    await page.goto("/gallery");
    const matrix = page.locator("#x-gm");
    await matrix.getByRole("checkbox", { name: "Show only differences" }).check();
    await expect(matrix.locator("tbody tr:visible")).toHaveCount(1);
    await expect(page.locator("hex-status")).toHaveText("Showing 1 of 3 criteria");
    await matrix.getByRole("checkbox", { name: "Show only differences" }).uncheck();
    await expect(matrix.locator("tbody tr:visible")).toHaveCount(3);
  });

  test("a score bar takes its width from its class, never an inline style", async ({ page }) => {
    await page.goto("/gallery");
    const bar = page.locator("#x-gm .s4 .bar");
    await expect(bar).not.toHaveAttribute("style", /.+/);
    expect(await bar.evaluate((el) => el.getBoundingClientRect().width)).toBeGreaterThan(0);
  });

  test("the block specimens have no axe violation", async ({ page }, testInfo) => {
    test.skip(!SCHEMES.includes(testInfo.project.name), "axe runs in the light and dark schemes");
    await page.goto("/gallery");
    await expectAxeClean(page, "#g-hex-tabs, #g-hex-matrix");
  });
});
