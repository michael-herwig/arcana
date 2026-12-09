// What an open page learns without a reload: comment threads and their margin counts and marks, agent replies on
// a page that does not watch the record, inbox rows with their excerpt, decision and clarify widgets.
import type { Page } from "@playwright/test";
import type { Console } from "./harness.ts";
import { expect, test } from "./fixtures.ts";
import { raise } from "./queue.ts";
import { PARAGRAPH, RECORD_PATH, peerSend, recordText } from "./wire.ts";

const connected = (page: Page) => expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");

async function comment(page: Page, body: string): Promise<string> {
  const rev = await page.locator("#record").getAttribute("data-rev");
  const block = await page.locator("#record p[data-block]").getAttribute("data-block");
  const exact = "any words";
  const start = PARAGRAPH.indexOf(exact);
  const [ack] = await peerSend(page, [
    {
      type: "comment.create",
      data: {
        path: RECORD_PATH,
        rev,
        proj_version: 1,
        block,
        exact,
        prefix: PARAGRAPH.slice(0, start),
        suffix: PARAGRAPH.slice(start + exact.length),
        start,
        end: start + exact.length,
        body,
      },
    },
  ]);
  expect(ack).toMatchObject({ ok: true, outcome: "applied" });
  const thread = await page.locator("#margin hex-thread").last().getAttribute("data-thread");
  if (thread === null) throw new Error("the comment opened no thread");
  return thread;
}

async function record(hex: Console, page: Page, path = `/r/${RECORD_PATH}`): Promise<void> {
  hex.editRecord(RECORD_PATH, recordText());
  hex.commit("interactive record");
  await hex.open(page, path);
  await connected(page);
}

test("a thread, its reply, resolve and reopen move the margin, its counts and the text marks live", async ({ hex, page }) => {
  await record(hex, page);
  await page.evaluate(() => Reflect.set(window, "__marker", "no reload"));
  const open = page.locator("#comments-open-h");
  const resolved = page.locator("#comments-resolved");
  await expect(open).toHaveText("Open (0)");

  const thread = await comment(page, "first");
  await expect(open, "a new thread counts as open").toHaveText("Open (1)");
  await expect(page.locator(`#record a.anchor[data-thread="${thread}"]`), "the mark in the text").toHaveCount(1);

  expect((await hex.callTool("hex_comment_reply", { thread, body: "agent says" })).isError).toBe(false);
  const mine = page.locator(`hex-thread[data-thread="${thread}"]`);
  await expect(mine.locator('li[data-author="agent"]')).toContainText("agent says");
  await expect(mine.locator('[data-field="state"]'), "the agent answered, so it is the human's turn").toHaveText("your turn");

  expect((await hex.callTool("hex_comment_resolve", { thread, state: "resolved" })).isError).toBe(false);
  await expect(open).toHaveText("Open (0)");
  await expect(resolved.locator("summary")).toHaveText("Resolved (1)");
  await expect(resolved.locator(`hex-thread[data-thread="${thread}"]`), "the thread moved into the fold").toHaveCount(1);
  expect(await resolved.evaluate((fold: HTMLDetailsElement) => fold.open), "the fold stays closed").toBe(false);

  expect((await hex.callTool("hex_comment_resolve", { thread, state: "open" })).isError).toBe(false);
  await expect(open).toHaveText("Open (1)");
  await expect(resolved.locator("summary")).toHaveText("Resolved (0)");
  await expect(page.locator(`#margin > hex-thread[data-thread="${thread}"]`)).toHaveCount(1);
  expect(await page.evaluate(() => Reflect.get(window, "__marker") as unknown), "no reload").toBe("no reload");
});

