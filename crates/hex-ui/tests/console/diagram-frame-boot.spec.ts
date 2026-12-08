// The diagram frame's boot in three engines (C-3577, C-3506; S-3581, S-3586). The frame
// documents are served from frame/dist/ through Playwright's `page.route` with the headers
// of C-3583, on an origin of the spec's own, because the `/d/<h>/` route lands in T11R13:
// the real-route half of S-3586 and S-3588 follows there. No hex server is started.

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { BrowserContext, Frame, Page } from "@playwright/test";
import { frameContrastFailures } from "../../e2e/contrast.ts";

const HEX_UI = join(import.meta.dirname, "..", "..");
const REPO = join(HEX_UI, "..", "..");
const DIST = join(HEX_UI, "frame", "dist");
const CORPUS = join(REPO, "crates", "hex", "tests", "fixtures", "diagrams");
const BOOT_FIXTURES = join(REPO, "crates", "hex", "tests", "fixtures", "t11", "boot");

const ORIGIN = "http://127.0.0.1:47310";
const HASH = "0123456789abcdef";
const FRAME_URL = `${ORIGIN}/d/${HASH}/frame.html`;
const testBootUrl = (name: string): string => `${ORIGIN}/d/${HASH}/test/${name}/frame.html`;

/** C-3583's `frame.html` policy for `ORIGIN`; `localhost` is the second host C-3082 accepts. */
const FRAME_CSP = [
  "default-src 'none'",
  `script-src ${ORIGIN}/d/${HASH}/ http://localhost:47310/d/${HASH}/`,
  "style-src 'unsafe-inline'",
  "img-src data:",
  "font-src 'none'",
  "connect-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
  `frame-ancestors ${ORIGIN} http://localhost:47310`,
  "sandbox allow-scripts",
].join("; ");

const FLOOR = {
  "x-content-type-options": "nosniff",
  "referrer-policy": "no-referrer",
  "cache-control": "public, max-age=31536000, immutable",
};

const HOST_PAGE = "<!doctype html><meta charset=utf-8><title>host</title><body></body>";

/** The frame file a `/d/<h>/` path names: the three assets, or one test boot's two (its mermaid.js is the shared one). */
function frameFile(rest: string): { file: string; html: boolean } | null {
  const plain = /^(frame\.html|boot\.js|mermaid\.js)$/.exec(rest);
  if (plain) return { file: join(DIST, rest), html: rest.endsWith(".html") };
  const test = /^test\/([a-z-]+)\/(frame\.html|boot\.js|mermaid\.js)$/.exec(rest);
  if (!test) return null;
  const [, name, leaf] = test as unknown as [string, string, string];
  return leaf === "mermaid.js"
    ? { file: join(DIST, "mermaid.js"), html: false }
    : { file: join(DIST, "test", name, leaf), html: leaf.endsWith(".html") };
}

/** Serves host pages and the frame set for `context`: any other `/d/` path, and any query, is a 404. */
async function serve(context: BrowserContext): Promise<void> {
  await context.route(`${ORIGIN}/**`, async (route) => {
    const url = new URL(route.request().url());
    if (url.pathname === "/host.html") {
      await route.fulfill({ status: 200, contentType: "text/html; charset=utf-8", body: HOST_PAGE });
      return;
    }
    const rest = url.pathname.startsWith(`/d/${HASH}/`) ? url.pathname.slice(`/d/${HASH}/`.length) : null;
    const found = rest === null || url.search !== "" ? null : frameFile(rest);
    if (!found) {
      await route.fulfill({ status: 404, body: "not found" });
      return;
    }
    await route.fulfill({
      status: 200,
      contentType: found.html ? "text/html; charset=utf-8" : "text/javascript; charset=utf-8",
      headers: found.html
        ? { ...FLOOR, "content-security-policy": FRAME_CSP, "cross-origin-resource-policy": "same-origin", "x-dns-prefetch-control": "off" }
        : { ...FLOOR, "cross-origin-resource-policy": "cross-origin" },
      body: readFileSync(found.file),
    });
  });
}

