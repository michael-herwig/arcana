// Component set II against the real `hex` binary: the owner criteria of `adr_0034`, each as one test over
// `crates/hex/tests/fixtures/console-t10/`, in the `light` and `dark` projects of the console config.

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Locator, Page } from "@playwright/test";
import { expectAxeClean, settle } from "../../e2e/fixtures.ts";
import { FIXTURE_T10_DIR, startConsole } from "./harness.ts";
import type { Console, InboxRow } from "./harness.ts";
import { expect, test as base } from "./fixtures.ts";
import { signIn } from "./session.ts";
import type { Wire } from "./wire.ts";
import { PARAGRAPH, dataOf, framesIn, isJson, lastSent, select, watch } from "./wire.ts";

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

const ADR = "/r/.agents/adrs/adr_0100_idle_wake_rung.md";
const REVIEW = "/r/.agents/reviews/review_feat-probes-1a2b3c4d.md/review";
const FIXTURES = join(import.meta.dirname, "..", "..", "..", "hex", "tests", "fixtures");
const BLOCKS = join(FIXTURES, "t10", "blocks");
const ADR_FIXTURES = join(FIXTURES, "t10", "adr");
const SHAPES = join(FIXTURES, "adr-shapes");
const PLAN_REVIEW = "/r/.agents/plans/plan_adr_0100_idle_rung.md/review";

const EXPLORER = "#x-idle-rung";
const SHEET = "hex-composer:not([data-thread]) form";

/** Binds the session first (so "Send to" names it), opens `path` and waits for the live socket. */
async function openBound(hex: Console, page: Page, path: string): Promise<void> {
  expect((await hex.ingest("SessionStart")).isError).toBe(false);
  await hex.open(page, path);
  await settle(page, () => document.querySelector("hex-shell")?.getAttribute("data-conn") === "open");
}

/** Axe reads the colours behind every element, so the sticky bars must not cover any: the viewport is the page. */
async function axe(page: Page, scope: string): Promise<void> {
  const height = await page.evaluate(() => document.documentElement.scrollHeight);
  await page.setViewportSize({ width: 1280, height });
  await expectAxeClean(page, scope);
}

async function belowHeader(page: Page, target: string): Promise<void> {
  const gap = await page.evaluate((selector) => {
    const bar = document.querySelector("header")?.getBoundingClientRect().bottom ?? 0;
    return (document.querySelector(selector)?.getBoundingClientRect().top ?? -1) - bar;
  }, target);
  expect(gap, `${target} sits below the sticky header`).toBeGreaterThanOrEqual(-1);
}

const panel = (group: Locator, option: string): Locator => group.locator(`.panel[data-opt="${option}"]`);

/** An ADR under `.agents/adrs/`, committed so the console serves it with the ADR view. */
function addAdr(hex: Console, name: string, text: string): string {
  hex.editRecord(`.agents/adrs/${name}`, text);
  hex.commit(`add ${name}`);
  return `/r/.agents/adrs/${name}`;
}

/** The composer sheet opens on every click in comment mode, and would cover the next target. */
const shut = (page: Page): Promise<void> =>
  page.evaluate(() => {
    document.querySelector<HTMLElement>('[data-act="comment.close"]')?.click();
  });

const frameTypes = (wire: Wire): unknown[] => wire.sent.map(({ frame }) => frame["type"]);

/** A record under `docs/`, committed so the console serves it. */
function addDoc(hex: Console, name: string, text: string): string {
  hex.editRecord(`docs/${name}`, text);
  hex.commit(`add ${name}`);
  return `/r/docs/${name}`;
}

