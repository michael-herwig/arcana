import type { Page } from "@playwright/test";
import { build } from "esbuild";
import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";
import type { MockSocket } from "./fixtures.ts";

// hex.js exports nothing, so the registered keys are read through a bundle of the real entry point.
const WEB = `${import.meta.dirname}/../web`;
let bundled: Promise<string> | undefined;

async function useListKeys(page: Page): Promise<void> {
  bundled ??= build({
    stdin: {
      contents: `import "./index.ts"; import { listKeys } from "./core/keymap.ts"; globalThis.hexKeys = listKeys;`,
      resolveDir: WEB,
      loader: "ts",
    },
    bundle: true,
    format: "iife",
    platform: "browser",
    target: "es2022",
    write: false,
    logLevel: "silent",
  }).then((result) => result.outputFiles[0]?.text ?? "");
  const body = await bundled;
  await page.route(/\/assets\/[^/]+\/hex\.js$/, (route) =>
    route.fulfill({ status: 200, contentType: "text/javascript", body }),
  );
}

function keyCount(page: Page, label: string): Promise<number> {
  return page.evaluate((wanted) => {
    const list = Reflect.get(globalThis, "hexKeys") as () => { label: string }[];
    return list().filter((key) => key.label === wanted).length;
  }, label);
}

function isAction(type: string): (frame: unknown) => boolean {
  return (frame) =>
    typeof frame === "object" && frame !== null && Reflect.get(frame, "type") === type;
}

async function connected(page: Page): Promise<MockSocket> {
  const socket = await mockSocket(page);
  // A live row asks the server for its detail pane; the gallery has no such page, so answer with one that holds none.
  await page.route("**/inbox/*", (route) => route.fulfill({ status: 200, contentType: "text/html", body: "<!doctype html><title>item</title>" }));
  await page.goto("/gallery?ws=1");
  await socket.waitForConnection();
  return socket;
}

