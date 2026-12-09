import { readFileSync } from "node:fs";
import { build } from "esbuild";
import type { Page } from "@playwright/test";
import type * as Projection from "../web/core/projection.ts";
import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";
import type { MockSocket } from "./fixtures.ts";

interface Point {
  path: number[];
  offset: number;
}

interface Expected {
  start: number;
  end: number;
  exact: string;
  prefix: string;
  suffix: string;
}

interface Case {
  name: string;
  block: string;
  text: string;
  selection: { start: Point; end: Point };
  expect: Expected;
}

interface RecordCase {
  name: string;
  blocks: string[];
  text: string;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isPoint(value: unknown): value is Point {
  return (
    isObject(value) &&
    typeof value["offset"] === "number" &&
    Array.isArray(value["path"]) &&
    value["path"].every((index: unknown) => typeof index === "number")
  );
}

function isExpected(value: unknown): value is Expected {
  return (
    isObject(value) &&
    typeof value["start"] === "number" &&
    typeof value["end"] === "number" &&
    typeof value["exact"] === "string" &&
    typeof value["prefix"] === "string" &&
    typeof value["suffix"] === "string"
  );
}

function isCase(value: unknown): value is Case {
  if (!isObject(value) || !isObject(value["selection"])) return false;
  return (
    typeof value["name"] === "string" &&
    typeof value["block"] === "string" &&
    typeof value["text"] === "string" &&
    isPoint(value["selection"]["start"]) &&
    isPoint(value["selection"]["end"]) &&
    isExpected(value["expect"])
  );
}

function isRecordCase(value: unknown): value is RecordCase {
  return (
    isObject(value) &&
    typeof value["name"] === "string" &&
    typeof value["text"] === "string" &&
    Array.isArray(value["blocks"]) &&
    value["blocks"].every((block: unknown) => typeof block === "string")
  );
}

// A served choice block with the text the server projects for it.
interface ChoiceCase {
  name: string;
  block: string;
  text: string;
}

function isChoiceCase(value: unknown): value is ChoiceCase {
  return (
    isObject(value) &&
    typeof value["name"] === "string" &&
    typeof value["block"] === "string" &&
    typeof value["text"] === "string"
  );
}

function readCorpus(raw: unknown): { cases: Case[]; records: RecordCase[]; choices: ChoiceCase[] } {
  if (
    !isObject(raw) ||
    !Array.isArray(raw["cases"]) ||
    !Array.isArray(raw["records"]) ||
    !Array.isArray(raw["choices"])
  ) {
    throw new Error("projection.json has no cases, records and choices lists");
  }
  const cases: unknown[] = raw["cases"];
  const records: unknown[] = raw["records"];
  const choices: unknown[] = raw["choices"];
  const badCase = cases.find((entry) => !isCase(entry));
  const badRecord = records.find((entry) => !isRecordCase(entry));
  const badChoice = choices.find((entry) => !isChoiceCase(entry));
  if (badCase !== undefined || badRecord !== undefined || badChoice !== undefined) {
    throw new Error("projection.json holds a malformed entry");
  }
  return { cases: cases.filter(isCase), records: records.filter(isRecordCase), choices: choices.filter(isChoiceCase) };
}

const corpus = readCorpus(JSON.parse(readFileSync(new URL("./fixtures/projection.json", import.meta.url), "utf8")));

// The page's own bundle exposes no projection API, so the module is built on
// its own and loaded into a blank page that has no Trusted Types policy.
const bundle = build({
  entryPoints: [new URL("../web/core/projection.ts", import.meta.url).pathname],
  bundle: true,
  format: "iife",
  globalName: "hexProjection",
  write: false,
}).then((result) => result.outputFiles[0]?.text ?? "");

async function load(page: Page, html: string): Promise<void> {
  await page.setContent(`<!doctype html><main>${html}</main>`);
  await page.addScriptTag({ content: await bundle });
}

async function project(page: Page, c: Case): Promise<{ text: string; anchor: Expected }> {
  await load(page, c.block);
  return page.evaluate(({ selection }) => {
    const api = Reflect.get(window, "hexProjection") as typeof Projection;
    const block = document.querySelector("[data-block]");
    if (block === null) throw new Error("no block");
    const at = (point: Point): Node => {
      let node: Node = block;
      for (const index of point.path) {
        const next = node.childNodes[index];
        if (next === undefined) throw new Error(`no child ${String(index)}`);
        node = next;
      }
      return node;
    };
    const range = document.createRange();
    range.setStart(at(selection.start), selection.start.offset);
    range.setEnd(at(selection.end), selection.end.offset);
    return { text: api.blockProjection(block), anchor: api.selectionAnchor(block, range) };
  }, { selection: c.selection });
}

function named(part: string): Case {
  const found = corpus.cases.find((c) => c.name.includes(part));
  if (found === undefined) throw new Error(`no corpus case "${part}"`);
  return found;
}

test.describe("projection", () => {
  test("every case of projection.json yields its expected text", async ({ page }) => {
    for (const c of corpus.cases) {
      expect((await project(page, c)).text, c.name).toBe(c.text);
    }
  });

  test("every case yields its expected start, end, prefix and suffix", async ({ page }) => {
    for (const c of corpus.cases) {
      expect((await project(page, c)).anchor, c.name).toEqual(c.expect);
    }
  });

  test("subtrees marked data-proj=skip are left out", async ({ page }) => {
    const c = named("skipped chips");
    const { text, anchor } = await project(page, c);
    expect(text).toBe("Copy this text");
    expect(anchor.exact).toBe("this ");
  });

  test("br yields a newline and whitespace is not collapsed", async ({ page }) => {
    expect((await project(page, named("br yields"))).text).toBe("line one\nline two\nline three");
    expect((await project(page, named("nested lists"))).text).toContain("\n    \n      two");
  });

  test("offsets count UTF-16 code units, astral characters included", async ({ page }) => {
    const { anchor } = await project(page, named("astral characters"));
    expect(anchor).toMatchObject({ start: 3, end: 6, exact: "b😀" });
    const clipped = await project(page, named("prefix cut inside"));
    expect(clipped.anchor.prefix).toHaveLength(31);
  });

  test("a record joins its blocks with a blank line", async ({ page }) => {
    for (const r of corpus.records) {
      await load(page, r.blocks.join(""));
      const text = await page.evaluate(() => {
        const api = Reflect.get(window, "hexProjection") as typeof Projection;
        return api.recordProjection([...document.querySelectorAll("[data-block]")]);
      });
      expect(text, r.name).toBe(r.text);
    }
  });

  // The browser's text of a served choice must be the text the server anchors against.
  test("projection_parity_choice: every choice fixture, open and answered, projects to the server's text", async ({ page }) => {
    expect(corpus.choices.length).toBeGreaterThan(0);
    for (const c of corpus.choices) {
      await load(page, c.block);
      const text = await page.evaluate(() => {
        const api = Reflect.get(window, "hexProjection") as typeof Projection;
        const block = document.querySelector("[data-block]");
        if (block === null) throw new Error("no block");
        return api.blockProjection(block);
      });
      expect(text, c.name).toBe(c.text);
    }
  });
});

const ULID = /^[0-9A-HJKMNP-TV-Z]{26}$/;
const PARAGRAPH = "Select any words in this paragraph and the Comment button appears beside them.";

function isAction(type: string): (frame: unknown) => boolean {
  return (frame) => typeof frame === "object" && frame !== null && Reflect.get(frame, "type") === type;
}

function dataOf(frame: unknown): unknown {
  return typeof frame === "object" && frame !== null ? Reflect.get(frame, "data") : undefined;
}

function idOf(frame: unknown): string {
  const id: unknown = typeof frame === "object" && frame !== null ? Reflect.get(frame, "id") : undefined;
  if (typeof id !== "string") throw new Error("the client frame has no id");
  return id;
}

function push(socket: MockSocket, type: string, data: unknown): void {
  socket.send({ type, data });
}

async function openWithSocket(page: Page): Promise<MockSocket> {
  const socket = await mockSocket(page);
  await page.goto("/gallery?ws=1");
  await socket.waitForConnection();
  return socket;
}

// Selects the first occurrence of `needle` inside one text node of the element.
async function select(page: Page, selector: string, needle: string): Promise<void> {
  await page.evaluate(({ selector: css, needle: text }) => {
    const root = document.querySelector(css);
    if (root === null) throw new Error(`no ${css}`);
    root.scrollIntoView({ block: "center" });
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
      const at = node instanceof Text ? node.data.indexOf(text) : -1;
      if (at >= 0) {
        document.getSelection()?.setBaseAndExtent(node, at, node, at + text.length);
        return;
      }
    }
    throw new Error(`no text "${text}" in ${css}`);
  }, { selector, needle });
}

