// S-3583 (C-3574 item 4): a draw starts once 300 ms have passed since the last scroll, wheel, key
// or pointer event, measured by a timer that each event restarts. The page's clock is driven by
// `page.clock`, and the engine frame reports each `render` it receives.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { addDiagramRecord } from "./diagram-fixtures.ts";
import { expect, test } from "./fixtures.ts";

const SMALL = readFileSync(
  join(import.meta.dirname, "..", "..", "..", "hex", "tests", "fixtures", "t11", "frame", "small.mmd"),
  "utf8",
);

test("no render before 300 ms of quiet, and one within 2 s after input stops", async ({ hex, page }) => {
  test.setTimeout(120_000);
  const path = addDiagramRecord(
    hex,
    "docs/idle.md",
    ["one", "two", "three"].map((name) => ({ name, src: SMALL.replace("Start", `Start ${name}`) })),
  );
  await page.addInitScript(() => {
    if (window !== window.top) {
      addEventListener("message", (event) => {
        const data: unknown = event.data;
        if (typeof data === "object" && data !== null && Reflect.get(data, "type") === "render") parent.postMessage({ probe: "render" }, "*");
      });
      return;
    }
    Reflect.set(window, "__renders", 0);
    // Input reaches the page on its own queue: this count says when an event has been handled.
    Reflect.set(window, "__events", 0);
    for (const type of ["scroll", "wheel", "keydown", "pointermove", "pointerdown"]) {
      addEventListener(type, () => Reflect.set(window, "__events", Number(Reflect.get(window, "__events")) + 1), { capture: true });
    }
    addEventListener("message", (event) => {
      const data: unknown = event.data;
      if (typeof data === "object" && data !== null && Reflect.get(data, "probe") === "render") {
        Reflect.set(window, "__renders", Number(Reflect.get(window, "__renders")) + 1);
      }
    });
  });
  const renders = (): Promise<number> => page.evaluate(() => Number(Reflect.get(window, "__renders")));
  const events = (): Promise<number> => page.evaluate(() => Number(Reflect.get(window, "__events")));
  const frames = (): Promise<number> => page.evaluate(() => document.querySelectorAll("iframe").length);

  // The page's clock stands still from the start: only `runFor` moves it.
  const now = Date.now();
  await page.clock.install({ time: now });
  await page.clock.pauseAt(now + 1000);
  await hex.open(page, path);
  await expect(page.locator("hex-diagram")).toHaveCount(3);

  // Two seconds of input, one event every 200 ms: scroll, wheel, key and pointer in turn.
  let step = 0;
  const inputs = [
    // A scroll event the page may or may not produce by itself, so one is dispatched.
    () => page.evaluate(() => { window.dispatchEvent(new Event("scroll")); }),
    () => page.mouse.wheel(0, 50),
    () => page.keyboard.press("Shift"),
    () => page.mouse.move(40 + (step += 1), 40),
    () => page.mouse.down().then(() => page.mouse.up()),
  ];
  for (let i = 0; i < 10; i += 1) {
    await page.clock.runFor(200);
    const before = await events();
    await inputs[i % inputs.length]?.();
    await expect.poll(events, { message: `input ${String(i)} reached the page` }).toBeGreaterThan(before);
  }
  expect(await renders(), "no render while input keeps coming").toBe(0);
  expect(await frames(), "no engine either").toBe(0);

  await page.clock.runFor(299);
  expect(await renders(), "no render before 300 ms of quiet").toBe(0);
  expect(await frames()).toBe(0);

  await page.clock.runFor(2000);
  await expect.poll(renders, { message: "a render within 2 s after the input stopped", timeout: 60_000 }).toBeGreaterThan(0);
  await page.clock.resume();
  await expect(page.locator("hex-diagram .pic img")).toHaveCount(3, { timeout: 90_000 });
});