interface FrameReply {
  type: string;
  id?: number;
  kind?: string;
  light?: string;
  dark?: string;
}

/** The engine global the frame documents define; only the calls this spec makes. */
declare const mermaid: {
  initialize(config: Record<string, unknown>): void;
  render(id: string, text: string): Promise<{ svg: string }>;
  mermaidAPI: { getConfig(): Record<string, unknown>; getSiteConfig(): Record<string, unknown> };
};

interface HostWindow {
  frameMessages: { data: FrameReply; fromFrame: boolean }[];
}

/** Opens the host page, embeds `url` as a sandboxed frame and resolves once it posted `ready`. */
async function mountFrame(page: Page, url: string): Promise<Frame> {
  await page.goto(`${ORIGIN}/host.html`);
  await page.evaluate((src) => {
    const host = window as unknown as HostWindow;
    host.frameMessages = [];
    const frame = document.createElement("iframe");
    frame.id = "engine";
    frame.setAttribute("sandbox", "allow-scripts");
    window.addEventListener("message", (event) => {
      host.frameMessages.push({ data: event.data as FrameReply, fromFrame: event.source === frame.contentWindow });
    });
    frame.src = src;
    document.body.append(frame);
  }, url);
  await page.waitForFunction(() =>
    (window as unknown as HostWindow).frameMessages.some((m) => m.fromFrame && m.data.type === "ready"),
  );
  const frame = page.frames().find((f) => f.url() === url);
  if (!frame) throw new Error(`no frame at ${url}`);
  return frame;
}

/** Posts one `render` and resolves to the frame's `drawn` or `error` for that id. */
function render(page: Page, id: number, src: string): Promise<FrameReply> {
  return page.evaluate(
    ({ id, src }) =>
      new Promise<FrameReply>((resolve, reject) => {
        const frame = document.getElementById("engine") as HTMLIFrameElement;
        const timer = setTimeout(() => {
          reject(new Error(`no answer for render ${String(id)}`));
        }, 30_000);
        const on = (event: MessageEvent): void => {
          const data = event.data as FrameReply;
          if (event.source !== frame.contentWindow || data.id !== id || (data.type !== "drawn" && data.type !== "error")) return;
          clearTimeout(timer);
          window.removeEventListener("message", on);
          resolve(data);
        };
        window.addEventListener("message", on);
        frame.contentWindow?.postMessage({ v: 2, type: "render", id, src }, "*");
      }),
    { id, src },
  );
}

const corpus = (set: string): { name: string; src: string }[] =>
  readdirSync(join(CORPUS, set))
    .filter((f) => f.endsWith(".mmd"))
    .sort()
    .map((f) => ({ name: `${set}/${f}`, src: readFileSync(join(CORPUS, set, f), "utf8") }));

