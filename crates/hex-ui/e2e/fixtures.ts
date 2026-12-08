import AxeBuilder from "@axe-core/playwright";
import { expect, test as base } from "@playwright/test";
import type { Locator, Page, WebSocketRoute } from "@playwright/test";
import { contrastRatio, requiredRatio } from "./contrast.ts";
import type { Rgb } from "./contrast.ts";

export { expect };

export const SUBPROTOCOL = "hex.console.v1";

const AXE_TAGS =["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

function serverURL(): string {
  const external = process.env["HEX_UI_BASE_URL"];
  if (external !== undefined && external !== "") return external;
  const port = process.env["HEX_UI_PORT"];
  if (port === undefined || port === "") {
    throw new Error(
      "no gallery server: set HEX_UI_BASE_URL, or run through playwright.config.ts so webServer reports HEX_UI_PORT",
    );
  }
  return `http://127.0.0.1:${port}/`;
}

// Every spec imports `test` from here: it supplies the discovered baseURL and
// fails a test that logged a console error, a page error or a CSP violation.
export const test = base.extend<{ consoleGuard: undefined }>({
  baseURL: async ({}, use) => {
    await use(serverURL());
  },
  consoleGuard: [
    async ({ page }, use) => {
      const problems: string[] = [];
      page.on("console", (message) => {
        if (message.type() === "error") problems.push(`console: ${message.text()}`);
      });
      page.on("pageerror", (error) => {
        problems.push(`page error: ${error.message}`);
      });
      await page.addInitScript(() => {
        document.addEventListener("securitypolicyviolation", (event) => {
          console.error(`CSP violation: ${event.violatedDirective} ${event.blockedURI}`);
        });
      });
      await use(undefined);
      expect(problems, "console errors, page errors or CSP violations").toEqual([]);
    },
    { auto: true },
  ],
});

type AxeResults = Awaited<ReturnType<AxeBuilder["analyze"]>>;

function describeFindings(findings: AxeResults["violations"]): string[] {
  return findings.flatMap((rule) => {
    const head = `${rule.id} (${rule.impact ?? "no impact"}): ${rule.help}`;
    if (rule.nodes.length === 0) return [head];
    // The check's own message names the measured colours or the reason it could not decide.
    return rule.nodes.map((node) => {
      const why = [...node.any, ...node.all, ...node.none].map((check) => check.message).join("; ");
      return `${head} at ${node.target.join(" ")}${why ? ` (${why})` : ""}`;
    });
  });
}

/**
 * Waits for a page condition without a retried web-first assertion. In Firefox a
 * `toHaveAttribute` or `toHaveText` that polled more than once, followed by an axe
 * run on a page with a labelled section, crashes the content process; a
 * `waitForFunction` does not. Use this for every wait that precedes `expectAxeClean`.
 */
export async function settle(page: Page, condition: () => boolean, options: { timeout?: number } = {}): Promise<void> {
  await page.waitForFunction(condition, undefined, options);
}

/** Fails with the rule id and target of every violation and every incomplete check. */
export async function expectAxeClean(page: Page, scope: string | string[]): Promise<void> {
  const scopes = typeof scope === "string" ? [scope] : scope;
  // One include per selector: an array passed to include() is read as an iframe path and matches nothing.
  let builder = new AxeBuilder({ page }).withTags(AXE_TAGS);
  for (const s of scopes) {
    expect(await page.locator(s).count(), `axe scope ${s} matches no element`).toBeGreaterThan(0);
    builder = builder.include(s);
  }
  // A scheme switch starts background/border transitions on buttons; axe would sample a blended colour.
  // Bounded: a transition on a page with no frames never finishes, and the pass must not hang on it.
  await page.evaluate(() =>
    Promise.race([
      Promise.all(document.getAnimations().filter((a) => a instanceof CSSTransition).map((a) => a.finished.catch(() => undefined))),
      new Promise((done) => setTimeout(done, 2000)),
    ]),
  );
  const results = await builder.analyze();
  expect(describeFindings(results.violations), "axe violations").toEqual([]);
  const incomplete = await measureSymbolContrast(page, results.incomplete);
  expect(describeFindings(incomplete), "axe incomplete checks").toEqual([]);
}

type Rgba = [number, number, number, number];

/**
 * axe leaves colour contrast incomplete on text made only of symbols. Such a
 * node passes when this helper measures it at or above the WCAG bound; a node
 * it cannot measure, and every other incomplete check, stays a failure.
 */
async function measureSymbolContrast(
  page: Page,
  incomplete: AxeResults["incomplete"],
): Promise<AxeResults["incomplete"]> {
  const left: AxeResults["incomplete"] = [];
  for (const rule of incomplete) {
    if (rule.id !== "color-contrast") {
      left.push(rule);
      continue;
    }
    const nodes: typeof rule.nodes = [];
    for (const node of rule.nodes) {
      const symbolOnly = node.any.some((check) => {
        const data: unknown = check.data;
        return typeof data === "object" && data !== null && "messageKey" in data && data.messageKey === "nonBmp";
      });
      const [selector] = node.target;
      const measured = symbolOnly && node.target.length === 1 && typeof selector === "string";
      if (!measured || !(await meetsContrast(page, selector))) nodes.push(node);
    }
    if (nodes.length > 0) left.push({ ...rule, nodes });
  }
  return left;
}

async function meetsContrast(page: Page, selector: string): Promise<boolean> {
  const element = page.locator(selector);
  if ((await element.count()) !== 1) return false;
  const style = await element.evaluate((el) => {
    // Only rgb()/rgba() is parsed; any other colour syntax leaves the node unmeasured, so it fails.
    const rgba = (text: string): Rgba | null => {
      if (!text.startsWith("rgb")) return null;
      const [r, g, b, a] = (text.match(/[\d.]+/g) ?? []).map(Number);
      return r === undefined || g === undefined || b === undefined ? null : [r, g, b, a ?? 1];
    };
    const layers: Rgba[] = [];
    for (let node: Element | null = el; node !== null; node = node.parentElement) {
      const computed = getComputedStyle(node);
      if (computed.backgroundImage !== "none") return null;
      const colour = rgba(computed.backgroundColor);
      if (colour === null) return null;
      if (colour[3] > 0) layers.push(colour);
      if (colour[3] >= 1) break;
    }
    const own = getComputedStyle(el);
    const fg = rgba(own.color);
    if (fg === null || layers.at(-1)?.[3] !== 1) return null;
    return { fg, layers, px: Number.parseFloat(own.fontSize), weight: Number(own.fontWeight) };
  });
  if (style === null) return false;
  // shortcut: ancestor opacity and text shadows are not composited; a node that uses them may measure high.
  const over = (top: Rgba, under: Rgb): Rgb => {
    const mix = (i: 0 | 1 | 2): number => top[i] * top[3] + under[i] * (1 - top[3]);
    return [mix(0), mix(1), mix(2)];
  };
  let background: Rgb = [0, 0, 0];
  for (const layer of [...style.layers].reverse()) background = over(layer, background);
  return contrastRatio(over(style.fg, background), background) >= requiredRatio(style.px, style.weight);
}

/**
 * One snapshot of the locator in the current project's scheme, named
 * `<name>-<project>.png`. The light and dark projects first check that the
 * emulated scheme is the one the project names. The reduced-motion project
 * renders as light, so it takes no baseline.
 */
export async function expectThemes(locator: Locator, name: string): Promise<void> {
  const project = test.info().project.name;
  if (project === "reduced-motion") return;
  if (project === "light" || project === "dark") {
    const dark = await locator
      .page()
      .evaluate(() => matchMedia("(prefers-color-scheme: dark)").matches);
    expect(dark ? "dark" : "light", "colour scheme the project emulates").toBe(project);
  }
  // The sticky top and status bars stay in flow so they never paint over the element; set
  // through the CSSOM because the page's CSP blocks an injected style sheet.
  const page = locator.page();
  await page.evaluate(() => {
    for (const el of document.querySelectorAll<HTMLElement>(".top, .bar")) el.style.setProperty("position", "static");
    for (const el of document.querySelectorAll<HTMLElement>(".skip")) el.style.setProperty("display", "none");
  });
  await expect(locator).toHaveScreenshot(`${name}.png`);
  await page.evaluate(() => {
    for (const el of document.querySelectorAll<HTMLElement>(".top, .bar, .skip")) el.removeAttribute("style");
  });
}

export interface MockSocket {
  /** Client frames in arrival order, JSON-parsed (`hello` included); text that is not JSON stays a string. */
  readonly frames: readonly unknown[];
  /** Number of times the page opened the socket. */
  connections(): number;
  waitForConnection(): Promise<void>;
  waitForFrame(match: (frame: unknown) => boolean, timeout?: number): Promise<unknown>;
  /**
   * Server to page, as JSON text. With the handshake on, an event object is
   * stamped with `schema_version` and the next `seq` of this connection (any
   * `seq` it carries is replaced), and it is held back until the client's
   * `hello` has arrived. An ack (`type: "ack"`) is sent as given.
   */
  send(frame: unknown): void;
  /** Answers an action frame (or its id) with an ack; defaults to `ok` and `applied`. */
  ack(action: unknown, fields?: Record<string, unknown>): void;
  close(code?: number, reason?: string): Promise<void>;
}

export interface MockSocketOptions {
  /** Socket URL to take over. */
  url?: string | RegExp;
  /**
   * Act as the server of the connection protocol: send `welcome` as seq 1 on
   * connect, number events, hold them until `hello`. Default true; the
   * handshake spec turns it off to drive the frames itself.
   */
  handshake?: boolean;
}

/**
 * Takes over the page's socket before `page.goto`. A page that does not offer
 * the `hex.console.v1` subprotocol is closed with 1002, as the server would.
 */
export async function mockSocket(page: Page, options: MockSocketOptions = {}): Promise<MockSocket> {
  const { url = /\/ws\/v1(?:\?|$)/, handshake = true } = options;
  const frames: unknown[] = [];
  let current: WebSocketRoute | undefined;
  let opened = 0;
  let seq = 0;
  let helloSeen = false;
  let held: string[] = [];

  const idOf = (action: unknown): unknown =>
    typeof action === "object" && action !== null ? Reflect.get(action, "id") : action;

  function emit(frame: unknown): void {
    if (current === undefined) throw new Error("the page has not opened the socket yet");
    const isEvent =
      handshake && typeof frame === "object" && frame !== null && Reflect.get(frame, "type") !== "ack";
    const body = isEvent ? { schema_version: 1, ...frame, seq: ++seq } : frame;
    const text = JSON.stringify(body);
    if (handshake && !helloSeen) held.push(text);
    else current.send(text);
  }

  await page.routeWebSocket(url, async (route) => {
    if (!route.protocols().includes(SUBPROTOCOL)) {
      await route.close({ code: 1002, reason: "subprotocol" });
      return;
    }
    current = route;
    opened += 1;
    seq = 0;
    helloSeen = false;
    held = [];
    route.onMessage((message) => {
      const text = typeof message === "string" ? message : message.toString("utf8");
      let parsed: unknown = text;
      try {
        parsed = JSON.parse(text);
      } catch {
        // not JSON: kept as text
      }
      frames.push(parsed);
      if (handshake && !helloSeen && typeof parsed === "object" && parsed !== null && Reflect.get(parsed, "type") === "hello") {
        helloSeen = true;
        for (const text of held.splice(0)) route.send(text);
      }
    });
    // The welcome goes out at once; later events wait for the hello.
    if (handshake) {
      route.send(
        JSON.stringify({
          schema_version: 1,
          seq: ++seq,
          type: "welcome",
          data: { server: { version: "1", read_only: false } },
        }),
      );
    }
  });

  return {
    frames,
    connections: () => opened,
    async waitForConnection() {
      await expect.poll(() => opened, { message: "page opened the socket" }).toBeGreaterThan(0);
    },
    async waitForFrame(match, timeout = 5_000) {
      await expect
        .poll(() => frames.some(match), { timeout, message: "matching client frame" })
        .toBe(true);
      return frames.find(match);
    },
    send: emit,
    ack(action, fields = {}) {
      emit({ type: "ack", re: idOf(action), ok: true, outcome: "applied", ...fields });
    },
    async close(code, reason) {
      if (current === undefined) throw new Error("the page has not opened the socket yet");
      await current.close({ code, reason });
    },
  };
}