test("opening a resolved thread from its mark leaves the Resolved fold as it was", async ({ hex, page }) => {
  await record(hex, page);
  const thread = await comment(page, "first");
  await hex.callTool("hex_comment_resolve", { thread, state: "resolved" });
  const fold = page.locator("#comments-resolved");
  await expect(fold.locator("summary")).toHaveText("Resolved (1)");
  await page.evaluate((id) => {
    const anchor = document.createElement("a");
    anchor.className = "anchor";
    anchor.dataset["thread"] = id;
    anchor.id = "probe-mark";
    anchor.textContent = "mark";
    document.querySelector("#record p[data-block]")?.append(anchor);
  }, thread);
  await page.locator("#probe-mark").click();
  await expect(page.locator(`hex-thread[data-thread="${thread}"][data-pop]`)).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-pop]")).toHaveCount(0);
  expect(await fold.evaluate((el: HTMLDetailsElement) => el.open), "the fold is closed again").toBe(false);
});

test("an agent reply reaches the unread badge of a page that watches no thread", async ({ hex, page }) => {
  await record(hex, page);
  const thread = await comment(page, "first");
  // The inbox pane is read, the page then moves to one that subscribes to no comments.
  await page.goto("/inbox");
  await connected(page);
  await page.locator("hex-inbox li[data-key] a").first().click();
  await page.goto("/");
  await connected(page);
  const badge = page.locator('a[data-nav="inbox"] [data-unread-badge]');
  await expect(badge).toBeHidden();
  expect((await hex.callTool("hex_comment_reply", { thread, body: "while you were away" })).isError).toBe(false);
  await expect(badge, "the reply was heard through the inbox topic").toBeVisible();
  await expect(page.locator('a[data-nav="inbox"] [data-unread-name]')).toHaveText(", 1 unread");
});

test("an inbox row that arrives live carries its excerpt", async ({ hex, page }) => {
  await record(hex, page);
  const second = await page.context().newPage();
  await hex.open(second, "/inbox");
  await connected(second);
  await comment(page, "A line to read in the row\nand a second line");
  const row = second.locator("hex-inbox li[data-key]");
  await expect(row).toHaveCount(1);
  await expect(row.locator('[data-field="excerpt"]')).toHaveText("A line to read in the row");
});

test("a decision answered from outside moves its widget from open to proceeded to answered", async ({ hex, page }) => {
  await record(hex, page, "/inbox");
  expect((await hex.ingest("SessionStart")).isError).toBe(false);
  const decision = raise(hex, "Rename the helper?", "notes.txt");
  const [ack] = await peerSend(page, [{ type: "decision.answer", data: { decision, option: "a", note: "because" } }]);
  expect(ack).toMatchObject({ ok: true, outcome: "applied" });
  const widget = page.locator(`hex-decision[ref="${decision}"]`);
  await expect(widget).toHaveAttribute("data-s", "open");
  expect((await hex.ingest("PostToolBatch")).isError).toBe(false);
  await expect(widget, "handed to the agent").toHaveAttribute("data-s", "proceeded");
  const [item] = await hex.inbox("handed_off");
  expect((await hex.callTool("hex_inbox_ack", { ids: [item?.id] })).isError).toBe(false);
  await expect(widget, "acknowledged by the agent").toHaveAttribute("data-s", "answered");
});

test("clarification markers added to and removed from the file show on the open page", async ({ hex, page }) => {
  const path = ".agents/adrs/adr_0099_clarify.md";
  const text = (markers: number) =>
    ["# ADR: Clarify", "", "## Metadata", "", "**Status:** Proposed", "", ...Array.from({ length: markers }, (_, n) => `[NEEDS CLARIFICATION: question ${String(n)}?] Recommended: a.\n`)].join("\n");
  hex.editRecord(path, text(1));
  hex.commit("adr");
  await hex.open(page, `/r/${path}`);
  await connected(page);
  const marks = page.locator("hex-choice.clarify");
  await expect(marks).toHaveCount(1);
  hex.editRecord(path, text(3));
  await expect(marks).toHaveCount(3);
  hex.editRecord(path, text(0));
  await expect(marks).toHaveCount(0);
});
