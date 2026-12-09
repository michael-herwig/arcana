import { rmSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import type { Console } from "./harness.ts";
import { expect, test } from "./fixtures.ts";
import { PARAGRAPH, RECORD_PATH, dataOf, peerClose, peerSend, recordText, select, unsupportedHello, watch } from "./wire.ts";
import type { Json } from "./wire.ts";

const RECORD_URL = `/r/${RECORD_PATH}`;

// A record on disk, opened in `page` once its socket has welcomed the page.
async function openRecord(hex: Console, page: Page): Promise<void> {
  hex.editRecord(RECORD_PATH, recordText());
  hex.commit("interactive record");
  await hex.open(page, RECORD_URL);
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
}

test("record edits and peer actions update an open page without reload", async ({ hex, page, context }) => {
  const wire = await watch(page);
  await openRecord(hex, page);
  let navigations = 0;
  page.on("framenavigated", () => {
    navigations += 1;
  });
  // Both survive only while the document does: a navigation or a replaced block loses them.
  await page.evaluate(() => {
    Reflect.set(window, "__marker", "set at load");
    const heading = document.querySelector("#record h2");
    if (heading !== null) Reflect.set(heading, "__same", true);
  });

  // A dropped socket resumes on a new one, with the revision the page holds: nothing to resend.
  // Opening the record signs in through a landing page first, so the page's own socket is not number 0.
  const before = wire.sockets();
  await wire.drop();
  await expect.poll(() => wire.sockets(), { message: "the page opens another socket" }).toBe(before + 1);
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const snapshotOfRecord = (): Json | undefined =>
    wire.received.find(
      ({ socket, frame }) => socket === before && frame["type"] === "snapshot" && dataOf(frame)["topic"] === "record",
    )?.frame;
  await expect.poll(snapshotOfRecord, { message: "a record snapshot on the new socket" }).toBeDefined();
  const resumed = snapshotOfRecord();
  expect(dataOf(resumed ?? {}), "the record snapshot of the second socket").toMatchObject({
    key: RECORD_PATH,
    unchanged: true,
  });
  expect(dataOf(resumed ?? {})["state"]).toBeUndefined();

  // A file edit morphs the open page in place.
  const edited = `${PARAGRAPH} Edited on disk.`;
  hex.editRecord(RECORD_PATH, recordText(edited));
  await expect(page.locator("#record p[data-block]")).toHaveText(edited, { timeout: 500 });
  expect(
    await page.evaluate((): unknown => {
      const same: unknown = Reflect.get(document.querySelector("#record h2") ?? {}, "__same");
      return same;
    }),
  ).toBe(true);

  // A second tab: it comments as a peer client would, and the thread reaches both tabs.
  const second = await context.newPage();
  await second.goto(`${hex.origin}${RECORD_URL}`);
  await expect(second.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const rev = await second.locator("#record").getAttribute("data-rev");
  const block = await second.locator("#record p[data-block]").getAttribute("data-block");
  if (rev === null || block === null) throw new Error("the second tab has no rev or block key");
  const exact = "Edited on disk";
  const start = edited.indexOf(exact);
  const [ack] = await peerSend(second, [
    {
      type: "comment.create",
      data: {
        path: RECORD_PATH,
        rev,
        proj_version: 1,
        block,
        exact,
        prefix: edited.slice(Math.max(0, start - 32), start),
        suffix: edited.slice(start + exact.length, start + exact.length + 32),
        start,
        end: start + exact.length,
        body: "From the second tab",
      },
    },
  ]);
  expect(ack).toMatchObject({ ok: true, outcome: "applied" });
  await expect(page.locator("#margin hex-thread"), "the thread in the first tab").toHaveCount(1);
  await expect(second.locator("#margin hex-thread"), "the thread in the second tab").toHaveCount(1);
  await expect(page.locator("#margin hex-thread li")).toContainText("From the second tab");

  // The agent replies through its tool; the reply appears in both tabs.
  const thread = await page.locator("#margin hex-thread").getAttribute("data-thread");
  if (thread === null) throw new Error("the thread has no id");
  const reply = await hex.callTool("hex_comment_reply", { thread, body: "Agent reply" });
  expect(reply.isError).toBe(false);
  for (const tab of [page, second]) {
    await expect(tab.locator('#margin hex-thread li[data-author="agent"]')).toContainText("Agent reply");
  }

  // Message text renders a markdown subset; markup in it stays text.
  const md = await hex.callTool("hex_comment_reply", {
    thread,
    body: "Merged to `main` and **done** <img src=x onerror=alert(1)> [x](javascript:alert(1))",
  });
  expect(md.isError).toBe(false);
  for (const tab of [page, second]) {
    const message = tab.locator('#margin hex-thread li[data-author="agent"]').last();
    await expect(message.locator("code")).toHaveText("main");
    await expect(message.locator("[data-field=text] strong")).toHaveText("done");
    await expect(message.locator("img, a")).toHaveCount(0);
    await expect(message).toContainText("<img src=x onerror=alert(1)>");
  }

  // Nothing above navigated: the marker is still there.
  expect(navigations, "navigations of the first tab").toBe(0);
  expect(
    await page.evaluate((): unknown => {
      const marker: unknown = Reflect.get(window, "__marker");
      return marker;
    }),
  ).toBe("set at load");
});

test("a block holding a selection waits behind an updated chip until it is released", async ({ hex, page }) => {
  await openRecord(hex, page);
  const paragraph = page.locator("#record p[data-block]");
  await select(page, "#record p[data-block]", "any words");
  hex.editRecord(RECORD_PATH, recordText(`${PARAGRAPH} Later.`));
  await expect(paragraph.locator("[data-updated]")).toHaveText("updated");
  await expect(paragraph).not.toContainText("Later");
  await page.evaluate(() => document.getSelection()?.removeAllRanges());
  await expect(paragraph).toContainText("Later");
  await expect(paragraph.locator("[data-updated]")).toHaveCount(0);
});

test("a block holding a dirty input waits behind an updated chip until it is released", async ({ hex, page }) => {
  await openRecord(hex, page);
  const choice = page.locator("#x-pick");
  const alpha = page.locator('#x-pick input[value="a"]');
  await alpha.check();
  hex.editRecord(RECORD_PATH, recordText(PARAGRAPH, "Alpha two"));
  await expect(choice.locator("[data-updated]")).toHaveText("updated");
  await expect(choice).not.toContainText("Alpha two");
  // The check also focused the radio. Leaving focus alone must not release a block whose input is still dirty.
  await alpha.blur();
  await expect(choice).not.toContainText("Alpha two");
  // A user cannot uncheck a radio; a form reset returns it to the markup's state and fires `change`, which releases the block.
  await alpha.evaluate((input: HTMLInputElement) => {
    input.checked = input.defaultChecked;
    input.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await expect(choice).toContainText("Alpha two");
  await expect(choice.locator("[data-updated]")).toHaveCount(0);
});

test("a block holding focus waits behind an updated chip until it is released", async ({ hex, page }) => {
  await openRecord(hex, page);
  const approve = page.locator("#x-approve");
  await approve.locator("button").focus();
  hex.editRecord(RECORD_PATH, recordText(PARAGRAPH, "Alpha", "Approve now"));
  await expect(approve.locator("[data-updated]")).toHaveText("updated");
  await expect(approve).not.toContainText("Approve now");
  await approve.locator("button").blur();
  await expect(approve).toContainText("Approve now");
  await expect(approve.locator("[data-updated]")).toHaveCount(0);
});

test("a removed record leaves a notice and its last content", async ({ hex, page }) => {
  await openRecord(hex, page);
  rmSync(join(hex.root, RECORD_PATH));
  await expect(page.locator("#record [data-gone]")).toContainText("This record is gone");
  await expect(page.locator("#record p[data-block]")).toHaveText(PARAGRAPH);
});

test("a record that grows over 1 MiB shows hex-error in place", async ({ hex, page }) => {
  await openRecord(hex, page);
  hex.editRecord(RECORD_PATH, recordText(`${PARAGRAPH} ${"word ".repeat(230_000)}`));
  await expect(page.locator("#record hex-error")).toBeVisible();
  await expect(page.locator("#record hex-error")).toContainText(/too large/i);
});

test("a stopped server closes the socket with 4010 and the page says the console stopped", async ({ hex, page }) => {
  const wire = await watch(page);
  await openRecord(hex, page);
  const before = wire.sockets();
  await hex.stop();
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "stopped");
  await expect(page.locator("footer [data-conn]")).toContainText("Console stopped");
  expect(await wire.closes()).toEqual([4010]);
  expect(wire.sockets(), "no reconnect after a terminal close").toBe(before);
});

test("a client of an unsupported version is closed with 4009", async ({ hex, page }) => {
  await openRecord(hex, page);
  expect(await peerClose(page, unsupportedHello())).toBe(4009);
});