// C-3531: the frame's stroke and accent pairs hold on the real token file; the planted pair shows the check can fail.
test("frame_contrast_pairs", () => {
  const tokens = readFileSync(join(HEX_UI, "css", "tokens.css"), "utf8");
  expect(frameContrastFailures(tokens)).toEqual([]);
  const planted = tokens.replace(/(--edge:\s*light-dark\()#[0-9a-fA-F]{6}/, "$1#d3dce3");
  expect(planted).not.toBe(tokens);
  const failures = frameContrastFailures(planted);
  expect(failures.length).toBeGreaterThan(0);
  expect(failures.every((line) => line.startsWith("light: --edge"))).toBe(true);
});

// S-3586, C-3577 item 1.
test.describe("frame_boot_locked_keys", () => {
  const probeKeys = readFileSync(join(BOOT_FIXTURES, "probe-keys.txt"), "utf8").trim().split("\n");

  /** A reachable value for `key` that differs from the current one: negate, add 7, append X, extend, flip each property. */
  const CHANGED: Readonly<Record<string, unknown>> = {
    theme: "dark",
    securityLevel: "loose",
    startOnLoad: true,
    maxTextSize: 99_999_999,
    maxEdges: 99_999,
    suppressErrorRendering: false,
    layout: "dagre",
    look: "handDrawn",
    dompurifyConfig: { ADD_TAGS: ["script"] },
    secure: ["x"],
    themeVariables: { primaryColor: "#ff0000" },
    themeCSS: "x{fill:red}",
    htmlLabels: false,
    railroad: { probe: 1 },
  };

  test("probe-keys.txt holds the probe's 57 distinct keys", () => {
    expect(probeKeys).toHaveLength(57);
    expect(new Set(probeKeys).size).toBe(57);
  });

  test("the computed list holds the probe's keys and every reported key", async ({ page, context }) => {
    await serve(context);
    await page.goto(`${ORIGIN}/host.html`);
    await page.addScriptTag({ url: `${ORIGIN}/d/${HASH}/mermaid.js` });
    const reported = await page.evaluate(() => Object.keys(mermaid.mermaidAPI.getConfig()));
    const frame = await mountFrame(await context.newPage(), FRAME_URL);
    const locked = await frame.evaluate(() => {
      const secure = mermaid.mermaidAPI.getSiteConfig().secure;
      return Array.isArray(secure) ? (secure as string[]) : [];
    });
    expect(new Set(locked)).toEqual(new Set([...probeKeys, ...reported, "deterministicIDSeed"]));
    for (const key of [...probeKeys, ...reported]) expect(locked, key).toContain(key);
    expect(new Set(locked).size).toBe(58);
  });

  test("a directive without the lock changes a key (the sweep can fail)", async ({ page, context }) => {
    await serve(context);
    await page.goto(`${ORIGIN}/host.html`);
    await page.addScriptTag({ url: `${ORIGIN}/d/${HASH}/mermaid.js` });
    const theme = await page.evaluate(async () => {
      mermaid.initialize({ startOnLoad: false, securityLevel: "strict" });
      await mermaid.render("control", '%%{init: {"theme": "dark"}}%%\nflowchart TD\n  A-->B');
      return mermaid.mermaidAPI.getConfig().theme;
    });
    expect(theme).toBe("dark");
  });

  test("a directive for each locked key leaves getConfig() unchanged in the no-guard boot", async ({ page, context }) => {
    test.setTimeout(180_000);
    await serve(context);
    const frame = await mountFrame(page, testBootUrl("no-guard"));
    const locked = await frame.evaluate(() => mermaid.mermaidAPI.getSiteConfig().secure as string[]);
    const snapshot = (): Promise<string> => frame.evaluate(() => JSON.stringify(mermaid.mermaidAPI.getConfig()));
    const before = await snapshot();

    const control = await render(page, 1, "flowchart TD\n  A-->B");
    expect(control.type, "the no-guard boot draws an undirected source").toBe("drawn");
    expect(await snapshot()).toBe(before);

    let answered = 0;
    for (const [index, key] of locked.entries()) {
      const value = await frame.evaluate(
        ({ key, preset }) => {
          const current = mermaid.mermaidAPI.getConfig()[key];
          if (key in preset) return preset[key];
          if (typeof current === "boolean") return !current;
          if (typeof current === "number") return current + 7;
          if (typeof current === "string") return `${current}X`;
          if (Array.isArray(current)) return [...(current as unknown[]), "x"];
          if (typeof current === "object" && current !== null) {
            const flipped = Object.fromEntries(
              Object.entries(current).map(([k, v]) => [k, typeof v === "boolean" ? !v : typeof v === "number" ? v + 7 : `${String(v)}X`]),
            );
            return { ...flipped, probe: 1 };
          }
          return `${String(current)}X`;
        },
        { key, preset: CHANGED },
      );
      const reply = await render(page, index + 2, `%%{init: ${JSON.stringify({ [key]: value })}}%%\nflowchart TD\n  A-->B`);
      if (reply.type === "drawn") answered += 1;
      expect(await snapshot(), `directive for ${key}`).toBe(before);
    }
    // A sweep in which every render failed would pass for the wrong reason.
    expect(answered, "directives the engine drew").toBeGreaterThan(locked.length / 2);
  });

  test("dompurifyConfig stays undefined after a SAFE_FOR_TEMPLATES directive", async ({ page, context }) => {
    await serve(context);
    const frame = await mountFrame(page, testBootUrl("no-guard"));
    await render(page, 1, '%%{init:{"dompurifyConfig":{"SAFE_FOR_TEMPLATES":true}}}%%\nflowchart TD\n  A-->B');
    expect(await frame.evaluate(() => (mermaid.mermaidAPI.getConfig() as { dompurifyConfig?: unknown }).dompurifyConfig)).toBeUndefined();
    expect(await frame.evaluate(() => (mermaid.mermaidAPI.getSiteConfig() as { dompurifyConfig?: unknown }).dompurifyConfig)).toBeUndefined();
  });
});

// S-3581, C-3506 item 4.
interface Fixture {
  name: string;
  src: string;
}

interface Finding {
  where: string;
  what: string;
}

const CLASS_NOTES: Fixture = {
  name: "t11/boot/class-notes.mmd",
  src: readFileSync(join(BOOT_FIXTURES, "class-notes.mmd"), "utf8"),
};

/**
 * One variant imported into a blank document. Reports a colour literal in a `style` attribute and, on every element
 * (C-3506 item 4), a computed `fill`, `stroke` or `color` that is no token of this variant, system colour, `none`
 * or `transparent`. There is no exception: a `url()` paint or an inherited Mermaid default is a finding.
 */
const analyse = (page: Page): Promise<Finding[]> =>
  page.evaluate(() => {
    const findings: Finding[] = [];
    const svg = document.querySelector("svg");
    if (!svg) return [{ where: "svg", what: "no svg in the variant" }];
    const block = /:root\{([^}]*)\}/.exec(svg.querySelector(":scope > style")?.textContent ?? "");
    const tokens = new Map(
      (block?.[1] ?? "")
        .split(";")
        .filter(Boolean)
        .map((d) => [d.slice(0, d.indexOf(":")), d.slice(d.indexOf(":") + 1)] as const),
    );
    if (tokens.size === 0) findings.push({ where: "svg", what: "no custom properties on the root" });

    const SYSTEM = ["Canvas", "CanvasText", "LinkText", "VisitedText", "ActiveText", "ButtonFace", "ButtonText", "ButtonBorder", "Field", "FieldText", "Highlight", "HighlightText", "SelectedItem", "SelectedItemText", "Mark", "MarkText", "GrayText", "AccentColor", "AccentColorText"];
    const probe = document.createElement("span");
    document.body.append(probe);
    const system = SYSTEM.map((name) => {
      probe.style.color = name;
      return getComputedStyle(probe).color;
    });
    probe.remove();
    const allowed = new Set([...tokens.values(), ...system, "none", "rgba(0, 0, 0, 0)"]);

    const KEYWORDS = new Set(["transparent", "currentcolor", "inherit", "initial", "unset", "revert", "none", ...SYSTEM.map((s) => s.toLowerCase())]);
    for (const el of document.querySelectorAll("[style]")) {
      const style = el.getAttribute("style") ?? "";
      const bare = style.replace(/var\([^)]*\)/g, " ");
      const literal =
        /#[0-9a-f]{3,8}\b/i.test(bare) ||
        /\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color|color-mix)\(/i.test(bare) ||
        bare.split(/[\s,:;!/()]+/).some((word) => /^[a-z]+$/i.test(word) && !KEYWORDS.has(word.toLowerCase()) && CSS.supports("color", word));
      if (literal) findings.push({ where: el.localName, what: `style="${style}"` });
    }

    for (const el of [svg, ...svg.querySelectorAll("*")]) {
      if (el.localName === "style") continue;
      const computed = getComputedStyle(el);
      for (const prop of ["fill", "stroke", "color"] as const) {
        const value = computed[prop];
        if (allowed.has(value)) continue;
        const shown = new XMLSerializer().serializeToString(el).slice(0, 110);
        findings.push({ where: `${el.localName}.${(el.getAttribute("class") ?? "").split(" ")[0] ?? ""}`, what: `${prop}: ${value} in ${shown}` });
      }
    }
    return findings;
  });