test("the explorer answers with one key and Compare diffs a preview against the recommendation (S-3409, S-3413, S-3440, S-3441, S-3442)", async ({
  hex,
  page,
}) => {
  await openBound(hex, page, ADR);
  const group = page.locator(EXPLORER);
  // No pick on arrival: the recommended option's panel shows and the caption says so.
  await expect(group.getByRole("group", { name: "Which idle wake rung does the console use in v1?" })).toBeVisible();
  await expect(group.locator("input:checked")).toHaveCount(0);
  await expect(group.locator(".cap")).toHaveText("Showing the recommended option. Not picked.");
  await expect(panel(group, "i2")).not.toHaveAttribute("hidden", /.*/);
  await expect(panel(group, "i3")).toHaveAttribute("hidden", "until-found");
  // Three option cards, and each preview sits in a named region of its panel, outside the label.
  await expect(group.locator("hex-option")).toHaveCount(3);
  await expect(group.locator("hex-option label .pv")).toHaveCount(0);
  await expect(panel(group, "i2").getByRole("region", { name: "Preview of I2 wait call" })).toBeVisible();

  // Compare, then the key: v opens the facet table and the preview diff against the recommendation.
  await group.getByRole("radio").first().focus();
  await page.keyboard.press("3");
  // settle, not expect: a retried web-first wait before axe crashes Firefox's content process.
  await settle(page, () => document.querySelectorAll<HTMLInputElement>("#x-idle-rung input[type=radio]")[2]?.checked === true);
  await page.keyboard.press("v");
  await settle(page, () => document.activeElement?.id === "cmp-x-idle-rung");
  await settle(
    page,
    () =>
      document.getElementById("cmp-x-idle-rung")?.textContent.replace(/\s+/g, " ").trim() ===
      "Comparing I3 messaging socket with I2 wait call (recommended)",
  );
  // The status names how many rows differ.
  await settle(page, () => /Comparing .* \d+ of \d+ rows differ/.test(document.querySelector("hex-status")?.textContent ?? ""));
  await settle(page, () => (document.querySelector('#x-idle-rung [role=region][aria-label="Option facets"]')?.getClientRects().length ?? 0) > 0);
  await settle(page, () => (document.querySelector("#x-idle-rung .cmp-diff")?.getClientRects().length ?? 0) > 0);
  await settle(
    page,
    () =>
      [...document.querySelectorAll("#x-idle-rung .cmp-diff figcaption")].map((c) => c.textContent.trim()).join("|") ===
      "I2 wait call|I3 messaging socket",
  );
  await page.keyboard.press("Escape");
  await settle(
    page,
    () => document.activeElement?.tagName === "BUTTON" && document.activeElement.textContent.trim() === "Compare",
  );
  await settle(page, () => document.querySelectorAll("#x-idle-rung .cmp").length === 0);

  // 3 then Enter: one `choose` frame reaches the session, and the list turns into view-only tabs on the pick.
  await group.getByRole("radio").nth(2).focus();
  await page.keyboard.press("Enter");
  await settle(page, () => document.querySelector("#x-idle-rung")?.getAttribute("data-s") === "answered");
  await settle(page, () => document.querySelectorAll("#x-idle-rung [role=tablist]:not([hidden]) [role=tab]").length === 3);
  await settle(
    page,
    () => document.querySelectorAll("#x-idle-rung [role=tablist]:not([hidden]) [role=tab]")[2]?.getAttribute("aria-selected") === "true",
  );
  await settle(
    page,
    () => document.activeElement === document.querySelectorAll("#x-idle-rung [role=tablist]:not([hidden]) [role=tab]")[2],
  );
  await settle(page, () => [...document.querySelectorAll("#x-idle-rung input[type=radio]")].every((r) => r.getClientRects().length === 0));
  await settle(page, () => document.querySelector("#x-idle-rung .answer")?.textContent.includes("Answered: I3 messaging socket") === true);
  const frames = framesIn((await hex.ingest("PostToolBatch")).body);
  expect(frames, "frames handed to the session").toHaveLength(1);
  expect(frames[0]?.text).toContain("i3");
  await axe(page, "#main");
});

test("a compare view=diff shows the changed line of two fences (S-3440)", async ({ hex, page }) => {
  const path = addDoc(hex, "compare.md", readFileSync(join(BLOCKS, "compare-diff.md"), "utf8"));
  await hex.open(page, path);
  const diff = page.locator("hex-compare[view=diff]");
  await expect(diff.locator("figcaption")).toHaveText("Lines changed versus before: 1");
  await expect(diff.locator("del")).toContainText("8080");
  await expect(diff.locator("ins")).toContainText("9090");
  await axe(page, "#main");
});

test("the decisions overview jumps to the explorer and back with g d (S-3444, S-3445)", async ({ hex, page }) => {
  await hex.open(page, ADR);
  await settle(page, () => document.querySelector("hex-shell")?.getAttribute("data-conn") === "open");
  const overview = page.locator("#decisions");
  await expect(overview.locator("#decisions-h")).toHaveText("Decisions in this record");
  await expect(overview.locator("tbody tr")).toHaveCount(6);
  await overview.locator('a[href="#x-idle-rung"]').click();
  await expect(page.locator(`${EXPLORER} fieldset`)).toBeFocused();
  await belowHeader(page, `${EXPLORER} fieldset`);
  await page.keyboard.press("g");
  await page.keyboard.press("d");
  await expect(overview.locator("#decisions-h")).toBeFocused();
  await belowHeader(page, "#decisions-h");
  await axe(page, "#decisions");
});

test("a formats fence switches its source to a derived TOML panel (S-3416)", async ({ hex, page }) => {
  const path = addDoc(hex, "formats.md", readFileSync(join(BLOCKS, "formats-fence.md"), "utf8"));
  await hex.open(page, path);
  const formats = page.locator("hex-formats");
  const tabs = formats.getByRole("tab");
  await expect(tabs).toHaveText(["TOML", "JSON"]);
  await expect(formats.getByRole("tabpanel", { name: "TOML" })).toBeVisible();
  await expect(formats.locator(".fmt-mark").first()).toHaveText("source");
  await tabs.nth(1).click();
  await expect(formats.getByRole("tabpanel", { name: "JSON" })).toBeVisible();
  await expect(formats.getByRole("tabpanel", { name: "JSON" }).locator(".fmt-mark")).toHaveText("derived from TOML");
  await expect(formats.getByRole("tabpanel", { name: "JSON" })).toContainText('"port": 8080');
  await expect(formats.getByRole("tabpanel", { name: "TOML" })).toBeHidden();
  await axe(page, "#main");
});