test.describe("hex-thread", () => {
  test("anchor marks show the states open, focused and resolved", async ({ page }) => {
    await page.goto("/gallery");
    const decoration = (id: string) =>
      page.locator(id).evaluate((element) => getComputedStyle(element).textDecorationStyle);
    await expect(page.locator("#ex-anchor-1")).toHaveAttribute("data-s", "open");
    await expect(page.locator("#ex-anchor-2")).toHaveAttribute("data-s", "resolved");
    await expect(page.locator("#ex-anchor-4")).toHaveAttribute("data-focus", "");
    expect(await decoration("#ex-anchor-1")).toBe("solid");
    expect(await decoration("#ex-anchor-2")).toBe("wavy");
    await page.locator("#ex-anchor-1").dispatchEvent("mouseover");
    await expect(page.locator("#ex-thread-1")).toHaveAttribute("data-focus", "");
    await expect(page.locator("#ex-anchor-1")).toHaveAttribute("data-focus", "");
    await expect(page.locator("#ex-anchor-4")).not.toHaveAttribute("data-focus");
    await page.locator("#ex-anchor-1").focus();
    await expect(page.locator("#ex-thread-1")).toHaveAttribute("data-focus", "");
  });

  test("anchor states anchored, fuzzy and orphaned differ, and fuzzy is marked approximate", async ({ page }) => {
    await page.goto("/gallery");
    const note = (id: string) =>
      page.locator(`${id} .head`).evaluate((head) => getComputedStyle(head, "::after").content);
    expect(await note("#ex-thread-1")).toBe("none");
    expect(await note("#ex-thread-2")).toContain("approximate");
    expect(await note("#ex-thread-3")).toContain("text changed");
    expect(await page.locator("#ex-thread-2").evaluate((e) => e.getAttribute("data-anchor"))).toBe("fuzzy");
  });

  test("an orphaned anchor is listed under its block or the record top", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.locator('a.anchor[data-thread="t3"]')).toHaveCount(0);
    await expect(page.locator("#ex-thread-record > [data-block] ~ #ex-thread-3")).toHaveCount(1);
  });

  test("a margin thread shows the states open, your turn, agent reading and resolved", async ({ page }) => {
    await page.goto("/gallery");
    const expected: [string, string, string][] = [
      ["#ex-thread-1", "open", "your turn"],
      ["#ex-thread-2", "resolved", "resolved"],
      ["#ex-thread-3", "running", "agent reading"],
      ["#ex-thread-4", "running", "agent reading"],
      ["#ex-thread-5", "open", "open"],
    ];
    for (const [id, s, word] of expected) {
      await expect(page.locator(id)).toHaveAttribute("data-s", s);
      const pill = page.locator(`${id} [data-field="state"]`);
      await expect(pill).toHaveText(word);
      await expect(pill).toHaveAttribute("data-s", s);
    }
    await expect(page.locator("#ex-thread-1").getByRole("button", { name: "Resolve comment 1" })).toBeVisible();
    await expect(page.locator("#ex-thread-2").getByRole("button", { name: "Reopen comment 2" })).toBeVisible();
    await expect(page.locator("#ex-thread-2 hex-composer")).toBeHidden();
  });

  test("resolve and reopen send thread.resolve and thread.reopen", async ({ page }) => {
    const socket = await openWithSocket(page);
    await page.getByRole("button", { name: "Resolve comment 1" }).click();
    const resolve = await socket.waitForFrame(isAction("thread.resolve"));
    expect(resolve).toMatchObject({ schema_version: 1, type: "thread.resolve", data: { thread: "t1" } });
    expect(idOf(resolve)).toMatch(ULID);
    await page.getByRole("button", { name: "Reopen comment 2" }).click();
    expect(await socket.waitForFrame(isAction("thread.reopen"))).toMatchObject({
      type: "thread.reopen",
      data: { thread: "t2" },
    });
  });

  test("a comment event appends a message cloned from the server template", async ({ page }) => {
    const socket = await openWithSocket(page);
    const items = page.locator("#ex-thread-1 ol > li");
    await expect(items).toHaveCount(2);
    const event = { id: "c9", thread: "t1", kind: "reply", author: "agent", body: "Fixed <b>now</b>" };
    push(socket, "comment", event);
    await expect(items).toHaveCount(3);
    const last = items.last();
    await expect(last).toHaveAttribute("data-author", "agent");
    await expect(last).toHaveAttribute("data-id", "c9");
    await expect(last.locator('[data-field="author"]')).toHaveText("Agent");
    await expect(last.locator('[data-field="text"]')).toHaveText("Fixed <b>now</b>");
    await expect(last.locator("b")).toHaveCount(0);
    push(socket, "comment", event);
    push(socket, "comment", { ...event, id: "c10", thread: "nope" });
    push(socket, "comment", { ...event, id: "c11", author: "human", body: "Thanks" });
    await expect(items).toHaveCount(4);
    await expect(items.last()).toHaveAttribute("data-author", "human");
  });

  test("a thread.state event patches the thread state", async ({ page }) => {
    const socket = await openWithSocket(page);
    push(socket, "thread.state", { thread: "t1", state: "resolved", anchor_state: "fuzzy" });
    const thread = page.locator("#ex-thread-1");
    await expect(thread).toHaveAttribute("data-s", "resolved");
    await expect(thread).toHaveAttribute("data-anchor", "fuzzy");
    await expect(thread.locator('[data-field="state"]')).toHaveText("resolved");
    await expect(thread.getByRole("button", { name: "Reopen comment 1" })).toBeVisible();
    await expect(thread.getByRole("button", { name: "Resolve comment 1" })).toBeHidden();
    await expect(thread.locator("hex-composer")).toBeHidden();
    await expect(page.locator("#ex-anchor-1")).toHaveAttribute("data-s", "resolved");
    await expect(page.locator("#ex-anchor-1")).toHaveAttribute("data-anchor", "fuzzy");

    push(socket, "thread.state", { thread: "t1", state: "open" });
    await expect(thread).toHaveAttribute("data-s", "open");
    await expect(thread.locator('[data-field="state"]')).toHaveText("your turn");
    await expect(thread.getByRole("button", { name: "Resolve comment 1" })).toBeVisible();
    await expect(page.locator("#ex-anchor-1")).toHaveAttribute("data-s", "open");
  });

  test("an agent reply makes an open thread your turn, a human reply makes it agent reading", async ({ page }) => {
    const socket = await openWithSocket(page);
    const thread = page.locator("#ex-thread-1");
    const word = thread.locator('[data-field="state"]');
    await expect(word).toHaveText("your turn");
    push(socket, "comment", { id: "c30", thread: "t1", kind: "reply", author: "human", body: "And drafts?" });
    await expect(word).toHaveText("agent reading");
    await expect(thread).toHaveAttribute("data-s", "running");
    await expect(word).toHaveAttribute("data-s", "running");
    push(socket, "comment", { id: "c31", thread: "t1", kind: "reply", author: "agent", body: "Skipped too." });
    await expect(word).toHaveText("your turn");
    await expect(thread).toHaveAttribute("data-s", "open");
    push(socket, "thread.state", { thread: "t1", state: "resolved" });
    await expect(word).toHaveText("resolved");
    push(socket, "comment", { id: "c32", thread: "t1", kind: "reply", author: "human", body: "Late." });
    await expect(word).toHaveText("resolved");
    push(socket, "thread.state", { thread: "t1", state: "open" });
    await expect(word).toHaveText("agent reading");
    push(socket, "thread.state", { thread: "t1", state: "your_turn" });
    push(socket, "thread.state", { thread: "t1", state: "draft" });
    await expect(word).toHaveText("agent reading");
  });

  test("a comment event with another kind is ignored", async ({ page }) => {
    const socket = await openWithSocket(page);
    const items = page.locator("#ex-thread-1 ol > li");
    const event = { id: "c20", thread: "t1", kind: "reply", author: "agent", body: "Sentinel" };
    push(socket, "comment", { ...event, id: "c19", kind: "note" });
    push(socket, "comment", event);
    await expect(items).toHaveCount(3);
    await expect(items.last()).toHaveAttribute("data-id", "c20");
    await expect(page.locator('#ex-thread-1 [data-id="c19"]')).toHaveCount(0);
  });

  test("thread.state ignores an unknown state or anchor word and reopens a resolved thread", async ({ page }) => {
    const socket = await openWithSocket(page);
    const thread = page.locator("#ex-thread-1");
    push(socket, "thread.state", { thread: "t1", state: "bogus", anchor_state: "orphaned" });
    await expect(thread).toHaveAttribute("data-anchor", "orphaned");
    await expect(page.locator("#ex-anchor-1")).toHaveAttribute("data-anchor", "orphaned");
    await expect(thread).toHaveAttribute("data-s", "open");
    await expect(thread.locator('[data-field="state"]')).toHaveText("your turn");

    push(socket, "thread.state", { thread: "t1", state: "resolved", anchor_state: "nonsense" });
    await expect(thread).toHaveAttribute("data-s", "resolved");
    await expect(thread).toHaveAttribute("data-anchor", "orphaned");

    push(socket, "thread.state", { thread: "t1", state: "open", anchor_state: "anchored" });
    await expect(thread).toHaveAttribute("data-s", "open");
    await expect(thread).toHaveAttribute("data-anchor", "anchored");
    await expect(page.locator("#ex-anchor-1")).toHaveAttribute("data-s", "open");
    await expect(page.locator("#ex-anchor-1")).toHaveAttribute("data-anchor", "anchored");
    await expect(thread.getByRole("button", { name: "Resolve comment 1" })).toBeVisible();
    await expect(thread.getByRole("button", { name: "Reopen comment 1" })).toBeHidden();
    await expect(thread.locator("hex-composer")).toBeVisible();
  });

  test("a second click on Resolve before the ack sends one thread.resolve", async ({ page }) => {
    const socket = await openWithSocket(page);
    const resolve = page.getByRole("button", { name: "Resolve comment 1" });
    await resolve.dblclick();
    await socket.waitForFrame(isAction("thread.resolve"));
    await expect(resolve).toHaveAttribute("aria-busy", "true");
    expect(socket.frames.filter(isAction("thread.resolve"))).toHaveLength(1);
  });

  test("under forced colours a focused anchor shows a ring apart from a lit one", async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== "forced-colors", "forced-colors project only");
    await page.goto("/gallery");
    const anchor = page.locator("#ex-anchor-4");
    await expect(anchor).toHaveAttribute("data-focus", "");
    const ring = (): Promise<string> =>
      anchor.evaluate((el) => `${getComputedStyle(el).outlineStyle} ${getComputedStyle(el).outlineOffset}`);
    const lit = await ring();
    await page.keyboard.press("Shift");
    await anchor.focus();
    await expect(anchor).toBeFocused();
    expect(await ring()).not.toBe(lit);
  });

  test("a hover after the server re-renders the lit pair lights it again", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("#ex-anchor-1").dispatchEvent("mouseover");
    await expect(page.locator("#ex-thread-1")).toHaveAttribute("data-focus", "");
    await page.evaluate(() => {
      for (const marked of document.querySelectorAll("[data-focus]")) marked.removeAttribute("data-focus");
    });
    await page.locator("#ex-anchor-1").dispatchEvent("mouseover");
    await expect(page.locator("#ex-thread-1")).toHaveAttribute("data-focus", "");
    await expect(page.locator("#ex-anchor-1")).toHaveAttribute("data-focus", "");
  });

  test("a failed resolve or reopen shows the failure on the button and clears busy", async ({ page }) => {
    const socket = await openWithSocket(page);
    const resolve = page.getByRole("button", { name: "Resolve comment 1" });
    await resolve.click();
    const first = await socket.waitForFrame(isAction("thread.resolve"));
    socket.ack(first, { ok: false, outcome: "not_applied", error: { class: "internal", retryable: false, message: "disk full" } });
    await expect(resolve).toHaveAttribute("data-failed", "");
    await expect(resolve).not.toHaveAttribute("aria-busy");
    await expect(page.locator("#ex-thread-1 .fail-note")).toHaveText("Could not resolve the comment. Not sent. disk full");

    const reopen = page.getByRole("button", { name: "Reopen comment 2" });
    await reopen.click();
    const second = await socket.waitForFrame(isAction("thread.reopen"));
    socket.ack(second, { ok: false, outcome: "unknown" });
    const note = page.locator("#ex-thread-2 .fail-note");
    await expect(note).toContainText("may have arrived");
    await expect(note).not.toContainText("Not sent");
    await expect(reopen).not.toHaveAttribute("aria-busy");
  });

  test("hovering the lit pair again keeps it lit and another pair replaces it", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("#ex-anchor-1").dispatchEvent("mouseover");
    await page.locator("#ex-anchor-1").dispatchEvent("mouseover");
    await expect(page.locator("#ex-thread-1")).toHaveAttribute("data-focus", "");
    await page.locator("#ex-thread-2").dispatchEvent("mouseover");
    await expect(page.locator("#ex-anchor-2")).toHaveAttribute("data-focus", "");
    await expect(page.locator("#ex-anchor-1")).not.toHaveAttribute("data-focus");
    await expect(page.locator("[data-focus]")).toHaveCount(2);
  });
});

