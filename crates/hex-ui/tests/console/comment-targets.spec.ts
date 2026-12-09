// Nothing in comment mode offers a comment the composer then refuses: every target a page carries either opens a
// composer whose send is accepted, or does not open one at all.

import type { Page } from "@playwright/test";
import { FIXTURE_T10_DIR, startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";
import { expect, test as base } from "./fixtures.ts";
import { ackOf, idOf, lastSent, watch } from "./wire.ts";
import type { Wire } from "./wire.ts";
import { settle } from "../../e2e/fixtures.ts";

const test = base.extend<{ hex: Console }>({
  hex: async ({}, use) => {
    const hex = await startConsole([], {}, { fixtureDir: FIXTURE_T10_DIR, graph: true });
    try {
      await use(hex);
    } finally {
      await hex.stop();
    }
  },
});

const SHEET = "hex-composer:not([data-thread]) form";
const REFUSED = "This part cannot take a comment";
// What the cursor can reach: the browser's own reading of the server's targets, in document order.
const RAW = "main :is([data-c],[data-c-for]):not([data-c-skip] *):not([hidden] *)";

async function bound(hex: Console, page: Page, path: string): Promise<Wire> {
  const wire = await watch(page);
  expect((await hex.ingest("SessionStart")).isError).toBe(false);
  await hex.open(page, path);
  await settle(page, () => document.querySelector("hex-shell")?.getAttribute("data-conn") === "open");
  await page.keyboard.press("c");
  await expect(page.locator("body")).toHaveClass(/commenting/);
  return wire;
}

const count = (page: Page): Promise<number> =>
  page.evaluate((selector) => [...document.querySelectorAll<HTMLElement>(selector)].filter((el) => el.checkVisibility()).length, RAW);

/** Clicks target `at`; resolves to what the composer did: no sheet, a refusal, or a sent comment. */
async function tryTarget(page: Page, wire: Wire, at: number): Promise<string> {
  const label = await page.evaluate(
    ([selector, index]) => {
      const el = [...document.querySelectorAll<HTMLElement>(selector as string)].filter((e) => e.checkVisibility())[index as number];
      if (el === undefined) return "";
      const named = `${el.localName}#${el.id}[${el.getAttribute("data-c") ?? el.getAttribute("data-c-for") ?? ""}]`;
      el.click();
      return named;
    },
    [RAW, at],
  );
  const sheet = page.locator(SHEET);
  await page.waitForTimeout(40);
  if (!(await sheet.isVisible())) return "closed";
  const creates = (): number => wire.sent.filter(({ frame }) => frame["type"] === "comment.create").length;
  const before = creates();
  await sheet.locator("textarea").fill(`probe ${label}`);
  await page.keyboard.press("Control+Enter");
  const notice = sheet.locator('[data-field="notice"]');
  await expect.poll(async () => (await notice.isVisible()) || creates() > before).toBe(true);
  if (await notice.isVisible()) {
    expect(await notice.textContent(), `${label}: the composer's notice`).toContain(REFUSED);
    await page.keyboard.press("Escape");
    return `refused ${label}`;
  }
  const sent = lastSent(wire, "comment.create");
  await expect.poll(() => ackOf(wire, idOf(sent))?.["ok"], { message: `${label}: the server's answer` }).toBe(true);
  await expect(sheet).toBeHidden();
  return "sent";
}

for (const [name, path, record] of [
  ["an ADR", "/r/.agents/adrs/adr_0100_idle_wake_rung.md", true],
  ["a plan", "/r/.agents/plans/plan_adr_0100_idle_rung.md", true],
  ["a plan's review", "/r/.agents/plans/plan_adr_0100_idle_rung.md/review", true],
  ["the records table", "/records?status=open", true],
  ["Home", "/", false],
  ["the inbox", "/inbox", false],
  ["the activity page", "/activity", false],
] as const) {
  test(`every target comment mode offers on ${name} takes a comment`, async ({ hex, page }) => {
    test.setTimeout(240_000);
    const wire = await bound(hex, page, path);
    const total = await count(page);
    const seen: string[] = [];
    for (let at = 0; at < total; at += 1) seen.push(await tryTarget(page, wire, at));
    expect(seen.filter((outcome) => outcome.startsWith("refused")), "targets the composer refused").toEqual([]);
    if (!record) expect(seen.filter((outcome) => outcome === "sent"), "targets outside a record").toEqual([]);
    else expect(seen, "a record page offers something").toContain("sent");
  });
}

test("the title of a record takes a comment on the record as a whole", async ({ hex, page }) => {
  const wire = await bound(hex, page, "/r/.agents/adrs/adr_0100_idle_wake_rung.md");
  await page.locator("#record-top").click();
  await page.locator(`${SHEET} textarea`).fill("About the whole record");
  await page.keyboard.press("Control+Enter");
  await expect.poll(() => lastSent(wire, "comment.create") !== undefined).toBe(true);
  expect(lastSent(wire, "comment.create")).toMatchObject({ data: { part: "record-top", block: "record-top", rev: "" } });
  await expect.poll(() => ackOf(wire, idOf(lastSent(wire, "comment.create")))?.["ok"]).toBe(true);
});
