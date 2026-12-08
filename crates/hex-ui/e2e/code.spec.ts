import { contrastRatio, type Rgb } from "./contrast.ts";
import { expect, expectAxeClean, test } from "./fixtures.ts";

const SCHEMES = ["light", "dark"];
const TOKENS = ["keyword", "string", "number", "comment", "function", "type", "variable", "punct", "invalid"];

function rgb(text: string): Rgb {
  const [r = 0, g = 0, b = 0] = (text.match(/[\d.]+/g) ?? []).map(Number);
  return [r, g, b];
}

test.describe("code part", () => {
  test("each of the nine token colours reaches 4.5:1 on the sunk surface", async ({ page }, testInfo) => {
    test.skip(!SCHEMES.includes(testInfo.project.name), "the pairs are measured in the light and dark schemes");
    await page.goto("/gallery");
    const pairs = await page.evaluate((names) => {
      const figure = document.querySelector("#ex-line-notes-code");
      if (figure === null) throw new Error("no code figure in the gallery");
      const ground = getComputedStyle(figure).backgroundColor;
      return names.map((name) => {
        const probe = document.createElement("span");
        probe.style.color = `var(--tok-${name})`;
        figure.append(probe);
        const colour = getComputedStyle(probe).color;
        probe.remove();
        return { name, colour, ground };
      });
    }, TOKENS);
    for (const { name, colour, ground } of pairs) {
      expect(contrastRatio(rgb(colour), rgb(ground)), `--tok-${name} on --sunk`).toBeGreaterThanOrEqual(4.5);
    }
  });

  test("forced colours collapse every token to CanvasText", async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== "forced-colors", "forced colours only");
    await page.goto("/gallery");
    const [token, text] = await page.evaluate(() => {
      const probe = document.createElement("span");
      probe.style.color = "CanvasText";
      document.body.append(probe);
      const text = getComputedStyle(probe).color;
      probe.remove();
      const keyword = document.querySelector("#ex-code-pseudo .t-keyword");
      return [keyword === null ? "" : getComputedStyle(keyword).color, text];
    });
    expect(token).toBe(text);
  });

  test("a fence has numbered lines in a named scroller and a line that can be targeted", async ({ page }) => {
    await page.goto("/gallery");
    const block = page.locator("#ex-line-notes-code");
    const scroller = block.locator("div[role=region]");
    await expect(scroller).toHaveAttribute("tabindex", "0");
    await expect(scroller).toHaveAttribute("aria-label", "Code: hex.md, toml, 3 lines");
    const gutter = await block.locator(".l").nth(1).evaluate((el) => getComputedStyle(el, "::before").content);
    expect(gutter).toContain("counter(");
    await page.goto("/gallery#ex-line-notes-code-l3");
    await expect(block.locator("#ex-line-notes-code-l3")).toHaveCSS("outline-style", "solid");
  });

  test("a highlighted line carries a second cue and the word Highlighted", async ({ page }, testInfo) => {
    await page.goto("/gallery");
    const line = page.locator("#ex-line-notes-code .l.hl");
    await expect(line).toHaveCount(1);
    await expect(line.locator(".sr-only")).toHaveText("Highlighted: ");
    // Forced colours drop box shadows, so the cue there is a border.
    if (testInfo.project.name === "forced-colors") await expect(line).toHaveCSS("border-left-width", "3px");
    else await expect(line).not.toHaveCSS("box-shadow", "none");
  });

  test("a line note and its gutter link point at each other", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.locator("#ex-line-notes-code-l2 a.gn")).toHaveAttribute("href", "#ex-line-notes-n1");
    await expect(page.locator("#ex-line-notes-n1 a.to")).toHaveAttribute("href", "#ex-line-notes-code-l2");
    await expect(page.locator("#ex-line-notes-n1")).toHaveCount(1);
  });

  test("the fold hides the tail, shows it on request and keeps the counted numbers", async ({ page }) => {
    await page.goto("/gallery");
    const tail = page.locator("#ex-code-fold-fig-l3");
    await expect(tail).toBeHidden();
    await page.getByText("Show 2 more lines").click();
    await expect(tail).toBeVisible();
    const number = await tail.evaluate((el) => getComputedStyle(el, "::before").content);
    expect(number).toBe('"12"');
  });

  test("copying a block puts its text on the clipboard without the line numbers", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await page.goto("/gallery");
    await page.locator("#ex-line-notes-code").getByRole("button", { name: "Copy" }).click();
    const text = await page.evaluate(() => navigator.clipboard.readText());
    expect(text).toBe('[console]\nport = 8080\nhost = "localhost"\n');
    await expect(page.locator("hex-status")).toHaveText("Copied");
  });

  test("console-copy: copying a console block gives the commands only and says what it removed", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await page.goto("/gallery");
    const block = page.locator("#ex-code-console-fig");
    await expect(block.locator("figcaption hex-pill")).toHaveText("exit 0");
    await expect(block.locator(".ps").first()).toHaveCSS("user-select", "none");
    await block.getByRole("button", { name: "Copy" }).click();
    const text = await page.evaluate(() => navigator.clipboard.readText());
    expect(text).toBe("hex lint a.md\nhex status\n");
    expect(text).not.toContain("‮");
    await expect(page.locator("hex-status")).toHaveText("Copied; 1 hidden character removed");
  });

  test("an http fence is two figures, each with its own Copy, and an error response is bordered", async ({ page }) => {
    await page.goto("/gallery");
    const pair = page.locator("#ex-code-http-fig");
    await expect(pair.locator("figure.code")).toHaveCount(2);
    await expect(pair.getByRole("button", { name: "Copy" })).toHaveCount(2);
    const response = pair.locator("figure").nth(1);
    await expect(response.locator(".err")).toHaveText("Error");
    await expect(response).toHaveCSS("border-top-width", "2px");
    await expect(pair.locator("figure").nth(0)).toHaveCSS("border-top-width", "1px");
  });

  test("a tree opens to its level, keeps the literal hidden and toggles from the keyboard", async ({ page }) => {
    await page.goto("/gallery");
    const view = page.locator("#ex-file-tree .tree-view");
    await expect(view.locator("details[open]")).toHaveCount(2);
    await expect(page.locator("#ex-file-tree-code-src")).toBeHidden();
    const first = view.locator("summary").first();
    await first.focus();
    await page.keyboard.press("Enter");
    await expect(view.locator("details").first()).not.toHaveAttribute("open", "");
  });

  test("the code states have no axe violation or incomplete check", async ({ page }, testInfo) => {
    test.skip(!SCHEMES.includes(testInfo.project.name), "axe runs in the light and dark schemes");
    await page.goto("/gallery");
    const height = await page.evaluate(() => document.documentElement.scrollHeight);
    await page.setViewportSize({ width: 1280, height });
    await expectAxeClean(page, ["#g-line-notes", "#g-file-tree", "#g-code-states"]);
  });
});
