// S-3579: the time gates of the engine frame, run only with HEX_T11_BENCH=1, with `--workers=1
// --retries=0` and `--project=chromium|firefox|webkit` (the console config has no timing project).
// Each figure is a `BENCH` line with the 1-minute load beside it; one taken above load 2 is re-taken
// and the second counts. HEX_T11_BENCH=plant:<ms> serves a boot that busy-loops that long per render.
// Manual item, not run here: a headed check per engine that the SVG's forced-colours rules apply
// inside an image (C-3579 item 8); a pass is logged as a records request, and "Diagram as text" stays
// open under forced colours (C-3506 item 5). The owner runs it at the first dispatch of
// .github/workflows/diagram-frame-bench.yml.
// Report, T11R17.1, local and not a gate figure (this host's load was 15 to 75): the clicked class
// diagram at the caps measured 4.4 to 5.4 s at load 19 to 75 against the 4 s gate; decided by the
// idle-runner run. Fall-backs on TABLE (C-009) follow that run's figures, never a local one:
// a family over 300 ms gets the largest ladder weight that meets it, or Click below its smallest
// corpus fixture; a family over 4 s at the caps becomes Source until its caps are lowered.

import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium, firefox, test as plain, webkit } from "@playwright/test";
import type { BrowserServer, BrowserType, Page, TestInfo } from "@playwright/test";
import { addDiagramRecord } from "./diagram-fixtures.ts";
import type { Source } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";

const HEX_UI = join(import.meta.dirname, "..", "..");
const T11 = join(HEX_UI, "..", "hex", "tests", "fixtures", "t11");
const BUDGET = join(T11, "render", "budget");
const LADDER = join(T11, "bench");
const AT_CAP = join(T11, "at-cap");
const SMALL = readFileSync(join(T11, "frame", "small.mmd"), "utf8");

/** C-3579 item 1: the longest page stall of an automatic draw. */
const AUTO_STALL_MS = 300;
/** C-3579 item 2: the longest page stall of a clicked draw at the caps. */
const CLICK_STALL_MS = 4000;
/** C-3593 as C-3579 item 4 keeps it: the first drawing from the engine's creation, ten in view from first paint. */
const FIRST_DRAWING_MS = 1500;
const TEN_IN_VIEW_MS = 3000;
/** Above this 1-minute load a figure is taken again before it counts. */
const LOADED = 2;
/** C-3579 item 5: a ceiling is this factor times the largest growth measured. */
const CEILING_FACTOR = 1.25;
/** The memory method of the growth gate: 2.5 s after the last drawing, the median of three samples 1 s apart. */
const MEMORY_SETTLE_MS = 2500;
const MEMORY_SAMPLES = 3;
/** After the last image appears, its decode and paint still count against the page. */
const SETTLE_MS = 250;

const MODE = process.env.HEX_T11_BENCH ?? "";
const PLANT_MS = Number(/^plant:(\d+)$/.exec(MODE)?.[1] ?? 0);
const ON = MODE === "1" || PLANT_MS > 0;
const ENGINES = new Set(["chromium", "firefox", "webkit"]);

/** The longest gap between two consecutive ticks that overlaps `[from, to]`. */
function longestStall(ticks: readonly number[], from: number, to: number): number {
  let longest = 0;
  for (let i = 1; i < ticks.length; i += 1) {
    const before = ticks[i - 1] ?? 0;
    const after = ticks[i] ?? 0;
    if (after >= from && before <= to) longest = Math.max(longest, after - before);
  }
  return longest;
}

plain("bench_longest_stall: only a gap that overlaps the phase counts", () => {
  const ticks = [0, 16, 32, 400, 416, 432, 448];
  plain.expect(longestStall(ticks, 0, 20)).toBe(16);
  plain.expect(longestStall(ticks, 100, 200)).toBe(368);
  plain.expect(longestStall(ticks, 400, 448)).toBe(368);
  plain.expect(longestStall(ticks, 416, 448)).toBe(16);
  plain.expect(longestStall([], 0, 10)).toBe(0);
});

plain("bench_report: the ceiling is 1.25 times the largest 32-block growth, rounded up", () => {
  const figures = { idle: [300, 301, 299], samples: [500, 508, 510] };
  plain.expect(growthOf(figures.idle, figures.samples)).toEqual([200, 208, 210]);
  plain.expect(ceilingOf([200, 208, 190])).toBe(260);
  plain.expect(ceilingOf([340.4, 330])).toBe(426);
  plain.expect(ceilingOf([519])).toBe(649);
  const report = reportOf("chromium", 1.5, { idle: figures.idle, samples: figures.samples });
  plain.expect(report.ceilingMb).toBe(263);
  plain.expect(report.growthMb).toEqual([200, 208, 210]);
  plain.expect(report.load).toBe(1.5);
});

