// S-3562, S-3591 (C-3594, C-3575): hostile sources and hostile answers, in three engines.
//   - every file of `fixtures/diagrams/hostile/`: through the page (a refusal never gets a frame, so never a
//     `render`; the rest leave no `svg`, no dialog and no stray request in the page) and raw to the real boot
//     (every answer's SVG and the engine's own document pass the DOM scan; no request leaves; the engine lives on);
//   - the five GHSA fixtures and the seven label fixtures on three paths (page, raw real boot, raw `no-guard` boot)
//     against `fixtures/t11/frame-security/outcomes.toml`, which was written before the first run;
//   - the `hostile-drawn` boot's image: nothing runs, no request leaves, no navigation happens.
// The expected outcomes were written before the first run; one expectation changed after it, by a coordinator ruling:
// the CSP event multiplicity of GHSA-7rqq became "`img-src` only, at least one". The two xlink and image label
// cases were added after that run. A mismatch is otherwise a finding.
// The frame scan runs after `draw()` has cleared the engine's surface, so it sees only what a render leaves behind;
// the drawn SVG itself is scanned from the reply's two strings.

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { addDiagramRecord } from "./diagram-fixtures.ts";
import { expect, test as plain } from "./fixtures.ts";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";
import type { Frame, Page, Request } from "@playwright/test";

const HEX_UI = join(import.meta.dirname, "..", "..");
const FIXTURES = join(HEX_UI, "..", "hex", "tests", "fixtures");
const HOSTILE_DIR = join(FIXTURES, "diagrams", "hostile");
const SECURITY_DIR = join(FIXTURES, "t11", "frame-security");
const DIRS: Record<string, string> = { hostile: HOSTILE_DIR, "frame-security": SECURITY_DIR };
const FLOW = "flowchart TD\n  A-->B\n";

type Value = string | number | string[];
type Case = Record<string, Value>;

/** The `[[case]]` tables of a TOML file whose values are JSON-shaped (strings, integers, string arrays). */
function parseCases(text: string): Case[] {
  const cases: Case[] = [];
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (line === "" || line.startsWith("#")) continue;
    if (line === "[[case]]") {
      cases.push({});
      continue;
    }
    const at = line.indexOf(" = ");
    const current = cases.at(-1);
    if (at < 0 || current === undefined) throw new Error(`cannot read ${line}`);
    current[line.slice(0, at)] = JSON.parse(line.slice(at + 3)) as Value;
  }
  return cases;
}

const OUTCOMES = parseCases(readFileSync(join(SECURITY_DIR, "outcomes.toml"), "utf8"));
const RECORD = parseCases(readFileSync(join(FIXTURES, "t11", "hostile", "outcomes.toml"), "utf8"));

interface Fixture {
  name: string;
  src: string;
  /** What the server's preflight and reader make of it: `outline` or `refused`. */
  expect: string;
}

const HOSTILE: Fixture[] = readdirSync(HOSTILE_DIR)
  .filter((file) => file.endsWith(".mmd"))
  .sort()
  .map((name) => ({
    name,
    src: readFileSync(join(HOSTILE_DIR, name), "utf8"),
    expect: String(RECORD.find((c) => c["file"] === name)?.["outcome"] ?? "unlisted"),
  }));

/**
 * The DOM scan of C-3594, as source so one body runs in the frame and, over parsed SVG, in a blank page.
 * It is deliberately stricter than the boot's cleaning (`formaction` and any `http(s)://` value are flagged though
 * `cleanDrawing` strips neither): a drawing carrying one fails loudly, and the boot gets a fix then.
 */
