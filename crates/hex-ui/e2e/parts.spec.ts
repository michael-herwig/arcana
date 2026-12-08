import { expect, expectAxeClean, expectThemes, test } from "./fixtures.ts";

const SCHEMES = ["light", "dark"];
const SECTIONS = [
  "g-prose",
  "g-table",
  "g-code",
  "g-tasklist",
  "g-chip",
  "g-heading-link",
  "g-kbd",
  "g-empty",
  "g-loading",
  "g-tabs",
];

test.describe("reading parts", () => {
  test("prose styles paragraphs, lists, quotes and inline code", async ({ page }) => {
    await page.goto("/gallery");
    const prose = page.locator("#ex-prose-body .prose");
    await expect(prose.locator("blockquote")).toHaveCSS("border-left-style", "solid");
    await expect(prose.locator("ul")).toHaveCSS("list-style-type", "disc");
    const inline = prose.locator("p code").first();
    await expect(inline).toHaveCSS("border-top-style", "solid");
    await expect(prose.locator("a").first()).toHaveCSS("text-decoration-line", "underline");
  });

  test("tables right-align numbers and show the state column as pills", async ({ page }) => {
    await page.goto("/gallery");
    const table = page.locator("#ex-table-steps table");
    for (const cell of await table.locator("td.num").all()) {
      await expect(cell).toHaveCSS("text-align", "right");
    }
    await expect(table.locator("th.num")).toHaveCSS("text-align", "right");
    await expect(table.locator("td hex-pill")).toHaveCount(3);
    await expect(table.locator("td hex-pill").first()).toContainText("Done");
    await expect(table.locator("tbody tr").first().locator("td.num")).toHaveCSS(
      "font-variant-numeric",
      /tabular-nums/,
    );
  });

  test("a code block shows a path caption, a copy button and a line gutter", async ({ page }) => {
    await page.goto("/gallery");
    const block = page.locator("#ex-code-path figure.code");
    await expect(block.locator("figcaption code")).toHaveText("crates/hex-ui/web/core/ulid.ts");
    await expect(block.getByRole("button", { name: "Copy code" })).toBeVisible();
    const lines = block.locator("pre .line");
    await expect(lines).toHaveCount(3);
    const gutter = await lines.nth(1).evaluate((el) => getComputedStyle(el, "::before").content);
    expect(gutter).toContain("counter(");
    await expect(block.locator("pre")).toHaveCSS("counter-reset", "ln 0");
  });

  test("the copy action puts the code on the clipboard and announces it", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await page.goto("/gallery");
    await page.getByRole("button", { name: "Copy code" }).click();
    const text = await page.evaluate(() => navigator.clipboard.readText());
    expect(text).toBe('export function ulid(): string {\n  return "01J0000000000000000000000";\n}\n');
    await expect(page.locator("hex-status")).toHaveText("Copied");
  });

  test("a rejected clipboard write announces that the copy failed", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      Object.defineProperty(navigator.clipboard, "writeText", {
        value: () => Promise.reject(new Error("denied")),
      });
    });
    await page.getByRole("button", { name: "Copy code" }).click();
    await expect(page.locator("hex-status")).toHaveText("Copy failed. Select the text and copy it by hand.");
  });

  test("a copy button that names no element announces a failure", async ({ page }) => {
    await page.goto("/gallery");
    await page.getByRole("button", { name: "Copy code" }).evaluate((button) => {
      button.setAttribute("data-copy", "no-such-element");
    });
    await page.getByRole("button", { name: "Copy code" }).click();
    await expect(page.locator("hex-status")).toHaveText("Copy failed. There is nothing to copy here.");
  });

  test("diff rows are marked with + and - as well as by colour", async ({ page }, testInfo) => {
    await page.goto("/gallery");
    const del = page.locator('#ex-code-diff [data-diff="del"]');
    const add = page.locator('#ex-code-diff [data-diff="add"]');
    expect(((await del.textContent()) ?? "").startsWith("-")).toBe(true);
    expect(((await add.textContent()) ?? "").startsWith("+")).toBe(true);
    if (testInfo.project.name === "forced-colors") return;
    const colours = await Promise.all(
      [del, add].map((row) => row.evaluate((el) => getComputedStyle(el).backgroundColor)),
    );
    expect(colours[0]).not.toBe(colours[1]);
  });

  test("task lists are read-only", async ({ page }) => {
    await page.goto("/gallery");
    const boxes = page.locator("#ex-tasklist-steps input[type=checkbox]");
    await expect(boxes).toHaveCount(2);
    for (const box of await boxes.all()) await expect(box).toBeDisabled();
    await expect(page.locator("#ex-tasklist-steps").getByLabel("Write the spec")).toBeChecked();
    await expect(page.locator("#ex-tasklist-steps").getByLabel("Implement the element")).not.toBeChecked();
  });

  test("the heading copy-link shows on hover and on focus and copies the address", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await page.goto("/gallery");
    const link = page.locator("#ex-heading-link-title .heading-link");
    await expect(link).toHaveCSS("opacity", "0");
    await page.locator("#ex-heading-link-title").hover();
    await expect(link).toHaveCSS("opacity", "1");
    await page.mouse.move(0, 0);
    await expect(link).toHaveCSS("opacity", "0");
    await link.focus();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Shift+Tab");
    await expect(link).toBeFocused();
    await expect(link).toHaveCSS("opacity", "1");
    await link.click();
    const copied = await page.evaluate(() => navigator.clipboard.readText());
    expect(copied).toBe(new URL("/gallery#ex-heading-link-title", page.url()).href);
    await expect(page.locator("hex-status")).toHaveText("Link copied");
  });
});

