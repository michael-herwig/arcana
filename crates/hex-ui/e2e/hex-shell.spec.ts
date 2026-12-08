import { build } from "esbuild";
import type { Page } from "@playwright/test";
import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";

// hex.js exports nothing, so a page-scoped key is registered through a bundle
// of the real entry point that also hands out `bindKeys`.
const WEB = `${import.meta.dirname}/../web`;

let bundled: Promise<string> | undefined;

async function bundleWithBind(): Promise<string> {
  const result = await build({
    stdin: {
      contents: `import "./index.ts"; import { bindKeys } from "./core/keymap.ts"; globalThis.hexBind = bindKeys;`,
      resolveDir: WEB,
      loader: "ts",
    },
    bundle: true,
    format: "iife",
    platform: "browser",
    target: "es2022",
    write: false,
    logLevel: "silent",
  });
  const file = result.outputFiles[0];
  if (file === undefined) throw new Error("esbuild produced no output");
  return file.text;
}

async function useBind(page: Page): Promise<void> {
  bundled ??= bundleWithBind();
  const body = await bundled;
  await page.route(/\/assets\/[^/]+\/hex\.js$/, (route) =>
    route.fulfill({ status: 200, contentType: "text/javascript", body }),
  );
}

function theme(page: Page): Promise<string | null> {
  return page.evaluate(() => document.documentElement.getAttribute("data-theme"));
}

async function setPrefs(page: Page, prefs: object): Promise<void> {
  await page.evaluate((json) => {
    document.querySelector("hex-shell")?.setAttribute("data-prefs", json);
  }, JSON.stringify(prefs));
}

function frameOfType(type: string): (frame: unknown) => boolean {
  return (frame) => typeof frame === "object" && frame !== null && Reflect.get(frame, "type") === type;
}

