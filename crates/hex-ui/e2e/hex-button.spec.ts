import type { Page } from "@playwright/test";
import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";
import type { MockSocket } from "./fixtures.ts";

const SCHEMES = ["light", "dark"];

interface PressFrame {
  id: string;
  type: "press";
  data: { path: string; control: string };
}

function isPress(frame: unknown): frame is PressFrame {
  return typeof frame === "object" && frame !== null && Reflect.get(frame, "type") === "press";
}

async function open(page: Page): Promise<MockSocket> {
  const socket = await mockSocket(page);
  await page.goto("/gallery?ws=1");
  await socket.waitForConnection();
  return socket;
}

async function pressFrame(socket: MockSocket): Promise<PressFrame> {
  const frame = await socket.waitForFrame(isPress);
  if (!isPress(frame)) throw new Error("no press frame");
  return frame;
}

test.describe("hex-button", () => {
  test("wraps a native button in the tones neutral, primary and danger", async ({ page }, testInfo) => {
    await page.goto("/gallery");
    for (const [id, tone, cls] of [
      ["ex-button-neutral", "neutral", "btn"],
      ["ex-button-primary", "primary", "btn-p"],
      ["ex-button-danger", "danger", "btn-d"],
    ] as const) {
      const host = page.locator(`hex-button#${id}`);
      await expect(host).toHaveAttribute("tone", tone);
      const button = host.locator("> button[type=button]");
      await expect(button).toHaveClass(new RegExp(`\\b${cls}\\b`));
      await expect(button).toHaveAttribute("data-act", "press");
    }
    // Forced colours repaint every tone alike; the class is the contract there.
    if (testInfo.project.name === "forced-colors") return;
    const neutral = await page.locator("#ex-button-neutral button").evaluate((el) => getComputedStyle(el).backgroundColor);
    const primary = await page.locator("#ex-button-primary button").evaluate((el) => getComputedStyle(el).backgroundColor);
    expect(primary).not.toBe(neutral);
  });

  test("the chrome variants agent, ghost and icon-only render", async ({ page }) => {
    await page.goto("/gallery");
    for (const id of ["ex-button-agent", "ex-button-ghost", "ex-button-icon"]) {
      await expect(page.locator(`#${id}`)).toBeVisible();
    }
    await expect(page.locator("#ex-button-agent")).toHaveClass(/\bbtn-c\b/);
    await expect(page.locator("#ex-button-ghost")).toHaveClass(/\bbtn-g\b/);
    await expect(page.locator("#ex-button-icon")).toHaveClass(/\bbtn-i\b/);
  });

  test("an icon-only button has an accessible name and an aria-hidden icon", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.getByRole("button", { name: "Copy path" })).toBeVisible();
    await expect(page.locator("#ex-button-icon svg")).toHaveAttribute("aria-hidden", "true");
  });

  test("pressed is exposed as aria-pressed", async ({ page }, testInfo) => {
    await page.goto("/gallery");
    const pressed = page.getByRole("button", { name: "Pressed" });
    await expect(pressed).toHaveAttribute("aria-pressed", "true");
    if (testInfo.project.name === "forced-colors") await expect(pressed).toHaveCSS("border-top-style", "double");
    else await expect(pressed).toHaveCSS("box-shadow", /inset/);
  });

  test("under forced colours a focused pressed button shows a ring apart from an unfocused one", async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== "forced-colors", "forced-colors project only");
    await page.goto("/gallery");
    const pressed = page.getByRole("button", { name: "Pressed" });
    const offset = (): Promise<string> => pressed.evaluate((el) => getComputedStyle(el).outlineOffset);
    const unfocused = await offset();
    await page.keyboard.press("Shift");
    await pressed.focus();
    await expect(pressed).toBeFocused();
    expect(await offset()).not.toBe(unfocused);
  });

  test("a disabled button cannot be pressed", async ({ page }) => {
    const socket = await open(page);
    const button = page.locator("#ex-button-disabled");
    await expect(button).toBeDisabled();
    await button.click({ force: true });
    await page.locator("#ex-button-neutral button").click();
    await pressFrame(socket);
    expect(socket.frames.filter(isPress).map((f) => f.data.control)).toEqual(["ex-button-neutral"]);
  });

  test("busy is exposed as aria-busy and the spinner keeps turning under reduced motion", async ({ page }) => {
    await page.goto("/gallery");
    const button = page.locator("#ex-button-busy");
    await expect(button).toHaveAttribute("aria-busy", "true");
    const animation = await button.evaluate((el) => getComputedStyle(el, "::before").animationName);
    expect(animation).toBe("hex-spin");
  });

  test("a busy button does not send a second press", async ({ page }) => {
    const socket = await open(page);
    await page.locator("#ex-button-busy").click();
    await page.locator("#ex-button-neutral button").click();
    await pressFrame(socket);
    expect(socket.frames.filter(isPress).map((f) => f.data.control)).toEqual(["ex-button-neutral"]);
  });

  test("a press sends press with the path and the control and marks the button busy", async ({ page }) => {
    const socket = await open(page);
    const button = page.locator("#ex-button-primary button");
    await button.click();
    const frame = await pressFrame(socket);
    expect(frame.data).toEqual({ path: "records/example.md", control: "ex-button-primary" });
    await expect(button).toHaveAttribute("aria-busy", "true");
    await page.locator("#ex-button-agent").click();
    const agent = socket.frames.filter(isPress).find((f) => f.data.control === "ex-button-agent");
    expect(agent?.data.path).toBe("records/example.md");
  });

  test("an applied ack releases the control and shows the outcome", async ({ page }) => {
    const socket = await open(page);
    const button = page.locator("#ex-button-primary button");
    await button.click();
    const frame = await pressFrame(socket);
    socket.send({ type: "ack", re: frame.id, ok: true, outcome: "applied" });
    await expect(button).not.toHaveAttribute("aria-busy", "true");
    const outcome = page.locator("#ex-button-primary .outcome");
    await expect(outcome).toHaveAttribute("data-outcome", "applied");
    await expect(outcome).toContainText("Applied");
  });

  test("a not_applied ack offers a resend and the next press sends again", async ({ page }) => {
    const socket = await open(page);
    const button = page.locator("#ex-button-primary button");
    await button.click();
    const first = await pressFrame(socket);
    socket.send({ type: "ack", re: first.id, ok: false, outcome: "not_applied" });
    const outcome = page.locator("#ex-button-primary .outcome");
    await expect(outcome).toHaveAttribute("data-outcome", "not_applied");
    await expect(outcome).toContainText("resend");
    await expect(button).toBeEnabled();
    await button.click();
    await expect.poll(() => socket.frames.filter(isPress).length).toBe(2);
    await expect(outcome).toHaveCount(0);
  });

  test("an error ack shows its message on the control", async ({ page }) => {
    const socket = await open(page);
    const button = page.locator("#ex-button-danger button");
    await button.click();
    const frame = await pressFrame(socket);
    socket.send({
      type: "ack",
      re: frame.id,
      ok: false,
      outcome: "unknown",
      error: { class: "internal", retryable: false, message: "The record is locked." },
    });
    const outcome = page.locator("#ex-button-danger .outcome");
    await expect(outcome).toHaveAttribute("data-outcome", "error");
    await expect(outcome).toContainText("The record is locked.");
    await expect(outcome).toHaveAttribute("id", "ex-button-danger-outcome");
    await expect(button).toHaveAttribute("aria-describedby", "ex-button-danger-outcome");
  });

  test("an ack without a message falls back to the default outcome texts", async ({ page }) => {
    const socket = await open(page);
    const button = page.locator("#ex-button-primary button");
    const outcome = page.locator("#ex-button-primary .outcome");
    const cases = [
      [{ ok: true, outcome: "unknown" }, "error", "Outcome unknown. Check the record before pressing again."],
      [{ ok: false, outcome: "applied" }, "error", "Outcome unknown. Check the record before pressing again."],
      [{ ok: false, outcome: "not_applied" }, "not_applied", "Not applied. Press again to resend."],
    ] as const;
    for (const [index, [ack, kind, text]] of cases.entries()) {
      await button.click();
      await expect.poll(() => socket.frames.filter(isPress).length).toBe(index + 1);
      const frame = socket.frames.filter(isPress)[index];
      socket.send({ type: "ack", re: frame?.id, ...ack });
      await expect(outcome).toHaveAttribute("data-outcome", kind);
      await expect(outcome).toHaveText(text);
    }
  });

  test("a server message that already says again is not given a second instruction", async ({ page }) => {
    const socket = await open(page);
    const button = page.locator("#ex-button-primary button");
    await button.click();
    const frame = await pressFrame(socket);
    socket.send({
      type: "ack",
      re: frame.id,
      ok: false,
      outcome: "not_applied",
      error: { class: "offline", retryable: true, message: "Not connected. Try again." },
    });
    await expect(page.locator("#ex-button-primary .outcome")).toHaveText("Not connected. Try again.");
  });

  test("a second press while the first awaits its ack sends nothing", async ({ page }) => {
    const socket = await open(page);
    const button = page.locator("#ex-button-primary button");
    await button.click();
    const first = await pressFrame(socket);
    await button.click({ force: true });
    await button.click({ force: true });
    expect(socket.frames.filter(isPress)).toHaveLength(1);
    socket.send({ type: "ack", re: first.id, ok: true, outcome: "applied" });
    await expect(button).not.toHaveAttribute("aria-busy", "true");
    await button.click();
    await expect.poll(() => socket.frames.filter(isPress).length).toBe(2);
  });

  test("a button with no record says the action is unavailable and sends nothing", async ({ page }) => {
    const socket = await open(page);
    await page.locator("#ex-button-tones").evaluate((panel) => {
      panel.removeAttribute("data-path");
    });
    await page.locator("#ex-button-neutral button").click();
    await expect(page.locator("hex-status")).toHaveText("This action is not available on this page.");
    expect(socket.frames.filter(isPress)).toEqual([]);
  });

  test("without a socket a press is not applied and says so", async ({ page }) => {
    await page.goto("/gallery");
    const button = page.locator("#ex-button-neutral button");
    await button.click();
    await expect(page.locator("#ex-button-neutral .outcome")).toContainText("Not connected");
    await expect(button).not.toHaveAttribute("aria-busy", "true");
  });

  test("the hit area is at least 24 by 24 CSS px", async ({ page }) => {
    await page.goto("/gallery");
    for (const selector of [
      "#ex-button-neutral button",
      "#ex-button-primary button",
      "#ex-button-danger button",
      "#ex-button-agent",
      "#ex-button-ghost",
      "#ex-button-icon",
    ]) {
      const box = await page.locator(selector).boundingBox();
      expect(box?.width, selector).toBeGreaterThanOrEqual(24);
      expect(box?.height, selector).toBeGreaterThanOrEqual(24);
    }
  });

  test("keyboard: Enter and Space press the focused button", async ({ page }) => {
    const socket = await open(page);
    await page.locator("#ex-button-neutral button").focus();
    await page.keyboard.press("Enter");
    await pressFrame(socket);
    await page.locator("#ex-button-ghost").focus();
    await page.keyboard.press("Space");
    await expect.poll(() => socket.frames.filter(isPress).length).toBe(2);
  });

  test("g-hex-button has no axe violation or incomplete check in both schemes", async ({ page }, testInfo) => {
    test.skip(!SCHEMES.includes(testInfo.project.name), "axe runs in the light and dark schemes");
    await page.goto("/gallery");
    await expectAxeClean(page, "#g-hex-button");
  });

  test("looks per scheme", async ({ page }) => {
    await page.goto("/gallery");
    await expectThemes(page.locator("#ex-button-tones"), "button-tones");
    await expectThemes(page.locator("#ex-button-variants"), "button-variants");
    await expectThemes(page.locator("#ex-button-states"), "button-states");
  });
});