test.describe("heading link on a coarse pointer", () => {
  test.use({ hasTouch: true, isMobile: true });

  test("is always shown", async ({ page }) => {
    await page.goto("/gallery");
    expect(await page.evaluate(() => matchMedia("(pointer: coarse)").matches)).toBe(true);
    await expect(page.locator("#ex-heading-link-title .heading-link")).toHaveCSS("opacity", "1");
  });
});

test.describe("control parts", () => {
  test("chips and badges render plain, linked, needs-you and count", async ({ page }) => {
    await page.goto("/gallery");
    const plain = page.locator("#ex-chip-plain");
    const linked = page.locator("#ex-chip-linked");
    const ask = page.locator("#ex-chip-ask");
    await expect(plain).toHaveText("P4");
    await expect(linked).toHaveAttribute("href", "#g-hex-step");
    await expect(ask).toContainText("need you");
    const color = (locator: typeof plain) => locator.evaluate((el) => getComputedStyle(el).color);
    expect(await color(ask)).not.toBe(await color(plain));
    const fill = (locator: typeof plain) => locator.evaluate((el) => getComputedStyle(el).backgroundColor);
    const count = page.locator("#ex-chip-count");
    await expect(count).toHaveText("3");
    expect(await fill(page.locator("#ex-chip-count-brass"))).not.toBe(await fill(count));
    expect(await fill(page.locator("#ex-chip-count-cyan"))).not.toBe(await fill(count));
  });

  test("kbd renders a single key, a chord and a sequence", async ({ page }) => {
    await page.goto("/gallery");
    const hints = page.locator("#ex-kbd-hints");
    await expect(hints.locator("li").nth(0).locator("kbd")).toHaveCount(1);
    await expect(hints.locator("li").nth(1).locator("kbd")).toHaveText(["Ctrl", "K"]);
    await expect(hints.locator("li").nth(2)).toContainText("then");
    await expect(hints.locator("kbd").first()).toHaveCSS("border-bottom-width", "2px");
  });

  test("empty names the next step", async ({ page }) => {
    await page.goto("/gallery");
    const empty = page.locator("#ex-empty-inbox .empty");
    await expect(empty).toContainText("Nothing needs you.");
    await expect(empty).toContainText("Next step:");
    await expect(empty).toHaveCSS("border-top-style", "dashed");
  });

  test("loading is a status region that names what it reads", async ({ page }) => {
    await page.goto("/gallery");
    const loading = page.locator("#ex-loading-records .loading");
    await expect(loading).toHaveAttribute("role", "status");
    await expect(loading).toContainText("Reading plans");
  });

  test("tabs follow the APG keys: arrows, Home and End", async ({ page }) => {
    await page.goto("/gallery");
    const open = page.locator("#ex-tabs-tab-open");
    const answered = page.locator("#ex-tabs-tab-answered");
    await open.focus();
    await page.keyboard.press("ArrowRight");
    await expect(answered).toBeFocused();
    await expect(answered).toHaveAttribute("aria-selected", "true");
    await expect(answered).toHaveAttribute("tabindex", "0");
    await expect(open).toHaveAttribute("aria-selected", "false");
    await expect(open).toHaveAttribute("tabindex", "-1");
    await page.keyboard.press("ArrowRight");
    await expect(open).toBeFocused();
    await page.keyboard.press("ArrowLeft");
    await expect(answered).toBeFocused();
    await page.keyboard.press("Home");
    await expect(open).toBeFocused();
    await expect(open).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("End");
    await expect(answered).toBeFocused();
    await expect(answered).toHaveAttribute("aria-selected", "true");
  });

  test("a modifier key leaves the tab selection alone", async ({ page }) => {
    await page.goto("/gallery");
    const open = page.locator("#ex-tabs-tab-open");
    await open.focus();
    await page.keyboard.press("Alt+ArrowRight");
    await expect(open).toBeFocused();
    await expect(open).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("#ex-tabs-tab-answered")).toHaveAttribute("aria-selected", "false");
  });

  test("a selection bubbles a tab-select event from the tab", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      const seen: string[] = [];
      Reflect.set(window, "tabSelects", seen);
      document.addEventListener("tab-select", (event) => {
        if (event.target instanceof Element) seen.push(event.target.id);
      });
    });
    await page.locator("#ex-tabs-tab-answered").click();
    expect(await page.evaluate((): unknown => Reflect.get(window, "tabSelects"))).toEqual(["ex-tabs-tab-answered"]);
  });

  test("each tab controls its own panel and shows only the selected one", async ({ page }) => {
    await page.goto("/gallery");
    const openPanel = page.locator("#ex-tabs-panel-open");
    const answeredPanel = page.locator("#ex-tabs-panel-answered");
    await expect(openPanel).toBeVisible();
    await expect(answeredPanel).toBeHidden();
    await page.locator("#ex-tabs-tab-answered").click();
    await expect(answeredPanel).toBeVisible();
    await expect(openPanel).toBeHidden();
    await expect(page.locator("#ex-tabs-tab-answered")).toHaveAttribute("aria-controls", "ex-tabs-panel-answered");
    await page.keyboard.press("Tab");
    await expect(answeredPanel).toBeFocused();
  });
});

test.describe("part sections", () => {
  for (const id of SECTIONS) {
    test(`${id} has no axe violation or incomplete check in both schemes`, async ({ page }, testInfo) => {
      test.skip(!SCHEMES.includes(testInfo.project.name), "axe runs in the light and dark schemes");
      await page.goto("/gallery");
      await expectAxeClean(page, `#${id}`);
    });
  }

  test("looks per scheme", async ({ page }) => {
    await page.goto("/gallery");
    for (const id of ["ex-prose-body", "ex-table-steps", "ex-code-path", "ex-code-diff", "ex-tasklist-steps"]) {
      await expectThemes(page.locator(`#${id}`), id);
    }
  });
});