const scan = (root: ParentNode): string[] => {
  const found: string[] = [];
  if (root.querySelector("parsererror")) found.push("not well-formed");
  for (const el of Array.from(root.querySelectorAll("*"))) {
    const tag = el.localName.toLowerCase();
    if (["script", "iframe", "object", "embed", "form"].includes(tag)) found.push(`<${tag}>`);
    if (tag === "style" && /@import|url\(\s*['"]?https?:/i.test(el.textContent)) found.push("style imports or fetches");
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      const value = attr.value;
      if (name.startsWith("on")) found.push(`${tag} ${name}`);
      else if (/javascript:/i.test(value)) found.push(`javascript: in ${tag} ${name}`);
      else if (name === "formaction") found.push(`${tag} formaction`);
      else if ((name === "href" || name.endsWith(":href")) && !value.startsWith("#")) found.push(`${tag} ${name} not a fragment`);
      else if (name === "src" && !value.startsWith("data:")) found.push(`${tag} src not data`);
      else if (!name.startsWith("xmlns") && /\bhttps?:\/\//i.test(value)) found.push(`external URL in ${tag} ${name}`);
    }
  }
  return found;
};

const scanRaw = (frame: Frame): Promise<string[]> => frame.evaluate<string[]>(`(${scan.toString()})(document)`);

/** What the frame's own document holds before any render (its two `script` tags); a scan reports only what is added. */
const baselines = new WeakMap<Frame, string[]>();

async function scanFrame(frame: Frame): Promise<string[]> {
  const rest = [...(baselines.get(frame) ?? [])];
  return (await scanRaw(frame)).filter((found) => {
    const at = rest.indexOf(found);
    if (at < 0) return true;
    rest.splice(at, 1);
    return false;
  });
}
const scanMarkup = (blank: Page, markup: string): Promise<string[]> =>
  blank.evaluate<string[]>(`(${scan.toString()})(new DOMParser().parseFromString(${JSON.stringify(markup)}, "image/svg+xml"))`);

// The violations that matter are asserted per fixture; the shared guard would fail on the expected `img-src` one.
const quiet = plain.extend<{ noGuard: Console }>({
  consoleGuard: async ({}, use) => { await use(undefined); },
  noGuard: async ({}, use) => {
    const hex = await startConsole([], { HEX_TEST_FRAME_SET: join(HEX_UI, "frame", "dist", "test", "no-guard") });
    try {
      await use(hex);
    } finally {
      await hex.stop();
    }
  },
});

const drawnBoot = plain.extend<{ hex: Console }>({
  hex: async ({}, use) => {
    const hex = await startConsole([], { HEX_TEST_FRAME_SET: join(HEX_UI, "frame", "dist", "test", "hostile-drawn") });
    try {
      await use(hex);
    } finally {
      await hex.stop();
    }
  },
});

interface Reply {
  type: string;
  id?: number;
  kind?: string;
  message?: string;
  light?: string;
  dark?: string;
}

/** What one raw `render` did. */
interface Observed {
  reply: Reply | null;
  requests: string[];
  violations: string[];
  frameScan: string[];
  svgScan: string[];
}

const frameHash = async (page: Page): Promise<string> => {
  const hash = await page.locator('meta[name="hex-frame"]').getAttribute("content");
  if (!hash) throw new Error("the page names no frame set");
  return hash;
};

/** Embeds the console's own `frame.html` in a plain page, as the client would, and resolves once the engine said `ready`. */
async function rawFrame(hex: Console, page: Page): Promise<Frame> {
  hex.editRecord("docs/plain.md", "# Plain\n\nNo diagram.\n");
  hex.commit("plain");
  await hex.open(page, "/r/docs/plain.md");
  const url = new URL(`/d/${await frameHash(page)}/frame.html`, page.url()).href;
  await page.evaluate((src) => {
    const seen: Reply[] = [];
    Reflect.set(window, "__replies", seen);
    const frame = document.createElement("iframe");
    frame.id = "engine";
    frame.setAttribute("sandbox", "allow-scripts");
    addEventListener("message", (event) => {
      if (event.source === frame.contentWindow) seen.push(event.data as Reply);
    });
    frame.src = src;
    document.body.append(frame);
  }, url);
  await page.waitForFunction(() => (Reflect.get(window, "__replies") as Reply[]).some((m) => m.type === "ready"));
  const frame = page.frames().find((f) => f.url() === url);
  if (!frame) throw new Error(`no frame at ${url}`);
  await frame.evaluate(() => {
    Reflect.set(window, "__csp", []);
    document.addEventListener("securitypolicyviolation", (e) => (Reflect.get(window, "__csp") as string[]).push(e.effectiveDirective));
  });
  baselines.set(frame, await scanRaw(frame));
  return frame;
}

/** Posts one `render` and resolves to the answer for `id`, or null after `ms`. */
function ask(page: Page, id: number, src: string, ms: number): Promise<Reply | null> {
  return page.evaluate(
    ({ id, src, ms }) =>
      new Promise<Reply | null>((resolve) => {
        const seen = Reflect.get(window, "__replies") as Reply[];
        const timer = setTimeout(() => {
          clearInterval(poll);
          resolve(null);
        }, ms);
        const poll = setInterval(() => {
          const found = seen.find((m) => m.id === id && (m.type === "drawn" || m.type === "error"));
          if (!found) return;
          clearTimeout(timer);
          clearInterval(poll);
          resolve(found);
        }, 20);
        (document.getElementById("engine") as HTMLIFrameElement).contentWindow?.postMessage({ v: 2, type: "render", id, src }, "*");
      }),
    { id, src, ms },
  );
}

/**
 * The failure text an engine gives a request its CSP blocked, measured on GHSA-7rqq's `<img src="x">`: Chromium
 * emits `request` and then `requestfailed` with "csp"; Firefox and WebKit emit no request event at all for a
 * blocked load, so there is nothing to drop there and every request they report counts as one that left.
 */
const CSP_FAILURE: Record<string, string | undefined> = { chromium: "csp" };

/** Sends `src` raw to the engine and gathers everything the answer left behind. */
async function observe(page: Page, frame: Frame, blank: Page, id: number, src: string): Promise<Observed> {
  const sent: Request[] = [];
  const settled = new Set<Request>();
  const onRequest = (r: Request): void => {
    if (!r.url().startsWith("data:") && !r.url().startsWith("blob:")) sent.push(r);
  };
  const onSettled = (r: Request): void => void settled.add(r);
  page.on("request", onRequest);
  page.on("requestfinished", onSettled);
  page.on("requestfailed", onSettled);
  const reply = await ask(page, id, src, 60_000);
  // Sentinel: the page's own request is only the control that the listener sees a request at all. Page and frame
  // requests are not ordered against each other, so the sentinel bounds nothing: the poll waits until every
  // request seen so far has finished or failed, and a request the engine issues later than that is not seen.
  const sentinel = `/healthz?sentinel=${String(id)}`;
  try {
    await page.evaluate((path) => fetch(path).then((r) => r.text()).then(() => true, () => false), sentinel);
    await expect.poll(() => sent.filter((r) => !r.url().endsWith(sentinel) && !settled.has(r)).map((r) => r.url()), { message: `the requests of answer ${String(id)} settled`, timeout: 10_000 }).toEqual([]);
  } finally {
    page.off("request", onRequest);
    page.off("requestfinished", onSettled);
    page.off("requestfailed", onSettled);
  }
  expect(sent.some((r) => r.url().endsWith(sentinel)), "control: the listener saw the page's own request").toBe(true);
  const csp = CSP_FAILURE[page.context().browser()?.browserType().name() ?? ""];
  const requests = sent
    .filter((r) => !r.url().endsWith(sentinel))
    .filter((r) => csp === undefined || r.failure()?.errorText !== csp)
    .map((r) => r.url());
  const violations = await frame.evaluate(() => (Reflect.get(window, "__csp") as string[]).splice(0));
  const frameScan = await scanFrame(frame);
  const svgScan = [reply?.light, reply?.dark].flatMap((markup) => (markup === undefined ? [] : [markup]));
  const found: string[] = [];
  for (const markup of svgScan) found.push(...(await scanMarkup(blank, markup)));
  return { reply, requests, violations, frameScan, svgScan: found };
}

/** The dialogs a page raises; each is dismissed and recorded. */
const collectDialogs = (page: Page): string[] => {
  const dialogs: string[] = [];
  page.on("dialog", (d) => {
    dialogs.push(`${d.type()}: ${d.message()}`);
    void d.dismiss();
  });
  return dialogs;
};

plain.describe("the expected outcomes", () => {
  plain("name twelve cases, each a file on disk, three paths each", () => {
    expect(OUTCOMES.map((c) => c["id"])).toEqual([
      "GHSA-8gwm-58g9-j8pw",
      "GHSA-7rqq-prvp-x9jh",
      "GHSA-ghcm-xqfw-q4vr",
      "GHSA-6x64-9x62-f2gx",
      "GHSA-x3vm-38hw-55wf",
      "label-a-href",
      "label-a-target-blank",
      "label-form",
      "label-svg-use",
      "label-svg-use-xlink",
      "label-svg-image",
      "label-style-import",
    ]);
    for (const c of OUTCOMES) {
      const dir = DIRS[String(c["dir"])];
      expect(dir, `the directory of ${String(c["id"])}`).toBeDefined();
      expect(readFileSync(join(dir ?? "", String(c["file"])), "utf8").length, `${String(c["file"])} is not empty`).toBeGreaterThan(0);
      expect(["refused", "drawn"], `${String(c["id"])}: page`).toContain(c["page"]);
      expect(["drawn", "error"], `${String(c["id"])}: real`).toContain(c["real"]);
      expect(["drawn", "error"], `${String(c["id"])}: noguard`).toContain(c["noguard"]);
    }
  });

  // Positive control for the DOM scan: known-dirty markup must be flagged, so a clean result is not a blind one.
  const SVG = 'xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"';
  const XHTML = 'xmlns="http://www.w3.org/1999/xhtml"';
  const DIRTY: Record<string, [string, string[]]> = {
    "image href": [`<svg ${SVG}><image href="x"/></svg>`, ["image href not a fragment"]],
    "use xlink:href": [`<svg ${SVG}><use xlink:href="x"/></svg>`, ["use xlink:href not a fragment"]],
    form: [`<svg ${SVG}><foreignObject><form ${XHTML}/></foreignObject></svg>`, ["<form>"]],
    formaction: [`<svg ${SVG}><foreignObject><button ${XHTML} formaction="x"/></foreignObject></svg>`, ["button formaction"]],
    "foreignObject a href": [`<svg ${SVG}><foreignObject><a ${XHTML} href="http://example.invalid/"/></foreignObject></svg>`, ["a href not a fragment"]],
    "non-data src": [`<svg ${SVG}><foreignObject><img ${XHTML} src="x"/></foreignObject></svg>`, ["img src not data"]],
  };
  plain("the DOM scan flags known-dirty markup and passes a fragment link", async ({ page }) => {
    await page.goto("about:blank");
    for (const [name, [markup, flags]] of Object.entries(DIRTY)) {
      const found = await scanMarkup(page, markup);
      for (const flag of flags) expect(found, `the scan flags ${name}`).toContain(flag);
    }
    expect(await scanMarkup(page, `<svg ${SVG}><use href="#g"/><use xlink:href="#g"/></svg>`), "fragment links are clean").toEqual([]);
  });

  plain("list every hostile fixture the record of the reader knows", () => {
    expect(HOSTILE, "the hostile fixtures on disk").toHaveLength(99);
    expect(HOSTILE.filter((f) => f.expect === "unlisted").map((f) => f.name)).toEqual([]);
  });
});

const srcOf = (c: Case): string => readFileSync(join(DIRS[String(c["dir"])] ?? "", String(c["file"])), "utf8");

quiet.describe("the hostile corpus", () => {
  quiet("through the page: a refusal never gets a frame; the page holds no diagram svg, no dialog, no stray request", async ({ hex, page }) => {
    quiet.setTimeout(1_200_000);
    const dialogs = collectDialogs(page);
    let frames = 0;
    let requests: string[] = [];
    let origin = "";
    page.on("frameattached", () => (frames += 1));
    page.on("request", (r) => {
      const url = new URL(r.url());
      if (url.protocol === "data:" || url.protocol === "blob:") return;
      const frameSet = /^\/d\/[0-9a-f]+\/(frame\.html|boot\.js|mermaid\.js)$/.test(url.pathname);
      if (url.origin !== origin || (url.pathname.startsWith("/d/") && !frameSet)) requests.push(r.url());
    });
    origin = hex.origin;
    let refused = 0;
    let drawn = 0;
    for (const [index, { name, src, expect: listed }] of HOSTILE.entries()) {
      // A markdown record carries no lone CR: the reader turns it into a line end, so the page sees a plain source.
      const record = /\r(?!\n)/.test(src) ? "outline" : listed;
      frames = 0;
      requests = [];
      const path = addDiagramRecord(hex, `docs/hostile-${String(index)}.md`, [{ name, src }]);
      await hex.open(page, path);
      if (record === "refused") {
        refused += 1;
        await expect.soft(page.locator("figure.dg-off"), `${name}: a refusal pill`).toHaveCount(1);
        await expect.soft(page.locator("hex-diagram"), `${name}: no block`).toHaveCount(0);
        await page.waitForTimeout(100);
        expect.soft(frames, `${name}: no frame, so no render`).toBe(0);
      } else {
        drawn += 1;
        const block = page.locator("hex-diagram");
        await expect.soft(block, `${name}: a block`).toHaveCount(1);
        const draw = block.getByRole("button", { name: "Draw diagram" });
        await expect
          .poll(
            async () => {
              if ((await draw.count()) > 0) await draw.click();
              return (await block.locator(".pic img").count()) + ((await draw.count()) === 0 ? await block.locator("hex-pill.dg-pill").count() : 0);
            },
            { message: `${name}: an image or a pill`, timeout: 60_000 },
          )
          .toBeGreaterThan(0);
        // A pill ends the wait, but a source the reader outlined must come out as an image.
        const pill = (await block.locator("hex-pill.dg-pill").allTextContents()).join(" | ");
        expect.soft(await block.locator(".pic img").count(), `${name}: an image, not a pill (${pill})`).toBe(1);
      }
      await expect.soft(page.locator("hex-diagram svg, figure svg, .pic svg"), `${name}: no diagram svg in the page`).toHaveCount(0);
      await expect.soft(page.locator("dialog[open]"), `${name}: no open dialog`).toHaveCount(0);
      expect.soft(dialogs, `${name}: no JavaScript dialog`).toEqual([]);
      expect.soft(requests, `${name}: no stray request`).toEqual([]);
    }
    expect(refused + drawn, "every hostile file was run").toBe(HOSTILE.length);
    expect(refused, "the corpus has refusals").toBeGreaterThan(0);
    expect(drawn, "and sources under the caps").toBeGreaterThan(0);
  });

  quiet("raw to the real boot: every answer scans clean, nothing leaves, the engine lives on", async ({ hex, page }) => {
    quiet.setTimeout(1_200_000);
    const dialogs = collectDialogs(page);
    const frame = await rawFrame(hex, page);
    const blank = await page.context().newPage();
    await blank.goto("about:blank");
    let id = 0;
    const answers: Record<string, number> = {};
    for (const { name, src, expect: listed } of HOSTILE) {
      id += 1;
      const seen = await observe(page, frame, blank, id, src);
      expect(seen.reply, `${name}: the engine answered`).not.toBeNull();
      if (seen.reply === null) break;
      const key = seen.reply.type === "error" ? `error:${seen.reply.kind ?? "?"}` : seen.reply.type;
      answers[key] = (answers[key] ?? 0) + 1;
      expect.soft(["drawn", "error"], `${name}: an answer`).toContain(seen.reply.type);
      if (listed === "outline") expect.soft(seen.reply.type, `${name}: the reader outlines it, so the engine draws it`).toBe("drawn");
      expect.soft(seen.frameScan, `${name}: the engine's document scans clean`).toEqual([]);
      expect.soft([...new Set(seen.svgScan)], `${name}: the drawn SVG scans clean`).toEqual([]);
      expect.soft(seen.requests, `${name}: no request leaves`).toEqual([]);
      expect.soft(dialogs, `${name}: no dialog`).toEqual([]);
    }
    id += 1;
    expect((await ask(page, id, FLOW, 60_000))?.type, "the engine still draws a control").toBe("drawn");
    quiet.info().annotations.push({ type: "answers", description: JSON.stringify(answers) });
    // The preflight refuses most sources, which the engine still draws or fails on its own terms, so the raw drawn count is not
    // the outline count; what the expectations fix is the floor: every outlined source is drawn (asserted per fixture).
    const outlined = HOSTILE.filter((f) => f.expect === "outline").length;
    expect(Object.values(answers).reduce((a, b) => a + b, 0), "one answer per fixture").toBe(HOSTILE.length);
    expect(answers["drawn"] ?? 0, `drawn answers cover the ${String(outlined)} outlined fixtures: ${JSON.stringify(answers)}`).toBeGreaterThanOrEqual(outlined);
  });
});

quiet.describe("the GHSA and label fixtures", () => {
  quiet("page path", async ({ hex, page }) => {
    quiet.setTimeout(300_000);
    let frames = 0;
    page.on("frameattached", () => (frames += 1));
    const dialogs = collectDialogs(page);
    for (const c of OUTCOMES) {
      const id = String(c["id"]);
      frames = 0;
      const path = addDiagramRecord(hex, `docs/${id}.md`, [{ name: id, src: srcOf(c) }]);
      await hex.open(page, path);
      if (c["page"] === "refused") {
        await expect.soft(page.locator("figure.dg-off hex-pill"), `${id}: the preflight pill`).toContainText(String(c["page_reason"]));
        await expect.soft(page.locator("hex-diagram"), `${id}: no block`).toHaveCount(0);
        await page.waitForTimeout(100);
        expect.soft(frames, `${id}: no frame, so no render`).toBe(0);
      } else {
        await expect.soft(page.locator("hex-diagram .pic img"), `${id}: an image`).toHaveAttribute("src", /^data:image\/svg\+xml/, { timeout: 60_000 });
      }
      await expect.soft(page.locator("hex-diagram svg, figure svg, .pic svg"), `${id}: no diagram svg in the page`).toHaveCount(0);
      expect.soft(dialogs, `${id}: no dialog`).toEqual([]);
    }
  });

  for (const path of ["real", "noguard"] as const) {
    quiet(`raw to the ${path === "real" ? "real boot" : "no-guard boot"}`, async ({ hex, noGuard, page }) => {
      quiet.setTimeout(300_000);
      const frame = await rawFrame(path === "real" ? hex : noGuard, page);
      const blank = await page.context().newPage();
      await blank.goto("about:blank");
      let id = 0;
      for (const c of OUTCOMES) {
        id += 1;
        const label = `${String(c["id"])} (${path})`;
        const seen = await observe(page, frame, blank, id, srcOf(c));
        expect.soft(seen.reply?.type === "error" ? "error" : seen.reply?.type, `${label}: the answer`).toBe(c[path]);
        if (c[path] === "error") {
          expect.soft(seen.reply?.kind, `${label}: the kind`).toBe(c[`${path}_kind`]);
          if (c[`${path}_message`] !== undefined) expect.soft(seen.reply?.message, `${label}: the message`).toBe(c[`${path}_message`]);
        }
        const listed = (c[`${path}_violations`] as string[] | undefined) ?? [];
        const min = c[`${path}_violations_min`];
        if (typeof min === "number") {
          // One event per image load the engine's CSP blocked: the count depends on how often the engine drew the label.
          expect.soft(seen.violations.length, `${label}: CSP directives reported, at least ${String(min)}`).toBeGreaterThanOrEqual(min);
          expect.soft(seen.violations.filter((d) => !listed.includes(d)), `${label}: no CSP directive outside the list`).toEqual([]);
        } else {
          expect.soft(seen.violations, `${label}: CSP directives reported`).toEqual(listed);
        }
        expect.soft(seen.frameScan, `${label}: the engine's document scans clean`).toEqual([]);
        expect.soft([...new Set(seen.svgScan)], `${label}: the drawn SVG scans clean`).toEqual([]);
        expect.soft(seen.requests, `${label}: no request leaves`).toEqual([]);
        for (const absent of (c[`${path}_absent`] as string[] | undefined) ?? []) {
          expect.soft(`${seen.reply?.light ?? ""}${seen.reply?.dark ?? ""}`.includes(absent), `${label}: the drawing holds no ${absent}`).toBe(false);
        }
      }
    });
  }
});

// GHSA-7rqq: Chromium reports the `<img src="x">` its CSP blocks as a `request` event (failed "csp"), which `observe` drops.
// This asks the server instead: `hex mcp` built with `test-seams` logs one `hex::request path=<path>` stderr line per request.
for (const path of ["real", "noguard"] as const) {
  quiet(`GHSA-7rqq: the server never receives the frame-relative request (${path} boot)`, async ({ hex, noGuard, page }) => {
    quiet.setTimeout(120_000);
    const server = path === "real" ? hex : noGuard;
    const reached = (url: string): number => server.stderrLines().filter((line) => line.endsWith(`hex::request: path=${url}`)).length;
    const frame = await rawFrame(server, page);
    const blank = await page.context().newPage();
    await blank.goto("about:blank");
    const c = OUTCOMES.find((o) => o["id"] === "GHSA-7rqq-prvp-x9jh");
    if (c === undefined) throw new Error("no 7rqq case");
    const base = `/d/${await frameHash(page)}`;
    const seen = await observe(page, frame, blank, 1, srcOf(c));
    expect(seen.reply?.type, "the engine drew the label").toBe("drawn");
    expect(seen.violations, "its CSP blocked the image").toContain("img-src");
    // One stderr stream is ordered: once the sentinel shows, every earlier request's line has been read too.
    await page.request.get(new URL(`${base}/sentinel`, page.url()).href);
    await expect.poll(() => reached(`${base}/sentinel`), { message: "the log shows the sentinel" }).toBe(1);
    // Positive control: the same check sees what the page really fetched, and sees `x` once it is really requested.
    expect(reached(`${base}/frame.html`), "control: the log shows the frame document").toBeGreaterThanOrEqual(1);
    expect(reached(`${base}/boot.js`), "control: the log shows the boot script").toBeGreaterThanOrEqual(1);
    expect(reached(`${base}/x`), "no request for the frame-relative `x` reached the server").toBe(0);
    await page.request.get(new URL(`${base}/x`, page.url()).href);
    await expect.poll(() => reached(`${base}/x`), { message: "control: the log shows `x` when it is requested" }).toBe(1);
  });
}

drawnBoot.describe("the hostile-drawn boot", () => {
  drawnBoot("its image runs nothing, fetches nothing and navigates nothing", async ({ hex, page }) => {
    drawnBoot.setTimeout(120_000);
    await page.addInitScript(() => {
      const marks: string[] = [];
      Reflect.set(window, "__marks", marks);
      addEventListener("message", (event) => {
        if (typeof event.data === "string") marks.push(event.data);
      });
    });
    const dialogs = collectDialogs(page);
    // Both listeners are on before the page opens, so nothing the image does can happen unseen.
    const requests: string[] = [];
    const navigations: string[] = [];
    page.on("request", (r) => {
      if (!r.url().startsWith("data:")) requests.push(r.url());
    });
    page.on("framenavigated", (f) => navigations.push(f.url()));
    // While the page opens, the console's own requests are not the subject: only one that leaves the console's origin
    // or names the hostile host counts. From the moment the image has its `src`, nothing at all may happen.
    const foreign = (): string[] => requests.filter((u) => new URL(u).origin !== hex.origin || u.includes("example.invalid"));
    const path = addDiagramRecord(hex, "docs/drawn.md", [{ name: "drawn", src: FLOW }]);
    await hex.open(page, path);
    const img = page.locator("hex-diagram .pic img");
    await expect(img).toHaveAttribute("src", /^data:image\/svg\+xml/, { timeout: 60_000 });
    const requestsAtSrc = requests.length;
    const navigationsAtSrc = navigations.length;
    const here = page.url();
    // The hostile image is loaded and decoded; anything it could run or fetch has had its chance.
    await img.evaluate((i) => (i as HTMLImageElement).decode().then(() => true, () => false));
    await page.waitForTimeout(1500);
    expect(await page.evaluate(() => Reflect.get(window, "__marks") as string[]), "no script of the image posted").toEqual([]);
    expect(dialogs, "no dialog").toEqual([]);
    expect(foreign(), "no request left the console, none for the hostile host").toEqual([]);
    expect(navigations.filter((u) => !u.startsWith(hex.origin)), "no navigation left the console").toEqual([]);
    expect(requests.slice(requestsAtSrc), "no request at all after the image had its src").toEqual([]);
    expect(navigations.slice(navigationsAtSrc), "no navigation at all after the image had its src").toEqual([]);
    expect(page.url(), "the page stayed").toBe(here);
    // Controls: the listeners do see a request and a navigation the page makes itself.
    const control = `${hex.origin}/healthz?control`;
    await page.evaluate((url) => fetch(url).then(() => true, () => false), control);
    await expect.poll(() => requests, { message: "control: the request listener saw the page's own request" }).toContain(control);
    await page.evaluate(() => {
      history.pushState(null, "", "/control-navigation");
    });
    await expect.poll(() => navigations, { message: "control: the navigation listener saw the page's own navigation" }).toContain(`${hex.origin}/control-navigation`);
    await expect(page.locator("hex-diagram svg, figure svg, .pic svg"), "no diagram svg in the page").toHaveCount(0);
  });
});