test.describe("hex-composer", () => {
  const form = "#ex-composer form";
  const button = '.bar [data-act="comment.open"]';

  test("a non-empty selection inside a data-block shows the status bar's Comment on selected text button", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.locator(button)).toBeHidden();
    await select(page, "#ex-composer-text", "this paragraph");
    await expect(page.locator(button)).toBeVisible();
    expect(await page.locator(button).evaluate((b) => b.tagName)).toBe("BUTTON");
    await page.evaluate(() => document.getSelection()?.removeAllRanges());
    await expect(page.locator(button)).toBeHidden();
    await select(page, "main > p", "Every element");
    await expect(page.locator(button)).toBeHidden();
  });

  test("the Comment button stays in the sticky status bar while the page scrolls and never floats over the text", async ({ page }) => {
    await page.goto("/gallery");
    await select(page, "#ex-composer-text", "this paragraph");
    const buttons = page.locator(button);
    await expect(buttons).toBeVisible();
    expect(await buttons.evaluate((b) => getComputedStyle(b).position)).toBe("static");
    expect(await page.locator("footer.bar").evaluate((bar) => getComputedStyle(bar).position)).toBe("sticky");
    const bottom = async (): Promise<number> => await buttons.evaluate((b) => window.innerHeight - b.getBoundingClientRect().bottom);
    const before = await bottom();
    await page.evaluate(() => {
      window.scrollBy(0, 40);
    });
    expect(await bottom()).toBe(before);
    await expect(page.locator('[data-act="comment.open"]')).toHaveCount(1);
  });

  test("the button or c opens the composer quoting the selection", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.locator(form)).toBeHidden();
    await select(page, "#ex-composer-text", "this paragraph");
    await page.locator(button).click();
    await expect(page.locator(form)).toBeVisible();
    await expect(page.locator(`${form} [data-field="quote"]`)).toHaveText("this paragraph");
    await expect(page.locator(`${form} textarea`)).toBeFocused();

    await page.getByRole("button", { name: "Close" }).click();
    await expect(page.locator(form)).toBeHidden();
    await select(page, "#ex-composer-text", "any words");
    await page.locator(button).focus();
    await page.keyboard.press("Enter");
    await expect(page.locator(`${form} [data-field="quote"]`)).toHaveText("any words");

    await page.getByRole("button", { name: "Close" }).click();
    await select(page, "#ex-composer-text", "beside them");
    await page.keyboard.press("c");
    await expect(page.locator(`${form} [data-field="quote"]`)).toHaveText("beside them");
    await expect(page.locator(`${form} textarea`)).toBeFocused();
  });

  test("the textarea is labelled", async ({ page }) => {
    await page.goto("/gallery");
    // The sheet is hidden until opened, which has no accessible name to read: the label link is the contract.
    const labels = await page.locator("hex-composer:not([data-thread]) textarea").evaluate((el) => Array.from((el as HTMLTextAreaElement).labels).map((l) => l.textContent));
    expect(labels).toEqual(["Comment"]);
    await expect(page.getByLabel("Reply to comment 1")).toHaveCount(1);
  });

  test("Ctrl+Enter sends comment.create with path, rev, proj_version, block, exact, prefix, suffix, start, end and body", async ({ page }) => {
    const socket = await openWithSocket(page);
    await select(page, "#ex-composer-text", "this paragraph");
    await page.keyboard.press("c");
    await page.locator(`${form} textarea`).fill("Say which paragraph");
    await page.keyboard.press("Control+Enter");
    const frame = await socket.waitForFrame(isAction("comment.create"));
    const start = PARAGRAPH.indexOf("this paragraph");
    const end = start + "this paragraph".length;
    expect(frame).toMatchObject({ schema_version: 1, type: "comment.create" });
    expect(idOf(frame)).toMatch(ULID);
    expect(dataOf(frame)).toEqual({
      path: "records/other.md",
      rev: "51be0c9a77d2",
      proj_version: 1,
      block: "ex-composer-block",
      exact: "this paragraph",
      prefix: PARAGRAPH.slice(0, start),
      suffix: PARAGRAPH.slice(end, end + 32),
      start,
      end,
      body: "Say which paragraph",
      to: "none",
    });
    socket.send({ type: "ack", re: idOf(frame), ok: true, outcome: "applied" });
    await expect(page.locator(form)).toBeHidden();
    await expect(page.locator(`${form} textarea`)).toHaveValue("");
  });

  test("prefix and suffix are at most 32 UTF-16 code units", async ({ page }) => {
    const socket = await openWithSocket(page);
    await select(page, "#ex-composer-text", "paragraph and");
    await page.keyboard.press("c");
    await page.locator(`${form} textarea`).fill("Check");
    await page.keyboard.press("Control+Enter");
    const data = dataOf(await socket.waitForFrame(isAction("comment.create")));
    const prefix = isObject(data) ? data["prefix"] : undefined;
    const suffix = isObject(data) ? data["suffix"] : undefined;
    if (typeof prefix !== "string" || typeof suffix !== "string") throw new Error("no prefix and suffix in the frame");
    expect(prefix.length).toBeLessThanOrEqual(32);
    expect(suffix.length).toBe(32);
    expect(prefix).toBe("Select any words in this ".slice(-25));
  });

  test("Ctrl+Enter in a thread sends comment.reply with thread and body", async ({ page }) => {
    const socket = await openWithSocket(page);
    await page.getByLabel("Reply to comment 1").fill("Thanks");
    await page.keyboard.press("Control+Enter");
    const frame = await socket.waitForFrame(isAction("comment.reply"));
    expect(frame).toMatchObject({ schema_version: 1, type: "comment.reply" });
    // The gallery has no page-level "Send to" list, so the reply names no receiver and the server's default applies.
    expect(dataOf(frame)).toEqual({ thread: "t1", body: "Thanks" });
    socket.send({ type: "ack", re: idOf(frame), ok: true, outcome: "applied" });
    await expect(page.getByLabel("Reply to comment 1")).toHaveValue("");
  });

  test("a reply names the receiver of the thread's last message", async ({ page }) => {
    const socket = await openWithSocket(page);
    await page.evaluate(() => {
      const list = document.createElement("div");
      list.id = "composer";
      const select = document.createElement("select");
      select.dataset["field"] = "to";
      for (const value of ["none", "agent-7"]) select.add(new Option(value, value, value === "none", value === "none"));
      list.append(select);
      document.body.append(list);
      document.querySelector("hex-composer[data-thread]")?.setAttribute("data-to", "agent-7");
    });
    await page.getByLabel("Reply to comment 1").fill("Thanks");
    await page.keyboard.press("Control+Enter");
    const frame = await socket.waitForFrame(isAction("comment.reply"));
    expect(dataOf(frame)).toEqual({ thread: "t1", body: "Thanks", to: "agent-7" });
  });

  test("a reply never goes to an entry the list hides or disables, and its form names the receiver", async ({ page }) => {
    const socket = await openWithSocket(page);
    const note = page.locator('#ex-thread-1 [data-field="sends-to"]');
    await expect(note).toHaveText("Sends to: this session");
    await page.evaluate(() => {
      const list = document.createElement("div");
      list.id = "composer";
      const select = document.createElement("select");
      select.dataset["field"] = "to";
      select.add(new Option("Note on the record (no agent)", "none", true, true));
      const peer = new Option("elsewhere \u00b7 session 7", "agent-7");
      peer.hidden = true;
      select.add(peer);
      list.append(select);
      document.body.append(list);
      document.querySelector("hex-composer[data-thread]")?.setAttribute("data-to", "agent-7");
    });
    await page.getByLabel("Reply to comment 1").focus();
    await expect(note).toHaveText("Sends to: Note on the record (no agent)");
    await page.getByLabel("Reply to comment 1").fill("Thanks");
    await page.keyboard.press("Control+Enter");
    const frame = await socket.waitForFrame(isAction("comment.reply"));
    expect(dataOf(frame)).toEqual({ thread: "t1", body: "Thanks", to: "none" });
  });

  test("a reply to a peer session goes there on a gate page, where its option is gate-only and shown by CSS", async ({ page }) => {
    const socket = await openWithSocket(page);
    await page.evaluate(() => {
      document.body.setAttribute("data-hex-gate", "1");
      const list = document.createElement("div");
      list.id = "composer";
      const select = document.createElement("select");
      select.dataset["field"] = "to";
      select.add(new Option("Note on the record (no agent)", "none", true, true));
      const peer = new Option("elsewhere · session 7", "agent-7");
      peer.hidden = true;
      peer.setAttribute("data-gate-only", "");
      select.add(peer);
      const ended = new Option("ended · session 8", "agent-8");
      ended.hidden = true;
      ended.disabled = true;
      ended.setAttribute("data-gate-only", "");
      select.add(ended);
      list.append(select);
      document.body.append(list);
      document.querySelector("hex-composer[data-thread]")?.setAttribute("data-to", "agent-7");
    });
    await page.getByLabel("Reply to comment 1").focus();
    await expect(page.locator('#ex-thread-1 [data-field="sends-to"]')).toHaveText("Sends to: elsewhere · session 7");
    await page.getByLabel("Reply to comment 1").fill("Thanks");
    await page.keyboard.press("Control+Enter");
    const frame = await socket.waitForFrame(isAction("comment.reply"));
    expect(dataOf(frame)).toEqual({ thread: "t1", body: "Thanks", to: "agent-7" });
  });

  test("the first-use hint names the shipped keys and goes after the first applied send, not after a failed one", async ({ page }) => {
    const socket = await openWithSocket(page);
    const hint = page.locator("#ex-composer [data-field=\"hint\"]");
    await expect(hint).toHaveText("Select text and press c to comment on it. With nothing selected, c turns on comment mode: arrow keys move, Enter comments, Escape leaves.");
    await openDraft(page, "First comment");
    await page.keyboard.press("Control+Enter");
    socket.ack(await socket.waitForFrame(isAction("comment.create")), { ok: false, outcome: "not_applied", error: { class: "internal", retryable: false, message: "busy" } });
    await expect(page.locator(`${form} [data-field="notice"]`)).toContainText("Not sent");
    await expect(hint).toHaveCount(1);
    await page.keyboard.press("Control+Enter");
    await expect.poll(() => sent(socket).length).toBe(2);
    socket.ack(sent(socket)[1], { ok: true, outcome: "applied" });
    await expect(hint).toHaveCount(0);
  });

  test("a conflict ack keeps the draft and says the text changed", async ({ page }) => {
    const socket = await openWithSocket(page);
    await select(page, "#ex-composer-text", "this paragraph");
    await page.keyboard.press("c");
    await page.locator(`${form} textarea`).fill("My long draft");
    await page.keyboard.press("Control+Enter");
    const frame = await socket.waitForFrame(isAction("comment.create"));
    socket.send({
      type: "ack",
      re: idOf(frame),
      ok: false,
      outcome: "not_applied",
      error: { class: "conflict", retryable: false, message: "stale rev" },
    });
    const notice = page.locator(`${form} [data-field="notice"]`);
    await expect(notice).toBeVisible();
    await expect(notice).toContainText("text changed");
    await expect(page.locator(`${form} textarea`)).toHaveValue("My long draft");
    await expect(page.locator(form)).toBeVisible();
    await expect(page.locator(form)).not.toHaveAttribute("aria-busy");
  });

  const sent = (socket: MockSocket) => socket.frames.filter(isAction("comment.create"));

  async function openDraft(page: Page, draft: string): Promise<void> {
    await select(page, "#ex-composer-text", "this paragraph");
    await page.keyboard.press("c");
    await page.locator(`${form} textarea`).fill(draft);
  }

  test("a selection across two blocks or of only whitespace shows no button", async ({ page }) => {
    await page.goto("/gallery");
    const open = page.locator(button);
    await select(page, "#ex-composer-text", "this paragraph");
    await expect(open).toBeVisible();
    await page.evaluate(() => {
      const first = document.querySelector("[data-block=ex-thread-block]")?.firstChild;
      const second = document.querySelector("#ex-composer-text")?.firstChild;
      if (!first || !second) throw new Error("no blocks");
      document.getSelection()?.setBaseAndExtent(first, 2, second, 5);
    });
    await expect(open).toBeHidden();
    await select(page, "#ex-composer-text", "this paragraph");
    await expect(open).toBeVisible();
    await select(page, "#ex-composer-text", " ");
    await expect(open).toBeHidden();
  });

  test("a selection set on element boundaries is quoted and sent with its offsets", async ({ page }) => {
    const socket = await openWithSocket(page);
    await page.evaluate(() => {
      const block = document.querySelector("#ex-composer-text");
      if (block === null) throw new Error("no block");
      document.getSelection()?.setBaseAndExtent(block, 1, block, 2);
    });
    await page.keyboard.press("c");
    await expect(page.locator(`${form} [data-field="quote"]`)).toHaveText("any words");
    await page.locator(`${form} textarea`).fill("Which words");
    await page.keyboard.press("Control+Enter");
    const start = PARAGRAPH.indexOf("any words");
    expect(dataOf(await socket.waitForFrame(isAction("comment.create")))).toMatchObject({
      exact: "any words",
      start,
      end: start + "any words".length,
    });
  });

  test("a draft survives close, a new selection and reopening", async ({ page }) => {
    await page.goto("/gallery");
    await openDraft(page, "Keep this draft");
    await page.getByRole("button", { name: "Close" }).click();
    await expect(page.locator(form)).toBeHidden();
    await select(page, "#ex-composer-text", "any words");
    await page.keyboard.press("c");
    await expect(page.locator(`${form} [data-field="quote"]`)).toHaveText("any words");
    await expect(page.locator(`${form} textarea`)).toHaveValue("Keep this draft");
  });

  test("a blank body is refused with a notice tied to the textarea and no frame", async ({ page }) => {
    const socket = await openWithSocket(page);
    await openDraft(page, "   ");
    await page.keyboard.press("Control+Enter");
    const notice = page.locator(`${form} [data-field="notice"]`);
    const area = page.locator(`${form} textarea`);
    await expect(notice).toHaveText("Write a comment first.");
    await expect(area).toBeFocused();
    await expect(area).toHaveAttribute("aria-invalid", "true");
    const id = await notice.getAttribute("id");
    expect(id).not.toBeNull();
    await expect(area).toHaveAttribute("aria-describedby", id ?? "");
    expect(sent(socket)).toHaveLength(0);
    await area.fill("Now text");
    await expect(area).not.toHaveAttribute("aria-invalid");
  });

  test("a send with nothing selected is refused with a notice and no frame", async ({ page }) => {
    const socket = await openWithSocket(page);
    await page.evaluate(() => {
      const open = document.querySelector("#ex-composer form");
      if (open instanceof HTMLElement) open.hidden = false;
    });
    await page.locator(`${form} textarea`).fill("Orphan draft");
    await page.keyboard.press("Control+Enter");
    await expect(page.locator(`${form} [data-field="notice"]`)).toContainText("Select the text to comment on first");
    expect(sent(socket)).toHaveLength(0);
  });

  test("a quoted block removed while typing gets the conflict notice and keeps the draft", async ({ page }) => {
    const socket = await openWithSocket(page);
    await openDraft(page, "Late draft");
    await page.evaluate(() => {
      document.querySelector("#ex-composer-text")?.remove();
    });
    await page.keyboard.press("Control+Enter");
    await expect(page.locator(`${form} [data-field="notice"]`)).toContainText("text changed");
    await expect(page.locator(`${form} textarea`)).toHaveValue("Late draft");
    expect(sent(socket)).toHaveLength(0);
  });

  const failures: [string, Record<string, unknown>, RegExp][] = [
    ["a failure that is not a conflict", { ok: false, outcome: "not_applied", error: { class: "internal", retryable: false, message: "disk full" } }, /Not sent\. Your draft is kept\. Disk full\.$/],
    ["a failure with a hint", { ok: false, outcome: "not_applied", error: { class: "not_found", retryable: false, message: "the record is gone.", hint: "reload the record" } }, /Not sent\. Your draft is kept\. The record is gone\. Reload the record\.$/],
    ["an unknown outcome", { ok: false, outcome: "unknown" }, /may have arrived\. Check the thread before you send it again/],
  ];
  for (const [name, ack, words] of failures) {
    test(`${name} keeps the draft, says so and clears busy`, async ({ page }) => {
      const socket = await openWithSocket(page);
      await openDraft(page, "Draft text");
      await page.keyboard.press("Control+Enter");
      socket.ack(await socket.waitForFrame(isAction("comment.create")), ack);
      await expect(page.locator(`${form} [data-field="notice"]`)).toHaveText(words);
      await expect(page.locator(`${form} textarea`)).toHaveValue("Draft text");
      await expect(page.locator(form)).not.toHaveAttribute("aria-busy");
    });
  }

  test("an unknown outcome does not say Not sent", async ({ page }) => {
    const socket = await openWithSocket(page);
    await openDraft(page, "Draft text");
    await page.keyboard.press("Control+Enter");
    socket.ack(await socket.waitForFrame(isAction("comment.create")), { ok: false, outcome: "unknown" });
    await expect(page.locator(`${form} [data-field="notice"]`)).not.toContainText("Not sent");
  });

  test("a send while offline keeps the draft and says it is not connected", async ({ page }) => {
    await page.goto("/gallery");
    await openDraft(page, "Offline draft");
    await page.keyboard.press("Control+Enter");
    await expect(page.locator(`${form} [data-field="notice"]`)).toContainText("Not connected");
    await expect(page.locator(`${form} textarea`)).toHaveValue("Offline draft");
    await expect(page.locator(form)).not.toHaveAttribute("aria-busy");
  });

  test("a failed reply keeps the reply text and shows the notice in the thread", async ({ page }) => {
    const socket = await openWithSocket(page);
    await page.getByLabel("Reply to comment 1").fill("Thanks");
    await page.keyboard.press("Control+Enter");
    socket.ack(await socket.waitForFrame(isAction("comment.reply")), {
      ok: false,
      outcome: "not_applied",
      error: { class: "internal", retryable: false, message: "busy" },
    });
    await expect(page.locator('#ex-thread-1 [data-field="notice"]')).toContainText("Not sent");
    await expect(page.getByLabel("Reply to comment 1")).toHaveValue("Thanks");
    await expect(page.locator("#ex-thread-1 hex-composer form")).not.toHaveAttribute("aria-busy");
  });
});