/** Each growth over the median idle figure, in MB. */
function growthOf(idle: readonly number[], samples: readonly number[]): number[] {
  const base = median(idle);
  return samples.map((sample) => Math.round((sample - base) * 10) / 10);
}

function median(values: readonly number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)] ?? 0;
}

/** The re-set ceiling in whole MB: the factor times the largest growth, rounded up. */
function ceilingOf(growths: readonly number[]): number {
  return Math.ceil(CEILING_FACTOR * Math.max(...growths) - 1e-9);
}

/** The JSON report of one memory scenario: the figures, their growth, the ceiling the rule gives and the 1-minute load. */
function reportOf(engine: string, load: number, figures: { idle: readonly number[]; samples: readonly number[] }) {
  const growthMb = growthOf(figures.idle, figures.samples);
  return { engine, load, idleMb: figures.idle, samplesMb: figures.samples, growthMb, ceilingMb: ceilingOf(growthMb) };
}

/** A copy of the real boot that spins for `ms` before every render, served as a test frame set. */
function plantedFrameSet(ms: number): string {
  const dist = join(HEX_UI, "frame", "dist");
  const dir = mkdtempSync(join(tmpdir(), "hex-bench-boot-"));
  mkdirSync(dir, { recursive: true });
  copyFileSync(join(dist, "frame.html"), join(dir, "frame.html"));
  const boot = readFileSync(join(dist, "boot.js"), "utf8");
  const spin = `{let t0=performance.now();while(performance.now()-t0<${String(ms)});}`;
  const planted = boot.replace(/let\{id:(\w),src:(\w)\}=(\w)\.data;/, (head) => `${head}${spin}`);
  if (planted === boot) throw new Error("bench: the real boot has no render handler to plant a busy loop in");
  writeFileSync(join(dir, "boot.js"), planted);
  return dir;
}

const bench = test.extend<{ hex: Console }>({
  hex: async ({}, use) => {
    const env: Record<string, string> = PLANT_MS > 0 ? { HEX_TEST_FRAME_SET: plantedFrameSet(PLANT_MS) } : {};
    const hex = await startConsole([], env);
    try {
      await use(hex);
    } finally {
      await hex.stop();
    }
  },
});

interface Marks {
  ticks: number[];
  engine: number;
  ready: number;
  press: number;
  imgs: number[];
}

