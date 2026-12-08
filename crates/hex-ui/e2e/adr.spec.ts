import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { FIXTURE_DIR } from "../tests/console/harness.ts";
import { test as served } from "../tests/console/fixtures.ts";
import { expect, expectAxeClean, mockSocket, test } from "./fixtures.ts";
import type { MockSocket } from "./fixtures.ts";

const PATH = "records/adr-clarify.md";
const PANEL = "#ex-clarify-panel";

function isAction(type: string): (frame: unknown) => boolean {
  return (frame) => typeof frame === "object" && frame !== null && Reflect.get(frame, "type") === type;
}

function dataOf(frame: unknown): unknown {
  const data: unknown = typeof frame === "object" && frame !== null ? Reflect.get(frame, "data") : undefined;
  return data;
}

const chooses =(socket: MockSocket): unknown[] => socket.frames.filter(isAction("choose"));

async function connected(page: Page): Promise<MockSocket> {
  const socket = await mockSocket(page);
  await page.goto("/gallery?ws=1");
  await socket.waitForConnection();
  return socket;
}

test.describe("clarify", () => {
  test("clarify-accept-all: no key opens the confirmation, confirming sends one choose per marker", async ({ page }) => {
    const socket = await connected(page);
    const panel = page.locator(PANEL);
    const button = panel.getByRole("button", { name: "Accept all 2 recommendations" });
    await expect(button).toBeVisible();
    await expect(button).not.toHaveAttribute("accesskey", /.*/);

    await page.locator("body").click({ position: { x: 1, y: 1 } });
    for (const key of ["a", "A", "Shift+A", "Enter"]) await page.keyboard.press(key);
    await expect(panel.locator("dialog")).toHaveCount(0);
    expect(chooses(socket)).toHaveLength(0);

    await button.click();
    const dialog = panel.locator("dialog[open]");
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText("2 questions");
    await expect(dialog.locator("li")).toHaveText([
      "does the console show the rung as none or hide the wake row? → show none",
      "which timeout does the wait call use? → 9 seconds",
    ]);
    await expect(dialog.getByRole("button", { name: "Cancel" })).toBeFocused();

    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(panel.locator("dialog")).toHaveCount(0);
    await expect(button).toBeFocused();
    expect(chooses(socket)).toHaveLength(0);

    await button.click();
    await panel.locator("dialog[open]").getByRole("button", { name: "Accept all 2 recommendations" }).click();
    await expect.poll(() => chooses(socket).length).toBe(2);
    expect(chooses(socket).map(dataOf)).toEqual([
      { path: PATH, control: "ex-clarify-1", values: ["accept"] },
      { path: PATH, control: "ex-clarify-2", values: ["accept"] },
    ]);
  });

  test("overview-accept-all: answered rows say so, the button leaves, Undo reopens the row", async ({ page }) => {
    const socket = await connected(page);
    const panel = page.locator(PANEL);
    const rows = panel.locator(".overview tbody tr");
    await expect(rows.first()).toContainText("Needs you");

    await panel.getByRole("button", { name: "Accept all 2 recommendations" }).click();
    await panel.locator("dialog[open]").getByRole("button", { name: "Accept all 2 recommendations" }).click();
    await expect.poll(() => chooses(socket).length).toBe(2);
    for (const frame of chooses(socket)) socket.ack(frame);

    await expect(rows.nth(0)).toContainText("Answered");
    await expect(rows.nth(1)).toContainText("Answered");
    await expect(rows.nth(0)).toContainText("show none");
    await expect(rows.nth(0)).toHaveAttribute("data-s", "answered");
    await expect(panel.locator('[data-act="clarify.accept-all"]')).toBeHidden();

    await panel.locator("#ex-clarify-1").getByRole("button", { name: "Undo" }).click();
    await expect(rows.nth(0)).toContainText("Needs you");
    await expect(rows.nth(0)).toContainText("rec. show none");
    await expect(rows.nth(1)).toContainText("Answered");
    // One open marker is not enough for "Accept all".
    await expect(panel.locator('[data-act="clarify.accept-all"]')).toBeHidden();
  });

  test("a marker sends Other with its text as the note", async ({ page }) => {
    const socket = await connected(page);
    const choice = page.locator("#ex-clarify-2");
    await choice.getByRole("radio", { name: "Other, explain" }).check();
    await choice.getByLabel("Your answer in words").fill("12 seconds");
    // The button names the pick once there is one.
    await choice.getByRole("button", { name: /^Send/ }).click();
    const frame = await socket.waitForFrame(isAction("choose"));
    expect(frame).toMatchObject({
      type: "choose",
      data: { path: PATH, control: "ex-clarify-2", values: ["other"], note: "12 seconds" },
    });
  });

  test("a marker that changed after its answer is stale and asks again", async ({ page }) => {
    const socket = await connected(page);
    const panel = page.locator(PANEL);
    await page.evaluate(() => {
      const open = document.getElementById("ex-clarify-1");
      const fresh = open?.cloneNode(true);
      if (!(fresh instanceof HTMLElement)) throw new Error("no marker");
      fresh.dataset["sig"] = "changed";
      Reflect.set(window, "freshMarker", fresh);
    });
    await panel.locator("#ex-clarify-1").getByRole("button", { name: /^Accept/ }).click();
    const frame = await socket.waitForFrame(isAction("choose"));
    socket.ack(frame);
    await expect(panel.locator("#ex-clarify-1")).toHaveAttribute("data-s", "answered");

    await page.evaluate(() => {
      const fresh: unknown = Reflect.get(window, "freshMarker");
      if (fresh instanceof HTMLElement) document.getElementById("ex-clarify-1")?.replaceWith(fresh);
    });
    const choice = panel.locator("#ex-clarify-1");
    await expect(choice).toHaveAttribute("data-s", "stale");
    await expect(choice).toContainText("The question changed after you answered it.");
    await expect(panel.locator(".overview tbody tr").first()).toContainText("Stale");
    // Stale stays answerable.
    await expect(choice.getByRole("button", { name: "Send", exact: true })).toBeEnabled();
  });
});