test.describe("comment sections", () => {
  test("g-hex-thread and g-hex-composer have no axe violation or incomplete check in both schemes", async ({ page }) => {
    await page.goto("/gallery");
    await expectAxeClean(page, "#g-hex-thread");
    await expectAxeClean(page, "#g-hex-composer");
    await expectThemes(page.locator("#g-hex-thread"), "threads");
    await select(page, "#ex-composer-text", "this paragraph");
    await expect(page.locator('.bar [data-act="comment.open"]')).toBeVisible();
    await expectAxeClean(page, "#g-hex-composer");
    await page.keyboard.press("c");
    await page.locator("#ex-composer textarea").fill("A draft");
    await expectAxeClean(page, "#g-hex-composer");
    // The open composer is a fixed bottom sheet outside the section's box, so the sheet itself is the shot.
    const sheet = page.locator("#ex-composer form");
    await expect(sheet.locator("textarea")).toHaveValue("A draft");
    await expectThemes(sheet, "composer-open");
  });
});

interface Tree {
  tag: string;
  attrs: Record<string, string>;
  kids: (Tree | string)[];
}

function h(tag: string, attrs: Record<string, string>, ...kids: (Tree | string)[]): Tree {
  return { tag, attrs, kids };
}

// Targets as the server writes them, built with DOM calls: the page's CSP forbids markup strings.
const FIXTURE = h(
  "section",
  { id: "cmt", "data-block": "cmt", "data-c": "" },
  h("h2", { id: "cmt-h", "data-c": "" }, "Heading"),
  h(
    "div",
    { id: "cmt-list", "data-c": "" },
    h("p", { "data-c": "a" }, "One"),
    h("p", { "data-c": "b" }, "Two"),
    h("p", { "data-c": "c" }, "Three ", h("a", { href: "#cmt-h2" }, "jump")),
  ),
  h("details", { id: "cmt-d", "data-c": "" }, h("summary", {}, "Fold"), h("p", { "data-c": "inner" }, "Inside")),
  h("h2", { id: "cmt-h2", "data-c": "" }, "Second"),
  h("p", { "data-c": "z" }, "After"),
);