test.describe("hex-shell", () => {
  test("the skip link is the first focusable element and moves focus to main", async ({ page }) => {
    await page.goto("/gallery");
    await page.keyboard.press("Tab");
    const skip = page.getByRole("link", { name: "Skip to content" });
    await expect(skip).toBeFocused();
    await expect(skip).toBeVisible();
    await page.keyboard.press("Enter");
    await expect(page.locator("main")).toBeFocused();
  });

  test("the top bar marks the active view with aria-current", async ({ page }) => {
    await page.goto("/gallery");
    const current = page.locator('header.top [aria-current="page"]');
    await expect(current).toHaveCount(1);
    await expect(current).toHaveText("Gallery");
  });

  test("the theme toggle cycles auto, light and dark and sets data-theme", async ({ page }) => {
    await page.goto("/gallery");
    const toggle = page.getByRole("button", { name: /^Theme:/ });
    await expect(toggle).toHaveText("Theme: auto");
    expect(await theme(page)).toBeNull();
    await toggle.click();
    await expect(toggle).toHaveText("Theme: light");
    expect(await theme(page)).toBe("light");
    await toggle.click();
    await expect(toggle).toHaveText("Theme: dark");
    expect(await theme(page)).toBe("dark");
    await toggle.click();
    await expect(toggle).toHaveText("Theme: auto");
    expect(await theme(page)).toBeNull();
  });

  test("the theme toggle sends prefs.set when a socket is open", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const toggle = page.getByRole("button", { name: /^Theme:/ });
    await expect.poll(() => page.evaluate(() => document.readyState)).toBe("complete");
    await toggle.click();
    const frame = await socket.waitForFrame(frameOfType("prefs.set"));
    expect(frame).toMatchObject({ type: "prefs.set", data: { theme: "light", shortcuts: true } });
    await toggle.click();
    await toggle.click();
    await expect.poll(() => socket.frames.filter(frameOfType("prefs.set")).length).toBe(3);
    expect(socket.frames.filter(frameOfType("prefs.set")).map((f) => Reflect.get(f as object, "data") as unknown)).toEqual([
      { theme: "light", shortcuts: true },
      { theme: "dark", shortcuts: true },
      { theme: "system", shortcuts: true },
    ]);
  });

  test("the shell keeps the live theme in data-prefs", async ({ page }) => {
    await page.goto("/gallery");
    await page.getByRole("button", { name: /^Theme:/ }).click();
    await expect(page.locator("hex-shell")).toHaveAttribute("data-prefs", '{"theme":"light","shortcuts":true}');
  });

  test("the theme toggle sends nothing when the page has no socket", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery");
    await page.getByRole("button", { name: /^Theme:/ }).click();
    expect(await theme(page)).toBe("light");
    expect(socket.connections()).toBe(0);
  });

  test("the status bar shows connection state, counts and a needs-you link from session events", async ({ page }) => {
    const socket = await mockSocket(page, { handshake: false });
    await page.goto("/gallery?ws=1");
    const connection = page.locator("footer [data-conn]");
    await expect(connection).toContainText("Connecting");
    await socket.waitForConnection();
    socket.send({ seq: 1, type: "welcome", data: { server: { version: "1", idle_rung: 0, read_only: false } } });
    await expect(connection).toContainText("Live");
    const session = page.locator("footer [data-session]");
    await expect(session).toBeHidden();
    socket.send({ seq: 2, type: "session", data: { state: "working", idle_rung: 0, bound: true, last_hook_seen: null } });
    await expect(session).toHaveText("Session working");
    await expect(session).toHaveAttribute("data-s", "active");
    socket.send({ seq: 3, type: "session", data: { state: "waiting", idle_rung: 0, bound: true, last_hook_seen: null } });
    await expect(session).toHaveText("Session waiting");
    const needs = page.locator("footer a[data-needs]");
    await expect(needs).toHaveAttribute("href", "#g-hex-inbox");
  });

  test("answering a decision lowers the needs-you count", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const needs = page.locator("footer a[data-needs]");
    const decision = (id: string, state: string): unknown => ({ type: "decision", data: { id, state } });
    const phrase = (n: number): string => (n === 0 ? "Nothing needs you" : n === 1 ? "1 needs you" : `${String(n)} need you`);
    // The gallery's server-rendered texts differ, so the seed is read off the first open decision.
    socket.send(decision("d-shell-1", "open"));
    await expect(needs).toHaveText(/^\d+ needs? you$/);
    const seed = Number.parseInt((await needs.textContent()) ?? "0", 10) - 1;
    socket.send(decision("d-shell-2", "open"));
    await expect(needs).toHaveText(phrase(seed + 2));
    socket.send(decision("d-shell-1", "answered"));
    await expect(needs).toHaveText(phrase(seed + 1));
    socket.send(decision("d-shell-2", "expired"));
    await expect(needs).toHaveText(phrase(seed));
    // A session event does not recount.
    socket.send({ type: "session", data: { state: "working", idle_rung: 0, bound: true, last_hook_seen: null } });
    await expect(needs).toHaveText(phrase(seed));
  });

  test("the status bar follows the link: reconnecting, stopped, idle session, unknown session state", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const connection = page.locator("footer [data-conn]");
    const link = (state: string) =>
      page.evaluate((value) => {
        document.querySelector("hex-shell")?.setAttribute("data-conn", value);
      }, state);
    await link("reconnecting");
    await expect(connection).toHaveText("Reconnecting");
    await expect(connection).toHaveAttribute("data-s", "pending");
    await link("stopped");
    await expect(connection).toHaveText("Console stopped");
    await expect(connection).toHaveAttribute("data-s", "parked");
    const why = "Console access was revoked. Open the console again from your terminal.";
    await page.evaluate((reason) => {
      document.querySelector("hex-shell")?.setAttribute("data-conn-reason", reason);
    }, why);
    await expect(connection).toHaveText(why);
    await link("unheard-of");
    await expect(connection).toHaveText("Connecting");

    const session = page.locator("footer [data-session]");
    socket.send({ type: "session", data: { state: "idle", idle_rung: 0, bound: true, last_hook_seen: null } });
    await expect(session).toHaveText("Session idle");
    await expect(session).toHaveAttribute("data-s", "idle");
    socket.send({ type: "session", data: { state: "sleeping", idle_rung: 0, bound: true, last_hook_seen: null } });
    socket.send({ type: "session", data: { idle_rung: 0 } });
    socket.send({ type: "notice", data: { level: "info", message: "after the unknown states" } });
    await expect(page.locator("hex-status")).toHaveText("after the unknown states");
    await expect(session).toHaveText("Session idle");
    await expect(session).toHaveAttribute("data-s", "idle");
  });

  test("n never lands on the status bar or a toast", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await expect.poll(() => page.evaluate(() => document.readyState)).toBe("complete");
    socket.send({ type: "session", data: { state: "waiting", idle_rung: 0, bound: true, last_hook_seen: null } });
    await expect(page.locator("footer [data-session]")).toHaveAttribute("data-s", "open");
    await page.evaluate(() => {
      document.querySelector("hex-shell")?.setAttribute("data-conn", "reconnecting");
    });
    await expect(page.locator("footer [data-conn]")).toHaveAttribute("data-s", "pending");
    const total = await page.locator('main [data-s="open"], main [data-s="pending"]').count();
    for (let i = 0; i < total + 2; i++) {
      await page.keyboard.press("n");
      expect(await page.evaluate(() => document.activeElement?.closest("footer, [data-toasts]") ?? null)).toBeNull();
      expect(await page.evaluate(() => document.activeElement?.closest("main") !== null)).toBe(true);
    }
    await expect(page.locator("footer [tabindex]")).toHaveCount(0);
  });

  test("a late failure ack of an older theme toggle does not blame the newer one", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await expect.poll(() => page.evaluate(() => document.readyState)).toBe("complete");
    const toggle = page.getByRole("button", { name: /^Theme:/ });
    await toggle.click();
    await toggle.click();
    await expect.poll(() => socket.frames.filter(frameOfType("prefs.set")).length).toBe(2);
    const [first, second] = socket.frames.filter(frameOfType("prefs.set"));
    socket.ack(second);
    socket.send({ type: "ack", re: Reflect.get(first as object, "id") as string, ok: false, outcome: "not_applied" });
    await page.waitForTimeout(300);
    await expect(page.locator("header .fail-note")).toHaveCount(0);
    await expect(toggle).not.toHaveAttribute("data-failed");
  });

  test("a refused theme save without a server message says the server refused it", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await expect.poll(() => page.evaluate(() => document.readyState)).toBe("complete");
    await page.getByRole("button", { name: /^Theme:/ }).click();
    const frame = await socket.waitForFrame(frameOfType("prefs.set"));
    socket.send({ type: "ack", re: Reflect.get(frame as object, "id") as string, ok: false, outcome: "not_applied" });
    await expect(page.locator("header .fail-note")).toHaveText("Theme not saved: the server refused it");
  });

  test("the status bar says there is no live session when the page has no socket", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.locator("footer [data-conn]")).toHaveText("No live session");
  });

  test("notice events are written to the live region", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    socket.send({ seq: 1, type: "notice", data: { level: "warn", message: "Hook not seen for 120 s" } });
    await expect(page.locator("hex-status")).toHaveText("Hook not seen for 120 s");
  });

  test("Ctrl+K, Cmd+K and / open the palette", async ({ page }) => {
    await page.goto("/gallery");
    for (const key of ["Control+k", "Meta+k", "/"]) {
      await page.keyboard.press(key);
      await expect(page.locator("hex-palette dialog")).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(page.locator("hex-palette dialog")).toBeHidden();
    }
  });

  test("? opens the key sheet, a native dialog listing global and registered keys", async ({ page }) => {
    await useBind(page);
    await page.goto("/gallery");
    await page.evaluate(() => {
      const bind = Reflect.get(globalThis, "hexBind") as (scope: Element, keys: object[]) => void;
      bind(document.body, [{ keys: "j", label: "Next decision", run: () => true }]);
    });
    await page.keyboard.press("?");
    const sheet = page.locator("dialog#keys");
    await expect(sheet).toBeVisible();
    expect(await sheet.evaluate((dialog: HTMLDialogElement) => dialog.matches(":modal"))).toBe(true);
    await expect(sheet.getByRole("heading", { name: "Keyboard shortcuts" })).toBeVisible();
    for (const label of ["Command palette", "Go to the inbox", "Go home", "Next item that needs you", "Cycle the theme", "Close the topmost layer", "Next decision"]) {
      await expect(sheet.getByRole("cell", { name: label })).toBeVisible();
    }
    await expect(sheet.getByRole("row", { name: /Next decision/ })).toContainText("This page");
    await expect(sheet.getByRole("row", { name: /Command palette/ })).toContainText("Ctrl+K");
  });

  test("g i goes to the inbox and g h goes home", async ({ page }) => {
    await page.goto("/gallery#g-hex-shell");
    await page.keyboard.press("g");
    await page.keyboard.press("i");
    await expect(page).toHaveURL(/#g-hex-inbox$/);
    await page.keyboard.press("g");
    await page.keyboard.press("h");
    await expect(page).toHaveURL(/\/gallery$/);
  });

  test("g sequences time out after 1 s", async ({ page }) => {
    await page.goto("/gallery#g-hex-shell");
    await page.keyboard.press("g");
    await page.waitForTimeout(1_150);
    await page.keyboard.press("i");
    await expect(page).toHaveURL(/#g-hex-shell$/);
  });

  test("n focuses the next open or pending element, wrapping", async ({ page }) => {
    await page.goto("/gallery");
    const items = page.locator('[data-s="open"], [data-s="pending"]');
    const total = await items.count();
    expect(total).toBeGreaterThan(1);
    const seen: string[] = [];
    for (let i = 0; i <= total; i++) {
      await page.keyboard.press("n");
      seen.push(
        await page.evaluate(() => {
          const active = document.activeElement;
          return active?.closest('[data-s="open"], [data-s="pending"]') === null || active === null
            ? "none"
            : `${active.tagName}#${active.id}:${String(
                [...document.querySelectorAll('[data-s="open"], [data-s="pending"]')].indexOf(
                  active.closest('[data-s="open"], [data-s="pending"]') as Element,
                ),
              )}`;
        }),
      );
    }
    expect(seen.every((entry) => entry !== "none")).toBe(true);
    expect(seen.slice(1)).toContain(seen[0]);
    expect(new Set(seen).size).toBeGreaterThan(1);
  });

  test("g then t still cycles the theme and g g i still goes to the inbox", async ({ page }) => {
    await page.goto("/gallery#g-hex-shell");
    await page.keyboard.press("g");
    await page.keyboard.press("t");
    expect(await theme(page)).toBe("light");
    await page.keyboard.press("g");
    await page.keyboard.press("g");
    await page.keyboard.press("i");
    await expect(page).toHaveURL(/#g-hex-inbox$/);
  });

  test("g with a modifier starts no sequence", async ({ page }) => {
    await page.goto("/gallery#g-hex-shell");
    await page.keyboard.press("Alt+g");
    await page.keyboard.press("i");
    await expect(page).toHaveURL(/#g-hex-shell$/);
  });

  test("with the key sheet open, single keys and sequences do nothing behind it", async ({ page }) => {
    await page.goto("/gallery#g-hex-shell");
    await page.keyboard.press("?");
    await expect(page.locator("dialog#keys")).toBeVisible();
    await page.keyboard.press("g");
    await page.keyboard.press("i");
    await page.keyboard.press("t");
    await page.keyboard.press("n");
    await expect(page).toHaveURL(/#g-hex-shell$/);
    expect(await theme(page)).toBeNull();
    await expect(page.locator("dialog#keys")).toBeVisible();
  });

  test("Esc with nothing open changes nothing", async ({ page }) => {
    await page.goto("/gallery#g-hex-shell");
    await page.keyboard.press("Escape");
    await expect(page).toHaveURL(/#g-hex-shell$/);
    expect(await theme(page)).toBeNull();
    await expect(page.locator("dialog[open]")).toHaveCount(0);
  });

  test("Esc closes the palette opened over the key sheet first, then the sheet", async ({ page }) => {
    await page.goto("/gallery");
    const opener = page.getByRole("button", { name: "Keyboard shortcuts" });
    await opener.focus();
    await page.keyboard.press("?");
    const sheet = page.locator("dialog#keys");
    const palette = page.locator("hex-palette dialog");
    await expect(sheet).toBeVisible();
    await page.keyboard.press("Control+k");
    await expect(palette).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(palette).toBeHidden();
    await expect(sheet).toBeVisible();
    expect(await sheet.evaluate((dialog) => dialog.contains(document.activeElement))).toBe(true);
    await page.keyboard.press("Escape");
    await expect(sheet).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test("with shortcuts off Esc still closes the topmost of two layers", async ({ page }) => {
    await page.goto("/gallery");
    await setPrefs(page, { shortcuts: false });
    await page.getByRole("button", { name: "Keyboard shortcuts" }).click();
    await page.keyboard.press("Control+k");
    await expect(page.locator("hex-palette dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator("hex-palette dialog")).toBeHidden();
    await expect(page.locator("dialog#keys")).toBeVisible();
  });

  test("? from the keyboard opens the key sheet and Esc returns focus to the focused control", async ({ page }) => {
    await page.goto("/gallery");
    const opener = page.getByRole("button", { name: /^Theme:/ });
    await opener.focus();
    await page.keyboard.press("?");
    await expect(page.locator("dialog#keys")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator("dialog#keys")).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test("t cycles the theme", async ({ page }) => {
    await page.goto("/gallery");
    await page.keyboard.press("t");
    expect(await theme(page)).toBe("light");
    await page.keyboard.press("t");
    expect(await theme(page)).toBe("dark");
  });

  test("Esc closes the topmost layer and focus returns to the opener", async ({ page }) => {
    await page.goto("/gallery");
    const opener = page.getByRole("button", { name: "Keyboard shortcuts" });
    await opener.focus();
    await page.keyboard.press("Enter");
    const sheet = page.locator("dialog#keys");
    await expect(sheet).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(sheet).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test("the Close button closes the key sheet", async ({ page }) => {
    await page.goto("/gallery");
    await page.keyboard.press("?");
    await page.locator("dialog#keys").getByRole("button", { name: /^Close/ }).click();
    await expect(page.locator("dialog#keys")).toBeHidden();
  });

  test("single keys do nothing inside text inputs", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      const input = document.createElement("input");
      input.type = "text";
      input.id = "probe-input";
      input.setAttribute("aria-label", "Probe");
      document.querySelector("main")?.append(input);
    });
    await page.locator("#probe-input").focus();
    await page.keyboard.type("t?");
    expect(await theme(page)).toBeNull();
    await expect(page.locator("dialog#keys")).toBeHidden();
    await expect(page.locator("#probe-input")).toHaveValue("t?");
  });

  test("with shortcuts off single keys and sequences do nothing but Esc still works", async ({ page }) => {
    await page.goto("/gallery#g-hex-shell");
    await setPrefs(page, { shortcuts: false });
    await page.keyboard.press("t");
    await page.keyboard.press("?");
    await page.keyboard.press("g");
    await page.keyboard.press("i");
    expect(await theme(page)).toBeNull();
    await expect(page.locator("dialog#keys")).toBeHidden();
    await expect(page).toHaveURL(/#g-hex-shell$/);

    const opener = page.getByRole("button", { name: "Keyboard shortcuts" });
    await opener.focus();
    await page.keyboard.press("Enter");
    const sheet = page.locator("dialog#keys");
    await expect(sheet).toBeVisible();
    await expect(sheet.locator("[data-keys-off]")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(sheet).toBeHidden();
    await expect(opener).toBeFocused();
  });

  for (const shortcuts of [true, false]) {
    test(`with shortcuts ${shortcuts ? "on" : "off"} Tab reaches every chrome control in order`, async ({ page }) => {
      await page.goto("/gallery");
      await setPrefs(page, { shortcuts });
      const stops: string[] = [];
      for (let i = 0; i < 7; i++) {
        await page.keyboard.press("Tab");
        stops.push(
          await page.evaluate(() => {
            const active = document.activeElement;
            return (active?.getAttribute("aria-label") ?? active?.textContent ?? "").trim();
          }),
        );
        await expect(page.locator(":focus-visible")).toHaveCount(1);
      }
      expect(stops).toEqual(["Skip to content", "hex console", "Gallery", "Inbox", "Comment", "Theme: auto", "? Keyboard shortcuts"]);
    });
  }

  test("g-hex-shell, the page chrome and the key sheet have no axe violation or incomplete check", async ({ page }) => {
    await page.goto("/gallery");
    await expectAxeClean(page, "#g-hex-shell");
    await expectAxeClean(page, ["header.top", "footer.bar", 'nav[aria-label="Gallery sections"]']);
    // Tall enough that no row sits below the sheet's scroll edge, where axe cannot compute contrast.
    await page.setViewportSize({ width: 1280, height: 1600 });
    await page.keyboard.press("?");
    await expect(page.locator("dialog#keys")).toBeVisible();
    await expectAxeClean(page, "dialog#keys");
  });

  test("snapshots of the top bar, the status bar and the key sheet", async ({ page }) => {
    await page.goto("/gallery");
    await expectThemes(page.locator("header.top"), "top-bar");
    await expectThemes(page.locator("footer.bar"), "status-bar");
    await page.keyboard.press("?");
    await expectThemes(page.locator("dialog#keys"), "key-sheet");
  });
});
