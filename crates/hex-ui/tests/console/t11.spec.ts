// Diagrams against the real `hex` binary: the owner criteria of `adr_0035`, each as one test over
// `crates/hex/tests/fixtures/console-t11/`, on the five projects of the console config. The fixture records are added
// through `Console.editRecord`; the committed bundle and the real engine frame draw them.

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Locator, Page } from "@playwright/test";
import { expectAxeClean, settle } from "../../e2e/fixtures.ts";
import { expect, test } from "./fixtures.ts";
import { startConsole } from "./harness.ts";
import { dataOf, lastSent, watch } from "./wire.ts";
import type { Console } from "./harness.ts";

const HEX_UI = join(import.meta.dirname, "..", "..");
const FIXTURE = join(HEX_UI, "..", "hex", "tests", "fixtures", "console-t11");
const DIR = ".agents/plans";
const PLAN_FILE = `${DIR}/plan_diagrams.md`;
const PLAN = `/r/${PLAN_FILE}`;
const MANY = `/r/${DIR}/plan_many.md`;
const BROKEN = `/r/${DIR}/plan_broken.md`;

/** The release 1 types of the fixture plan: block id, caption and the legend lines the block owes. */
const TYPES: ReadonlyArray<readonly [string, string, readonly string[]]> = [
  ["pair", "Answer path", ["brass outline: human", "cyan outline: agent", "dotted line: wait or return"]],
  ["activity", "Release activity", []],
  ["c4", "Console containers", ["brass outline: human", "cyan outline: agent"]],
  ["pairing", "Pairing", []],
  ["lifecycle", "Plan step lifecycle", []],
  ["model", "Record model", []],
  ["store", "Comment store", []],
];

const MAY_DIFFER = "Diagram as text may differ from the drawing";
const FAILED = "diagram failed to draw";
const RELOAD = "Reload to draw more diagrams";

/** Adds the fixture records to the console's repository and commits them. */
function addFixture(hex: Console): void {
  for (const name of readdirSync(FIXTURE).filter((file) => file.endsWith(".md"))) {
    hex.editRecord(`${DIR}/${name}`, readFileSync(join(FIXTURE, name), "utf8"));
  }
  hex.commit("add the t11 fixture records");
}

const blockOf = (page: Page, id: string): Locator => page.locator(`hex-diagram#x-${id}`);
const pillOf = (block: Locator): Locator => block.locator("hex-pill.dg-pill");

/** Binds the session first (so "Send to" names it), opens `path` and waits for the live socket. */
async function openBound(hex: Console, page: Page, path: string): Promise<void> {
  expect((await hex.ingest("SessionStart")).isError).toBe(false);
  await hex.open(page, path);
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
}

/** Opens a `details` of `block` unless the page already did (forced colours open "Diagram as text"). */
async function openDetails(block: Locator, selector: string): Promise<Locator> {
  const details = block.locator(selector);
  // A click that lands while the block settles its drawing may not toggle: press again until it is open.
  await expect(async () => {
    if (!(await details.evaluate((el: HTMLDetailsElement) => el.open))) await details.locator(":scope > summary").click();
    await expect(details).toHaveAttribute("open", /.*/, { timeout: 2000 });
  }).toPass();
  return details;
}

/** Scrolls to `block` and waits until its image has decoded. */
async function drawn(block: Locator): Promise<Locator> {
  await block.scrollIntoViewIfNeeded();
  const img = block.locator(".pic img");
  await expect(img).toHaveCount(1, { timeout: 120_000 });
  await expect.poll(() => img.evaluate((el: HTMLImageElement) => el.complete && el.naturalWidth > 0), { message: "the image decodes" }).toBe(true);
  return img;
}

/**
 * Records, on the page, the frames it holds (`maxFrames`) and the engine's traffic in arrival order (`log`: "render" when
 * the frame receives one, "answer" for its `drawn` or `error`). The probe in the frame reports to the page only.
 */
async function probeEngine(page: Page): Promise<void> {
  await page.addInitScript(() => {
    if (window !== window.top) {
      addEventListener("message", (event) => {
        const data: unknown = event.data;
        if (typeof data !== "object" || data === null) return;
        const type: unknown = Reflect.get(data, "type");
        parent.postMessage({ probe: type }, "*");
      });
      return;
    }
    const seen = { log: [] as string[], maxFrames: 0 };
    Reflect.set(window, "__engine", seen);
    new MutationObserver(() => {
      seen.maxFrames = Math.max(seen.maxFrames, document.querySelectorAll("iframe").length);
    }).observe(document, { childList: true, subtree: true });
    addEventListener("message", (event) => {
      const data: unknown = event.data;
      if (typeof data !== "object" || data === null) return;
      const type: unknown = Reflect.get(data, "type");
      if (Reflect.get(data, "probe") === "render") seen.log.push("render");
      else if (event.source !== window && (type === "drawn" || type === "error")) seen.log.push("answer");
    });
  });
}

interface Engine {
  log: string[];
  maxFrames: number;
}

const engineOf = (page: Page): Promise<Engine> => page.evaluate(() => Reflect.get(window, "__engine") as Engine);

/** The most renders in flight at once, and how many were sent. */
function flight(log: readonly string[]): { most: number; renders: number } {
  let open = 0;
  let most = 0;
  for (const entry of log) {
    open += entry === "render" ? 1 : -1;
    most = Math.max(most, open);
  }
  return { most, renders: log.filter((entry) => entry === "render").length };
}

/**
 * axe over `scope` with the shell's sticky top and status bars in flow: axe cannot decide the colour of a node that
 * bar covers at the scroll position. Every rule stays on; the bars are set through the CSSOM (the page's CSP blocks
 * an injected style sheet). The frame is hidden and inert, so it is outside the scope.
 */
async function axeClean(page: Page, scope: string): Promise<void> {
  // The bars' own inline `position` comes back as it was; any other inline style on them stays untouched.
  const before = await page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>(".top, .bar")].map((el) => {
      const was = el.style.getPropertyValue("position");
      el.style.setProperty("position", "static");
      return was;
    }),
  );
  try {
    await expectAxeClean(page, scope);
  } finally {
    await page.evaluate((was) => {
      for (const [at, el] of document.querySelectorAll<HTMLElement>(".top, .bar").entries()) {
        if (was[at]) el.style.setProperty("position", was[at]);
        else el.style.removeProperty("position");
      }
    }, before);
  }
}