// The bottom edge of the sticky header: a jump target must start below it.
async function belowHeader(page: Page, target: string): Promise<void> {
  const gap = await page.evaluate((selector) => {
    const bar = document.querySelector("header")?.getBoundingClientRect().bottom ?? 0;
    return (document.querySelector(selector)?.getBoundingClientRect().top ?? -1) - bar;
  }, target);
  expect(gap).toBeGreaterThanOrEqual(-1);
}

test.describe("record navigation", () => {
  test("overview-jump: a row link focuses the explorer, g d the overview heading, j and k step the rows", async ({ page }) => {
    await page.goto("/gallery");
    const panel = page.locator(PANEL);
    await panel.locator('.overview a[href="#ex-clarify-1"]').click();
    await expect(panel.locator("#ex-clarify-1 fieldset")).toBeFocused();
    await belowHeader(page, "#ex-clarify-1 fieldset");

    await page.keyboard.press("g");
    await page.keyboard.press("d");
    await expect(panel.locator("#ex-clarify-decisions-h")).toBeFocused();
    await belowHeader(page, "#ex-clarify-decisions-h");

    const links = panel.locator(".overview tbody th a");
    await page.keyboard.press("j");
    await expect(links.nth(0)).toBeFocused();
    await page.keyboard.press("j");
    await expect(links.nth(1)).toBeFocused();
    await page.keyboard.press("j");
    await expect(links.nth(1)).toBeFocused();
    await page.keyboard.press("k");
    await expect(links.nth(0)).toBeFocused();
  });

  test("contract-fragment: a fragment naming a contract opens its group and focuses the card", async ({ page }) => {
    await page.goto("/gallery#ex-nav-c-3");
    const group = page.locator("#ex-nav-record details.group").nth(1);
    await expect(group).toHaveAttribute("open", "");
    await expect(page.locator("#ex-nav-c-3")).toBeFocused();
    await expect(page.locator("hex-status")).toHaveText("Beta group opened.");
    await belowHeader(page, "#ex-nav-c-3");
    await expect(page.locator("#ex-nav-record details.group").first()).not.toHaveAttribute("open", "");

    await page.evaluate(() => {
      location.hash = "#ex-nav-c-1";
    });
    await expect(page.locator("#ex-nav-record details.group").first()).toHaveAttribute("open", "");
    await expect(page.locator("#ex-nav-c-1")).toBeFocused();
    await expect(page.locator("hex-status")).toHaveText("Alpha group opened.");
  });

  test("scenario-fold-open-by-link: a fragment naming a folded scenario opens the fold", async ({ page }) => {
    await page.goto("/gallery#ex-nav-s-13");
    await expect(page.locator("#ex-nav-record .scenarios details")).toHaveAttribute("open", "");
    await expect(page.locator("#ex-nav-s-13")).toBeFocused();
    await expect(page.locator("hex-status")).toHaveText("Scenarios opened.");
  });

  test("Open all groups opens every contract group", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("#ex-nav-record").getByRole("button", { name: "Open all groups" }).click();
    await expect(page.locator("#ex-nav-record details.group[open]")).toHaveCount(2);
    await expect(page.locator("hex-status")).toHaveText("All groups opened.");
  });

  test("slot-keys: ] and [ step the slot headings, Alt does nothing", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("#ex-nav-context").evaluate((heading) => {
      heading.setAttribute("tabindex", "-1");
      heading.focus();
    });
    await page.keyboard.press("]");
    await expect(page.locator("#ex-nav-contracts")).toBeFocused();
    await page.keyboard.press("]");
    await expect(page.locator("#ex-nav-scenarios")).toBeFocused();
    await page.keyboard.press("Alt+]");
    await expect(page.locator("#ex-nav-scenarios")).toBeFocused();
    await page.keyboard.press("[");
    await expect(page.locator("#ex-nav-contracts")).toBeFocused();
    await page.keyboard.press("[");
    await page.keyboard.press("[");
    await expect(page.locator("#ex-nav-context")).toBeFocused();
  });

  test("palette-record-group: the record's parts come first and a pick opens its group", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("body").click({ position: { x: 1, y: 1 } });
    await page.keyboard.press("Control+K");
    const options = page.locator("hex-palette [role=option]");
    await expect(options.first()).toContainText("Context");
    await expect(options.first()).toContainText("In this record");
    await page.keyboard.type("third");
    await expect(options.first()).toContainText("C-3 Third rule");
    await page.keyboard.press("Enter");
    await expect(page.locator("#ex-nav-record details.group").nth(1)).toHaveAttribute("open", "");
    await expect(page.locator("#ex-nav-c-3")).toBeFocused();
    await expect(page.locator("hex-status")).toHaveText("Beta group opened.");
  });

  test("the Contents button opens the palette on the record's parts only", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("#ex-nav-record").getByRole("button", { name: "Contents", exact: true }).click();
    const options = page.locator("hex-palette [role=option]");
    await expect(options.first()).toContainText("Context");
    const total = await options.count();
    await expect(page.locator("hex-palette [role=option]", { hasText: "In this record" })).toHaveCount(total);
    await expect(page.locator("hex-palette [role=option]", { hasText: "Command" })).toHaveCount(0);
  });
});

