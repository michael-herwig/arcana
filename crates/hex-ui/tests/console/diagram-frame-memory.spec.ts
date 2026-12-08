// S-3578 (C-3579 item 5): the page of the 32-block record grows its browser by at most a ceiling per
// engine over the idle console page. The spec starts its own browser per engine (`launchServer`), so
// the browsers of other workers do not count, and sums proportional set size over that server's
// process tree. Run it with `--workers=1`. The record is `t11/frame/memory-32.md`: the seven release
// 1 examples plus three median flowcharts of the cost note, repeated to 32 blocks.

import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium, firefox, test as plain, webkit } from "@playwright/test";
import type { BrowserServer, BrowserType, Page } from "@playwright/test";
import { expect, test } from "./fixtures.ts";

const RECORD = readFileSync(join(import.meta.dirname, "..", "..", "..", "hex", "tests", "fixtures", "t11", "frame", "memory-32.md"), "utf8");

/** C-3579 item 5, in MB over the idle page; T11R17's bench re-sets them by a C-002 integration commit. */
const CEILING_MB: Record<string, number> = { chromium: 208, firefox: 340, webkit: 519 };
const TYPES: Record<string, BrowserType> = { chromium, firefox, webkit };
/** The settled figure: three samples 1 s apart, 2.5 s after the last drawing. */
const SETTLE_MS = 2500;
const SAMPLES = 3;

function median(values: readonly number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)] ?? 0;
}

plain("memory_record: 32 mermaid blocks, each of the ten sources three or four times", () => {
  const sources = [...RECORD.matchAll(/```mermaid\n([\s\S]*?)\n```/g)].map((m) => m[1] ?? "");
  plain.expect(sources).toHaveLength(32);
  plain.expect(new Set(sources).size).toBe(10);
  plain.expect(median([3, 1, 2])).toBe(2);
});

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

/** Three samples 1 s apart after 2.5 s of quiet; the page's `iframe` count is read at each. */
async function sampled(page: Page, server: BrowserServer): Promise<{ mb: number[]; frames: number[] }> {
  await page.waitForTimeout(SETTLE_MS);
  const mb: number[] = [];
  const frames: number[] = [];
  for (let i = 0; i < SAMPLES; i += 1) {
    if (i > 0) await sleep(1000);
    mb.push(Math.round(pssMb(server) * 10) / 10);
    frames.push(await page.evaluate(() => document.querySelectorAll("iframe").length));
  }
  return { mb, frames };
}

/** Scrolls to the first undrawn block and presses every "Draw diagram" until each block holds an image or a pill. */
async function drawAll(page: Page): Promise<void> {
  await page.waitForFunction(
    () => {
      for (const button of document.querySelectorAll<HTMLButtonElement>("hex-diagram button")) if (button.textContent === "Draw diagram") button.click();
      const blocks = [...document.querySelectorAll("hex-diagram")];
      const open = blocks.filter((b) => b.querySelector(".pic img") === null && b.querySelector("hex-pill.dg-pill") === null);
      open[0]?.scrollIntoView({ block: "center" });
      return blocks.length > 0 && open.length === 0;
    },
    undefined,
    { timeout: 300_000, polling: 500 },
  );
}

test("memory_32_blocks: growth over the idle page stays within the engine's ceiling, one iframe at most", async ({ hex }, info) => {
  test.setTimeout(600_000);
  const engine = info.project.name;
  const type = TYPES[engine];
  test.skip(type === undefined, "the memory gate runs in chromium, firefox and webkit only");
  if (type === undefined) return;
  hex.editRecord("docs/memory-32.md", RECORD);
  hex.commit("memory record");
  const server = await type.launchServer();
  try {
    const browser = await type.connect(server.wsEndpoint());
    try {
      const context = await browser.newContext({ viewport: info.project.use.viewport ?? { width: 1280, height: 720 } });
      const page = await context.newPage();
      await hex.open(page, "/");
      const idle = await sampled(page, server);
      await hex.open(page, "/r/docs/memory-32.md");
      await expect(page.locator("hex-diagram")).toHaveCount(32);
      await drawAll(page);
      await expect(page.locator("hex-diagram .pic img")).toHaveCount(32);
      const drawn = await sampled(page, server);
      const growth = Math.round((median(drawn.mb) - median(idle.mb)) * 10) / 10;
      const load = readFileSync("/proc/loadavg", "utf8").split(" ")[0];
      const report = { engine, load, idleMb: idle.mb, drawnMb: drawn.mb, growthMb: growth, ceilingMb: CEILING_MB[engine], frames: [...idle.frames, ...drawn.frames] };
      console.log(`MEMORY ${JSON.stringify(report)}`);
      mkdirSync(info.outputDir, { recursive: true });
      writeFileSync(info.outputPath(`memory-${engine}.json`), `${JSON.stringify(report, null, 2)}\n`);
      expect(Math.max(...report.frames), "iframes at every sample").toBeLessThanOrEqual(1);
      expect(growth, `growth over the idle page, load ${String(load)}`).toBeLessThanOrEqual(CEILING_MB[engine] ?? 0);
    } finally {
      await browser.close();
    }
  } finally {
    await server.close();
  }
});