// Appends `tree` to `host`; the composer panel carries the record's path and rev, so a send has both.
async function plant(page: Page, tree: Tree = FIXTURE, host = "main"): Promise<void> {
  await page.evaluate(({ root, into }) => {
    const build = (node: Tree | string): Node => {
      if (typeof node === "string") return document.createTextNode(node);
      const element = document.createElement(node.tag);
      for (const [name, value] of Object.entries(node.attrs)) element.setAttribute(name, value);
      element.append(...node.kids.map(build));
      return element;
    };
    // Only a part of a record takes a comment: a tree planted straight into `main` sits in a record of its own.
    const at = document.querySelector(into);
    if (into !== "main") {
      at?.append(build(root));
      return;
    }
    const record = document.createElement("div");
    record.setAttribute("data-path", "records/planted.md");
    record.append(build(root));
    at?.append(record);
  }, { root: tree, into: host });
}

const RECORD = "#ex-composer-panel";
const SHEET = "hex-composer:not([data-thread]) form";
const comments = (socket: MockSocket): unknown[] => socket.frames.filter(isAction("comment.create"));

// Records every `hex:comment-open` the page fires, as the ids or paths of the elements it names.
async function watchOpen(page: Page): Promise<void> {
  await page.evaluate(() => {
    const log: unknown[] = [];
    Reflect.set(window, "openLog", log);
    const name = (el: unknown): string | null =>
      el instanceof Element ? el.id || el.getAttribute("data-c") || el.getAttribute("data-c-for") : null;
    document.addEventListener("hex:comment-open", (event) => {
      const detail: unknown = event instanceof CustomEvent ? event.detail : undefined;
      const get = (key: string): unknown => (typeof detail === "object" && detail !== null ? Reflect.get(detail, key) : undefined);
      log.push({ el: name(get("el")), stop: name(get("stop")), pick: get("pick") });
    });
  });
}

async function opened(page: Page): Promise<unknown[]> {
  return page.evaluate(() => {
    const log: unknown = Reflect.get(window, "openLog");
    return Array.isArray(log) ? (log as unknown[]) : [];
  });
}

// Focuses a plain element, as a reader would by clicking it or tabbing in.
async function focusOn(page: Page, selector: string): Promise<void> {
  await page.locator(selector).evaluate((el) => {
    if (!el.hasAttribute("tabindex") && !(el instanceof HTMLInputElement) && !(el instanceof HTMLButtonElement)) {
      el.setAttribute("tabindex", "-1");
    }
    el.focus();
  });
}

const commenting = (page: Page) => expect(page.locator("body"));
const pos = (page: Page) => page.locator("#cm-pos");