/** Scrolls through every block so each draws, then waits (without a retried assertion: axe follows) for no busy block and an image decoded in each. */
async function drawAll(page: Page): Promise<void> {
  for (const block of await page.locator("hex-diagram").all()) await block.scrollIntoViewIfNeeded();
  // 120 s: 32 queued draws run one after another, the same bound as the drawn() wait.
  await settle(
    page,
    () =>
      document.querySelectorAll('hex-diagram[aria-busy="true"], hex-diagram [aria-busy="true"]').length === 0 &&
      [...document.querySelectorAll("hex-diagram")].every((block) => {
        const img = block.querySelector<HTMLImageElement>(".pic img");
        return img !== null && img.complete && img.naturalWidth > 0;
      }),
    { timeout: 120_000 },
  );
}

/** Opens "Diagram as text" of `pair` by property and waits for it without a retried assertion: axe reads the open rows. */
async function openPairText(page: Page): Promise<void> {
  await blockOf(page, "pair").locator("details.dg-text").evaluate((el: HTMLDetailsElement) => {
    el.open = true;
  });
  await settle(page, () => document.querySelector("hex-diagram#x-pair details.dg-text")?.hasAttribute("open") === true);
}

/** The console's colour tokens as the page resolves them now, named as the image's `:root` rule names them. */
function tokensOf(page: Page): Promise<Record<string, string>> {
  return page.evaluate(() => {
    const probe = document.createElement("span");
    document.body.append(probe);
    const out: Record<string, string> = {};
    for (const name of ["--brass", "--cyan", "--edge", "--ink", "--ink-2", "--panel", "--panel-2"]) {
      probe.style.setProperty("color", `var(${name})`);
      out[name] = getComputedStyle(probe).color;
    }
    probe.remove();
    return out;
  });
}

function expectTokens(svg: string, tokens: Record<string, string>, what: string): void {
  for (const [name, colour] of Object.entries(tokens)) {
    expect(colour, `${what}: the page resolves ${name}`).not.toBe("");
    expect(svg, `${what}: the image carries ${name}`).toContain(`${name}:${colour}`);
  }
}

const srcOf = (img: Locator): Promise<string> => img.evaluate((el: HTMLImageElement) => el.src);
const svgOf = (url: string): string => decodeURIComponent(url.slice(url.indexOf(",") + 1));

test("every release 1 type draws as an image in the console's tokens, light and dark (S-001, S-3555)", async ({ hex, page }, testInfo) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await probeEngine(page);
  await page.emulateMedia({ colorScheme: "light" });
  await hex.open(page, PLAN);
  // Under forced colours the engine paints both variants from the same system colours.
  const forced = testInfo.project.name === "forced-colors";

  const light: string[] = [];
  for (const [id, title, legend] of TYPES) {
    const block = blockOf(page, id);
    const img = await drawn(block);
    const at = (what: string): string => `${id}: ${what}`;
    const sized = await img.evaluate((el: HTMLImageElement) => ({
      w: Number.parseFloat(el.style.width),
      h: Number.parseFloat(el.style.height),
      nw: el.naturalWidth,
      nh: el.naturalHeight,
      alt: el.alt,
    }));
    expect(sized.w > 0 && sized.h > 0, at("the image is sized in CSS px")).toBe(true);
    expect(Math.abs(sized.w / sized.h / (sized.nw / sized.nh) - 1), at("the box keeps the drawing's ratio")).toBeLessThan(0.03);
    expect(sized.alt, at("the image is decorative; the figure is named")).toBe("");
    expect(await srcOf(img), at("a data URL the browser decodes as an image")).toMatch(/^data:image\/svg\+xml/);
    await expect(block.locator(".pic svg"), at("no drawing in the page DOM")).toHaveCount(0);
    // Named by the caption's id; a role query here would make Firefox crash under the axe run that follows.
    await expect(block.locator(`.pic[role="img"][aria-labelledby="x-${id}-cap"]`), at("the drawing is named by the caption")).toHaveCount(1);
    await expect(block.locator(":scope > figure > figcaption"), at("caption")).toHaveText(title);
    await expect(block.locator(":scope > figure > p"), at("takeaway")).not.toBeEmpty();
    await expect(block.locator(".tools"), at("the toolbar comes with the drawing")).toBeVisible();
    const items = block.locator("ul.legend > li");
    await expect(items, at("legend")).toHaveText([...legend]);
    light.push(await srcOf(img));
  }
  await settle(page, () => document.querySelectorAll("iframe").length === 1);
  expect((await engineOf(page)).maxFrames, "never two frames").toBe(1);

  // The console's tokens: each image carries the page's resolved token colours of the scheme it was drawn for.
  if (!forced) for (const [at, [id]] of TYPES.entries()) expectTokens(svgOf(light[at] ?? ""), await tokensOf(page), `${id} in light`);

  // "Diagram as text" open on the answer path: axe reads its rows and comment buttons in both schemes.
  await openPairText(page);
  await axeClean(page, "#main");

  // Dark: every image swaps its variant, with no message to the engine and no new render.
  await page.emulateMedia({ colorScheme: "dark" });
  expect(await page.evaluate(() => matchMedia("(prefers-color-scheme: dark)").matches), "the page renders dark").toBe(true);
  for (const [at, [id]] of TYPES.entries()) {
    const img = await drawn(blockOf(page, id));
    if (forced) {
      expect(await srcOf(img), `${id}: forced colours paint one variant`).toBe(light[at]);
      continue;
    }
    await expect.poll(() => srcOf(img), { message: `${id} swaps to its dark variant` }).not.toBe(light[at]);
    expectTokens(svgOf(await srcOf(img)), await tokensOf(page), `${id} in dark`);
  }
  expect(flight((await engineOf(page)).log).renders, "one render per block, none for the theme").toBe(TYPES.length);
  await settle(page, () => document.querySelectorAll("iframe").length === 1 && document.querySelectorAll("hex-diagram .pic svg").length === 0);
  await axeClean(page, "#main");
  await expect(page.locator("hex-error")).toHaveCount(0);
});