/** Draws each fixture in the real frame and hands each variant, imported into a blank page, to `check`. */
async function eachVariant(
  { page, context }: { page: Page; context: BrowserContext },
  fixtures: Fixture[],
  check: (blank: Page, scheme: "light" | "dark", name: string, svg: string) => Promise<string[]>,
): Promise<string[]> {
  await serve(context);
  await mountFrame(page, FRAME_URL);
  const blank = await context.newPage();
  const problems: string[] = [];
  const seen = new Set<string>();
  let id = 0;
  for (const { name, src } of fixtures) {
    id += 1;
    const reply = await render(page, id, src);
    if (reply.type !== "drawn" || !reply.light || !reply.dark) {
      problems.push(`${name}: not drawn (${reply.type} ${reply.kind ?? ""})`);
      continue;
    }
    for (const scheme of ["light", "dark"] as const) {
      await blank.setContent(`<!doctype html><html style="color-scheme:${scheme}"><body>${reply[scheme] ?? ""}</body></html>`);
      for (const line of await check(blank, scheme, name, reply[scheme] ?? "")) {
        // One line per distinct finding (the markup excerpt after " in <" is not part of it), with the first fixture that shows it.
        const key = `${scheme}: ${line.split(" in <", 1)[0] ?? line}`;
        if (!seen.has(key)) {
          seen.add(key);
          problems.push(`${scheme}: ${line} (first in ${name})`);
        }
      }
    }
  }
  return problems;
}

