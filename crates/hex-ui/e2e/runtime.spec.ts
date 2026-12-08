import { build } from "esbuild";
import type { Page } from "@playwright/test";
import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";
import type { MockSocket } from "./fixtures.ts";

const RECORD = "records/live.md";
const BLOCKS = "#ex-runtime-record [data-block]";
const CORE = `${import.meta.dirname}/../web/core`;

// The action tests need a control that sends; the shipped bundle has none yet,
// so the real connection and bus are bundled with a probe and injected in
// place of hex.js.
const PROBE = `
import { socketUrl } from "./element.ts";
import { startConnection } from "./connection.ts";
import { onAck, send } from "./socket.ts";

const acks = [];
const ids = [];
function boot() {
  startConnection(socketUrl());
  globalThis.hexLink = {
    press() {
      const control = document.querySelector("#probe-press");
      const id = send("press", { path: "records/example.md", control: "probe-press" }, control);
      ids.push(id);
      onAck(id, (ack) => acks.push(ack));
      return id;
    },
    acks: () => acks,
    ids: () => ids,
  };
}
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
else boot();
`;

interface SeenAck {
  re: string;
  ok: boolean;
  outcome: string;
}

declare global {
  interface Window {
    hexLink: { press(): string; acks(): SeenAck[]; ids(): string[] };
  }
}

let bundled: Promise<string> | undefined;

async function bundleProbe(): Promise<string> {
  const result = await build({
    stdin: { contents: PROBE, resolveDir: CORE, loader: "ts" },
    bundle: true,
    format: "iife",
    platform: "browser",
    target: "es2022",
    write: false,
    logLevel: "silent",
  });
  const file = result.outputFiles[0];
  if (file === undefined) throw new Error("esbuild produced no output for the probe");
  return file.text;
}

async function useProbe(page: Page): Promise<void> {
  bundled ??= bundleProbe();
  await page.route(/\/assets\/[^/]+\/hex\.js$/, (route) =>
    route.fulfill({ status: 200, contentType: "text/javascript", body: "" }),
  );
  await page.addInitScript({ content: await bundled });
}

function frameType(frame: unknown): unknown {
  return typeof frame === "object" && frame !== null ? Reflect.get(frame, "type") : undefined;
}

const isHello = (frame: unknown): boolean => frameType(frame) === "hello";

interface Hello {
  schema_version: number;
  id: string;
  type: string;
  data: { subscriptions: { topic: string; key?: string; rev?: string }[]; pending_actions: string[] };
}

function helloAt(socket: MockSocket, index: number): Hello {
  const frame = socket.frames.filter(isHello)[index];
  if (frame === undefined) throw new Error(`no hello number ${(index + 1).toString()}`);
  return frame as Hello;
}

// A scripted console: numbers its events per connection, as the server does.
class Server {
  #seq = 0;
  readonly socket: MockSocket;

  constructor(socket: MockSocket) {
    this.socket = socket;
  }