test("one engine frame after first paint draws near the viewport, one at a time; the page reads without script (S-3576, S-3583, S-3570)", async ({
  hex,
  page,
  browser,
}) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await probeEngine(page);
  // The page's clock stands still: only `runFor` moves it.
  const now = Date.now();
  await page.clock.install({ time: now });
  await page.clock.pauseAt(now + 1000);
  await hex.open(page, PLAN);
  await expect(page.locator("hex-diagram")).toHaveCount(8);
  // The paused clock stops the paint entries, so the page reads as shown: its record is laid out and visible.
  await expect(page.locator("hex-record-header h1")).toBeVisible();
  await expect(page.locator("iframe"), "no engine before the page is quiet").toHaveCount(0);
  await page.clock.runFor(299);
  expect(flight((await engineOf(page)).log).renders, "no render before 300 ms of quiet").toBe(0);
  await expect(page.locator("iframe")).toHaveCount(0);
  // The 300 ms start at the first frame (16 ms of this clock), so the gate opens at 316 ms. The checks above hold as well
  // when the timer never arms, so a frame must follow soon after.
  await page.clock.runFor(20);
  await expect(page.locator("iframe"), "the engine frame comes once 300 ms of quiet have passed").toHaveCount(1);
  await page.clock.runFor(2000);
  await page.clock.resume();

  // The first drawing is the block in view; a block far below waits until it is scrolled to.
  const far = blockOf(page, "store");
  const top = await far.evaluate((el) => el.getBoundingClientRect().top + scrollY);
  expect(top, "the last block lies more than two viewports down").toBeGreaterThan(2 * (page.viewportSize()?.height ?? 720));
  await expect(blockOf(page, "pair").locator(".pic img")).toHaveCount(1, { timeout: 120_000 });
  await expect(far.locator(".pic img"), "a far block is not drawn yet").toHaveCount(0);
  for (const [id] of TYPES) await drawn(blockOf(page, id));
  const seen = await engineOf(page);
  expect(seen.maxFrames, "one engine frame").toBe(1);
  const traffic = flight(seen.log);
  expect(traffic.most, "renders go out one at a time").toBe(1);
  expect(traffic.renders, "one render per block").toBe(TYPES.length);

  // Script off: no frame, no image; the reading parts and every row are there.
  const bare = await browser.newContext({ javaScriptEnabled: false, storageState: await page.context().storageState() });
  try {
    const plain = await bare.newPage();
    await plain.goto(`${hex.origin}${PLAN}`);
    await expect(plain.locator("hex-diagram")).toHaveCount(8);
    await expect(plain.locator("iframe")).toHaveCount(0);
    await expect(plain.locator("hex-diagram img")).toHaveCount(0);
    for (const [id, title, legend] of TYPES) {
      const block = plain.locator(`hex-diagram#x-${id}`);
      await expect(block.locator(".stage"), `${id}: the stage needs script`).toBeHidden();
      await expect(block.locator(".tools"), `${id}: the toolbar needs script`).toBeHidden();
      await expect(block.locator(":scope > figure > figcaption")).toHaveText(title);
      await expect(block.locator(":scope > figure > p")).toBeVisible();
      await expect(block.locator("ul.legend > li")).toHaveText([...legend]);
      const source = block.locator("details.dg-src");
      await source.locator(":scope > summary").click();
      await expect(source, `${id}: Diagram source opens`).toHaveAttribute("open", /.*/);
      const text = block.locator("details.dg-text");
      await text.locator(":scope > summary").click();
      await expect(text, `${id}: Diagram as text opens`).toHaveAttribute("open", /.*/);
      const rows = text.locator("li[data-n]");
      expect(await rows.count(), `${id}: rows`).toBeGreaterThan(0);
      for (const row of await rows.all()) await expect(row).toBeVisible();
    }
    // A block that is not drawn reads without script too: caption, pill and highlighted source.
    for (const id of ["unsupported", "refused", "over"]) {
      const off = plain.locator(`figure.dg-off#x-${id}`);
      await expect(off.locator("hex-pill"), `${id}: pill`).toBeVisible();
      await expect(off.locator("figure.code"), `${id}: source`).toBeVisible();
    }
    await expect(plain.locator("hex-error")).toHaveCount(0);
  } finally {
    await bare.close();
  }
});

test("Diagram source highlights Mermaid and marks the failing line; each server pill and the parse pill read (S-3535, C-3505, C-3590)", async ({
  hex,
  page,
}) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await page.emulateMedia({ colorScheme: "light" });
  await hex.open(page, PLAN);

  // A drawn block: "Diagram source" shows the Mermaid highlighted, comments included.
  const pair = blockOf(page, "pair");
  await pair.scrollIntoViewIfNeeded();
  const source = await openDetails(pair, "details.dg-src");
  await expect(source.locator(".t-keyword").filter({ hasText: "flowchart" }).first()).toBeVisible();
  await expect(source.locator(".t-comment").filter({ hasText: "%% link" }).first()).toBeVisible();
  await expect(source.locator(".t-string").first()).toBeVisible();
  await expect(source.locator("span.l.err"), "a drawn block marks no line").toHaveCount(0);

  // A block that is not drawn: the pill of C-3505 and the source, the failing line marked.
  const unsupported = page.locator("figure.dg-off#x-unsupported");
  await expect(unsupported.locator("hex-pill")).toHaveText(/^diagram not rendered: .*pie.* is not supported/);
  await expect(unsupported.locator("figure.code")).toContainText("pie title Pets");
  const refused = page.locator("figure.dg-off#x-refused");
  await expect(refused.locator("hex-pill")).toHaveText(/^diagram refused, line \d+ \(diagram line 2\): (`%%\{` directive|front matter.*) is not allowed$/);
  await expect(refused.locator("span.l.err"), "the refused line is marked").toHaveCount(1);
  await expect(refused.locator("span.l.err")).toContainText("%%{init");
  await expect(refused.locator(".t-keyword").filter({ hasText: "flowchart" }).first()).toBeVisible();
  const over = page.locator("figure.dg-off#x-over");
  await expect(over.locator("hex-pill")).toHaveText("diagram too large: more than 100 nodes");
  await expect(over.locator("figure.code")).toContainText("n101");
  for (const off of [unsupported, refused, over]) {
    await expect(off.locator("hex-pill"), "the pill is the info state").toHaveAttribute("state", "info");
    await expect(off.locator("xpath=ancestor::hex-diagram"), "no block, no stage").toHaveCount(0);
  }
  await expect(page.locator("figure.dg-off .stage, figure.dg-off .tools")).toHaveCount(0);

  await settle(page, () => document.querySelectorAll("hex-error").length === 0);
  await axeClean(page, "#main");
  await page.emulateMedia({ colorScheme: "dark" });
  await axeClean(page, "#main");

  // A source the server reads and Mermaid rejects: the parse pill, the source open, the failing line anchored.
  await page.goto(`${hex.origin}${BROKEN}`);
  const broken = blockOf(page, "broken");
  await broken.scrollIntoViewIfNeeded();
  await expect(pillOf(broken)).toHaveText(/^diagram error, diagram line [1-9]\d*: ./, { timeout: 120_000 });
  const line = /diagram line (\d+):/.exec((await pillOf(broken).textContent()) ?? "")?.[1] ?? "";
  await expect(broken.locator("figure > figcaption hex-pill.dg-pill"), "the pill stands in the block's caption").toHaveCount(1);
  await expect(broken.locator(".stage")).toHaveCount(0);
  await expect(broken.locator(".pic img")).toHaveCount(0);
  await expect(broken.locator("details.dg-src")).toHaveAttribute("open", /.*/);
  await expect(broken.locator(`#x-broken-src-l${line}`), "the pill's line resolves in the source view").toHaveCount(1);
  await expect(broken.locator("details.dg-text"), "the text alternative stays").toHaveCount(1);
  await expect(page.locator("hex-status")).toHaveText(await pillOf(broken).innerText());

  await expect(page.locator("hex-error")).toHaveCount(0);

  // The 33rd diagram of a record is shown as source with the server pill.
  await page.goto(`${hex.origin}${MANY}`);
  await settle(page, () => document.querySelectorAll("hex-diagram").length === 32 && document.querySelectorAll("figure.dg-off").length === 1);
  const last = page.locator("figure.dg-off");
  await expect(last).toHaveAttribute("id", "x-d33");
  await expect(last.locator("hex-pill")).toHaveText("diagram not rendered: more than 32 diagrams in this record");
  await expect(last.locator("figure.code")).toContainText("flowchart LR");
  await settle(page, () => document.querySelectorAll("hex-error").length === 0);
  // The whole record at once: 32 blocks and the one that shows the server pill, in both schemes, each drawn first (C-3592).
  await page.emulateMedia({ colorScheme: "light" });
  await drawAll(page);
  await axeClean(page, "#main");
  await page.emulateMedia({ colorScheme: "dark" });
  await drawAll(page);
  await axeClean(page, "#main");
});