test("the example ADR renders header, outcome, options, matrix, ledger and contract cards with no hint (S-3419, C-3440)", async ({
  hex,
  page,
}) => {
  await hex.open(page, ADR);
  await settle(page, () => document.querySelector("hex-shell")?.getAttribute("data-conn") === "open");
  await expect(page.locator("hex-record-header h1")).toHaveText("ADR: idle wake rung for the console");
  await expect(page.locator("#decisions-h")).toHaveText("Decisions in this record");
  await expect(page.locator("#x-idle-rung")).toBeVisible();
  await expect(page.locator("#x-fallback")).toBeVisible();
  await expect(page.locator("#x-idle-matrix")).toBeVisible();
  await expect(page.locator("#x-idle-matrix tbody tr")).toHaveCount(4);
  await expect(page.locator("hex-interface-change#x-ic-pair-null-origin, hex-interface-change#x-ic-idle-rung")).toBeVisible();
  await expect(page.locator("hex-not-verified")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Sub-choices" })).toBeVisible();
  // No hint, no error card, no unrendered directive fence.
  await expect(page.locator("hex-error, .hint-card, [data-hint]")).toHaveCount(0);
  await expect(page.locator("main")).not.toContainText(":::");
  await axe(page, "#main");
});

/** First load of `path` as served, within the limits on compressed bytes, requests and origins. */
async function expectWithinWeight(hex: Console, page: Page, path: string): Promise<void> {
  const KB = 1024;
  await signIn(hex, page.context());
  const transfers: Array<Promise<{ kind: string; bytes: number }>> = [];
  const requests: string[] = [];
  page.on("request", (request) => {
    requests.push(request.url());
  });
  page.on("response", (response) => {
    transfers.push(
      (async () => {
        await response.finished();
        const { responseBodySize } = await response.request().sizes();
        const url = new URL(response.url());
        const kind = response.request().resourceType() === "document" ? "html" : /\.m?js$/.test(url.pathname) ? "js" : /\.css$/.test(url.pathname) ? "css" : "other";
        return { kind, bytes: responseBodySize };
      })(),
    );
  });
  await page.goto(`${hex.origin}${path}`, { waitUntil: "networkidle" });
  const seen = await Promise.all(transfers);
  const sum = (kind: string): number => seen.filter((t) => t.kind === kind).reduce((total, t) => total + t.bytes, 0);
  const line = `${path}: js ${String(sum("js"))} B, css ${String(sum("css"))} B, html ${String(sum("html"))} B; ${String(requests.length)} requests`;
  test.info().annotations.push({ type: "t10-weight", description: line });
  expect(sum("html"), line).toBeLessThanOrEqual(100 * KB);
  expect(sum("js"), line).toBeLessThanOrEqual(64 * KB);
  expect(sum("css"), line).toBeLessThanOrEqual(20 * KB);
  expect(requests.filter((url) => /^https?:/.test(url)).length, line).toBeLessThanOrEqual(8);
  expect(requests.filter((url) => /^https?:/.test(url) && !url.startsWith(hex.origin)), "off-origin requests").toEqual([]);
}

test("the largest ADR fixture, adr_long, loads within the page-weight budget and marks every block (C-3493, C-3099)", async ({ hex, page }) => {
  const path = addDoc(hex, "adr_long.md", readFileSync(join(ADR_FIXTURES, "adr_long.md"), "utf8"));
  await expectWithinWeight(hex, page, path);
  await expect(page.locator("hex-record-header h1")).toContainText("hex console component set II");
  // A thematic break has no content to comment on, so it is the one block without a target.
  expect(await page.locator("[data-block]:not([data-c]):not([data-proj=\"skip\"]):not(hr)").count(), "blocks without data-c").toBe(0);
  expect(await page.locator("#decisions tbody tr[data-c-for]").count(), "overview rows with data-c-for").toBeGreaterThan(0);
});

test("the example ADR page loads within the page-weight budget and carries data-c on its parts (C-3099, C-3493)", async ({
  hex,
  page,
}) => {
  await expectWithinWeight(hex, page, ADR);
  // Every part a comment can target carries `data-c`: the options, matrix rows, code lines and overview rows.
  for (const selector of [
    '.panel[data-opt][data-c]',
    '#x-idle-matrix tbody tr[data-c]',
    '#decisions tbody tr[data-c-for]',
    '.code .l[data-c]',
    'hex-interface-change[data-c]',
  ]) {
    expect(await page.locator(selector).count(), selector).toBeGreaterThan(0);
  }
  expect(await page.locator('[data-block]:not([data-c]):not([data-proj="skip"])').count(), "blocks without data-c").toBe(0);
});

test("a code block highlights, comments on a line range and copies commands only (S-3404, S-3405)", async ({ hex, page, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const path = addDoc(
    hex,
    "code.md",
    [
      "# Code",
      "",
      "```console {exit=0}",
      "$ hex lint a.md",
      "ok",
      "$ hex status",
      "ok",
      "```",
      "",
      "```toml {#cfg hl=2}",
      "[console]",
      "port = 8080",
      'host = "localhost"',
      "```",
      "",
    ].join("\n"),
  );
  await openBound(hex, page, path);
  const wire = await watch(page);
  await page.reload();
  await settle(page, () => document.querySelector("hex-shell")?.getAttribute("data-conn") === "open");
  // Highlight: the line carries the word and a second cue.
  const hl = page.locator("#x-cfg .l.hl");
  await expect(hl).toHaveCount(1);
  await expect(hl.locator(".sr-only")).toHaveText("Highlighted: ");
  // Copy gives the commands only and says what it removed.
  const block = page.locator("figure.code").first();
  await block.getByRole("button", { name: "Copy" }).click();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("hex lint a.md\nhex status\n");
  // A range comment names its lines.
  await page.locator("#x-cfg").getByRole("button", { name: "Comment on this code" }).click();
  await expect(page.getByLabel("Line or range")).toBeVisible();
  await page.getByLabel("Line or range").fill("2-3");
  await page.locator(`${SHEET} textarea`).fill("Why these two");
  await page.keyboard.press("Control+Enter");
  await expect.poll(() => lastSent(wire, "comment.create") !== undefined).toBe(true);
  const sent = dataOf(lastSent(wire, "comment.create") ?? {});
  expect(sent).toMatchObject({ exact: 'port = 8080\nhost = "localhost"\n' });
  await expect(page.locator(`${SHEET} [data-field="notice"]`), "the composer's notice").toBeHidden();
  await expect(page.locator(SHEET)).toBeHidden();
  await axe(page, "#main");
});

test("records overview filters by link and opens a pipeline trace (S-3421, S-3422)", async ({ hex, page, browser }) => {
  await hex.open(page, "/records?status=open");
  await expect(page.locator("hex-records")).toHaveAttribute("data-count", "Showing 9 of 9");
  await axe(page, "#main");
  // j and k move between rows.
  const rows = page.locator(".rec-row");
  await rows.first().locator("a").first().focus();
  await page.keyboard.press("j");
  await expect(rows.nth(1).locator("a").first()).toBeFocused();
  await page.keyboard.press("k");
  await expect(rows.first().locator("a").first()).toBeFocused();
  // l follows the trace of a pipeline cell.
  const trace = page.locator("a[data-trace]").first();
  await trace.focus();
  await page.keyboard.press("l");
  await expect(page.locator(".rec-trace:target, .rec-trace:visible").first()).toBeVisible();
  await expect(page.locator(".rec-trace:visible").first()).toContainText("Pipeline");
  await axe(page, "#main");

  // Script off: the filter is a link, and the list follows it.
  const bare = await browser.newContext({ javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await bare.newPage();
  await plain.goto(`${hex.origin}/records?status=open`);
  await plain.getByRole("link", { name: "ADRs", exact: true }).click();
  await expect(plain).toHaveURL(/\/records\?kinds=adr/);
  await expect(plain.getByRole("link", { name: "ADRs", exact: true })).toHaveAttribute("aria-current", "true");
  await expect(plain.locator(".rec-row")).not.toHaveCount(0);
  await expect(plain.locator(".rec-kind", { hasText: "plan" })).toHaveCount(0);
  await bare.close();
});

test("the review route shows interface changes, confidence and not verified (S-3423b, S-3430)", async ({ hex, page }) => {
  await hex.open(page, REVIEW);
  await expect(page.locator("h1")).toContainText("Black-box review");
  await expect(page.locator("hex-interface-change")).toHaveCount(1);
  await expect(page.locator("hex-interface-change")).toContainText("breaking");
  const grid = page.locator("#review-grid");
  await expect(grid.locator("tbody tr")).toHaveCount(1);
  await expect(grid).not.toContainText(/%|score|total/i);
  await expect(page.locator("main hex-pill", { hasText: "1 not verified" })).toBeVisible();
  await expect(page.locator("hex-not-verified")).toContainText("planned, not written");
  await axe(page, "#main");
});

test("comment mode: c turns it on, arrows move the cursor, a click on a radio sends nothing and opens the composer sheet", async ({
  hex,
  page,
}) => {
  await openBound(hex, page, ADR);
  const wire = await watch(page);
  await page.reload();
  await settle(page, () => document.querySelector("hex-shell")?.getAttribute("data-conn") === "open");
  const group = page.locator(EXPLORER);
  await group.getByRole("radio").first().focus();
  await page.keyboard.press("c");
  await expect(page.locator("body")).toHaveClass(/commenting/);
  await expect(page.locator("header [data-act='comment.mode']")).toHaveAttribute("aria-pressed", "true");
  const where = page.locator("#cm-pos");
  const first = (await where.textContent()) ?? "";
  await page.keyboard.press("ArrowDown");
  await expect(where).not.toHaveText(first);
  expect(await page.locator(".cursor").count()).toBe(1);

  // A click on a radio is inert: nothing is picked or sent, and the composer opens on it.
  await group.getByRole("radio").nth(1).click();
  await expect(group.getByRole("radio").nth(1)).not.toBeChecked();
  const sheet = page.locator(SHEET);
  await expect(sheet).toBeVisible();
  const box = await sheet.boundingBox();
  const viewport = page.viewportSize();
  expect(box, "the composer has a box").not.toBeNull();
  expect(viewport, "a viewport").not.toBeNull();
  if (box !== null && viewport !== null) {
    expect(await sheet.evaluate((el) => getComputedStyle(el).position), "a fixed sheet").toBe("fixed");
    expect(viewport.height - (box.y + box.height), "the sheet rests just above the status bar").toBeLessThanOrEqual(48);
    expect(box.height, "never past half the viewport").toBeLessThanOrEqual(viewport.height / 2 + 1);
    expect(box.width, "the sheet spans the column").toBeGreaterThan(viewport.width * 0.5);
  }
  // "Send to" names this session, and no other while the page is not under the gate.
  const to = sheet.getByLabel("Send to");
  await expect(to.locator("option:checked")).toContainText("This session");
  await expect(to.locator("option")).toHaveCount(2);
  expect(wire.sent.some(({ frame }) => frame["type"] === "choose" || frame["type"] === "decision.answer")).toBe(false);
  expect(await hex.inbox(), "nothing reached the session").toEqual([]);
  await axe(page, "#main");
});

/** The envelope fields a receiver must find on every comment item. */
function expectEnvelope(row: InboxRow, path: string): Record<string, unknown> {
  const context = row.context;
  expect(context, `context of ${row.id}`).not.toBeNull();
  const envelope = context ?? {};
  expect(envelope["record"], "record").toMatchObject({ path });
  for (const field of ["trail", "element", "source", "server_state"]) {
    expect(envelope[field], field).toBeDefined();
  }
  expect(envelope["before"] !== undefined || envelope["after"] !== undefined, "neighbours").toBe(true);
  expect(row["routed_from"] ?? null, "routed_from").toBeNull();
  return envelope;
}

async function commentOn(page: Page, text: string): Promise<void> {
  const sheet = page.locator(SHEET);
  await expect(sheet).toBeVisible();
  await expect(sheet.getByLabel("Send to").locator("option:checked")).toContainText("This session");
  await sheet.locator("textarea").fill(text);
  await page.keyboard.press("Control+Enter");
  await expect(sheet.locator('[data-field="notice"]'), "the composer's notice").toBeHidden();
  await expect(sheet).toBeHidden();
}

test("a comment on an option panel and a matrix row reaches the session named in Send to with its context (S-3451, S-3455, S-3456)", async ({
  hex,
  page,
}) => {
  await openBound(hex, page, ADR);
  const group = page.locator(EXPLORER);

  // The option panel, with Compare open on a base: the page's own view travels as `seen`.
  await group.getByRole("radio").first().focus();
  await page.keyboard.press("3");
  await page.keyboard.press("v");
  await expect(group.locator(".cmp")).toBeVisible();
  await page.locator("header [data-act='comment.mode']").click();
  await group.getByRole("radio").nth(2).click();
  await commentOn(page, "Is this the right socket?");

  // A matrix row.
  await page.locator("#x-idle-matrix tbody tr[data-c='r-wake-latency'] th").click();
  await commentOn(page, "Why is latency weighted 0.15?");

  const items = await hex.inbox();
  expect(items.map((item) => item.kind)).toEqual(["comment", "comment"]);
  const [panelItem, rowItem] = items;
  if (panelItem === undefined || rowItem === undefined) throw new Error("two items expected");

  const onPanel = expectEnvelope(panelItem, ".agents/adrs/adr_0100_idle_wake_rung.md");
  expect(onPanel["element"]).toMatchObject({ kind: "option", whole: true });
  const seen = onPanel["seen"];
  expect(isJson(seen) ? Object.keys(seen) : [], "seen keys of the panel").toEqual(expect.arrayContaining(["shown", "compare", "diff_base"]));
  expect(JSON.stringify(onPanel["trail"])).toContain("x-idle-rung");

  const onRow = expectEnvelope(rowItem, ".agents/adrs/adr_0100_idle_wake_rung.md");
  expect(JSON.stringify(onRow["element"])).toContain("r-wake-latency");

  // The frame and the hook text both carry the context block's labelled lines.
  const frame = (await hex.inboxItem(panelItem.id)).frame;
  const text = await hex.hookText("PostToolBatch");
  for (const piece of [frame, text]) {
    expect(piece).toContain("context as of rev");
    expect(piece).toContain("trail:");
    expect(piece).toContain("element: option");
    expect(piece).toContain("source");
    expect(piece).toContain("state:");
    expect(piece).toContain("as seen:");
    expect(piece).toMatch(/diff_base=/);
    expect(piece).not.toContain("routed from");
  }
  expect(text).toContain("Is this the right socket?");
});

test("a record rewrite that moves a thread's anchor updates the open thread without a reload", async ({ hex, page }) => {
  const path = addDoc(hex, "anchor.md", `# Anchor\n\n${PARAGRAPH}\n`);
  await openBound(hex, page, path);
  const wire = await watch(page);
  await page.reload();
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  await select(page, "#record p[data-block]", "any words");
  await page.keyboard.press("c");
  await commentOn(page, "Which words?");
  const thread = page.locator("#comments hex-thread").first();
  await expect(thread).toHaveAttribute("data-anchor", "anchored");

  hex.editRecord("docs/anchor.md", "# Anchor\n\nA totally different sentence now.\n");
  await expect(page.locator("#record p[data-block]")).toContainText("totally different");
  await expect
    .poll(() => wire.received.some(({ frame }) => frame["type"] === "thread.state" && dataOf(frame)["anchor_state"] !== undefined), {
      message: "a thread.state with the new anchor_state arrived",
    })
    .toBe(true);
  await expect(thread, "the open page's thread shows its moved anchor").toHaveAttribute("data-anchor", "orphaned");
});

test("a comment on a records row reaches the session named in Send to with its context (S-3456)", async ({ hex, page }) => {
  expect((await hex.ingest("SessionStart")).isError).toBe(false);
  await hex.open(page, "/records?status=open");
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  await page.locator("header [data-act='comment.mode']").click();
  await page.locator("#rec-plan-plan-adr-0100-idle-rung").click();
  await commentOn(page, "Is this plan in the right group?");
  const [item] = await hex.inbox();
  expect(item?.context?.["view"]).toBe("records");
  expect(item?.["routed_from"] ?? null).toBeNull();
});

test("answering with I2 turns the list into vertical view-only tabs with I2 selected and focused (S-3441)", async ({ hex, page }) => {
  await openBound(hex, page, ADR);
  const group = page.locator(EXPLORER);
  await group.getByRole("radio").first().focus();
  await page.keyboard.press("2");
  await page.keyboard.press("Enter");
  // settle, not expect: a retried web-first wait before axe crashes Firefox's content process.
  await settle(page, () => document.querySelector("#x-idle-rung")?.getAttribute("data-s") === "answered");
  await settle(
    page,
    () => document.querySelector("#x-idle-rung [role=tablist]:not([hidden])")?.getAttribute("aria-orientation") === "vertical",
  );
  await settle(
    page,
    () => document.querySelectorAll("#x-idle-rung [role=tablist]:not([hidden]) [role=tab]")[1]?.getAttribute("aria-selected") === "true",
  );
  await settle(
    page,
    () => document.activeElement === document.querySelectorAll("#x-idle-rung [role=tablist]:not([hidden]) [role=tab]")[1],
  );
  await settle(
    page,
    () => document.querySelectorAll("#x-idle-rung [role=tablist]:not([hidden]) [role=tab]")[1]?.textContent.includes("I2 wait call") === true,
  );
  await settle(
    page,
    () => document.querySelector("hex-status")?.textContent.includes("Sent I2 wait call. Answered. Options are now view only.") === true,
  );
  await axe(page, "#main");
});

test("in an explorer 2 selects and sends nothing, Enter sends choose, off does nothing and the Other textarea types (S-3413)", async ({ hex, page }) => {
  const path = addAdr(hex, "adr_9100_overview_rows.md", readFileSync(join(ADR_FIXTURES, "overview-rows.md"), "utf8"));
  await openBound(hex, page, path);
  const wire = await watch(page);
  await page.reload();
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const rung = page.locator("#x-rung");
  await rung.getByRole("radio").first().focus();
  await page.keyboard.press("2");
  await expect(rung.getByRole("radio").nth(1)).toBeChecked();
  expect(frameTypes(wire), "2 selects and sends nothing").not.toContain("choose");
  const second = await rung.getByRole("radio").nth(1).getAttribute("value");
  await page.keyboard.press("Enter");
  await expect.poll(() => lastSent(wire, "choose") !== undefined).toBe(true);
  expect(dataOf(lastSent(wire, "choose") ?? {})).toMatchObject({ values: [second] });

  // The Other textarea takes the digit as text.
  const clarify = page.locator("#clarify-1");
  await clarify.getByRole("radio", { name: /Other, explain/ }).check();
  const note = clarify.locator("textarea");
  await note.focus();
  await page.keyboard.type("2");
  await expect(note).toHaveValue("2");
  await expect(clarify.getByRole("radio", { name: /Other, explain/ })).toBeChecked();
  expect(frameTypes(wire).filter((type) => type === "choose"), "the textarea sent nothing").toHaveLength(1);

  // Shortcuts off: the digit does nothing.
  await page.locator("hex-shell").evaluate((el) => {
    el.setAttribute("data-prefs", JSON.stringify({ theme: "system", shortcuts: false }));
  });
  const fallback = page.locator("#x-fallback");
  await fallback.getByRole("radio").first().focus();
  await page.keyboard.press("2");
  await expect(fallback.locator("input:checked")).toHaveCount(0);
  expect(frameTypes(wire).filter((type) => type === "choose")).toHaveLength(1);
});

test("the overview of two open choices, one open marker and nine agent defaults shows three open rows and a closed fold (S-3444)", async ({
  hex,
  page,
}) => {
  const path = addAdr(hex, "adr_9100_overview_rows.md", readFileSync(join(ADR_FIXTURES, "overview-rows.md"), "utf8"));
  await hex.open(page, path);
  const overview = page.locator("#decisions");
  await expect(overview.locator(":scope > table tbody tr")).toHaveCount(3);
  for (const target of ["#x-rung", "#x-fallback", "#clarify-1"]) {
    await expect(overview.locator(`:scope > table a[href="${target}"]`)).toHaveCount(1);
  }
  const fold = overview.locator("details");
  await expect(fold.locator("summary")).toHaveText("Decided here: 9 (agent defaults: 9)");
  await expect(fold).not.toHaveJSProperty("open", true);
  await expect(fold.locator("tbody tr")).toHaveCount(9);
  await axe(page, "#decisions");
});

test("a YAML null, an anchor and a broken TOML source each render as the formats cases say (S-3416)", async ({ hex, page }) => {
  const doc = (name: string): string => addDoc(hex, `${name}.md`, readFileSync(join(BLOCKS, `${name}.md`), "utf8"));
  const [nullPath, anchorPath, brokenPath] = [doc("formats-null"), doc("formats-anchor"), doc("formats-broken")];
  await hex.open(page, nullPath);
  const formats = page.locator("hex-formats");
  await expect(formats.getByRole("tab")).toHaveText(["YAML", "JSON", "TOML"]);
  await formats.getByRole("tab", { name: "TOML" }).click();
  const toml = formats.getByRole("tabpanel", { name: "TOML" });
  await expect(toml).toContainText("TOML has no null; null values dropped: 1");
  await expect(toml.locator(".fmt-mark")).toHaveText("derived from YAML");

  await page.goto(`${hex.origin}${anchorPath}`);
  await expect(page.locator("hex-error")).toContainText("YAML anchors and aliases are refused.");
  await page.goto(`${hex.origin}${brokenPath}`);
  await expect(page.locator("hex-error")).toContainText("The TOML source does not parse");
  await expect(page.locator("figure.code")).toContainText("port = = 8080");
});

test("the frozen ADR shapes render header, outcome and option cards, and only the garbled copy shows the hint (S-3419)", async ({ hex, page }) => {
  const names = readdirSync(SHAPES).filter((name) => name.endsWith(".md")).sort();
  expect(names.length, "adr_0025 to adr_0033 and the garbled copy").toBeGreaterThanOrEqual(10);
  for (const name of names) hex.editRecord(`.agents/adrs/${name}`, readFileSync(join(SHAPES, name), "utf8"));
  hex.commit("add the adr shapes");
  await signIn(hex, page.context());
  for (const name of names) {
    await page.goto(`${hex.origin}/r/.agents/adrs/${name}`);
    await expect(page.locator("hex-record-header h1"), name).toBeVisible();
    if (name.includes("garbled")) {
      await expect(page.locator("main"), name).toContainText("Not parsed as");
      continue;
    }
    await expect(page.locator("main"), name).not.toContainText("Not parsed as");
    // The table form (a `**Chosen Option:**` line) gives an outcome and option cards; older shapes give neither.
    const table = /^\*\*Chosen Option:\*\*/m.test(readFileSync(join(SHAPES, name), "utf8"));
    await expect(page.locator("section.derived.outcome"), `${name}: outcome`).toHaveCount(table ? 1 : 0);
    expect(await page.locator("section.derived.options .option-card").count() > 0, `${name}: option cards`).toBe(table);
  }
});

test("a 12-line code block comments on lines 7 to 9, and 9-7 names the block's lines and sends nothing (S-3404)", async ({ hex, page }) => {
  const lines = Array.from({ length: 12 }, (_, at) => `line ${String(at + 1)}`);
  const path = addDoc(hex, "twelve.md", ["# Twelve", "", "```text {#tw}", ...lines, "```", ""].join("\n"));
  await openBound(hex, page, path);
  const wire = await watch(page);
  await page.reload();
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  await page.locator("#x-tw").getByRole("button", { name: "Comment on this code" }).click();
  const range = page.getByLabel("Line or range");
  await range.fill("9-7");
  await page.locator(`${SHEET} textarea`).fill("Why these");
  await page.keyboard.press("Control+Enter");
  await expect(page.locator(`${SHEET} [data-field="notice"]`)).toHaveText("Enter one line (7) or a range (7-9), within 1 to 12.");
  expect(lastSent(wire, "comment.create"), "nothing was sent").toBeUndefined();
  await range.fill("7-9");
  await range.press("Control+Enter");
  await expect(page.locator(SHEET)).toBeHidden();
  expect(dataOf(lastSent(wire, "comment.create") ?? {})).toMatchObject({ exact: "line 7\nline 8\nline 9\n" });
  const [item] = await hex.inbox();
  expect((await hex.inboxItem(item?.id ?? "")).frame).toContain("· lines 7-9");
});

test("a pipeline trace page lists its hops, labels the inferred edge and says no link recorded for research (S-3421)", async ({ hex, page }) => {
  await hex.open(page, "/r/docs/trace.md");
  const trace = page.locator("hex-relations .rel-trace");
  await expect(trace.locator(".rel-hop").first()).toBeVisible();
  const hops = await trace.locator(".rel-hop > h4").allTextContents();
  expect(hops.slice(0, 7), "hops in order").toEqual(["Pipeline", "Plan", "Contracts", "ADRs", "Discussion", "Research", "Goal"]);
  await expect(trace.locator(".rel-hop", { hasText: "Research" }).locator(".rel-none")).toHaveText("no link recorded");
  const inferred = trace.locator(".rel-basis");
  await expect(inferred).toHaveCount(1);
  await expect(inferred).toHaveText("inferred");
  const owner = inferred.locator("xpath=ancestor::li[1]");
  await expect(owner).toContainText("adr_0102_probe_runner");
  await expect(owner).not.toContainText("adr_0101_probe_contracts");
  await axe(page, "#main");
});

test("a plan target shows its State, sections 0 to 4 and neither file section (S-3430)", async ({ hex, page }) => {
  await hex.open(page, PLAN_REVIEW);
  const header = page.locator("#review-header");
  await expect(header.locator(".chip")).toHaveText(["plan", "State: review"]);
  for (const id of ["rv-changes", "rv-grid", "rv-unverified"]) await expect(page.locator(`h2#${id}`)).toBeVisible();
  for (const id of ["rv-files", "rv-unaccounted"]) await expect(page.locator(`#${id}`), id).toHaveCount(0);
  await expect(page.locator("main")).not.toContainText("Reading order");
  await expect(page.locator("main")).not.toContainText("surfaces.toml");
  await expect(page.locator("#review-grid tbody tr")).toHaveCount(1);
  await expect(page.locator("#review-grid")).not.toContainText(/%|score|total/i);
  await axe(page, "#main");
});

test("in comment mode a click on a radio, a link, Send, Compare or a hex-button and the keys 3, a and v change nothing and open the composer (S-3455)", async ({
  hex,
  page,
}) => {
  const adr = readFileSync(join(FIXTURE_T10_DIR, ".agents", "adrs", "adr_0100_idle_wake_rung.md"), "utf8");
  const path = addAdr(hex, "adr_9200_inert.md", `${adr}\n::::choice[Go on?]{#inert}\n:::option[Yes]{value=y recommended=true}\nGo.\n:::\n:::option[No]{value=n}\nStop.\n:::\n\`\`\`hex-button {#approve label="Approve" tone=primary}\n\`\`\`\n::::\n`);
  await openBound(hex, page, path);
  const wire = await watch(page);
  await page.reload();
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const group = page.locator(EXPLORER);
  await page.locator("header [data-act='comment.mode']").click();
  await expect(page.locator("body")).toHaveClass(/commenting/);
  const url = page.url();
  const sheet = page.locator(SHEET);
  const targets: Array<[string, Locator]> = [
    ["a radio", group.getByRole("radio").nth(1)],
    ["a link", page.locator('#decisions a[href="#x-idle-rung"]')],
    ["Send", group.locator("button[type=submit]")],
    ["Compare", group.getByRole("button", { name: "Compare" })],
    ["a hex-button", page.locator("#x-inert hex-button button")],
  ];
  for (const [what, target] of targets) {
    await target.click();
    await expect(sheet, `${what} opens the composer`).toBeVisible();
    await shut(page);
    await expect(sheet).toBeHidden();
  }
  await group.getByRole("radio").first().focus();
  for (const key of ["3", "a", "v"]) await page.keyboard.press(key);
  expect(page.url(), "no navigation").toBe(url);
  await expect(group.locator("input:checked")).toHaveCount(0);
  await expect(group.locator(".cmp")).toHaveCount(0);
  await expect(group).not.toHaveAttribute("data-s", "answered");
  expect(frameTypes(wire).filter((type) => type === "choose" || type === "press" || type === "decision.answer")).toEqual([]);
  expect(await hex.inbox(), "nothing reached the session").toEqual([]);
});

test("c types in a text field, opens on a selection, opens on the cursor in the mode, and otherwise turns the mode on (S-3451)", async ({
  hex,
  page,
}) => {
  const path = addAdr(hex, "adr_9100_overview_rows.md", readFileSync(join(ADR_FIXTURES, "overview-rows.md"), "utf8"));
  const wire = await watch(page);
  await openBound(hex, page, path);
  const sheet = page.locator(SHEET);
  const mode = page.locator("body");
  // 1. A text field: `c` types.
  const clarify = page.locator("#clarify-1");
  await clarify.getByRole("radio", { name: /Other, explain/ }).check();
  const note = clarify.locator("textarea");
  await note.focus();
  await page.keyboard.press("c");
  await expect(note).toHaveValue("c");
  await expect(mode).not.toHaveClass(/commenting/);
  await expect(sheet).toBeHidden();
  // 2. A selection in one block: the composer opens on it, and the mode stays off.
  await note.blur();
  await page.locator("#record p[data-block]", { hasText: "three questions" }).evaluate((el) => {
    el.dataset["sel"] = "";
  });
  await select(page, "[data-sel]", "three questions");
  await page.keyboard.press("c");
  await expect(sheet).toBeVisible();
  await expect(page.locator(`${SHEET} [data-field="quote"]`)).toHaveText("three questions");
  await expect(mode).not.toHaveClass(/commenting/);
  await shut(page);
  // 4. Otherwise `c` turns the mode on, the cursor on the focused element.
  await page.evaluate(() => {
    document.getSelection()?.removeAllRanges();
    const first = document.querySelector<HTMLElement>("[data-sel]");
    first?.setAttribute("tabindex", "-1");
    first?.focus();
  });
  await page.keyboard.press("c");
  await expect(mode).toHaveClass(/commenting/);
  const focused = page.locator("[data-sel]");
  await expect(focused).toHaveClass(/cursor/);
  await expect(focused).toBeFocused();
  // 3. Mode on: `c` opens the composer on the cursor target.
  await page.keyboard.press("c");
  await expect(sheet).toBeVisible();
  await expect(page.locator(`${SHEET} [data-field="quote"]`)).toHaveText("");
  // The composer is bound to the cursor target: its preview names that block.
  const preview = await page.locator('hex-composer:not([data-thread]) [data-field="preview"]').textContent();
  const named = /^A comment on \S+ "(.*)" at /.exec(preview ?? "")?.[1];
  const words = ((await focused.textContent()) ?? "").replace(/\s+/g, " ").trim();
  // Read before sending: the live thread update redraws the block and drops the test's `data-sel` mark.
  const block = await focused.getAttribute("data-block");
  expect(named, `the sheet names a target: ${preview ?? ""}`).toBeTruthy();
  expect(words.startsWith(named ?? "\0"), "the sheet names the cursor target").toBe(true);
  // Sent, the comment names the cursor block's own key, and the quote of the selection shut before is gone.
  await page.locator(`${SHEET} textarea`).fill("On the cursor block");
  await page.keyboard.press("Control+Enter");
  await expect(sheet).toBeHidden();
  const sent = dataOf(lastSent(wire, "comment.create") ?? {});
  expect(sent["part"]).toBe(block);
  expect(sent["exact"]).toBe("");
});

test("the composer sheet leaves its target and the sticky header uncovered, with no sideways page scroll, at 320 and 1440 px (S-3464)", async ({
  hex,
  page,
}) => {
  await openBound(hex, page, ADR);
  for (const [width, height] of [
    [320, 700],
    [1440, 900],
  ] as const) {
    await page.setViewportSize({ width, height });
    await page.goto(`${hex.origin}${ADR}`);
    await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
    await page.locator("#x-idle-matrix").scrollIntoViewIfNeeded();
    await page.keyboard.press("c");
    await expect(page.locator("body")).toHaveClass(/commenting/);
    const row = page.locator("#x-idle-matrix tbody tr[data-c='r-wake-latency']");
    await row.locator("th").click();
    await expect(page.locator(SHEET)).toBeVisible();
    const boxes = await page.evaluate((selector) => {
      const rect = (el: Element | null): { top: number; bottom: number; left: number; right: number } => {
        const r = el?.getBoundingClientRect();
        return { top: r?.top ?? 0, bottom: r?.bottom ?? 0, left: r?.left ?? 0, right: r?.right ?? 0 };
      };
      return {
        target: rect(document.querySelector(selector)),
        sheet: rect(document.querySelector("hex-composer:not([data-thread]) form")),
        header: rect(document.querySelector("header")),
        wide: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      };
    }, "#x-idle-matrix tbody tr[data-c='r-wake-latency']");
    // One pixel of slack: a fractional row height leaves the target a tenth of a pixel inside the sheet's top edge.
    const meets = (a: typeof boxes.target, b: typeof boxes.target): boolean =>
      a.top < b.bottom - 1 && a.bottom > b.top + 1 && a.left < b.right - 1 && a.right > b.left + 1;
    const at = `${String(width)} px`;
    expect(meets(boxes.target, boxes.sheet), `the sheet covers the target at ${at}: ${JSON.stringify(boxes)}`).toBe(false);
    expect(meets(boxes.target, boxes.header), `the header covers the target at ${at}: ${JSON.stringify(boxes)}`).toBe(false);
    expect(boxes.wide, `page-level horizontal scroll at ${at}`).toBeLessThanOrEqual(0);
    await shut(page);
  }
});