test.describe("frame_svg_no_colour_literal", () => {
  const sets: Record<string, Fixture[]> = {
    docs: corpus("docs"),
    repo: corpus("repo"),
    note: corpus("note"),
    "class-notes": [CLASS_NOTES],
  };

  for (const [set, fixtures] of Object.entries(sets)) {
    test(set, async ({ page, context }) => {
      test.setTimeout(600_000);
      const problems = await eachVariant({ page, context }, fixtures, async (blank) =>
        (await analyse(blank)).map((f) => `${f.where} ${f.what}`),
      );
      expect(problems.slice(0, 200)).toEqual([]);
    });
  }

  test("the class diagram's notes paint var(--token) and resolve to the variant's tokens", async ({ page, context }) => {
    const problems = await eachVariant({ page, context }, [CLASS_NOTES], async (blank, _scheme, _name, svg) => {
      const out: string[] = [];
      for (const paint of ['fill="var(--panel-2)"', "stroke:var(--edge)"]) {
        if (!svg.includes(paint)) out.push(`the markup holds no ${paint}`);
      }
      const seen = await blank.evaluate(() => {
        const svg = document.querySelector("svg");
        const block = /:root\{([^}]*)\}/.exec(svg?.querySelector(":scope > style")?.textContent ?? "");
        const token = (name: string): string | undefined =>
          (block?.[1] ?? "").split(";").find((d) => d.startsWith(`${name}:`))?.slice(name.length + 1);
        const notes = [...document.querySelectorAll('[id*="-note"]')];
        const paths = notes.flatMap((n) => [...n.querySelectorAll("path")]);
        return {
          notes: notes.length,
          fills: [...new Set(paths.map((p) => getComputedStyle(p).fill))],
          strokes: [...new Set(paths.map((p) => getComputedStyle(p).stroke))],
          text: [...new Set(notes.flatMap((n) => [...n.querySelectorAll(".nodeLabel")]).map((l) => getComputedStyle(l).color))],
          panel2: token("--panel-2"),
          edge: token("--edge"),
          ink: token("--ink"),
        };
      });
      if (seen.notes !== 2) out.push(`${String(seen.notes)} notes, expected 2`);
      if (!seen.fills.includes(seen.panel2 ?? "")) out.push(`no note path fills with --panel-2 (${seen.fills.join(" | ")} against ${seen.panel2 ?? "?"})`);
      if (!seen.strokes.includes(seen.edge ?? "")) out.push(`no note path strokes with --edge (${seen.strokes.join(" | ")} against ${seen.edge ?? "?"})`);
      if (seen.text.join() !== (seen.ink ?? "")) out.push(`note text colours ${seen.text.join(" | ")} against --ink ${seen.ink ?? "?"}`);
      return out;
    });
    expect(problems).toEqual([]);
  });
});