test("axe is clean on a block that shows the parse pill, light and dark (S-001, C-3592)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await page.emulateMedia({ colorScheme: "light" });
  await hex.open(page, BROKEN);
  await settle(page, () => /^diagram error, diagram line [1-9]\d*: ./.test(document.querySelector("hex-diagram#x-broken hex-pill.dg-pill")?.textContent ?? ""), {
    timeout: 120_000,
  });
  await axeClean(page, "#main");
  await page.emulateMedia({ colorScheme: "dark" });
  await axeClean(page, "#main");
});

test("a node row link opens its anchor, and Diagram as text lists the steps (S-3529)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await hex.open(page, PLAN);
  const pair = blockOf(page, "pair");
  await drawn(pair);
  const text = await openDetails(pair, "details.dg-text");

  const rows = text.locator("li[data-n]");
  await expect(rows).toHaveCount(3);
  for (const [at, label] of ["Decision card", "Signed?", "Agent resumes"].entries()) {
    await expect(rows.nth(at)).toHaveAttribute("data-n", String(at + 1));
    await expect(rows.nth(at)).toContainText(label);
  }
  await expect(rows.nth(0).locator(".chip")).toHaveText("human");
  await expect(rows.nth(2).locator(".chip")).toHaveText("agent");
  await expect(rows.nth(1).getByRole("link", { name: "link", exact: true }), "a node without a `%% link` has no link").toHaveCount(0);

  // `%% link Q #release-steps`: the row's link opens the heading of this record.
  const anchor = rows.nth(0).getByRole("link", { name: "link", exact: true });
  await expect(anchor).toHaveAttribute("href", "#release-steps");
  await anchor.click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#release-steps");
  await expect(page.locator("#release-steps")).toBeInViewport();

  // `%% link A plan_many.md`: a relative path in the worktree opens that record.
  const file = rows.nth(2).getByRole("link", { name: "link", exact: true });
  await expect(file).toHaveAttribute("href", `/r/${DIR}/plan_many.md`);
  await file.click();
  await expect(page).toHaveURL(new RegExp(`/r/${DIR}/plan_many\\.md$`));
  await expect(page.locator("hex-record-header h1")).toContainText("Thirty-three diagrams");
});

test("Full view opens the image in a dialog and Escape returns focus; a costly diagram waits for Draw diagram (S-001, S-3574)", async ({
  hex,
  page,
}) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await probeEngine(page);
  await hex.open(page, PLAN);
  const pair = blockOf(page, "pair");
  const img = await drawn(pair);
  const opener = pair.getByRole("button", { name: "Full view", exact: true });
  const src = await srcOf(img);
  await opener.click();
  const dialog = page.locator("dialog:modal");
  await expect(dialog).toHaveCount(1);
  await expect(page.getByRole("dialog", { name: "Answer path" })).toHaveCount(1);
  expect(await srcOf(dialog.locator("img")), "the same image").toBe(src);
  await expect.poll(() => dialog.locator("img").evaluate((el: HTMLImageElement) => el.complete && el.naturalWidth > 0)).toBe(true);
  await page.keyboard.press("Escape");
  await expect(page.locator("dialog:modal")).toHaveCount(0);
  await expect(opener).toBeFocused();

  // A diagram over its family's budget is not drawn by itself: the press draws it.
  const costly = blockOf(page, "costly");
  await expect(costly.locator(".pic")).toHaveAttribute("data-draw", "click");
  // Every block that draws by itself is drawn: the engine has nothing left that the page would send it.
  for (const [id] of TYPES) await drawn(blockOf(page, id));
  await costly.scrollIntoViewIfNeeded();
  const press = costly.getByRole("button", { name: "Draw diagram", exact: true });
  await expect(press).toBeVisible();
  // The costly block sits in view and the engine is idle: hold that over several quiet gates (300 ms each).
  await page.waitForTimeout(1500);
  expect(flight((await engineOf(page)).log).renders, "no automatic draw for the costly block").toBe(TYPES.length);
  await expect(costly.locator(".pic img"), "nothing draws it before the press").toHaveCount(0);
  await press.click();
  await expect(costly.locator(".pic img")).toHaveCount(1, { timeout: 180_000 });
  expect(flight((await engineOf(page)).log).renders, "the press sent one render").toBe(TYPES.length + 1);
  await expect(press).toHaveCount(0);
  await expect(costly.locator(".tools")).toBeVisible();
  await expect(costly.locator(".stage")).not.toHaveAttribute("aria-busy", "true");
  await expect(pillOf(costly)).toHaveCount(0);
  await expect(page.locator("hex-error")).toHaveCount(0);
});