test.describe("comment mode", () => {
  test("comment-c-precedence: a text field types, a selection opens, mode on opens, else mode turns on", async ({ page }) => {
    await page.goto("/gallery");
    await plant(page);
    await watchOpen(page);
    // 1. A text field: `c` types.
    const area = page.getByLabel("Reply to comment 1");
    await area.focus();
    await page.keyboard.press("c");
    await expect(area).toHaveValue("c");
    await commenting(page).not.toHaveClass(/commenting/);
    expect(await opened(page)).toEqual([]);
    // 2. A selection in one block: the composer opens on it, and the mode stays off.
    await area.blur();
    await select(page, "#cmt-list p:nth-child(1)", "One");
    await page.keyboard.press("c");
    expect(await opened(page)).toEqual([{ el: null, stop: null, pick: false }]);
    await commenting(page).not.toHaveClass(/commenting/);
    // 4. Otherwise `c` turns the mode on, the cursor on the focused element.
    await page.evaluate(() => document.getSelection()?.removeAllRanges());
    await focusOn(page, '#cmt-list p[data-c="b"]');
    await page.keyboard.press("c");
    await commenting(page).toHaveClass(/commenting/);
    await expect(page.locator('#cmt-list p[data-c="b"]')).toHaveClass(/cursor/);
    await expect(page.locator('#cmt-list p[data-c="b"]')).toBeFocused();
    await expect(page.locator('[data-act="comment.mode"]').first()).toHaveAttribute("aria-pressed", "true");
    // 3. Mode on: `c` opens the composer on the cursor target.
    await page.keyboard.press("c");
    expect((await opened(page)).at(-1)).toEqual({ el: "b", stop: "b", pick: false });
  });

  test("comment-cursor-keys: arrows, Home, End and Page keys move the cursor and #cm-pos follows", async ({ page }) => {
    await page.goto("/gallery");
    await plant(page);
    await focusOn(page, '#cmt-list p[data-c="b"]');
    await page.keyboard.press("c");
    await expect(pos(page)).toHaveText(/^Paragraph, 2 of 3, in div /);
    await expect(page.locator('#cmt-list p[data-c="b"]')).toHaveAttribute("aria-describedby", "cm-pos");
    const at = async (selector: string, text: RegExp): Promise<void> => {
      await expect(page.locator(selector)).toBeFocused();
      await expect(page.locator(selector)).toHaveClass(/cursor/);
      await expect(pos(page)).toHaveText(text);
    };
    await page.keyboard.press("ArrowDown");
    await at('#cmt-list p[data-c="c"]', /^Paragraph, 3 of 3/);
    await page.keyboard.press("ArrowUp");
    await at('#cmt-list p[data-c="b"]', /^Paragraph, 2 of 3/);
    await page.keyboard.press("ArrowLeft");
    await at("#cmt-list", /^Div, 2 of 5, in section /);
    await page.keyboard.press("ArrowRight");
    await at('#cmt-list p[data-c="a"]', /^Paragraph, 1 of 3/);
    await page.keyboard.press("End");
    await at('#cmt-list p[data-c="c"]', /^Paragraph, 3 of 3/);
    await page.keyboard.press("Home");
    await at('#cmt-list p[data-c="a"]', /^Paragraph, 1 of 3/);
    await page.keyboard.press("PageDown");
    await at("#cmt-h2", /^Section, 4 of 5/);
    await page.keyboard.press("PageUp");
    await at("#cmt-h", /^Section, 1 of 5/);
    // Down past the last sibling goes to the parent's next sibling; a closed `details` is entered by Right only.
    await page.keyboard.press("Escape");
    await focusOn(page, '#cmt-list p[data-c="c"]');
    await page.keyboard.press("c");
    await page.keyboard.press("ArrowDown");
    await at("#cmt-d", /^Details, 3 of 5/);
    await expect(page.locator("#cmt-d")).not.toHaveAttribute("open");
    await page.keyboard.press("ArrowRight");
    await expect(page.locator("#cmt-d")).toHaveAttribute("open", "");
    await at('#cmt-d p[data-c="inner"]', /^Paragraph, 1 of 1, in details /);
    // A morph replaces the element: the same key has focus afterwards.
    await page.locator('#cmt-d p[data-c="inner"]').evaluate((el) => {
      el.replaceWith(el.cloneNode(true));
    });
    await at('#cmt-d p[data-c="inner"]', /^Paragraph, 1 of 1/);
  });

  test("comment-mode-inner-keys: tabs, the records list and a code scroller keep their keys", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      for (const selector of ["#x-gt", "#ex-records", "#code-2"]) {
        document.querySelector(selector)?.setAttribute("data-c", "");
        // Only a part of a record takes a comment.
        document.querySelector(selector)?.setAttribute("data-path", "records/example.md");
      }
    });
    // Tabs: Right moves between tabs, the cursor stays on the tabs element.
    await focusOn(page, "#gt-t1");
    await page.keyboard.press("c");
    await expect(page.locator("#x-gt")).toHaveClass(/cursor/);
    const where = await pos(page).textContent();
    await focusOn(page, "#gt-t1");
    await page.keyboard.press("ArrowRight");
    await expect(page.locator("#gt-t2")).toBeFocused();
    await expect(page.locator("#x-gt")).toHaveClass(/cursor/);
    await expect(pos(page)).toHaveText(where ?? "");
    // The records list and a code scroller: an arrow moves nothing in the cursor.
    for (const [inner, host] of [
      ["#ex-records a >> nth=0", "#ex-records"],
      ["#code-2-src >> nth=0", "#code-2 >> nth=0"],
    ] as const) {
      await focusOn(page, inner);
      await page.keyboard.press("ArrowDown");
      await expect(page.locator(host)).not.toHaveClass(/cursor/);
      await expect(page.locator("#x-gt")).toHaveClass(/cursor/);
      await expect(pos(page)).toHaveText(where ?? "");
    }
  });

  test("comment-mode-click-inert: a click in the mode changes nothing and sends no frame", async ({ page }) => {
    const socket = await openWithSocket(page);
    await plant(page);
    await watchOpen(page);
    await page.evaluate(() => {
      document.querySelector("#ex-choice-single")?.setAttribute("data-c", "");
      document.querySelector('[data-act="press"]')?.closest(".panel")?.setAttribute("data-c", "");
    });
    await page.locator('[data-act="comment.mode"]').first().click();
    await commenting(page).toHaveClass(/commenting/);
    // Each click opens the composer sheet, which would cover the next target.
    const shut = (): Promise<void> =>
      page.evaluate(() => {
        document.querySelector<HTMLElement>('[data-act="comment.close"]')?.click();
      });
    const radio = page.locator("#ex-choice-single-2 input");
    await radio.click();
    await expect(radio).not.toBeChecked();
    await shut();
    await page.locator("#ex-choice-single button[type=submit]").click();
    await shut();
    await page.locator('[data-act="press"]').first().click();
    await shut();
    await page.locator('#cmt-list a[href="#cmt-h2"]').click();
    await shut();
    expect(new URL(page.url()).hash).toBe("");
    const log = await opened(page);
    expect(log[0]).toMatchObject({ el: "ex-choice-single-2-panel", stop: "ex-choice-single-2" });
    expect(log.length).toBe(4);
    // Outside the mode the same press does send, so the silence above was the mode.
    await page.keyboard.press("Escape");
    await commenting(page).not.toHaveClass(/commenting/);
    await page.locator('[data-act="press"]').first().click();
    await socket.waitForFrame(isAction("press"));
    const sent = socket.frames.map((frame): unknown =>
      typeof frame === "object" && frame !== null ? Reflect.get(frame, "type") : "",
    );
    expect(sent.filter((type) => type === "choose" || type === "decision.answer")).toEqual([]);
    expect(sent.filter((type) => type === "press")).toHaveLength(1);
  });

  test("comment-mode-guard: the content keys of choice, decision, inbox, dag and records do nothing in the mode", async ({ page }) => {
    await page.goto("/gallery");
    const cases = [
      ["hex-choice", "#ex-choice-single-2 input", "3"],
      ["hex-decision", "hex-decision", "a"],
      ["hex-inbox", "hex-inbox", "j"],
      ["hex-dag", "hex-dag", "j"],
      ["hex-records", "#ex-records", "j"],
    ] as const;
    const handled = (selector: string, key: string): Promise<boolean> =>
      page.locator(selector).first().evaluate(
        (el, k) => !el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true })),
        key,
      );
    for (const [name, selector, key] of cases) {
      await page.evaluate(() => {
        document.body.classList.remove("commenting");
      });
      expect(await handled(selector, key), `${name} handles ${key} outside the mode`).toBe(true);
      await page.evaluate(() => {
        document.body.classList.add("commenting");
      });
      expect(await handled(selector, key), `${name} ignores ${key} in the mode`).toBe(false);
    }
  });

  test("comment-mode-esc-order: Escape closes the palette first, then leaves the mode", async ({ page }) => {
    await page.goto("/gallery");
    await plant(page);
    await focusOn(page, '#cmt-list p[data-c="a"]');
    await page.keyboard.press("c");
    await commenting(page).toHaveClass(/commenting/);
    await page.keyboard.press("Control+k");
    await expect(page.locator("hex-palette dialog[open]")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator("hex-palette dialog[open]")).toHaveCount(0);
    await commenting(page).toHaveClass(/commenting/);
    await page.keyboard.press("Escape");
    await commenting(page).not.toHaveClass(/commenting/);
    await expect(page.locator('#cmt-list p[data-c="a"]')).not.toHaveClass(/cursor/);
    await expect(page.locator('[data-act="comment.mode"]').first()).toHaveAttribute("aria-pressed", "false");
  });

  test("comment-mode-gating: with single keys off `c` is inert, and the toggle, arrows and Enter work", async ({ page }) => {
    await page.goto("/gallery");
    await plant(page);
    await watchOpen(page);
    await page.locator("hex-shell").evaluate((el) => {
      el.setAttribute("data-prefs", JSON.stringify({ theme: "system", shortcuts: false }));
    });
    await focusOn(page, '#cmt-list p[data-c="a"]');
    await page.keyboard.press("c");
    await commenting(page).not.toHaveClass(/commenting/);
    await page.locator('[data-act="comment.mode"]').first().click();
    await commenting(page).toHaveClass(/commenting/);
    await expect(page.locator(".cursor")).toHaveCount(1);
    const first = await pos(page).textContent();
    await page.keyboard.press("ArrowUp");
    await expect(pos(page)).not.toHaveText(first ?? "");
    await page.keyboard.press("Enter");
    expect(await opened(page)).toHaveLength(1);
    await page.keyboard.press("c");
    expect(await opened(page)).toHaveLength(1);
  });

  test("the palette offers Comment mode and Comment on", async ({ page }) => {
    await page.goto("/gallery");
    await plant(page);
    await watchOpen(page);
    await page.keyboard.press("Control+k");
    await page.keyboard.type("Comment mode");
    await page.keyboard.press("Enter");
    await commenting(page).toHaveClass(/commenting/);
    await page.keyboard.press("Control+k");
    await page.keyboard.type("Comment on");
    await page.keyboard.press("Enter");
    expect(await opened(page)).toEqual([{ el: null, stop: null, pick: true }]);
  });
});