const EXAMPLE = "#ex-adr";

interface Stop {
  readonly name: string;
  readonly top: number;
  readonly bottom: number;
  readonly head: number;
  readonly bar: number;
}

// Tab through `scope` from its first link; each stop is recorded with where it sits between the app header and the status bar.
async function walk(page: Page, scope: string): Promise<Stop[]> {
  await page.locator(`${scope} a[href]`).first().focus();
  const stops: Stop[] = [];
  for (let step = 0; step < 150; step++) {
    const at = await page.evaluate((root) => {
      const el = document.activeElement;
      if (!(el instanceof HTMLElement) || el.closest(root) === null) return null;
      const box = el.getBoundingClientRect();
      return {
        top: box.top,
        bottom: box.bottom,
        head: document.querySelector("header")?.getBoundingClientRect().bottom ?? 0,
        bar: document.querySelector("footer.bar")?.getBoundingClientRect().top ?? innerHeight,
      };
    }, scope);
    if (at === null) break;
    const snapshot = await page.locator(":focus").ariaSnapshot();
    stops.push({ name: snapshot.split("\n")[0] ?? "", ...at });
    await page.keyboard.press("Tab");
  }
  return stops;
}

test.describe("ADR page, one column", () => {
  test("measure-74ch: prose stops at 74ch, tables take the page width", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto("/gallery");
    const measure = await page.evaluate((root) => {
      const page = document.querySelector(root);
      if (page === null) throw new Error("no example page");
      const ch = (el: Element): number => {
        const probe = document.createElement("span");
        probe.style.cssText = "display:block;width:74ch;height:0;visibility:hidden";
        el.append(probe);
        const width = probe.getBoundingClientRect().width;
        probe.remove();
        return width;
      };
      const prose = [...page.querySelectorAll(":scope > p, :scope > ul > li")].map((el) => ({
        text: el.textContent.slice(0, 24),
        width: el.getBoundingClientRect().width,
        limit: ch(el),
      }));
      const table = page.querySelector(":scope > table");
      return { prose, table: table?.getBoundingClientRect().width ?? 0, page: page.getBoundingClientRect().width };
    }, EXAMPLE);
    expect(measure.prose.length).toBeGreaterThan(0);
    for (const item of measure.prose) expect(item.width, item.text).toBeLessThanOrEqual(item.limit + 1);
    expect(measure.table, "the sub-choices table").toBeGreaterThan(measure.page * 0.9);
  });

  test("tab-walk-names: every stop in the page has an accessible name", async ({ page }) => {
    await page.goto("/gallery");
    const stops = await walk(page, EXAMPLE);
    expect(stops.length, "stops in the example page").toBeGreaterThan(10);
    // A name shows as `role "name"` (quoted by YAML when it holds a colon) or, for a summary, as `text: "name"`.
    expect(stops.filter((stop) => !/^- ('?\w+ "[^"]+"|text: ")/.test(stop.name)).map((stop) => stop.name)).toEqual([]);
  });

  test("focus-not-obscured: every stop sits between the app header and the status bar", async ({ page }) => {
    await page.goto("/gallery");
    const stops = await walk(page, EXAMPLE);
    expect(stops.length).toBeGreaterThan(10);
    const hidden = stops.filter((stop) => stop.top < stop.head - 1 || stop.bottom > stop.bar + 1);
    expect(hidden.map((stop) => stop.name)).toEqual([]);
  });

  test("forced-colours-selected-row: a picked option keeps an outline when shadows are dropped", async ({ page }, info) => {
    test.skip(info.project.name !== "forced-colors", "forced colours only");
    await page.goto("/gallery");
    const option = page.locator("#ex-adr-rung-1");
    await option.locator("input").check();
    const outline = await option.evaluate((el) => {
      const style = getComputedStyle(el);
      return { style: style.outlineStyle, width: parseFloat(style.outlineWidth) };
    });
    expect(outline.style).not.toBe("none");
    expect(outline.width).toBeGreaterThan(0);
  });

  test("the placeholder of a missing slot says Not filled and offers the agent button", async ({ page }) => {
    await page.goto("/gallery");
    const placeholder = page.locator("#ex-adr-slot-validation");
    await expect(placeholder).toContainText("Not filled");
    await expect(placeholder.getByRole("button", { name: "Ask the agent to fill" })).toBeVisible();
    const border = await placeholder.evaluate((el) => getComputedStyle(el).borderTopStyle);
    expect(border).toBe("dashed");
  });
});

const T10_ADR = join(FIXTURE_DIR, "..", "t10", "adr");
const EXAMPLE_PATH = ".agents/adrs/adr_9001_example.md";
const LONG_PATH = ".agents/adrs/adr_9002_long.md";
const LEGACY_PATH = ".agents/adrs/adr_9003_legacy.md";
const LEGACY = `# ADR: Which wake rung does the console use

## Metadata

**Status:** Accepted
**Date:** 2026-01-02
**Deciders:** the owner

## Context

The console cannot wake an idle session today. Probe P-2 woke 10 of 10 runs.

## Decision Drivers

- Wakes an idle session on this client today.

## Considered Options

- Wait call: the model holds one wait call open.
- Stop hook: a Stop hook wakes the session.

## Decision Outcome

**Chosen Option:** Wait call

**Rationale:** It is the only rung with a passing probe.

### Consequences

**Positive:** v1 ships on Linux now.

## Changelog

| Date | Author | Change |
|---|---|---|
| 2026-01-02 | the owner | Created |
`;

served.describe("served ADR records", () => {
  served.beforeEach(({ hex }) => {
    hex.editRecord(EXAMPLE_PATH, readFileSync(join(T10_ADR, "example-adr.md"), "utf8"));
    hex.editRecord(LONG_PATH, readFileSync(join(T10_ADR, "adr_long.md"), "utf8"));
    hex.editRecord(LEGACY_PATH, LEGACY);
  });

  for (const [name, path] of [
    ["the example ADR page", EXAMPLE_PATH],
    ["adr_long", LONG_PATH],
  ] as const) {
    for (const width of [320, 1920]) {
      served(`adr-reflow: ${name} at ${String(width)} px has no page-level horizontal scroll`, async ({ hex, page }) => {
        served.setTimeout(120_000);
        await page.setViewportSize({ width, height: 900 });
        await hex.open(page, `/r/${path}`);
        const { spill, wide } = await page.evaluate(() => {
          const root = document.documentElement;
          // Names what pushes the page wide: boxes past the right edge that no scroll region contains.
          const scrolls = (el: Element): boolean => {
            for (let up = el.parentElement; up !== null && up !== document.body; up = up.parentElement) {
              if (getComputedStyle(up).overflowX !== "visible") return true;
            }
            return false;
          };
          const wide = [...document.body.querySelectorAll("*")]
            .filter((el) => el.getBoundingClientRect().right > root.clientWidth + 1 && !scrolls(el))
            .slice(0, 6)
            .map((el) => `${el.tagName.toLowerCase()}${el.id === "" ? "" : `#${el.id}`}.${el.className} in ${el.closest("[id]")?.id ?? "-"} ${el.textContent.slice(0, 30)}`);
          return { spill: root.scrollWidth - root.clientWidth, wide };
        });
        expect(spill, `horizontal overflow in px, from ${wide.join(" | ")}`).toBeLessThanOrEqual(0);
      });
    }
  }

  const SCHEMES = ["light", "dark"] as const;
  async function axeBothSchemes(page: Page): Promise<void> {
    // The whole page in one viewport: a line scrolled under the fixed bars is reported incomplete.
    // Text clipped by a code region's edge is reported as obscured: show each region whole and wrap its lines. Nothing is excluded.
    await page.evaluate(() => {
      for (const el of document.querySelectorAll<HTMLElement>(".scroll, .pv, .diff-body")) el.style.maxHeight = "none";
      for (const el of document.querySelectorAll<HTMLElement>(".scroll pre, .diff-body pre")) {
        el.style.whiteSpace = "pre-wrap";
        el.style.width = "auto";
        el.style.overflowWrap = "anywhere";
      }
    });
    const height = await page.evaluate(() => document.documentElement.scrollHeight);
    await page.setViewportSize({ width: 1280, height: Math.min(height, 16000) });
    for (const scheme of SCHEMES) {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      // A colour transition still running at the scheme switch reads as a 1:1 contrast.
      await page.evaluate(
        () =>
          new Promise<void>((done) => {
            const timer = setTimeout(done, 1500);
            void Promise.allSettled(document.getAnimations().map((animation) => animation.finished)).then(() => {
              clearTimeout(timer);
              done();
            });
          }),
      );
      await expectAxeClean(page, "html");
    }
  }

  served("axe: the example ADR page, both schemes", async ({ hex, page }) => {
    served.setTimeout(120_000);
    await hex.open(page, `/r/${EXAMPLE_PATH}`);
    await axeBothSchemes(page);
  });

  served("axe: adr_long with its groups closed and then open, both schemes", async ({ hex, page }) => {
    served.setTimeout(240_000);
    await hex.open(page, `/r/${LONG_PATH}`);
    await expect(page.locator("details.group[open]")).toHaveCount(0);
    await axeBothSchemes(page);
    await page.getByRole("button", { name: "Open all groups" }).click();
    await expect(page.locator("details.group:not([open])")).toHaveCount(0);
    await axeBothSchemes(page);
  });

  served("axe: a legacy record, both schemes", async ({ hex, page }) => {
    await hex.open(page, `/r/${LEGACY_PATH}`);
    await axeBothSchemes(page);
  });

  served("slot-placeholder-legacy: a legacy record shows the empty marks in the ruler and no placeholder", async ({ hex, page }) => {
    await hex.open(page, `/r/${LEGACY_PATH}`);
    await expect(page.locator(".slot-ph")).toHaveCount(0);
    const missing = page.locator("nav.slots li", { hasText: "Validation" });
    await expect(missing).toContainText("○");
    await expect(missing.locator("a")).toHaveCount(0);
    await expect(page.locator("nav.slots li", { hasText: "Context" })).toContainText("✓");
  });

  served("S-3448: a fragment naming a contract of adr_long opens its group and focuses the card below the header", async ({ hex, page }) => {
    served.setTimeout(120_000);
    await hex.open(page, `/r/${LONG_PATH}#c-3420`);
    const card = page.locator("#c-3420");
    await expect(card).toBeFocused();
    await expect(page.locator("details.group[open]").filter({ has: card })).toHaveCount(1);
    await expect(page.locator("hex-status")).toHaveText(/ opened\.$/);
    const gap = await page.evaluate(() => {
      const bar = document.querySelector("header")?.getBoundingClientRect().bottom ?? 0;
      return (document.querySelector("#c-3420")?.getBoundingClientRect().top ?? -1) - bar;
    });
    expect(gap).toBeGreaterThanOrEqual(-1);
  });

  served("S-3445: a row of the overview focuses the explorer, g d returns to the overview heading, on both records", async ({ hex, page }) => {
    served.setTimeout(120_000);
    await hex.open(page, `/r/${EXAMPLE_PATH}`);
    await page.locator("#decisions tbody th a").first().click();
    await expect(page.locator("#x-idle-rung fieldset")).toBeFocused();
    await page.keyboard.press("g");
    await page.keyboard.press("d");
    await expect(page.locator("#decisions-h")).toBeFocused();
    await hex.open(page, `/r/${LONG_PATH}`);
    await page.locator("body").click({ position: { x: 1, y: 1 } });
    await page.keyboard.press("g");
    await page.keyboard.press("d");
    await expect(page.locator("#decisions-h")).toBeFocused();
    const gap = await page.evaluate(() => {
      const bar = document.querySelector("header")?.getBoundingClientRect().bottom ?? 0;
      return (document.querySelector("#decisions-h")?.getBoundingClientRect().top ?? -1) - bar;
    });
    expect(gap).toBeGreaterThanOrEqual(-1);
  });
});