/** The composer sheet and what it sends, as the console's other specs drive them. */
const SHEET = "hex-composer:not([data-thread]) form";

test("diagram-node-comment: a mark on a row opens the composer and the comment reaches the inbox on the node (S-3537, C-3545)", async ({
  hex,
  page,
}) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await openBound(hex, page, PLAN);
  const pair = blockOf(page, "pair");
  await drawn(pair);
  const text = await openDetails(pair, "details.dg-text");

  // The mark is a button (an `a` with role button) of at least 24 by 24 CSS px, named after the node and the diagram.
  const mark = text.locator('li[data-c="n-Q"] a.cm');
  await expect(mark).toHaveAccessibleName('Comment on node "Decision card" in diagram "Answer path"');
  const box = await mark.boundingBox();
  expect(box, "the mark has a box").not.toBeNull();
  expect(box?.width ?? 0, "the mark is at least 24 CSS px wide").toBeGreaterThanOrEqual(24);
  expect(box?.height ?? 0, "the mark is at least 24 CSS px high").toBeGreaterThanOrEqual(24);

  // A pseudostate takes no comment.
  const lifecycle = blockOf(page, "lifecycle");
  await lifecycle.scrollIntoViewIfNeeded();
  const states = await openDetails(lifecycle, "details.dg-text");
  expect(await states.locator("li[data-n]").count(), "the rows of the state diagram").toBeGreaterThan(0);
  expect(await states.locator("li[data-c]").count(), "a row per state, none per [*]").toBe(4);
  expect(await states.locator("li[data-n]:not([data-c]) a.cm").count(), "no mark on a pseudostate").toBe(0);

  await pair.scrollIntoViewIfNeeded();
  await mark.click();
  const sheet = page.locator(SHEET);
  await expect(sheet).toBeVisible();
  await expect(sheet.getByLabel("Send to").locator("option:checked")).toContainText("This session");
  await sheet.locator("textarea").fill("Who signs this?");
  await page.keyboard.press("Control+Enter");
  await expect(sheet.locator('[data-field="notice"]'), "the composer's notice").toBeHidden();
  await expect(sheet).toBeHidden();

  const items = await hex.inbox();
  expect(items.map((item) => item.kind)).toEqual(["comment"]);
  const [item] = items;
  expect(item?.context, "the envelope").not.toBeNull();
  const element = JSON.stringify(item?.context?.["element"]);
  expect(element, "the target is the node").toContain("n-Q");
  expect(JSON.stringify(item?.context?.["record"])).toContain(PLAN_FILE);
  expect(await hex.hookText("PostToolBatch")).toContain("Who signs this?");
});

/** Every target kind of S-3537 (C-3545): block, row key, the row's label and the caption its mark names. */
const TARGETS: ReadonlyArray<readonly [kind: string, block: string, node: string, label: string, caption: string]> = [
  ["flowchart node of the #pair answer path", "pair", "G", "Signed?", "Answer path"],
  ["state id", "lifecycle", "active", "active", "Plan step lifecycle"],
  ["class name", "model", "Decision", "Decision", "Record model"],
  ["entity name", "store", "THREAD", "THREAD", "Comment store"],
  ["participant id", "pairing", "G", "Gate", "Pairing"],
];

test("diagram-node-comment-targets: the row button of every target kind sends a comment keyed on its node (S-3537, C-3545)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await openBound(hex, page, PLAN);
  const seen = new Set<string>();
  for (const [at, [kind, id, node, label, caption]] of TARGETS.entries()) {
    const block = blockOf(page, id);
    await drawn(block);
    const text = await openDetails(block, "details.dg-text");
    const mark = text.locator(`li[data-c="n-${node}"] a.cm`);
    const name = `Comment on node "${label}" in diagram "${caption}"`;
    await expect(mark, `${kind}: one button on the row`).toHaveCount(1);
    await expect(mark, `${kind}: the button is named`).toHaveAccessibleName(name);
    await expect(text.getByRole("button", { name, exact: true }), `${kind}: the role is button`).toHaveCount(1);
    await mark.click();
    const sheet = page.locator(SHEET);
    await expect(sheet, `${kind}: the composer opens`).toBeVisible();
    await sheet.locator("textarea").fill(`About ${kind}`);
    await page.keyboard.press("Control+Enter");
    await expect(sheet).toBeHidden();
    const items = await hex.inbox();
    expect(items, `${kind}: the inbox holds one more comment`).toHaveLength(at + 1);
    const item = items.find((row) => !seen.has(row.id));
    seen.add(item?.id ?? "");
    expect(JSON.stringify(item?.context?.["element"]), `${kind}: the target is the key x-${id}/n-${node}`).toContain(`x-${id}/n-${node}`);
    expect(JSON.stringify(item?.context?.["record"])).toContain(PLAN_FILE);
    expect(await hex.hookText("PostToolBatch"), `${kind}: the agent is handed the comment`).toContain(`About ${kind}`);
  }
});

test("diagram-node-comment-pseudostate: [*] has no button, every real state has one (S-3537, C-3545)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await hex.open(page, PLAN);
  const lifecycle = blockOf(page, "lifecycle");
  await drawn(lifecycle);
  const text = await openDetails(lifecycle, "details.dg-text");
  // `[*]` is a sentence of the moves ("Starts at pending", "Ends after done"), never a node row.
  const moves = text.locator("ul.dg-moves > li");
  await expect(moves.filter({ hasText: "Starts at pending" })).toHaveCount(1);
  await expect(moves.filter({ hasText: "Ends after done" })).toHaveCount(1);
  await expect(text.locator("li[data-n]:not([data-c])"), "no row stands for [*]").toHaveCount(0);
  await expect(moves.locator("a.cm"), "no button on a move").toHaveCount(0);
  await expect(text.locator("li[data-c] a.cm"), "one button per state").toHaveCount(4);
  await expect(text.locator("a.cm"), "no button beyond the four states").toHaveCount(4);
  for (const state of ["pending", "active", "done", "failed"]) await expect(text.locator(`li[data-c="n-${state}"] a.cm`)).toHaveCount(1);
});