test.describe("hex-inbox", () => {
  test("rows show the states open, proceeded, answered and selected", async ({ page }) => {
    await page.goto("/gallery");
    const rows = page.locator("#ex-inbox li[data-key]");
    await expect(rows).toHaveCount(3);
    await expect(page.locator("#ex-inbox-row-1")).toHaveAttribute("data-s", "open");
    await expect(page.locator("#ex-inbox-row-2")).toHaveAttribute("data-s", "proceeded");
    await expect(page.locator("#ex-inbox-row-3")).toHaveAttribute("data-s", "answered");
    await expect(page.locator("#ex-inbox-row-1 .glyph")).toHaveText("Open");
    await expect(page.locator("#ex-inbox-row-2 .glyph")).toHaveText("Proceeded");
    await expect(page.locator("#ex-inbox-row-1 a")).toHaveAttribute("aria-current", "true");
    await expect(page.locator("#ex-inbox-row-1 a")).toBeVisible();
    await expect(page.locator("#ex-inbox li[aria-current]")).toHaveCount(0);
    await expect(page.locator("#ex-inbox [data-detail=I-101]")).toBeVisible();
    await expect(page.locator("#ex-inbox [data-detail=I-102]")).toBeHidden();
  });

  test("clicking a row selects it and shows its detail", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("#ex-inbox-row-2 a").click();
    await expect(page.locator("#ex-inbox-row-2 a")).toHaveAttribute("aria-current", "true");
    await expect(page.locator("#ex-inbox-row-1 a")).not.toHaveAttribute("aria-current");
    await expect(page.locator("#ex-inbox [data-detail=I-102]")).toBeVisible();
    await expect(page.locator("#ex-inbox [data-detail=I-101]")).toBeHidden();
  });

  for (const width of [1280, 420]) {
    test(`a row fills the list width at ${String(width)}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto("/gallery");
      const list = await page.locator("#ex-inbox-panel-open").boundingBox();
      for (const sel of ["#ex-inbox-row-1", "#ex-inbox-row-1 a"]) {
        const box = await page.locator(sel).boundingBox();
        expect(Math.abs((box?.width ?? 0) - (list?.width ?? -1))).toBeLessThanOrEqual(1);
      }
    });
  }

  test("filter tabs show counts", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.getByRole("tab", { name: /^Open/ }).first()).toContainText("2");
    await expect(page.locator("#ex-inbox-tab-answered .badge")).toHaveText("1");
  });

  test("f cycles the filter", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("#ex-inbox-row-1 a").focus();
    await page.keyboard.press("f");
    await expect(page.locator("#ex-inbox-tab-answered")).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("#ex-inbox-row-3")).toBeVisible();
    await expect(page.locator("#ex-inbox-row-3 a")).toHaveAttribute("aria-current", "true");
    await page.keyboard.press("f");
    await expect(page.locator("#ex-inbox-tab-open")).toHaveAttribute("aria-selected", "true");
  });

  test("j and k and the arrow keys move between rows", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("#ex-inbox-row-1 a").focus();
    await page.keyboard.press("j");
    await expect(page.locator("#ex-inbox-row-2 a")).toBeFocused();
    await expect(page.locator("#ex-inbox-row-2 a")).toHaveAttribute("aria-current", "true");
    await page.keyboard.press("j");
    await expect(page.locator("#ex-inbox-row-2 a")).toBeFocused();
    await page.keyboard.press("k");
    await expect(page.locator("#ex-inbox-row-1 a")).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.locator("#ex-inbox-row-2 a")).toBeFocused();
    await page.keyboard.press("ArrowUp");
    await expect(page.locator("#ex-inbox-row-1 a")).toBeFocused();
  });

  test("in the detail, 1 to 9 pick an option", async ({ page }) => {
    const socket = await connected(page);
    await page.locator("#ex-inbox-row-1 a").focus();
    await page.keyboard.press("2");
    const frame = await socket.waitForFrame(isAction("decision.answer"));
    expect(frame).toMatchObject({ data: { decision: "D-041", option: "wait" } });
    await page.keyboard.press("9");
    expect(socket.frames.filter(isAction("decision.answer"))).toHaveLength(1);
  });

  test("a accepts and confirms a proceeded decision", async ({ page }) => {
    const socket = await connected(page);
    await page.locator("#ex-inbox-row-1 a").focus();
    await page.keyboard.press("a");
    expect(await socket.waitForFrame(isAction("decision.answer"))).toMatchObject({
      data: { decision: "D-041", option: "merge" },
    });
    await page.locator("#ex-inbox-row-2 a").click();
    const before = socket.frames.filter(isAction("decision.answer")).length;
    await page.keyboard.press("a");
    await expect.poll(() => socket.frames.filter(isAction("decision.answer")).length).toBe(before + 1);
    expect(socket.frames.filter(isAction("decision.answer")).at(-1)).toMatchObject({
      data: { decision: "D-042", option: "files" },
    });
  });

  test("x reverses a proceeded decision", async ({ page }) => {
    const socket = await connected(page);
    await page.locator("#ex-inbox-row-2 a").click();
    await page.keyboard.press("x");
    expect(await socket.waitForFrame(isAction("decision.answer"))).toMatchObject({
      data: { decision: "D-042", option: "sqlite" },
    });
  });

  test("Enter on a row opens its detail and Enter on an option sends it", async ({ page }) => {
    const socket = await connected(page);
    await page.locator("#ex-inbox-row-2 a").focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("#ex-inbox [data-detail=I-102]")).toBeFocused();
    await page.locator("#ex-inbox [data-detail=I-102] [data-act='decision.confirm']").focus();
    await page.keyboard.press("Enter");
    expect(await socket.waitForFrame(isAction("decision.answer"))).toMatchObject({
      data: { decision: "D-042", option: "files" },
    });
  });

  test("the empty state names the next step", async ({ page }) => {
    await page.goto("/gallery");
    const empty = page.locator("#ex-inbox-empty [data-empty]:visible");
    await expect(empty).toHaveCount(1);
    await expect(empty).toContainText("Next step");
    await expect(page.locator("#ex-inbox [data-empty]:visible")).toHaveCount(0);
  });

  test("withdraw and reassign send inbox.withdraw and inbox.reassign", async ({ page }) => {
    const socket = await connected(page);
    await page.locator("#ex-inbox [data-detail=I-101] [data-act='inbox.reassign']").click();
    const reassign = await socket.waitForFrame(isAction("inbox.reassign"));
    expect(reassign).toMatchObject({ type: "inbox.reassign", data: { id: "I-101" } });

    await page.locator("#ex-inbox [data-detail=I-101] [data-act='inbox.withdraw']").click();
    const withdraw = await socket.waitForFrame(isAction("inbox.withdraw"));
    expect(withdraw).toMatchObject({ type: "inbox.withdraw", data: { id: "I-101" } });
    await page.locator("#ex-inbox [data-detail=I-101] [data-act='inbox.withdraw']").focus();
    socket.ack(withdraw);
    await expect(page.locator("#ex-inbox-row-1")).toHaveCount(0);
    await expect(page.locator("#ex-inbox-row-2 a")).toBeFocused();
    await expect(page.locator("#ex-inbox-tab-open .badge")).toHaveText("1");
  });

  test("a not_applied ack on withdraw keeps the row and shows the failure", async ({ page }) => {
    const socket = await connected(page);
    const button = page.locator("#ex-inbox [data-detail=I-101] [data-act='inbox.withdraw']");
    await button.click();
    const frame = await socket.waitForFrame(isAction("inbox.withdraw"));
    socket.ack(frame, { ok: false, outcome: "not_applied" });
    await expect(button).toHaveAttribute("data-failed", "");
    await expect(page.locator("#ex-inbox-row-1")).toHaveCount(1);
  });

  test("an unknown ack on withdraw says it may have arrived and keeps the row", async ({ page }) => {
    const socket = await connected(page);
    const button = page.locator("#ex-inbox [data-detail=I-101] [data-act='inbox.withdraw']");
    await button.click();
    socket.ack(await socket.waitForFrame(isAction("inbox.withdraw")), { ok: false, outcome: "unknown" });
    const note = page.locator("#ex-inbox [data-detail=I-101] .fail-note");
    await expect(note).toContainText("may have arrived");
    await expect(note).not.toContainText("Not sent");
    await expect(page.locator("#ex-inbox-row-1")).toHaveCount(1);
    await expect(button).not.toHaveAttribute("aria-busy");
  });

  test("an inbox.item event patches the row with its id and moves it between tabs", async ({ page }) => {
    const socket = await connected(page);
    await socket.waitForFrame(isAction("hello"));
    socket.send({ type: "inbox.item", data: { id: "I-101", state: "acknowledged", kind: "decision_answer", record: "records/merged.md" } });
    const row = page.locator("#ex-inbox-row-1");
    await expect(row).toHaveAttribute("data-s", "answered");
    await expect(row.locator(".glyph")).toHaveText("Answered");
    await expect(row.locator("[data-field=record]")).toHaveText("records/merged.md");
    await expect(page.locator("#ex-inbox-panel-answered #ex-inbox-row-1")).toHaveCount(1);
    await expect(page.locator("#ex-inbox-tab-open .badge")).toHaveText("1");
    await expect(page.locator("#ex-inbox-tab-answered .badge")).toHaveText("2");
  });

  test("a row cloned from an inbox.item shows its kind and record", async ({ page }) => {
    const socket = await connected(page);
    socket.send({
      type: "inbox.item",
      data: { id: "I-210", state: "pending", kind: "decision_answer", record: "records/ship.md", anchor_id: "a-7", control: "pick", decision: "D-210", created: "2026-12-05" },
    });
    const row = page.locator("#ex-inbox-panel-open li[data-key=I-210]");
    await expect(row.locator("[data-field=kind]")).toHaveText("decision_answer");
    await expect(row.locator("[data-field=record]")).toHaveText("records/ship.md");
    await expect(row.locator("[data-field=anchor_id]")).toHaveText("a-7");
    await expect(row.locator("[data-field=control]")).toHaveText("pick");
    await expect(row.locator("[data-field=decision]")).toHaveText("D-210");
    await expect(row.locator("[data-field=created]")).toHaveAttribute("datetime", "2026-12-05");
    await expect(row.locator("[data-field=title]")).toHaveCount(0);
  });

  test("an inbox.item event for a new id clones the server row template and fills it by textContent", async ({ page }) => {
    const socket = await connected(page);
    socket.send({ type: "inbox.item", data: { id: "I-200", state: "pending", record: "<b>Ship it?</b>" } });
    const row = page.locator("#ex-inbox-panel-open li[data-key=I-200]");
    await expect(row).toHaveCount(1);
    await expect(row).toHaveAttribute("data-s", "open");
    await expect(row.locator("[data-field=record]")).toHaveText("<b>Ship it?</b>");
    await expect(row.locator("b")).toHaveCount(0);
    await expect(page.locator("#ex-inbox-tab-open .badge")).toHaveText("3");
    socket.send({ type: "inbox.item", data: { id: "I-200", state: "withdrawn" } });
    await expect(row).toHaveCount(0);
    await expect(page.locator("#ex-inbox-tab-open .badge")).toHaveText("2");
  });

  test("an item arriving in an empty inbox hides the empty state", async ({ page }) => {
    const socket = await connected(page);
    const empty = page.locator("#ex-inbox-empty-panel-open [data-empty]");
    await expect(empty).toBeVisible();
    await expect(page.locator("#ex-inbox-empty-tab-open .badge")).toHaveText("0");
    socket.send({ type: "inbox.item", data: { id: "I-300", state: "pending", record: "First" } });
    await expect(page.locator("#ex-inbox-empty [data-key=I-300]")).toHaveCount(1);
    await expect(empty).toBeHidden();
    await expect(page.locator("#ex-inbox-empty-tab-open .badge")).toHaveText("1");
  });

  test("an expired item shows its state word and moves to the answered panel", async ({ page }) => {
    const socket = await connected(page);
    socket.send({ type: "inbox.item", data: { id: "I-101", state: "expired" } });
    const row = page.locator("#ex-inbox-row-1");
    await expect(row).toHaveAttribute("data-s", "expired");
    await expect(row.locator(".glyph")).toHaveText("Expired");
    await expect(row.locator(".glyph")).toHaveAttribute("data-s", "expired");
    await expect(page.locator("#ex-inbox-panel-answered #ex-inbox-row-1")).toHaveCount(1);
    await expect(page.locator("#ex-inbox-tab-open .badge")).toHaveText("1");
    await expect(page.locator("#ex-inbox-tab-answered .badge")).toHaveText("2");
  });

  test("the keys survive a move of the inbox and stay single", async ({ page }) => {
    await useListKeys(page);
    await page.goto("/gallery");
    // The gallery holds two inboxes, so the count is compared across the move.
    const before = await keyCount(page, "Accept the decision");
    expect(before).toBe(2);
    await page.evaluate(() => {
      const inbox = document.querySelector("#ex-inbox");
      const parent = inbox?.parentElement;
      if (!inbox || !parent) throw new Error("no inbox");
      inbox.remove();
      parent.append(inbox);
    });
    expect(await keyCount(page, "Accept the decision")).toBe(before);
    await page.locator("#ex-inbox-row-1 a").focus();
    await page.keyboard.press("j");
    await expect(page.locator("#ex-inbox-row-2 a")).toBeFocused();
    await expect(page.locator("#ex-inbox li > a[aria-current]")).toHaveCount(1);
  });

  test("the c key is listed once while the composer is on the page, gone, and back", async ({ page }) => {
    const label = "Comment on selected text, or turn comment mode on";
    await useListKeys(page);
    await page.goto("/gallery");
    expect(await keyCount(page, label)).toBe(1);
    await page.evaluate(() => {
      const composer = document.querySelector("#ex-composer");
      if (!composer) throw new Error("no composer");
      Reflect.set(globalThis, "hexParked", { composer, parent: composer.parentElement });
      composer.remove();
    });
    expect(await keyCount(page, label)).toBe(1);
    await page.evaluate(() => {
      const parked = Reflect.get(globalThis, "hexParked") as { composer: Element; parent: Element };
      parked.parent.append(parked.composer);
    });
    expect(await keyCount(page, label)).toBe(1);
  });

  test("g-hex-inbox has no axe violation or incomplete check in both schemes", async ({ page }) => {
    await page.goto("/gallery");
    await expectAxeClean(page, "#g-hex-inbox");
  });

  test("snapshots", async ({ page }) => {
    await page.goto("/gallery");
    await expectThemes(page.locator("#ex-inbox-panel"), "inbox");
    await expectThemes(page.locator("#ex-inbox-empty-panel"), "inbox-empty");
  });
});