// Lines of a 12-line code figure inside a record block: "line 1\n" to "line 12\n".
const CODE = h(
  "section",
  { id: "cl-block", "data-block": "cl-block", "data-c": "" },
  h(
    "figure",
    { id: "cl", class: "code", "data-c": "" },
    h(
      "pre",
      {},
      h(
        "code",
        {},
        ...Array.from({ length: 12 }, (_, at) => h("span", { id: `cl-l${String(at + 1)}`, class: "l", "data-c": "" }, `line ${String(at + 1)}\n`)),
      ),
    ),
  ),
);

// Opens the sheet on the target the way a reader does: focus it, `c`, Enter.
async function openOn(page: Page, selector: string): Promise<void> {
  await focusOn(page, selector);
  await page.keyboard.press("c");
  await page.keyboard.press("Enter");
  await expect(page.locator(SHEET)).toBeVisible();
}

test.describe("composer sheet", () => {
  test("code-line-comment: 9-7 names the block's lines and sends nothing, 7-9 sends those whole lines", async ({ page }) => {
    const socket = await openWithSocket(page);
    await plant(page, CODE, RECORD);
    await openOn(page, "#cl");
    await expect(page.getByLabel("Line or range")).toBeVisible();
    await page.getByLabel("Line or range").fill("9-7");
    await page.locator(`${SHEET} textarea`).fill("Why these");
    await page.keyboard.press("Control+Enter");
    await expect(page.locator(`${SHEET} [data-field="notice"]`)).toHaveText("Enter one line (7) or a range (7-9), within 1 to 12.");
    expect(comments(socket)).toEqual([]);
    await page.getByLabel("Line or range").fill("7-9");
    await page.getByLabel("Line or range").press("Control+Enter");
    const data = dataOf(await socket.waitForFrame(isAction("comment.create")));
    expect(data).toMatchObject({ block: "cl-block", part: "cl", exact: "line 7\nline 8\nline 9\n", start: 42, end: 63, to: "none" });
  });

  test("comment-shortcuts-off: with single keys off the toggle and the status bar button still comment", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator("hex-shell").evaluate((el) => {
      el.setAttribute("data-prefs", JSON.stringify({ theme: "system", shortcuts: false }));
    });
    await select(page, "#ex-composer-text", "this paragraph");
    await page.keyboard.press("c");
    await expect(page.locator(SHEET)).toBeHidden();
    await page.locator('.bar [data-act="comment.open"]').click();
    await expect(page.locator(SHEET)).toBeVisible();
    await expect(page.locator(`${SHEET} [data-field="quote"]`)).toHaveText("this paragraph");
    await page.locator(`${SHEET} [data-act="comment.close"]`).click();
    await page.locator('[data-act="comment.mode"]').first().click();
    await expect(page.locator("body")).toHaveClass(/commenting/);
  });

  test("composer-sheet-reflow: at 320 px and 1280 px the sheet fits, scrolls inside, and the page does not scroll sideways", async ({ page }) => {
    for (const [width, height] of [
      [320, 600],
      [1280, 800],
    ] as const) {
      await page.setViewportSize({ width, height });
      await page.goto("/gallery");
      const wide = await page.evaluate(() => document.documentElement.scrollWidth);
      await select(page, "#ex-composer-text", "this paragraph");
      await page.locator('.bar [data-act="comment.open"]').click();
      const box = await page.locator(SHEET).evaluate((form) => {
        const rect = form.getBoundingClientRect();
        return { left: rect.left, right: rect.right, bottom: rect.bottom, height: rect.height, vh: window.innerHeight, vw: window.innerWidth };
      });
      expect(box.left).toBeGreaterThanOrEqual(0);
      expect(box.right).toBeLessThanOrEqual(box.vw);
      expect(box.bottom).toBeLessThanOrEqual(box.vh);
      expect(box.height).toBeLessThanOrEqual(Math.min(box.vh * 0.5, 384) + 1);
      // The sheet adds no sideways scroll of its own.
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(wide);
      expect(await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).scrollPaddingBottom))).toBeGreaterThan(0);
      expect(await page.locator(SHEET).getAttribute("role")).toBe("region");
    }
  });

  test("composer-quote-field: a quote that moved is found again, one that vanished reads Not found and attaches to its block", async ({ page }) => {
    const socket = await openWithSocket(page);
    await select(page, "#ex-composer-text", "this paragraph");
    await page.keyboard.press("c");
    const start = PARAGRAPH.indexOf("this paragraph");
    await page.evaluate(() => {
      const old = document.querySelector("#ex-composer-text");
      const next = old?.cloneNode(true);
      if (next instanceof Element) next.prepend("New: ");
      if (next) old?.replaceWith(next);
    });
    await page.locator(`${SHEET} textarea`).fill("Still there");
    await page.keyboard.press("Control+Enter");
    const first = await socket.waitForFrame(isAction("comment.create"));
    expect(dataOf(first)).toMatchObject({ exact: "this paragraph", start: start + "New: ".length });
    // A failed send keeps the sheet and the draft open for the next one.
    socket.ack(first, { ok: false, outcome: "not_applied", error: { class: "internal", retryable: false, message: "x" } });
    await expect(page.locator(`${SHEET} [data-field="notice"]`)).toBeVisible();
    await page.evaluate(() => {
      const old = document.querySelector("#ex-composer-text");
      const next = old?.cloneNode(false);
      if (next instanceof Element) next.textContent = "Nothing alike";
      if (next) old?.replaceWith(next);
    });
    await expect(page.locator(`${SHEET} [data-field="quote"]`)).toHaveText("Not found in Nothing alike");
    await page.keyboard.press("Control+Enter");
    await expect.poll(() => comments(socket).length).toBe(2);
    expect(dataOf(comments(socket)[1])).toMatchObject({ block: "ex-composer-block", exact: "", start: 0, end: 0 });
  });

  test("composer-morph-retarget: a morph that replaces the target keeps the comment on it, and on the nearest part left when it is gone", async ({ page }) => {
    const socket = await openWithSocket(page);
    await plant(page, FIXTURE, RECORD);
    await openOn(page, '#cmt-list p[data-c="b"]');
    await page.evaluate(() => {
      const old = document.querySelector('#cmt-list p[data-c="b"]');
      if (old) old.replaceWith(old.cloneNode(true));
    });
    await page.locator(`${SHEET} textarea`).fill("Same part");
    await page.keyboard.press("Control+Enter");
    const first = await socket.waitForFrame(isAction("comment.create"));
    expect(dataOf(first)).toMatchObject({ part: "cmt-list/b" });
    socket.ack(first, { ok: false, outcome: "not_applied", error: { class: "internal", retryable: false, message: "x" } });
    await expect(page.locator(`${SHEET} [data-field="notice"]`)).toBeVisible();
    await page.evaluate(() => {
      document.querySelector('#cmt-list p[data-c="b"]')?.remove();
    });
    await expect(page.locator(`${SHEET} [data-field="notice"]`)).toContainText("attaches to");
    await page.keyboard.press("Control+Enter");
    await expect.poll(() => comments(socket).length).toBe(2);
    expect(dataOf(comments(socket)[1])).toMatchObject({ part: "cmt-list" });
  });

  test("composer-stale-rev: a conflict ack keeps the draft and the sheet and says the text changed", async ({ page }) => {
    const socket = await openWithSocket(page);
    await plant(page, FIXTURE, RECORD);
    await openOn(page, '#cmt-list p[data-c="a"]');
    await page.locator(`${SHEET} textarea`).fill("My draft");
    await page.keyboard.press("Control+Enter");
    socket.ack(await socket.waitForFrame(isAction("comment.create")), {
      ok: false,
      outcome: "not_applied",
      error: { class: "conflict", retryable: false, message: "rev" },
    });
    await expect(page.locator(`${SHEET} [data-field="notice"]`)).toContainText("changed");
    await expect(page.locator(`${SHEET} textarea`)).toHaveValue("My draft");
    await expect(page.locator(SHEET)).toBeVisible();
  });

  test("composer-send-to-console-alone: another session shows under the gate only, an ended one disabled", async ({ page }) => {
    const socket = await openWithSocket(page);
    await page.evaluate(() => {
      const option = document.createElement("option");
      option.value = "bbbbbbbb-2";
      option.textContent = "second";
      option.setAttribute("data-gate-only", "");
      option.hidden = true;
      document.querySelector("#ex-composer-to")?.append(option);
    });
    const shown = (selector: string): Promise<string[]> =>
      page.locator(selector).evaluateAll((options) =>
        options.filter((o) => getComputedStyle(o).display !== "none").map((o) => (o instanceof HTMLOptionElement ? o.value : "")),
      );
    expect(await shown("#ex-composer-to option")).toEqual(["none"]);
    expect(await shown("#ex-comments-gate-to option")).toEqual(["aaaaaaaa-1", "none", "bbbbbbbb-2", "cccccccc-3"]);
    await expect(page.locator('#ex-comments-gate-to option[value="cccccccc-3"]')).toBeDisabled();
    await select(page, "#ex-composer-text", "this paragraph");
    await page.keyboard.press("c");
    await page.locator(`${SHEET} textarea`).fill("Alone");
    await page.keyboard.press("Control+Enter");
    expect(dataOf(await socket.waitForFrame(isAction("comment.create")))).toMatchObject({ to: "none" });
  });

  test("the palette's Comment on lists the targets in a Target select and opens the sheet on the first", async ({ page }) => {
    await page.goto("/gallery");
    await plant(page);
    await page.keyboard.press("Control+k");
    await page.keyboard.type("Comment on");
    await page.keyboard.press("Enter");
    await expect(page.locator(SHEET)).toBeVisible();
    expect(await page.locator("#composer-pick option").count()).toBeGreaterThan(1);
    expect(await page.locator("#composer-pick option").count()).toBeLessThanOrEqual(60);
  });
});