test("diagram-message-comment: a comment on a sequence message carries a line range of the source (S-3537, C-3545, C-3414)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await openBound(hex, page, PLAN);
  const wire = await watch(page);
  await page.reload();
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const pairing = blockOf(page, "pairing");
  await drawn(pairing);
  // Messages and edges have no id: they are the lines of "Diagram source", the block `x-pairing-src`.
  const source = await openDetails(pairing, "details.dg-src");
  const code = source.locator("figure.code#x-pairing-src");
  await expect(code.locator("span.l").filter({ hasText: "POST /answer" })).toHaveCount(1);
  await code.getByRole("button", { name: "Comment on this code" }).click();
  const range = page.getByLabel("Line or range");
  await expect(range).toBeVisible();
  // `B->>G: GET /pair?code`, `G-->>B: Set-Cookie`, `B->>G: POST /answer` are lines 7 to 9 of the source.
  await range.fill("8-9");
  await page.locator(`${SHEET} textarea`).fill("Why the cookie before the answer");
  await page.keyboard.press("Control+Enter");
  await expect.poll(() => lastSent(wire, "comment.create") !== undefined).toBe(true);
  expect(dataOf(lastSent(wire, "comment.create") ?? {})).toMatchObject({ exact: "  G-->>B: Set-Cookie\n  B->>G: POST /answer\n" });
  await expect(page.locator(SHEET)).toBeHidden();
  const [item] = await hex.inbox();
  expect(JSON.stringify(item?.context?.["element"]), "the target is the source block").toContain("x-pairing-src");
  expect((await hex.inboxItem(item?.id ?? "")).frame, "the inbox shows the range").toContain("· lines 8-9");
});

test("diagram-source-comment-titleless: a line comment on the source of a titleless block that shows a pill is accepted (S-3537, C-3545)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  hex.editRecord(
    `${DIR}/plan_bare.md`,
    "# Plan: A titleless diagram\n\n## Objective\n\n```mermaid {#bare}\nflowchart TD\n  A[Start] --> B[Next]\n  B --> C[Fine]\n  C -> D[Wrong arrow]\n```\n",
  );
  hex.commit("add a titleless broken diagram");
  await openBound(hex, page, `/r/${DIR}/plan_bare.md`);
  const wire = await watch(page);
  await page.reload();
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const bare = blockOf(page, "bare");
  await bare.scrollIntoViewIfNeeded();
  await expect(pillOf(bare)).toHaveText(/^diagram error, diagram line [1-9]\d*: ./, { timeout: 120_000 });
  // The block has no caption of its own, so the pill's figcaption is the client's, and the record's text has no such line.
  await expect(bare.locator(":scope > figure > figcaption")).toHaveCount(1);
  const code = bare.locator("figure.code#x-bare-src");
  await expect(code.locator("span.l").filter({ hasText: "A[Start]" })).toHaveCount(1);
  await code.getByRole("button", { name: "Comment on this code" }).click();
  await page.getByLabel("Line or range").fill("2-3");
  await page.locator(`${SHEET} textarea`).fill("Why the first two nodes");
  await page.keyboard.press("Control+Enter");
  await expect.poll(() => lastSent(wire, "comment.create") !== undefined).toBe(true);
  expect(dataOf(lastSent(wire, "comment.create") ?? {})).toMatchObject({ exact: "  A[Start] --> B[Next]\n  B --> C[Fine]\n" });
  await expect(page.locator(SHEET)).toBeHidden();
  await expect(page.locator("hex-error")).toHaveCount(0);
  const [item] = await hex.inbox();
  expect(JSON.stringify(item?.context?.["element"]), "the target is the source block").toContain("x-bare-src");
  expect((await hex.inboxItem(item?.id ?? "")).frame, "the inbox shows the range").toContain("· lines 2-3");
});

/** The source of a block that is not drawn: its line range to comment on and the text of those lines. */
const NOT_DRAWN: ReadonlyArray<readonly [id: string, range: string, exact: string]> = [
  ["unsupported", "2-3", '  "Dogs" : 3\n  "Cats" : 2\n'],
  ["refused", "2-3", '  %%{init: {"theme": "dark"}}%%\n  A --> B\n'],
];

for (const [id, range, exact] of NOT_DRAWN) {
  test(`diagram-source-comment-not-drawn: a line comment on the source of the not-drawn block ${id} reaches the inbox with its lines (S-3537, C-3545)`, async ({
    hex,
    page,
  }) => {
    test.setTimeout(300_000);
    addFixture(hex);
    await openBound(hex, page, PLAN);
    const wire = await watch(page);
    await page.reload();
    await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
    const off = page.locator(`figure.dg-off#x-${id}`);
    await off.scrollIntoViewIfNeeded();
    const code = off.locator(`figure.code#x-${id}-src`);
    await expect(code).toBeVisible();
    await code.getByRole("button", { name: "Comment on this code" }).click();
    await page.getByLabel("Line or range").fill(range);
    await page.locator(`${SHEET} textarea`).fill(`Why is ${id} not drawn`);
    await page.keyboard.press("Control+Enter");
    await expect.poll(() => lastSent(wire, "comment.create") !== undefined).toBe(true);
    expect(dataOf(lastSent(wire, "comment.create") ?? {})).toMatchObject({ exact });
    await expect(page.locator(SHEET)).toBeHidden();
    await expect(page.locator("hex-error")).toHaveCount(0);
    const [item] = await hex.inbox();
    expect(JSON.stringify(item?.context?.["element"]), "the target is the source block").toContain(`x-${id}-src`);
    expect((await hex.inboxItem(item?.id ?? "")).frame, "the inbox shows the range").toContain(`· lines ${range}`);
  });
}