  push(type: string, data: unknown = {}, seq?: number): void {
    this.#seq = seq ?? this.#seq + 1;
    this.socket.send({ schema_version: 1, seq: this.#seq, type, data });
  }

  // A fresh connection starts at seq 1 with welcome; returns the nth hello.
  async handshake(connection: number): Promise<Hello> {
    await expect.poll(() => this.socket.connections(), { message: "page opened a socket" }).toBe(connection);
    this.#seq = 0;
    this.push("welcome", { server: { version: "1", read_only: false } });
    await expect
      .poll(() => this.socket.frames.filter(isHello).length, { message: "hello arrived" })
      .toBe(connection);
    return helloAt(this.socket, connection - 1);
  }

  changed(rev: string, order: string[], blocks: { key: string; html: string }[]): void {
    this.push("record.changed", { path: RECORD, rev, order, blocks });
  }
}

// With `probe` the page runs the probe bundle instead of the shipped one.
async function open(page: Page, probe = false): Promise<Server> {
  const socket = await mockSocket(page, { handshake: false });
  if (probe) await useProbe(page);
  await page.goto("/gallery?ws=1");
  const server = new Server(socket);
  await server.handshake(1);
  return server;
}

// One subscription per [data-topic] element on the page, as the gallery serves
// it, with the rev the page has applied.
const declared = (page: Page): Promise<unknown[]> =>
  page.locator("[data-topic]").evaluateAll((nodes) =>
    nodes.map((node) => ({
      topic: node.getAttribute("data-topic"),
      key: node.getAttribute("data-key") ?? undefined,
      rev: node.getAttribute("data-rev") ?? undefined,
    })),
  );

const ORDER = ["b-intro", "b-note", "b-quote", "b-reply", "b-tail"];

const block = (key: string, inner: string): { key: string; html: string } => ({
  key,
  html: `<div data-block="${key}">${inner}</div>`,
});

const keys = (page: Page): Promise<string[]> =>
  page.locator(BLOCKS).evaluateAll((nodes) => nodes.map((node) => node.getAttribute("data-block") ?? ""));

const status = (page: Page) => page.locator("hex-status");

test.describe("socket connection", () => {
  test("offers the hex.console.v1 subprotocol and sends hello within 5 s of welcome", async ({ page }) => {
    const socket = await mockSocket(page, { handshake: false });
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    expect(socket.frames, "the client speaks only after welcome").toEqual([]);
    const sentAt = Date.now();
    new Server(socket).push("welcome", { server: { version: "1", read_only: false } });
    const hello = await socket.waitForFrame(isHello);
    expect(Date.now() - sentAt).toBeLessThan(5_000);
    expect(hello).toMatchObject({ schema_version: 1, type: "hello" });
  });

  test("hello carries one subscription per [data-rev] and the ids of unacknowledged actions", async ({ page }) => {
    const server = await open(page, true);
    const id = await page.evaluate(() => window.hexLink.press());
    await server.socket.waitForFrame((frame) => frameType(frame) === "press");
    const first = helloAt(server.socket, 0);
    expect(first.data.subscriptions).toEqual(await declared(page));
    expect(first.data.subscriptions).toContainEqual({ topic: "record", key: RECORD, rev: "rev-1" });
    expect(first.data.pending_actions).toEqual([]);

    await server.socket.close(1001);
    const second = await server.handshake(2);
    expect(second.data.pending_actions).toEqual([id]);
  });

  test("drops events with seq at or below seq_head", async ({ page }) => {
    const server = await open(page);
    server.push("snapshot", { topic: "record", key: RECORD, rev: "rev-1", seq_head: 4, unchanged: true });
    server.changed("rev-2", ORDER, [block("b-intro", "<p>covered by the snapshot</p>")]);
    server.changed("rev-3", ORDER, [block("b-intro", "<p>also covered</p>")]);
    server.changed("rev-4", ORDER, [block("b-intro", "<p>after the snapshot</p>")]);
    await expect(page.locator("[data-block=b-intro]")).toHaveText("after the snapshot");
    expect(server.socket.connections()).toBe(1);
  });

  test("closes and reconnects with the last rev per topic on a seq gap", async ({ page }) => {
    const server = await open(page);
    server.changed("rev-2", ORDER, [block("b-intro", "<p>second</p>")]);
    await expect(page.locator("[data-block=b-intro]")).toHaveText("second");
    server.push("notice", { level: "info", message: "skipped one" }, 5);
    const hello = await server.handshake(2);
    expect(hello.data.subscriptions).toEqual(await declared(page));
    expect(hello.data.subscriptions).toContainEqual({ topic: "record", key: RECORD, rev: "rev-2" });
  });

  test("hello sends the applied rev while a changed block is held", async ({ page }) => {
    const server = await open(page);
    const input = page.locator("#in-note");
    await input.focus();
    server.changed("rev-2", ORDER, [
      block("b-note", `<p><label for="in-note">Note</label> <input type="text" id="in-note" data-key="note" value="server text"></p>`),
    ]);
    await expect(page.locator("[data-block=b-note] .chip[data-proj=skip]")).toHaveText("updated");
    server.push("notice", { level: "info", message: "skipped one" }, 5);
    const hello = await server.handshake(2);
    expect(hello.data.subscriptions).toContainEqual({ topic: "record", key: RECORD, rev: "rev-1" });
  });

  test("backs off with full jitter, base 250 ms, cap 10 s", async ({ page }) => {
    const server = await open(page);
    // Each retry is drawn from [0, 250 * 2^n), so it can never exceed that bound.
    for (let attempt = 0; attempt < 3; attempt++) {
      const closedAt = Date.now();
      await server.socket.close(1001);
      await expect
        .poll(() => server.socket.connections(), { timeout: 5_000 })
        .toBe(attempt + 2);
      expect(Date.now() - closedAt).toBeLessThan(250 * 2 ** attempt + 1_000);
    }
  });

  for (const [code, why] of [
    [4001, /access was revoked/],
    [4009, /does not match the console version/],
    [4010, /Console stopped/],
  ] as const) {
    test(`does not reconnect on close code ${code.toString()} and announces why`, async ({ page }) => {
      const server = await open(page);
      await server.socket.close(code);
      await expect(status(page)).toHaveText(why);
      // The first retry would come within 250 ms.
      await page.waitForTimeout(800);
      expect(server.socket.connections()).toBe(1);
    });
  }

  test("announces reconnecting, then console stopped on close 4010 with no retry", async ({ page }) => {
    const server = await open(page);
    const shell = page.locator("hex-shell");
    await expect(shell).toHaveAttribute("data-conn", "open");
    await server.socket.close(1001);
    await expect(status(page)).toHaveText("Connection lost. Reconnecting.");
    await expect(shell).toHaveAttribute("data-conn", "reconnecting");
    await server.handshake(2);
    await expect(status(page)).toHaveText("Reconnected.");
    await expect(shell).toHaveAttribute("data-conn", "open");
    await server.socket.close(4010);
    await expect(status(page)).toHaveText("Console stopped.");
    await page.waitForTimeout(800);
    expect(server.socket.connections()).toBe(2);
    await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "stopped");
  });

  test("never resends an unacknowledged action and shows the outcome hello returns", async ({ page }) => {
    const server = await open(page, true);
    const id = await page.evaluate(() => window.hexLink.press());
    const button = page.locator("#probe-press");
    await expect(button).toHaveAttribute("aria-busy", "true");
    await server.socket.waitForFrame((frame) => frameType(frame) === "press");

    await server.socket.close(1001);
    const hello = await server.handshake(2);
    expect(hello.data.pending_actions).toEqual([id]);
    await expect(button).toHaveAttribute("aria-busy", "true");

    server.socket.send({ schema_version: 1, type: "ack", re: id, ok: false, outcome: "not_applied" });
    await expect(button).not.toHaveAttribute("aria-busy");
    expect(await page.evaluate(() => window.hexLink.acks())).toMatchObject([{ re: id, outcome: "not_applied" }]);
    expect(server.socket.frames.filter((frame) => frameType(frame) === "press")).toHaveLength(1);
  });

  // The resend control belongs to the element that owns the action.
  test.fixme("offers a resend when the outcome is not_applied", () => undefined);

  test("ignores unknown fields and unknown event types", async ({ page }) => {
    const server = await open(page);
    server.socket.send({ schema_version: 1, seq: 2, type: "from.the.future", data: { anything: true }, extra: 1 });
    server.push("record.changed", {
      path: RECORD,
      rev: "rev-2",
      order: ORDER,
      blocks: [block("b-intro", "<p>still alive</p>")],
      unknown_field: [1, 2, 3],
    }, 3);
    await expect(page.locator("[data-block=b-intro]")).toHaveText("still alive");
    expect(server.socket.connections()).toBe(1);
  });
});

test.describe("morph", () => {
  test("record.changed replaces blocks by data-block key and reorders per order", async ({ page }) => {
    const server = await open(page);
    await page.evaluate(() => {
      document.querySelector("[data-block=b-quote]")?.setAttribute("data-kept", "yes");
    });
    server.changed("rev-2", ["b-tail", "b-intro", "b-note", "b-quote", "b-reply", "b-extra"], [
      block("b-intro", "<p>The opening was rewritten.</p>"),
      block("b-extra", "<p>A block that is new.</p>"),
    ]);
    await expect(page.locator("[data-block=b-intro]")).toHaveText("The opening was rewritten.");
    expect(await keys(page)).toEqual(["b-tail", "b-intro", "b-note", "b-quote", "b-reply", "b-extra"]);
    await expect(page.locator("[data-block=b-extra]")).toHaveText("A block that is new.");
    // An unchanged block is the same node, not a copy.
    await expect(page.locator("[data-block=b-quote]")).toHaveAttribute("data-kept", "yes");
    await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-2");
  });

  test("two blocks with one data-block warn in the console", async ({ page }) => {
    const warnings: string[] = [];
    page.on("console", (message) => {
      if (message.type() === "warning") warnings.push(message.text());
    });
    const server = await open(page);
    await page.evaluate(() => {
      const note = document.querySelector("[data-block=b-note]");
      note?.after(note.cloneNode(true));
    });
    server.changed("rev-2", ORDER, [block("b-intro", "<p>Changed.</p>")]);
    await expect(page.locator("[data-block=b-intro]")).toHaveText("Changed.");
    expect(warnings.some((text) => text.includes('duplicate data-block="b-note"'))).toBe(true);
  });

  test("record.removed says the record is gone", async ({ page }) => {
    const server = await open(page);
    server.push("record.removed", { path: RECORD });
    await expect(status(page)).toHaveText(/record is gone/i);
    const note = page.locator("#ex-runtime-record [data-gone]");
    await expect(note).toBeVisible();
    await expect(note).toHaveText(/gone/i);
    server.push("record.removed", { path: RECORD });
    await expect(note).toHaveCount(1);
    server.changed("rev-9", ORDER, [block("b-intro", "<p>It came back.</p>")]);
    await expect(note).toHaveCount(0);
  });

  test("skips a block holding focus, marks it with an updated chip and applies on release", async ({ page }) => {
    const server = await open(page);
    const input = page.locator("#in-note");
    await input.focus();
    server.changed("rev-2", ORDER, [
      block("b-note", `<p><label for="in-note">Note</label> <input type="text" id="in-note" data-key="note" value="server text"></p>`),
      block("b-tail", "<p>The closing paragraph changed.</p>"),
    ]);
    await expect(page.locator("[data-block=b-tail]")).toHaveText("The closing paragraph changed.");
    const chip = page.locator("[data-block=b-note] .chip[data-proj=skip]");
    await expect(chip).toHaveText("updated");
    await expect(input).toBeFocused();
    await expect(input).toHaveValue("first draft");
    await expect(page.locator("[data-block=b-tail] .chip")).toHaveCount(0);
    await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-1");

    await page.locator("#probe-press").focus();
    await expect(page.locator("#in-note")).toHaveValue("server text");
    await expect(chip).toHaveCount(0);
    await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-2");
  });

  test("skips a block holding a non-collapsed selection until it collapses", async ({ page }) => {
    const server = await open(page);
    await page.evaluate(() => {
      const text = document.querySelector("#quote-text")?.firstChild;
      if (text === null || text === undefined) throw new Error("the quote text is missing");
      const range = document.createRange();
      range.setStart(text, 2);
      range.setEnd(text, 12);
      const selection = getSelection();
      selection?.removeAllRanges();
      selection?.addRange(range);
    });
    server.changed("rev-2", ORDER, [block("b-quote", `<p id="quote-text">The quote was replaced.</p>`)]);
    await expect(page.locator("[data-block=b-quote] .chip[data-proj=skip]")).toHaveText("updated");
    await expect(page.locator("#quote-text")).toContainText("Select a few words");

    await page.evaluate(() => getSelection()?.removeAllRanges());
    await expect(page.locator("#quote-text")).toHaveText("The quote was replaced.");
    await expect(page.locator("[data-block=b-quote] .chip")).toHaveCount(0);
  });

  test("skips a block with a dirty control until release", async ({ page }) => {
    const server = await open(page);
    const reply = page.locator("#in-reply");
    await reply.fill("half a thought");
    await page.locator("#probe-press").focus();
    server.changed("rev-2", ORDER, [
      block("b-reply", `<p><label for="in-reply">Reply</label></p><textarea id="in-reply" data-key="reply" rows="2" cols="40"></textarea><p id="reply-note">Reply box rebuilt.</p>`),
    ]);
    await expect(page.locator("[data-block=b-reply] .chip[data-proj=skip]")).toHaveText("updated");
    await expect(page.locator("#reply-note")).toHaveCount(0);
    await page.waitForTimeout(300);
    await expect(reply).toHaveValue("half a thought");

    await reply.fill("");
    await page.locator("#probe-press").focus();
    await expect(page.locator("#reply-note")).toHaveText("Reply box rebuilt.");
    await expect(page.locator("[data-block=b-reply] .chip")).toHaveCount(0);
  });

  test("restores focus by data-key after a swap", async ({ page }) => {
    const server = await open(page);
    const input = page.locator("#in-note");
    await input.focus();
    await input.fill("typing");
    await input.evaluate((node) => {
      (node as HTMLInputElement).setSelectionRange(2, 4);
    });
    // The held block moves to the front; moving a focused node drops focus.
    server.changed("rev-2", ["b-note", "b-intro", "b-quote", "b-reply", "b-tail"], []);
    await expect.poll(() => keys(page)).toEqual(["b-note", "b-intro", "b-quote", "b-reply", "b-tail"]);
    await expect(page.locator("[data-key=note]")).toBeFocused();
    await expect(page.locator("[data-key=note]")).toHaveValue("typing");
    const caret = await page.locator("[data-key=note]").evaluate((node) => {
      const field = node as HTMLInputElement;
      return [field.selectionStart, field.selectionEnd];
    });
    expect(caret).toEqual([2, 4]);
  });

  for (const [name, markup, change] of [
    [
      "a checked checkbox",
      `<p><label><input type="checkbox" id="in-box"> Agree</label></p>`,
      (page: Page) => page.locator("#in-box").check(),
    ],
    [
      "a chosen radio",
      `<p><label><input type="radio" name="pick" id="in-one" value="1"> One</label><label><input type="radio" name="pick" value="2"> Two</label></p>`,
      (page: Page) => page.locator("#in-one").check(),
    ],
    [
      "a changed select",
      `<p><label for="in-sel">Pick</label><select id="in-sel"><option value="a" selected>A</option><option value="b">B</option></select></p>`,
      (page: Page) => page.locator("#in-sel").selectOption("b"),
    ],
  ] as const) {
    test(`holds a block with ${name} until the control is reset`, async ({ page }) => {
      const server = await open(page);
      server.changed("rev-2", ORDER, [block("b-reply", markup)]);
      await expect(page.locator("[data-block=b-reply]")).toContainText(/Agree|One|Pick/);
      await change(page);
      await page.locator("#probe-press").focus();
      server.changed("rev-3", ORDER, [block("b-reply", `<p id="replaced">Rebuilt.</p>`)]);
      await expect(page.locator("[data-block=b-reply] .chip[data-proj=skip]")).toHaveText("updated");
      await page.waitForTimeout(300);
      await expect(page.locator("#replaced")).toHaveCount(0);
      await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-2");

      await page.locator("[data-block=b-reply]").evaluate((node) => {
        for (const control of node.querySelectorAll("input, select")) {
          if (control instanceof HTMLInputElement) control.checked = control.defaultChecked;
          else if (control instanceof HTMLSelectElement) {
            for (const option of control.options) option.selected = option.defaultSelected;
          }
        }
        node.dispatchEvent(new Event("change", { bubbles: true }));
      });
      await expect(page.locator("#replaced")).toHaveText("Rebuilt.");
      await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-3");
    });
  }

  test("moves the other blocks around one that holds a selection and keeps the selection", async ({ page }) => {
    const server = await open(page);
    await page.evaluate(() => {
      const text = document.querySelector("#quote-text")?.firstChild;
      if (text === null || text === undefined) throw new Error("the quote text is missing");
      const range = document.createRange();
      range.setStart(text, 2);
      range.setEnd(text, 12);
      const selection = getSelection();
      selection?.removeAllRanges();
      selection?.addRange(range);
    });
    const wanted = ["b-reply", "b-quote", "b-intro", "b-note", "b-tail"];
    server.changed("rev-2", wanted, []);
    await expect.poll(() => keys(page)).toEqual(wanted);
    // A moved block would have collapsed its selection.
    expect(await page.evaluate(() => getSelection()?.toString())).toBe("lect a few");
    await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-1");

    await page.evaluate(() => getSelection()?.removeAllRanges());
    await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-2");
  });

  test("a held block dropped from the order and listed again loses its chip and stays", async ({ page }) => {
    const server = await open(page);
    await page.locator("#in-note").focus();
    server.changed("rev-2", ["b-intro", "b-quote", "b-reply", "b-tail"], []);
    const chip = page.locator("[data-block=b-note] .chip[data-proj=skip]");
    await expect(chip).toHaveText("updated");
    server.changed("rev-3", ORDER, []);
    await expect(chip).toHaveCount(0);
    await expect(page.locator("#in-note")).toBeFocused();
    expect(await keys(page)).toEqual(ORDER);
  });

  test("two changes while a block is held apply together on release", async ({ page }) => {
    const server = await open(page);
    await page.locator("#in-note").focus();
    server.changed("rev-2", ORDER, [
      block("b-note", `<p><label for="in-note">Note</label> <input type="text" id="in-note" data-key="note" value="server one"></p>`),
    ]);
    await expect(page.locator("[data-block=b-note] .chip")).toHaveText("updated");
    server.changed("rev-3", ORDER, [block("b-tail", "<p>The tail changed meanwhile.</p>")]);
    await expect(page.locator("[data-block=b-tail]")).toHaveText("The tail changed meanwhile.");
    await expect(page.locator("#in-note")).toHaveValue("first draft");
    await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-1");

    await page.locator("#probe-press").focus();
    await expect(page.locator("#in-note")).toHaveValue("server one");
    await expect(page.locator("[data-block=b-note] .chip")).toHaveCount(0);
    await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-3");
  });

  test("a block whose HTML lacks its data-block is skipped and the record keeps its rev", async ({ page }) => {
    const server = await open(page);
    const warned: string[] = [];
    page.on("console", (message) => {
      if (message.type() === "warning") warned.push(message.text());
    });
    server.changed("rev-2", ORDER, [{ key: "b-intro", html: `<div data-block="b-other"><p>wrong key</p></div>` }]);
    await expect.poll(() => warned.join("\n")).toContain('no element with data-block="b-intro"');
    await expect(page.locator("[data-block=b-intro]")).toHaveText("The record opens with a short paragraph.");
    await expect(page.locator("#ex-runtime-record")).toHaveAttribute("data-rev", "rev-1");
  });

  test("removes a block that left the order after release and moves focus to the nearest block", async ({ page }) => {
    const server = await open(page);
    await page.locator("#in-note").focus();
    server.changed("rev-2", ["b-intro", "b-quote", "b-reply", "b-tail"], []);
    await expect(page.locator("[data-block=b-note] .chip[data-proj=skip]")).toHaveText("updated");
    expect(await keys(page)).toContain("b-note");

    await page.evaluate(() => {
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    });
    await expect.poll(() => keys(page)).toEqual(["b-intro", "b-quote", "b-reply", "b-tail"]);
    await expect(page.locator("[data-block=b-intro]")).toBeFocused();
  });

  test("server HTML reaches the DOM only through the hex-morph policy with zero CSP violations", async ({ page }) => {
    const server = await open(page);
    server.changed("rev-2", ORDER, [
      block(
        "b-tail",
        `<p>Status <hex-pill id="late-pill" state="done" data-s="done">Done</hex-pill></p><svg id="late-svg" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M1 6h10"/></svg>`,
      ),
    ]);
    await expect(page.locator("#late-pill")).toHaveText("Done");
    await expect(page.locator("#late-pill")).toHaveCount(1);
    expect(await page.locator("#late-pill").evaluate((pill) => pill.matches(":defined"))).toBe(true);
    await expect(page.locator("#late-svg")).toHaveCount(1);
    expect(await page.evaluate(() => "trustedTypes" in window), "Trusted Types are enforced here").toBe(true);
    // The fixture fails this test on any console error or CSP violation.
  });

  // Chromium logs the blocked write as a console error, which the fixture's guard
  // would fail on; a page made here is outside that guard.
  test("a raw innerHTML write is rejected by the page policy", async ({ browser, baseURL }) => {
    const context = await browser.newContext({ baseURL });
    try {
      const page = await context.newPage();
      await page.goto("/gallery");
      const outcome = await page.evaluate(() => {
        try {
          // eslint-disable-next-line no-restricted-properties -- the probe is the point of this test
          document.createElement("div").innerHTML = "<b>raw</b>";
          return "allowed";
        } catch (error) {
          return error instanceof TypeError ? "rejected" : String(error);
        }
      });
      expect(outcome).toBe("rejected");
    } finally {
      await context.close();
    }
  });
});

// The sticky bars cover the strips at the viewport's edges; at the page end the status bar rests in place.
const scrollToEnd = (page: Page): Promise<void> =>
  page.evaluate(() => {
    window.scrollTo(0, document.documentElement.scrollHeight);
  });

test.describe("g-runtime section", () => {
  test("has no axe violation or incomplete check in both schemes", async ({ page }) => {
    await page.goto("/gallery");
    await scrollToEnd(page);
    await expectAxeClean(page, "#g-runtime");
  });

  test("holds a change on a dirty control and shows the updated chip", async ({ page }) => {
    const server = await open(page);
    await page.locator("#in-reply").fill("half a thought");
    await page.locator("#probe-press").focus();
    server.changed("rev-2", ORDER, [block("b-reply", `<p><label for="in-reply">Reply</label></p><textarea id="in-reply" data-key="reply" rows="2" cols="40"></textarea>`)]);
    await expect(page.locator("[data-block=b-reply] .chip")).toHaveText("updated");
    await scrollToEnd(page);
    await expectAxeClean(page, "#g-runtime");
    await expectThemes(page.locator("#ex-runtime-record"), "runtime-updated-chip");
  });

  test("shows the connection states as a glyph and a word", async ({ page }) => {
    await page.goto("/gallery");
    const states = page.locator("#ex-runtime-states");
    await expect(states).toContainText("Reconnecting");
    await expect(states).toContainText("Console stopped");
    await expectThemes(states, "runtime-connection-states");
    await expectThemes(page.locator("#ex-runtime-chip"), "runtime-updated-example");
  });
});