/** Records, on the page's own clock, every animation frame, the engine's creation and ready, the first press and each image. */
async function probe(page: Page): Promise<void> {
  await page.addInitScript(() => {
    if (window !== window.top) return;
    const marks: Marks = { ticks: [], engine: -1, ready: -1, press: -1, imgs: [] };
    Reflect.set(window, "__bench", marks);
    const tick = (): void => {
      marks.ticks.push(performance.now());
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    new MutationObserver(() => {
      const now = performance.now();
      if (marks.engine < 0 && document.querySelector("iframe") !== null) marks.engine = now;
      const count = document.querySelectorAll(".pic img").length;
      while (marks.imgs.length < count) marks.imgs.push(now);
    }).observe(document, { childList: true, subtree: true });
    addEventListener("message", (event) => {
      const data: unknown = event.data;
      if (marks.ready < 0 && typeof data === "object" && data !== null && Reflect.get(data, "type") === "ready") marks.ready = performance.now();
    });
    addEventListener("click", () => {
      if (marks.press < 0) marks.press = performance.now();
    }, true);
  });
}

const marksOf = (page: Page): Promise<Marks> => page.evaluate(() => Reflect.get(window, "__bench") as Marks);

const load1 = (): number => Number(readFileSync("/proc/loadavg", "utf8").split(" ")[0]);

interface Figure {
  ms: number;
  load: number;
}

/** Runs `take`; a figure taken at a load above 2 is taken once more, both are printed and the second counts. */
async function counted(scenario: string, engine: string, bound: number, take: () => Promise<number>): Promise<Figure> {
  const attempts: Figure[] = [];
  for (let attempt = 1; attempt <= 2; attempt += 1) {
    const ms = Math.round(await take());
    const figure = { ms, load: load1() };
    attempts.push(figure);
    const line = `BENCH ${JSON.stringify({ scenario, engine, attempt, bound, ms, load: figure.load, plant: PLANT_MS })}`;
    console.log(line);
    test.info().annotations.push({ type: "bench", description: line });
    if (figure.load <= LOADED) break;
  }
  return attempts[attempts.length - 1] ?? { ms: Infinity, load: load1() };
}

/** Every pid under `root`, itself included, from the parent links in /proc. */
function treeOf(root: number): number[] {
  const parent = new Map<number, number>();
  for (const name of readdirSync("/proc")) {
    if (!/^\d+$/.test(name)) continue;
    try {
      const stat = readFileSync(`/proc/${name}/stat`, "utf8");
      parent.set(Number(name), Number(stat.slice(stat.lastIndexOf(")") + 2).split(" ")[1]));
    } catch {
      // The process ended between the listing and the read.
    }
  }
  const found = [root];
  for (const pid of found) for (const [child, up] of parent) if (up === pid && !found.includes(child)) found.push(child);
  return found;
}

/** Proportional set size of the server's process tree, in MB. */
function pssMb(server: BrowserServer): number {
  let kb = 0;
  for (const pid of treeOf(server.process().pid ?? 0)) {
    try {
      kb += Number(/^Pss:\s+(\d+) kB/m.exec(readFileSync(`/proc/${String(pid)}/smaps_rollup`, "utf8"))?.[1] ?? 0);
    } catch {
      // A process of another user or one that ended: it holds nothing of the page's.
    }
  }
  return kb / 1024;
}

/** The settled figure: three samples 1 s apart, after 2.5 s of quiet. */
async function sampled(page: Page, server: BrowserServer): Promise<number[]> {
  await page.waitForTimeout(MEMORY_SETTLE_MS);
  const out: number[] = [];
  for (let i = 0; i < MEMORY_SAMPLES; i += 1) {
    if (i > 0) await sleep(1000);
    out.push(Math.round(pssMb(server) * 10) / 10);
  }
  return out;
}

/** Its own browser per call: a server of `type`, one connected page, both closed after `run`. */
async function inBrowser<T>(type: BrowserType, run: (page: Page, server: BrowserServer) => Promise<T>): Promise<T> {
  const server = await type.launchServer();
  try {
    const browser = await type.connect(server.wsEndpoint());
    try {
      const page = await (await browser.newContext({ viewport: { width: 1280, height: 12_000 } })).newPage();
      return await run(page, server);
    } finally {
      await browser.close();
    }
  } finally {
    await server.close();
  }
}

/** Idle page first, then `act` on the same page; growth is the settled figure over the idle one. */
async function growth(engine: string, hex: Console, act: (page: Page) => Promise<void>): Promise<ReturnType<typeof reportOf>> {
  const type = { chromium, firefox, webkit }[engine as "chromium"];
  return inBrowser(type, async (page, server) => {
    await hex.open(page, "/");
    const idle = await sampled(page, server);
    await act(page);
    return reportOf(engine, load1(), { idle, samples: await sampled(page, server) });
  });
}

/** A source pool of the budget and small ladder fixtures, cycled to `count` blocks. */
function typical(count: number, ladder: readonly string[]): Source[] {
  const pool = [...AUTO.map((f) => source(BUDGET, f)), ...ladder.map((f) => source(LADDER, f))];
  return Array.from({ length: count }, (_, i) => ({ ...(pool[i % pool.length] as Source), name: `t${String(i).padStart(2, "0")}` }));
}

const LADDERS = readdirSync(LADDER).filter((f) => f.endsWith(".mmd")).sort();
const SMALL_LADDER = LADDERS.filter((f) => /-(05|10|20)\.mmd$/.test(f));

/** Presses every "Draw diagram" as it appears (blocks upgrade late), scrolls to the undrawn automatic ones, and resolves when each block holds an image or a pill. */
async function drawAll(page: Page, timeout: number): Promise<void> {
  await page.waitForFunction(
    () => {
      for (const button of document.querySelectorAll<HTMLButtonElement>("hex-diagram button")) if (button.textContent === "Draw diagram") button.click();
      const blocks = [...document.querySelectorAll("hex-diagram")];
      const open = blocks.filter((b) => b.querySelector(".pic img") === null && b.querySelector("hex-pill.dg-pill") === null);
      // An automatic block draws only within a viewport of the view: bring the first one in.
      open[0]?.scrollIntoView({ block: "center" });
      return blocks.length > 0 && open.length === 0;
    },
    undefined,
    { timeout, polling: 500 },
  );
}

function writeReport(info: TestInfo, name: string, body: unknown): void {
  const path = info.outputPath(`${name}-${info.project.name}.json`);
  mkdirSync(info.outputDir, { recursive: true });
  writeFileSync(path, `${JSON.stringify(body, null, 2)}\n`);
  console.log(`BENCH_REPORT ${JSON.stringify({ name, ...(body as object) })}`);
  info.annotations.push({ type: "bench-report", description: path });
}

/** Auto-drawn budget fixtures: every file but the `-over` ones, which the server marks for a click. */
const AUTO = readdirSync(BUDGET).filter((f) => f.endsWith(".mmd") && !f.endsWith("-over.mmd")).sort();
const CAPS = readdirSync(AT_CAP).filter((f) => f.endsWith(".mmd")).sort();

const source = (dir: string, file: string): Source => ({ name: file.replace(/\.mmd$/, ""), src: readFileSync(join(dir, file), "utf8") });

/** Opens `path`, waits for the first image, and gives back the marks once the last image has settled. */
async function drawn(hex: Console, page: Page, path: string, images: number, press: boolean): Promise<Marks> {
  await hex.open(page, path);
  const block = page.locator("hex-diagram").first();
  await expect(block).toBeVisible();
  if (press) {
    const draw = await block.locator(".pic").getAttribute("data-draw");
    if (draw === "click") await block.getByRole("button", { name: "Draw diagram" }).click();
  }
  await expect(page.locator("hex-diagram .pic img")).toHaveCount(images, { timeout: 90_000 });
  await page.waitForTimeout(SETTLE_MS + 50);
  return marksOf(page);
}

bench.describe("diagram_frame_bench", () => {
  bench.beforeEach(({}, info) => {
    bench.skip(!ON, "set HEX_T11_BENCH=1 to run the bench");
    bench.skip(!ENGINES.has(info.project.name), "the bench runs in chromium, firefox and webkit only");
  });

  for (const file of AUTO) {
    bench(`automatic draw stall at ${file} is at most ${String(AUTO_STALL_MS)} ms`, async ({ hex, page }, info) => {
      test.setTimeout(240_000);
      const path = addDiagramRecord(hex, "docs/bench-auto.md", [source(BUDGET, file)]);
      await probe(page);
      const figure = await counted(`auto:${file}`, info.project.name, AUTO_STALL_MS, async () => {
        const marks = await drawn(hex, page, path, 1, false);
        const draw = await page.locator("hex-diagram .pic").first().getAttribute("data-draw");
        expect(draw, `${file} must draw on its own`).toBe("auto");
        const from = marks.ready >= 0 ? marks.ready : marks.engine;
        return longestStall(marks.ticks, from, (marks.imgs[0] ?? 0) + SETTLE_MS);
      });
      expect(figure.ms, `${file}: longest page stall of the draw, load ${String(figure.load)}`).toBeLessThanOrEqual(AUTO_STALL_MS);
    });
  }

  for (const file of CAPS) {
    bench(`clicked draw stall at the caps of ${file} is at most ${String(CLICK_STALL_MS)} ms`, async ({ hex, page }, info) => {
      test.setTimeout(240_000);
      const path = addDiagramRecord(hex, "docs/bench-caps.md", [source(AT_CAP, file)]);
      await probe(page);
      const figure = await counted(`click:${file}`, info.project.name, CLICK_STALL_MS, async () => {
        const marks = await drawn(hex, page, path, 1, true);
        const from = marks.press >= 0 ? marks.press : marks.engine;
        return longestStall(marks.ticks, from, (marks.imgs[0] ?? 0) + SETTLE_MS);
      });
      expect(figure.ms, `${file}: longest page stall of the draw, load ${String(figure.load)}`).toBeLessThanOrEqual(CLICK_STALL_MS);
    });
  }

  bench(`the first drawing comes within ${String(FIRST_DRAWING_MS)} ms of the engine's creation and ten in view within ${String(TEN_IN_VIEW_MS)} ms of first paint`, async ({ hex, page }, info) => {
    test.setTimeout(240_000);
    const sources = Array.from({ length: 10 }, (_, i) => {
      const name = `d${String(i).padStart(2, "0")}`;
      return { name, src: SMALL.replace("Start", `Start ${name}`) };
    });
    const path = addDiagramRecord(hex, "docs/bench-ten.md", sources);
    // Tall enough that all ten blocks are in view, so none waits for a scroll.
    await page.setViewportSize({ width: 1280, height: 6000 });
    await probe(page);
    const times = { first: 0, ten: 0 };
    await counted("first-and-ten", info.project.name, TEN_IN_VIEW_MS, async () => {
      const marks = await drawn(hex, page, path, 10, false);
      const paint = await page.evaluate(() => {
        const entry = performance.getEntriesByName("first-contentful-paint")[0] ?? performance.getEntriesByName("first-paint")[0];
        return entry?.startTime ?? -1;
      });
      expect(paint, "the engine reports a first paint").toBeGreaterThanOrEqual(0);
      const lowest = await page.locator("hex-diagram").last().evaluate((el) => el.getBoundingClientRect().bottom);
      expect(lowest, "all ten blocks are in the viewport").toBeLessThan(6000);
      times.first = (marks.imgs[0] ?? 0) - marks.engine;
      times.ten = (marks.imgs[9] ?? 0) - paint;
      console.log(`BENCH ${JSON.stringify({ scenario: "first-drawing", engine: info.project.name, bound: FIRST_DRAWING_MS, ms: Math.round(times.first), load: load1(), plant: PLANT_MS })}`);
      return times.ten;
    });
    expect.soft(times.first, "first drawing from the engine's creation").toBeLessThanOrEqual(FIRST_DRAWING_MS);
    expect.soft(times.ten, "ten in view from first paint").toBeLessThanOrEqual(TEN_IN_VIEW_MS);
  });

  // Reports, not gates: each prints a BENCH_REPORT line and writes a JSON artifact with the 1-minute load.
  bench("memory report: ten diagrams, 300 redraws and 32 blocks over the idle page", async ({ hex }, info) => {
    test.setTimeout(900_000);
    const engine = info.project.name;
    const record = (name: string, sources: Source[]): string => addDiagramRecord(hex, `docs/bench-${name}.md`, sources);
    const draw = async (page: Page, path: string, count: number): Promise<void> => {
      await hex.open(page, path);
      await drawAll(page, 300_000);
      await expect(page.locator("hex-diagram .pic img")).toHaveCount(count);
    };
    const ten = typical(10, LADDERS.filter((f) => /-(05|10)\.mmd$/.test(f)));
    const tenPath = record("mem-ten", ten);
    const redrawPath = record("mem-redraw", [{ name: "one", src: SMALL }]);
    const manyPath = record("mem-32", typical(32, SMALL_LADDER));
    const tenReport = await growth(engine, hex, (page) => draw(page, tenPath, 10));
    const redrawReport = await growth(engine, hex, async (page) => {
      await draw(page, redrawPath, 1);
      await page.evaluate(async () => {
        const block = document.querySelector("hex-diagram") as unknown as { draw(): Promise<void> };
        for (let i = 0; i < 300; i += 1) await block.draw();
      });
    });
    const manyReport = await growth(engine, hex, (page) => draw(page, manyPath, 32));
    writeReport(info, "memory", {
      engine,
      rule: `ceiling = ${String(CEILING_FACTOR)} x the largest 32-block growth, rounded up, both variants held`,
      reference: "adr_0035 C-3579 items 6 and 7: ten diagrams +92, +107, +161 MB; 10 to 30 drawings +41, +36 MB in chromium and webkit",
      ten: tenReport,
      redraw300: redrawReport,
      blocks32: manyReport,
      ceilingMb: manyReport.ceilingMb,
    });
  });

  bench("image report: every ladder fixture draws once and the largest encoded URL is measured", async ({ hex, page }, info) => {
    test.setTimeout(900_000);
    const sources = [...LADDERS.map((f) => source(LADDER, f)), ...CAPS.map((f) => source(AT_CAP, f))];
    const path = addDiagramRecord(hex, "docs/bench-images.md", sources);
    await hex.open(page, path);
    await drawAll(page, 600_000);
    const blocks = await page.locator("hex-diagram").evaluateAll((all) =>
      all.map((b) => ({ src: b.querySelector(".pic img")?.getAttribute("src")?.length ?? 0, pill: b.querySelector("hex-pill.dg-pill")?.textContent ?? "" })),
    );
    const rows = blocks.map((b, i) => ({ name: sources[i]?.name ?? "", urlLength: b.src, failed: b.src === 0 ? b.pill : "" }));
    const largest = rows.reduce((a, b) => (b.urlLength > a.urlLength ? b : a));
    writeReport(info, "images", { engine: info.project.name, load: load1(), largest, failed: rows.filter((r) => r.failed !== ""), rows });
    expect(rows.filter((r) => r.failed !== ""), "fixtures that did not draw").toEqual([]);
  });
});
