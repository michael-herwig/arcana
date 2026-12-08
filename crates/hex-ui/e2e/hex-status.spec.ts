import { build } from "esbuild";
import type { Page } from "@playwright/test";
import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";

// The shipped bundle exports nothing, so toasts are raised through a bundle of
// the real entry point that also hands out the announce module.
const WEB = `${import.meta.dirname}/../web`;

let bundled: Promise<string> | undefined;

async function bundleWithToast(): Promise<string> {
  const result = await build({
    stdin: {
      contents: `import "./index.ts"; import * as announce from "./core/announce.ts"; globalThis.hexAnnounce = announce;`,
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

async function useToast(page: Page): Promise<void> {
  bundled ??= bundleWithToast();
  const body = await bundled;
  await page.route(/\/assets\/[^/]+\/hex\.js$/, (route) =>
    route.fulfill({ status: 200, contentType: "text/javascript", body }),
  );
}

interface Announce {
  announce(message: string): void;
  showToast(message: string, tone?: string): void;
}

function raise(page: Page, message: string, tone: string): Promise<void> {
  return page.evaluate(
    ([text, kind]) => {
      (Reflect.get(globalThis, "hexAnnounce") as Announce).showToast(text ?? "", kind);
    },
    [message, tone],
  );
}

test.describe("hex-status", () => {
  test("the region is polite, atomic, empty in the initial HTML and outside every data-block", async ({ page }) => {
    await page.goto("/gallery");
    const region = page.locator("hex-status");
    await expect(region).toHaveCount(1);
    await expect(region).toBeEmpty();
    await expect(region).toHaveAttribute("role", "status");
    await expect(region).toHaveAttribute("aria-live", "polite");
    await expect(region).toHaveAttribute("aria-atomic", "true");
    await expect(page.locator("[data-block] hex-status")).toHaveCount(0);
    await expect(page.locator("[data-toasts]")).toBeEmpty();
    await expect(page.locator("[data-toasts]")).not.toHaveAttribute("aria-live");
  });

  test("announce debounces 500 ms and writes the latest text", async ({ page }) => {
    await useToast(page);
    await page.clock.install({ time: new Date("2026-01-01T00:00:00Z") });
    await page.goto("/gallery");
    await page.clock.pauseAt(new Date("2026-01-01T00:00:10Z"));
    const region = page.locator("hex-status");
    await page.evaluate(() => {
      const module = Reflect.get(globalThis, "hexAnnounce") as Announce;
      module.announce("first");
      module.announce("second");
    });
    await page.clock.fastForward(499);
    await expect(region).toBeEmpty();
    // runFor, not fastForward: the region is cleared, then written in a nested timer.
    await page.clock.runFor(2);
    await expect(region).toHaveText("second");
  });

  test("toasts in tones ok, ask, live and fail stay at least 5 s", async ({ page }) => {
    await useToast(page);
    await page.clock.install({ time: new Date("2026-01-01T00:00:00Z") });
    await page.goto("/gallery");
    await page.clock.pauseAt(new Date("2026-01-01T00:00:10Z"));
    for (const tone of ["ok", "ask", "live", "fail"]) await raise(page, `A ${tone} toast`, tone);
    const toasts = page.locator("[data-toasts] .toast");
    await expect(toasts).toHaveCount(4);
    for (const [index, word] of ["Done", "Needs you", "Live", "Failed"].entries()) {
      await expect(toasts.nth(index)).toContainText(word);
    }
    await page.clock.fastForward(4_900);
    await expect(toasts).toHaveCount(4);
    await page.clock.fastForward(200);
    await expect(toasts).toHaveCount(0);
  });

  test("toasts do not wipe the live text and the live text does not wipe toasts", async ({ page }) => {
    await useToast(page);
    await page.clock.install({ time: new Date("2026-01-01T00:00:00Z") });
    await page.goto("/gallery");
    await page.clock.pauseAt(new Date("2026-01-01T00:00:10Z"));
    await raise(page, "Saved the record", "ok");
    await page.clock.runFor(600);
    await expect(page.locator("hex-status")).toHaveText("Saved the record");
    await expect(page.locator("[data-toasts] .toast")).toHaveCount(1);
    await expect(page.locator("hex-status .toast")).toHaveCount(0);
  });

  test("a toast has a Dismiss button", async ({ page }) => {
    await useToast(page);
    await page.goto("/gallery");
    await raise(page, "Link copied", "ok");
    await page.locator("[data-toasts]").getByRole("button", { name: "Dismiss" }).click();
    await expect(page.locator("[data-toasts] .toast")).toHaveCount(0);
  });

  test("dismissing a toast from the keyboard keeps focus on the next toast, then on main", async ({ page }) => {
    await useToast(page);
    await page.goto("/gallery");
    await raise(page, "First", "ok");
    await raise(page, "Second", "ok");
    const dismiss = page.locator("[data-toasts]").getByRole("button", { name: "Dismiss" });
    await dismiss.first().focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("[data-toasts] .toast")).toHaveCount(1);
    await expect(dismiss).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.locator("[data-toasts] .toast")).toHaveCount(0);
    await expect(page.locator("main")).toBeFocused();
  });

  test("dismissing a toast with the mouse does not move focus to the next toast", async ({ page }) => {
    await useToast(page);
    await page.goto("/gallery");
    await raise(page, "First", "ok");
    await raise(page, "Second", "ok");
    const dismiss = page.locator("[data-toasts]").getByRole("button", { name: "Dismiss" });
    await dismiss.first().click();
    await expect(page.locator("[data-toasts] .toast")).toHaveCount(1);
    await expect(dismiss).not.toBeFocused();
  });

  test("a toast pauses on hover and on focus", async ({ page }) => {
    await useToast(page);
    await page.clock.install({ time: new Date("2026-01-01T00:00:00Z") });
    await page.goto("/gallery");
    await page.clock.pauseAt(new Date("2026-01-01T00:00:10Z"));
    const toasts = page.locator("[data-toasts] .toast");

    await raise(page, "Hover me", "ask");
    await toasts.hover();
    await page.clock.fastForward(8_000);
    await expect(toasts).toHaveCount(1);
    await page.mouse.move(0, 0);
    await page.clock.fastForward(1_100);
    await expect(toasts).toHaveCount(0);

    await raise(page, "Focus me", "live");
    await toasts.getByRole("button", { name: "Dismiss" }).focus();
    await page.clock.fastForward(8_000);
    await expect(toasts).toHaveCount(1);
    await page.evaluate(() => {
      (document.activeElement as HTMLElement).blur();
    });
    await page.clock.fastForward(1_100);
    await expect(toasts).toHaveCount(0);
  });

  test("a failed action is also shown on its own control, never only in a toast", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const toggle = page.getByRole("button", { name: /^Theme:/ });
    await toggle.click();
    const frame = await socket.waitForFrame((f) => typeof f === "object" && f !== null && Reflect.get(f, "type") === "prefs.set");
    const id = Reflect.get(frame as object, "id") as string;
    socket.send({
      type: "ack",
      re: id,
      ok: false,
      outcome: "not_applied",
      error: { class: "unavailable", retryable: true, message: "The preferences file is read-only." },
    });
    const note = page.locator("header .fail-note");
    await expect(note).toContainText("The preferences file is read-only.");
    await expect(toggle).toHaveAttribute("data-failed", "");
    await expect(toggle).toHaveAccessibleDescription(/read-only/);
    await expect(page.locator("[data-toasts] .toast[data-tone='fail']")).toContainText("read-only");

    await toggle.click();
    await expect(note).toHaveCount(0);
    await expect(toggle).not.toHaveAttribute("data-failed");
  });

  test("g-hex-status and the toasts have no axe violation or incomplete check", async ({ page }) => {
    await useToast(page);
    await page.goto("/gallery");
    // The sticky status bar would overlap a section scrolled to the viewport's lower edge.
    await page.evaluate(() => {
      window.scrollTo(0, document.documentElement.scrollHeight);
    });
    await expectAxeClean(page, "#g-hex-status");
    for (const tone of ["ok", "ask", "live", "fail"]) await raise(page, `A ${tone} toast`, tone);
    await expect(page.locator("[data-toasts] .toast")).toHaveCount(4);
    // axe cannot compute contrast while a toast still fades in.
    await page.locator("[data-toasts]").evaluate((host) =>
      Promise.all(host.getAnimations({ subtree: true }).map((animation) => animation.finished)),
    );
    await expectAxeClean(page, "[data-toasts]");
  });

  test("snapshot of the four toast tones", async ({ page }) => {
    await useToast(page);
    await page.clock.install({ time: new Date("2026-01-01T00:00:00Z") });
    await page.goto("/gallery");
    await page.clock.pauseAt(new Date("2026-01-01T00:00:10Z"));
    for (const tone of ["ok", "ask", "live", "fail"]) await raise(page, `A ${tone} toast`, tone);
    await expectThemes(page.locator("[data-toasts]"), "toasts");
  });
});