// Comment anywhere on the client has shipped, so the branch of this spec that skipped a block-level comment and
// logged the skip is moot: the block comment below is pressed and its target asserted.
test("diagram-block-comment: a comment on the block itself reaches the inbox keyed on the block, not on a node (S-3537, C-3545)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await openBound(hex, page, PLAN);
  const pair = blockOf(page, "pair");
  await drawn(pair);
  await page.locator("header [data-act='comment.mode']").click();
  await pair.locator(":scope > figure > figcaption").click();
  const sheet = page.locator(SHEET);
  await expect(sheet).toBeVisible();
  await sheet.locator("textarea").fill("Is this the whole answer path?");
  await page.keyboard.press("Control+Enter");
  await expect(sheet).toBeHidden();
  const [item] = await hex.inbox();
  const element = JSON.stringify(item?.context?.["element"]);
  expect(item?.context?.["element"], "the target is the block").toMatchObject({ key: "x-pair" });
  expect(element, "no node of the block is the target").not.toContain("x-pair/");
  expect(JSON.stringify(item?.context?.["record"])).toContain(PLAN_FILE);
  expect(await hex.hookText("PostToolBatch")).toContain("Is this the whole answer path?");
});

/** The fence `#pair` as written, accessibility and `%% link` lines included: what Copy source owes the clipboard. */
const pairSource = (): string => {
  const record = readFileSync(join(FIXTURE, "plan_diagrams.md"), "utf8");
  return /```mermaid \{#pair[^\n]*\}\n([\s\S]*?)```/.exec(record)?.[1] ?? "";
};

test("the toolbar: Zoom in and Zoom out stop at 200% and 50% with aria-disabled, Fit returns to 100%, Copy source copies the raw source (S-3532, C-3541)", async ({
  hex,
  page,
}) => {
  test.setTimeout(300_000);
  // The clipboard of a test browser is not readable in every engine: the page's own write is caught.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        writeText: (text: string): Promise<void> => {
          Reflect.set(window, "__copied", text);
          return Promise.resolve();
        },
      },
    });
  });
  addFixture(hex);
  await hex.open(page, PLAN);
  const pair = blockOf(page, "pair");
  const img = await drawn(pair);
  const press = (name: string): Locator => pair.getByRole("button", { name, exact: true });
  const width = (): Promise<number> => img.evaluate((el: HTMLElement) => Number.parseFloat(el.style.width));
  const w0 = await width();
  const factor = async (): Promise<number> => Math.round(((await width()) / w0) * 100) / 100;

  // A button at its limit is `aria-disabled`, which Playwright treats as disabled: the press is forced, and a listener proves it reached the button.
  const atLimit = async (name: string): Promise<void> => {
    const button = press(name);
    await button.evaluate((el) => {
      Reflect.set(el, "__hits", 0);
      el.addEventListener("click", () => Reflect.set(el, "__hits", Number(Reflect.get(el, "__hits")) + 1), { once: true });
    });
    await button.click({ force: true });
    expect(await button.evaluate((el) => Reflect.get(el, "__hits") as number), `the press of ${name} at its limit reached the button`).toBe(1);
  };

  const up: number[] = [];
  for (let step = 0; step < 5; step += 1) {
    await (step < 4 ? press("Zoom in").click() : atLimit("Zoom in"));
    up.push(await factor());
  }
  expect(up, "four steps up to 200%, then the limit").toEqual([1.25, 1.5, 1.75, 2, 2]);
  await expect(press("Zoom in")).toHaveAttribute("aria-disabled", "true");
  await expect(press("Zoom out")).not.toHaveAttribute("aria-disabled", "true");
  await press("Fit").click();
  expect(await factor(), "Fit never enlarges").toBe(1);
  await expect(press("Zoom in")).not.toHaveAttribute("aria-disabled", "true");

  const down: number[] = [];
  for (let step = 0; step < 4; step += 1) {
    await (step < 2 ? press("Zoom out").click() : atLimit("Zoom out"));
    down.push(await factor());
  }
  expect(down, "two steps down to 50%, then the limit").toEqual([0.75, 0.5, 0.5, 0.5]);
  await expect(press("Zoom out")).toHaveAttribute("aria-disabled", "true");
  await press("Fit").click();
  expect(await factor()).toBe(1);

  await press("Copy source").click();
  await expect.poll(() => page.evaluate(() => typeof Reflect.get(window, "__copied"))).toBe("string");
  const copied = await page.evaluate(() => Reflect.get(window, "__copied") as string);
  expect(copied, "the fence as written, lifted lines included").toBe(pairSource());
});

/** The `pair` block's source is swapped in the page after the server let it through (or, with `prepend`, gains `source` in front): the engine's own answer is what the page shows. */
async function swapSource(page: Page, source: string, prepend = false): Promise<void> {
  await page.addInitScript(([to, keep]) => {
    const watch = new MutationObserver(() => {
      const block = document.querySelector("hex-diagram#x-pair");
      // The text alternative follows the source in the markup: with it present, the source is complete.
      if (block === null || block.querySelector("details.dg-text") === null) return;
      watch.disconnect();
      const hidden = block.querySelector("pre.src");
      if (hidden !== null) hidden.textContent = keep ? `${to}${hidden.textContent}` : to;
    });
    watch.observe(document, { childList: true, subtree: true });
  }, [source, prepend] as const);
}

// The kind `render` is the fails-render boot below (and bad-image for `failed`): "diagram failed to draw".
for (const [kind, source, pill, real] of [
  // The server's own table refuses `pie` first, so the engine's "unsupported" answer is reached only by a swap.
  ["unsupported, which stands for server and engine table skew", 'pie title Pets\n  "Dogs" : 3\n', /^diagram not rendered: \S/, false],
  ["parse without a line", "sequenceDiagram\n  A->>-B: hi\n", /^diagram error: \S/, true],
] as const) {
  test(`the client pill of an engine answer of kind ${kind} (C-3594, C-3590)`, async ({ hex, page }) => {
    test.setTimeout(300_000);
    addFixture(hex);
    if (!real) await swapSource(page, source);
    else {
      hex.editRecord(`${DIR}/plan_noline.md`, `# Plan: A parse error without a line\n\n## Objective\n\n\`\`\`mermaid {#pair}\n${source}\`\`\`\n`);
      hex.commit("add a diagram the engine rejects without a line");
    }
    await hex.open(page, real ? `/r/${DIR}/plan_noline.md` : PLAN);
    const pair = blockOf(page, "pair");
    await pair.scrollIntoViewIfNeeded();
    await expect(pillOf(pair)).toHaveText(pill, { timeout: 120_000 });
    expect(await pillOf(pair).innerText(), "the pill names no line").not.toContain("diagram line");
    await expect(pillOf(pair)).toHaveAttribute("state", "info");
    await expect(pair.locator(".stage")).toHaveCount(0);
    await expect(pair.locator("details.dg-src")).toHaveAttribute("open", /.*/);
    await expect(page.locator("hex-status")).toHaveText(await pillOf(pair).innerText());
    await expect(page.locator("hex-error")).toHaveCount(0);
  });
}