const MARKED = h(
  "p",
  { id: "mk", "data-block": "mk", "data-c": "" },
  "Marked ",
  h("a", { class: "cm", href: "#thread-t1", "data-cm": "mk", "aria-label": "1 open comments on Paragraph" }, "1"),
);

const PANEL = h(
  "section",
  { id: "comments", "data-c-skip": "" },
  h("h2", { id: "comments-h" }, "Comments"),
  h("h3", { id: "comments-open-h" }, "Open (2)"),
  h(
    "aside",
    { id: "margin", "data-topic": "comments" },
    h("hex-thread", { id: "p1", tabindex: "-1", "data-thread": "p1" }, "First"),
    h("hex-thread", { id: "p2", tabindex: "-1", "data-thread": "p2" }, "Second"),
  ),
  h("h3", { id: "comments-orphans-h" }, "Unanchored (0)"),
  h("div", { id: "comments-orphans", role: "group", "aria-labelledby": "comments-orphans-h" }),
);

test.describe("marks and panel", () => {
  test("thread-marks: a mark is a 24 px link, and its target wears the double brass outline while the thread is lit", async ({ page }, testInfo) => {
    await page.goto("/gallery");
    await plant(page, MARKED);
    const mark = page.locator("#mk a.cm");
    const box = await mark.boundingBox();
    expect(box?.width).toBeGreaterThanOrEqual(24);
    expect(box?.height).toBeGreaterThanOrEqual(24);
    const ring = (): Promise<string[]> =>
      page.locator("#mk").evaluate((el) => {
        const style = getComputedStyle(el);
        return [style.outlineWidth, style.outlineStyle, style.boxShadow];
      });
    expect((await ring())[1]).toBe("none");
    await mark.hover();
    await expect(page.locator("#ex-thread-1")).toHaveAttribute("data-focus", "");
    await expect(mark).toHaveAttribute("data-focus", "");
    const [width, style, shadow] = await ring();
    // Forced colours draw the same two rings as one double outline in a system colour.
    expect([width, style]).toEqual(["3px", testInfo.project.name === "forced-colors" ? "double" : "solid"]);
    if (testInfo.project.name !== "forced-colors") expect(shadow).not.toBe("none");
  });

  test("orphan-mark: an unanchored mark is dashed and says unanchored, was", async ({ page }) => {
    await page.goto("/gallery");
    await plant(
      page,
      h(
        "p",
        { id: "om", "data-block": "om", "data-c": "" },
        "Gone ",
        h("a", { class: "cm cm-orphan", href: "#thread-t1", "data-cm": "om" }, "unanchored · was: Paragraph, Old text"),
      ),
    );
    const mark = page.locator("#om a.cm");
    await expect(mark).toHaveText("unanchored · was: Paragraph, Old text");
    expect(await mark.evaluate((el) => getComputedStyle(el).borderStyle)).toBe("dashed");
  });

  test("comments-panel-groups: j and k move between the panel's threads, nowhere else, and an orphaned state regroups with counts", async ({ page }) => {
    const socket = await openWithSocket(page);
    await plant(page, PANEL);
    await plant(page, MARKED);
    await page.locator("#p1").focus();
    await page.keyboard.press("j");
    await expect(page.locator("#p2")).toBeFocused();
    await page.keyboard.press("k");
    await expect(page.locator("#p1")).toBeFocused();
    await focusOn(page, "#mk");
    await page.keyboard.press("j");
    await expect(page.locator("#mk")).toBeFocused();
    await page.evaluate(() => {
      const margin = document.querySelector("#margin");
      const thread = document.querySelector("#ex-thread-1");
      if (margin && thread) margin.append(thread);
    });
    push(socket, "thread.state", { thread: "t1", state: "open", anchor_state: "orphaned" });
    await expect(page.locator("#comments-orphans > #ex-thread-1")).toHaveCount(1);
    await expect(page.locator("#comments-open-h")).toHaveText("Open (2)");
    await expect(page.locator("#comments-orphans-h")).toHaveText("Unanchored (1)");
    push(socket, "thread.state", { thread: "t1", state: "open", anchor_state: "anchored" });
    await expect(page.locator("#margin > #ex-thread-1")).toHaveCount(1);
    await expect(page.locator("#comments-orphans-h")).toHaveText("Unanchored (0)");
  });

  test("comment-node-mark: a diagram row's mark opens the composer on its row, stays in place and is a quiet 24 px link", async ({ page }) => {
    await page.goto("/gallery");
    await plant(
      page,
      h(
        "section",
        { id: "dg-block", "data-block": "dg-block", "data-c": "" },
        h(
          "p",
          { id: "dg-row", "data-c": "" },
          "Node Parser ",
          h(
            "a",
            { class: "cm", href: "#dg-row", role: "button", "data-act": "comment.node", "data-c-skip": "", "data-proj": "skip", "data-label": "Parser", "aria-label": 'Comment on node "Parser"' },
            "Comment",
          ),
        ),
      ),
      RECORD,
    );
    const mark = page.locator('#dg-row a.cm[data-act="comment.node"]');
    const box = await mark.boundingBox();
    expect(box?.height).toBeGreaterThanOrEqual(24);
    expect(await mark.evaluate((el) => getComputedStyle(el).backgroundColor)).toMatch(/^rgba\(\d+, \d+, \d+, 0\)$/);
    await mark.click();
    await expect(page.locator(SHEET)).toBeVisible();
    await expect(page.locator(`${SHEET} [data-field="target"]`)).toContainText("Node Parser");
    expect(page.url()).not.toContain("#dg-row");
  });

  test("overview_row_comment: a comment on an overview row names the source row and says it came from the overview", async ({ page }) => {
    const socket = await openWithSocket(page);
    await plant(
      page,
      h(
        "section",
        { id: "ov", "data-block": "ov", "data-c": "" },
        h("div", { id: "sub-highlighter", "data-c": "" }, "Highlighter ", h("a", { class: "cm", href: "#thread-t1", "data-cm": "sub-highlighter" }, "1")),
        h("div", { class: "overview" }, h("div", { id: "ov-row", "data-c-for": "sub-highlighter" }, "Highlighter ", h("a", { class: "cm", href: "#thread-t1", "data-cm": "sub-highlighter" }, "1"))),
      ),
      RECORD,
    );
    await expect(page.locator("#sub-highlighter a.cm")).toBeVisible();
    await expect(page.locator("#ov-row a.cm")).toBeVisible();
    await openOn(page, "#ov-row");
    await page.locator(`${SHEET} textarea`).fill("Why this one");
    await page.keyboard.press("Control+Enter");
    expect(dataOf(await socket.waitForFrame(isAction("comment.create")))).toMatchObject({
      part: "sub-highlighter",
      seen: { via: "overview" },
    });
  });

  test("the gate specimen and comment mode have no axe violation or incomplete check in both schemes", async ({ page }) => {
    await page.goto("/gallery");
    await expectAxeClean(page, "#g-comments-gate");
    await plant(page);
    await focusOn(page, '#cmt-list p[data-c="b"]');
    await page.keyboard.press("c");
    await expectAxeClean(page, ["#g-hex-thread", "#g-hex-composer", "#g-comments-gate"]);
    await page.keyboard.press("Enter");
    await expect(page.locator(SHEET)).toBeVisible();
    await expectAxeClean(page, ["#g-hex-thread", "#g-hex-composer", "#g-comments-gate"]);
  });
});

test("a record snapshot swaps only the blocks that changed", async ({ page }) => {
  const socket = await openWithSocket(page);
  const root = page.locator('[data-topic="record"]').first();
  const path = await root.getAttribute("data-key");
  const keys = await root.locator("[data-block]").evaluateAll((nodes) =>
    nodes.map((node) => node.getAttribute("data-block") ?? ""),
  );
  expect(keys.length).toBeGreaterThan(1);
  const [first, second] = keys as [string, string];
  const blocks = await root.locator("[data-block]").evaluateAll((nodes) =>
    nodes.map((node) => ({ key: node.getAttribute("data-block"), html: new XMLSerializer().serializeToString(node) })),
  );
  // Client state on an unchanged block: a snapshot that replaced it would lose this.
  await page.evaluate((key) => document.querySelector(`[data-block="${key}"]`)?.setAttribute("data-kept", "yes"), second);
  const changed = blocks.map((b) => (b.key === first ? { ...b, html: b.html.replace(/>/, ' data-new="1">') } : b));
  socket.send({
    type: "snapshot",
    data: {
      topic: "record",
      key: path,
      rev: "rev-snap",
      seq_head: 1,
      state: { path, rev: "rev-snap", order: keys, blocks: changed },
    },
  });
  await expect(root).toHaveAttribute("data-rev", "rev-snap");
  await expect(page.locator(`[data-block="${first}"]`)).toHaveAttribute("data-new", "1");
  await expect(page.locator(`[data-block="${second}"]`)).toHaveAttribute("data-kept", "yes");
});
