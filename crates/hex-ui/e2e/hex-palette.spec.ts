import type { Page } from "@playwright/test";
import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";

const DIALOG = "hex-palette dialog";
const OPTIONS = `${DIALOG} [role="option"]`;

async function open(page: Page): Promise<void> {
  await page.goto("/gallery");
  await page.keyboard.press("Control+k");
  await expect(page.locator(DIALOG)).toBeVisible();
}

function labels(page: Page): Promise<string[]> {
  return page.locator(`${OPTIONS} .l`).allTextContents();
}

test.describe("hex-palette", () => {
  test("Ctrl+K, Cmd+K and / open a native dialog holding the combobox", async ({ page }) => {
    await page.goto("/gallery");
    for (const key of ["Control+k", "Meta+k", "/"]) {
      await page.keyboard.press(key);
      const dialog = page.locator(DIALOG);
      await expect(dialog).toBeVisible();
      expect(await dialog.evaluate((node) => node instanceof HTMLDialogElement && node.matches(":modal"))).toBe(true);
      await expect(dialog.getByRole("combobox")).toBeFocused();
      await expect(dialog.getByRole("combobox")).toHaveValue("");
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
    }
  });

  test("the combobox exposes aria-expanded, aria-controls and aria-activedescendant over a listbox", async ({ page }) => {
    await open(page);
    const input = page.locator(DIALOG).getByRole("combobox");
    await expect(input).toHaveAttribute("aria-expanded", "true");
    const listId = await input.getAttribute("aria-controls");
    expect(listId).not.toBeNull();
    await expect(page.locator(`#${listId ?? ""}`)).toHaveAttribute("role", "listbox");
    const first = page.locator(OPTIONS).first();
    await expect(input).toHaveAttribute("aria-activedescendant", (await first.getAttribute("id")) ?? "");
    await expect(first).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("ArrowDown");
    const second = page.locator(OPTIONS).nth(1);
    await expect(input).toHaveAttribute("aria-activedescendant", (await second.getAttribute("id")) ?? "");
    await expect(second).toHaveAttribute("aria-selected", "true");
    await expect(first).toHaveAttribute("aria-selected", "false");
    await expect(input).toBeFocused();
  });

  test("lists headings, pipelines, steps and decisions that have an id and a label", async ({ page }) => {
    await open(page);
    const options = page.locator(OPTIONS);
    await page.locator(DIALOG).getByRole("combobox").fill("hex-palette");
    await expect(options.filter({ hasText: "Heading" }).first()).toBeVisible();
    await page.locator(DIALOG).getByRole("combobox").fill("Socket and morph");
    await page.locator(DIALOG).getByRole("combobox").fill("Palette pipeline");
    await expect(options.filter({ hasText: "Pipeline" }).first()).toContainText("T5P3 Palette pipeline");
    await page.locator(DIALOG).getByRole("combobox").fill("Socket and morph");
    await expect(options.filter({ hasText: "Step" }).first()).toContainText("P1 Socket and morph");
    await page.locator(DIALOG).getByRole("combobox").fill("Merge the console branch");
    await expect(options.filter({ hasText: "Decision" }).first()).toContainText("D-031");
  });

  test("lists the commands go to the inbox, go home, cycle the theme, keyboard shortcuts and toggle single-key shortcuts", async ({ page }) => {
    await open(page);
    const names = await labels(page);
    for (const name of ["Go to the inbox", "Go home", "Cycle the theme", "Keyboard shortcuts", "Toggle single-key shortcuts"]) {
      expect(names).toContain(name);
    }
  });

  test("filters case-insensitively by substring over label and id, prefix matches first, then document order", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      const host = document.createElement("div");
      for (const [id, text] of [["aa-x", "Alpha zzq"], ["zzq-beta", "Beta"], ["m", "zzq first"], ["n", "No match here"]] as const) {
        const heading = document.createElement("h2");
        heading.id = `pal-${id}`;
        heading.textContent = text;
        host.append(heading);
      }
      document.querySelector("main")?.append(host);
    });
    await page.keyboard.press("Control+k");
    const input = page.locator(DIALOG).getByRole("combobox");
    await input.fill("PAL-ZZQ");
    await expect.poll(() => labels(page)).toEqual(["Beta"]);
    await input.fill("ZZQ");
    // "zzq first" starts with the query; "Alpha zzq" and "Beta" (by id) only contain it.
    await expect.poll(() => labels(page)).toEqual(["zzq first", "Alpha zzq", "Beta"]);
    await input.fill("pal-aa");
    await expect.poll(() => labels(page)).toEqual(["Alpha zzq"]);
    await input.fill("pal-");
    await expect.poll(async () => (await labels(page)).slice(0, 4)).toEqual(["Alpha zzq", "Beta", "zzq first", "No match here"]);
  });

  test("shows at most 50 entries", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      for (let i = 0; i < 60; i++) {
        const heading = document.createElement("h2");
        heading.id = `many-${String(i)}`;
        heading.textContent = `Many ${String(i)}`;
        document.querySelector("main")?.append(heading);
      }
    });
    await page.keyboard.press("Control+k");
    await expect(page.locator(OPTIONS)).toHaveCount(50);
    await page.locator(DIALOG).getByRole("combobox").fill("many");
    await expect(page.locator(OPTIONS)).toHaveCount(50);
  });

  test("arrows move the active entry and Enter follows it", async ({ page }) => {
    await open(page);
    const input = page.locator(DIALOG).getByRole("combobox");
    await input.fill("ex-step-p3");
    await expect(page.locator(OPTIONS).first()).toContainText("P3 Shell and status");
    await page.keyboard.press("Enter");
    await expect(page.locator(DIALOG)).toBeHidden();
    await expect(page).toHaveURL(/#ex-step-p3$/);
    await expect(page.locator("#ex-step-p3")).toBeInViewport();

    await page.keyboard.press("Control+k");
    await input.fill("cmd.");
    await expect.poll(() => labels(page)).toEqual(["Go to the inbox", "Go home", "Cycle the theme", "Keyboard shortcuts", "Toggle single-key shortcuts"]);
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    await expect(page.locator(OPTIONS).nth(2)).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("ArrowUp");
    await expect(page.locator(OPTIONS).nth(1)).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("End");
    await expect(page.locator(OPTIONS).nth(4)).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Home");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/gallery$/);
  });

  test("Down wraps from the last entry to the first and Up from the first to the last", async ({ page }) => {
    await open(page);
    await page.locator(DIALOG).getByRole("combobox").fill("cmd.");
    const options = page.locator(OPTIONS);
    await expect(options).toHaveCount(5);
    await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("ArrowUp");
    await expect(options.nth(4)).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("ArrowDown");
    await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
  });

  test("a click on an entry follows it", async ({ page }) => {
    await open(page);
    await page.locator(OPTIONS).filter({ hasText: "Cycle the theme" }).click();
    await expect(page.locator(DIALOG)).toBeHidden();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  });

  test("the commands run the shell's actions", async ({ page }) => {
    await open(page);
    const input = page.locator(DIALOG).getByRole("combobox");
    await input.fill("Go to the inbox");
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/#g-hex-inbox$/);

    await page.keyboard.press("Control+k");
    await input.fill("Keyboard shortcuts");
    await page.keyboard.press("Enter");
    await expect(page.locator("dialog#keys")).toBeVisible();
    await page.keyboard.press("Escape");

    await page.keyboard.press("Control+k");
    await input.fill("Toggle single-key shortcuts");
    await page.keyboard.press("Enter");
    await expect(page.locator("hex-shell")).toHaveAttribute("data-prefs", /"shortcuts":false/);
    await page.keyboard.press("t");
    await expect(page.locator("html")).not.toHaveAttribute("data-theme", /.+/);
    await page.keyboard.press("Control+k");
    await input.fill("Toggle single-key shortcuts");
    await page.keyboard.press("Enter");
    await expect(page.locator("hex-shell")).toHaveAttribute("data-prefs", /"shortcuts":true/);
    await page.keyboard.press("t");
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  });

  test("Esc closes the palette and returns focus to the opener", async ({ page }) => {
    await page.goto("/gallery");
    const opener = page.getByRole("button", { name: /^Theme:/ });
    await opener.focus();
    await page.keyboard.press("Control+k");
    await expect(page.locator(DIALOG)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator(DIALOG)).toBeHidden();
    await expect(opener).toBeFocused();
    await page.keyboard.press("/");
    await expect(page.locator(DIALOG).getByRole("combobox")).toHaveValue("");
    await page.keyboard.press("Escape");
    await expect(opener).toBeFocused();
  });

  test("a click on the backdrop closes the palette and returns focus to the opener", async ({ page }) => {
    await page.goto("/gallery");
    const opener = page.getByRole("button", { name: /^Theme:/ });
    await opener.focus();
    await page.keyboard.press("Control+k");
    await expect(page.locator(DIALOG)).toBeVisible();
    await page.mouse.click(4, 4);
    await expect(page.locator(DIALOG)).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test("running a command returns focus to the opener", async ({ page }) => {
    await page.goto("/gallery");
    const opener = page.locator('header a[data-nav="home"]');
    await opener.focus();
    await page.keyboard.press("Control+k");
    await page.locator(DIALOG).getByRole("combobox").fill("Cycle the theme");
    await page.keyboard.press("Enter");
    await expect(page.locator(DIALOG)).toBeHidden();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
    await expect(opener).toBeFocused();
  });

  test("a heading entry focuses its target", async ({ page }) => {
    await open(page);
    await page.locator(DIALOG).getByRole("combobox").fill("g-hex-palette-h");
    await page.keyboard.press("Enter");
    await expect(page.locator(DIALOG)).toBeHidden();
    await expect(page.locator("#g-hex-palette-h")).toBeFocused();
    await expect(page).toHaveURL(/#g-hex-palette-h$/);
  });

  test("Toggle single-key shortcuts after a theme change keeps the live theme in data-prefs and prefs.set", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await expect.poll(() => page.evaluate(() => document.readyState)).toBe("complete");
    await page.keyboard.press("t");
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
    await page.keyboard.press("Control+k");
    await page.locator(DIALOG).getByRole("combobox").fill("Toggle single-key shortcuts");
    await page.keyboard.press("Enter");
    await expect(page.locator("hex-shell")).toHaveAttribute("data-prefs", '{"theme":"light","shortcuts":false}');
    await expect
      .poll(() => socket.frames.filter((f) => typeof f === "object" && f !== null && Reflect.get(f, "type") === "prefs.set").length)
      .toBe(2);
    const sent = socket.frames.filter((f) => typeof f === "object" && f !== null && Reflect.get(f, "type") === "prefs.set");
    expect(sent[1]).toMatchObject({ data: { theme: "light", shortcuts: false } });
  });

  test("/ does nothing with shortcuts off or inside a text field, while Ctrl+K and Cmd+K still open", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      document.querySelector("hex-shell")?.setAttribute("data-prefs", JSON.stringify({ shortcuts: false }));
    });
    await page.keyboard.press("/");
    await expect(page.locator(DIALOG)).toBeHidden();
    for (const key of ["Control+k", "Meta+k"]) {
      await page.keyboard.press(key);
      await expect(page.locator(DIALOG)).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(page.locator(DIALOG)).toBeHidden();
    }

    await page.evaluate(() => {
      document.querySelector("hex-shell")?.setAttribute("data-prefs", JSON.stringify({ shortcuts: true }));
      const input = document.createElement("input");
      input.type = "text";
      input.id = "probe-input";
      input.setAttribute("aria-label", "Probe");
      document.querySelector("main")?.append(input);
    });
    await page.locator("#probe-input").focus();
    await page.keyboard.type("a/b");
    await expect(page.locator("#probe-input")).toHaveValue("a/b");
    await expect(page.locator(DIALOG)).toBeHidden();
    await page.keyboard.press("Control+k");
    await expect(page.locator(DIALOG)).toBeVisible();
  });

  test("a slash typed in the query is text, not a second open", async ({ page }) => {
    await open(page);
    await page.keyboard.type("a/b");
    await expect(page.locator(DIALOG).getByRole("combobox")).toHaveValue("a/b");
  });

  test("a query with no match shows the no-match state", async ({ page }) => {
    await open(page);
    const input = page.locator(DIALOG).getByRole("combobox");
    await input.fill("qqqzzzxx");
    const none = page.locator(`${DIALOG} [data-none]`);
    await expect(none).toBeVisible();
    await expect(none).toContainText("No entry matches");
    await expect(none).toContainText("qqqzzzxx");
    await expect(page.locator(OPTIONS)).toHaveCount(0);
    await expect(input).not.toHaveAttribute("aria-activedescendant", /.+/);
    // The count node sits inside the modal dialog; the page's live region is inert behind it.
    const count = page.locator(`${DIALOG} [data-count]`);
    await expect(count).toHaveAttribute("role", "status");
    await expect(count).toContainText("No entry matches");
    await page.keyboard.press("Enter");
    await expect(page.locator(DIALOG)).toBeVisible();
    for (const key of ["ArrowDown", "ArrowUp", "Home", "End"]) await page.keyboard.press(key);
    await expect(page.locator(DIALOG)).toBeVisible();
    await expect(input).not.toHaveAttribute("aria-activedescendant", /.+/);
    await input.fill("cmd.");
    await expect(count).toHaveText("5 entries");
    await input.fill("cmd.inbox");
    await expect(count).toHaveText("1 entry");
  });

  test("g-hex-palette has no axe violation or incomplete check in both schemes", async ({ page }) => {
    await page.goto("/gallery");
    // The open dialog sits under its backdrop, where axe cannot resolve contrast; the static states carry the same markup.
    await expectAxeClean(page, "#g-hex-palette");
  });

  test("the four states and the open dialog look the same in both schemes", async ({ page }) => {
    await page.goto("/gallery");
    for (const name of ["query", "results", "selected", "none"]) {
      await expectThemes(page.locator(`#ex-palette-${name}`), `palette-${name}`);
    }
    await page.keyboard.press("Control+k");
    await expectThemes(page.locator(DIALOG), "palette-open");
  });
});