test("diagram-morph-focus: focus on a row survives an edit elsewhere in the record, and the drawing is not redrawn (S-3520)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await hex.open(page, PLAN);
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const pair = blockOf(page, "pair");
  await drawn(pair);
  const text = await openDetails(pair, "details.dg-text");
  const mark = text.locator("li[data-n]").nth(1).locator("a.cm");
  await mark.focus();
  await expect(mark).toBeFocused();
  const held = await pair.locator(".pic img").evaluate((img) => {
    Reflect.set(window, "__held", document.activeElement);
    Reflect.set(img, "__keep", true);
    Reflect.set(img.closest("hex-diagram") ?? img, "__keep", true);
    return document.activeElement?.getAttribute("aria-label") ?? "";
  });
  expect(held, "the mark of the second row has focus").toContain("Signed?");
  const src = await srcOf(pair.locator(".pic img"));

  // The edit is a paragraph away from every diagram.
  const record = readFileSync(join(FIXTURE, "plan_diagrams.md"), "utf8");
  hex.editRecord(PLAN_FILE, record.replace("Edit marker: untouched.", "Edit marker: edited."));
  await expect(page.locator("#record")).toContainText("Edit marker: edited.", { timeout: 30_000 });

  expect(await page.evaluate(() => document.activeElement === Reflect.get(window, "__held")), "the same row mark still has focus").toBe(true);
  await expect(mark).toBeFocused();
  expect(
    await pair.evaluate((el) => Reflect.get(el, "__keep") === true && Reflect.get(el.querySelector(".pic img") ?? el, "__keep") === true),
    "the block and its image are the elements they were",
  ).toBe(true);
  await expect(text, "Diagram as text stays open").toHaveAttribute("open", /.*/);
  expect(await srcOf(pair.locator(".pic img")), "the image is the same").toBe(src);
});

test("a configuration the engine refuses shows the refusal pill and opens the source (C-3594, C-3590)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  addFixture(hex);
  // The server's own gate refuses a directive first, so the hidden source is given one after the server let the page through.
  await swapSource(page, '%%{init: {"theme": "dark"}}%%\n', true);
  await hex.open(page, PLAN);
  const pair = blockOf(page, "pair");
  await pair.scrollIntoViewIfNeeded();
  await expect(pillOf(pair)).toHaveText("diagram refused: Mermaid found configuration in the source", { timeout: 120_000 });
  await expect(pair.locator(".stage")).toHaveCount(0);
  await expect(pair.locator("details.dg-src")).toHaveAttribute("open", /.*/);
  await expect(page.locator("hex-error")).toHaveCount(0);
});

/** The same test, with the engine frame set of the named test boot. */
const withBoot = (name: string) =>
  test.extend<{ hex: Console }>({
    hex: async ({}, use) => {
      const hex = await startConsole([], { HEX_TEST_FRAME_SET: join(HEX_UI, "frame", "dist", "test", name) });
      try {
        await use(hex);
      } finally {
        await hex.stop();
      }
    },
  });

/** A failed block: the pill, no stage, the source open, the text alternative kept. */
async function expectFailed(block: Locator, pill: string): Promise<void> {
  await expect(pillOf(block)).toHaveText(pill, { timeout: 40_000 });
  await expect(block.locator(".stage")).toHaveCount(0);
  await expect(block.locator(".pic img")).toHaveCount(0);
  await expect(block.locator("details.dg-src")).toHaveAttribute("open", /.*/);
  await expect(block.locator("details.dg-text")).toHaveCount(1);
}

withBoot("silent")("an engine that never answers shows the too-slow pill after 10 s (S-3564)", async ({ hex, page }) => {
  test.setTimeout(180_000);
  addFixture(hex);
  await hex.open(page, PLAN);
  const pair = blockOf(page, "pair");
  await pair.scrollIntoViewIfNeeded();
  await expectFailed(pair, "diagram too slow to draw");
  await expect(page.locator("hex-error")).toHaveCount(0);
});

withBoot("bad-image")("an image that does not decode shows the failed pill and opens the source (S-3589)", async ({ hex, page }) => {
  test.setTimeout(180_000);
  addFixture(hex);
  await hex.open(page, PLAN);
  const pair = blockOf(page, "pair");
  await pair.scrollIntoViewIfNeeded();
  await expectFailed(pair, FAILED);
  await expect(page.locator("hex-error")).toHaveCount(0);
});

withBoot("wrong-counts")("counts that disagree show the may-differ pill and keep the drawing (S-3569)", async ({ hex, page }) => {
  test.setTimeout(180_000);
  addFixture(hex);
  await hex.open(page, PLAN);
  const pair = blockOf(page, "pair");
  await drawn(pair);
  await expect(pillOf(pair)).toHaveText(MAY_DIFFER, { timeout: 20_000 });
  await expect(page.locator("hex-status")).toHaveText(MAY_DIFFER);
  await expect(pair.locator(".stage")).toHaveCount(1);
  await expect(pair.locator("details.dg-text")).toHaveCount(1);
  await expect(page.locator("hex-error")).toHaveCount(0);
});

withBoot("fails-render")("a failed engine: five failures, then Reload to draw more diagrams, and a press still draws (S-3584)", async ({ hex, page }) => {
  test.setTimeout(300_000);
  addFixture(hex);
  await probeEngine(page);
  await hex.open(page, PLAN);
  for (const [at, [id]] of TYPES.entries()) {
    const block = blockOf(page, id);
    await block.scrollIntoViewIfNeeded();
    if (at < 5) await expectFailed(block, FAILED);
    else {
      await expect(pillOf(block)).toHaveText(RELOAD, { timeout: 40_000 });
      await expect(block.locator(".stage"), "a waiting block keeps its stage").toHaveCount(1);
      await expect(block.getByRole("button", { name: "Draw diagram", exact: true })).toBeVisible();
    }
  }
  expect((await engineOf(page)).maxFrames, "never two frames").toBe(1);
  await expect(page.locator("hex-error")).toHaveCount(0);
});
