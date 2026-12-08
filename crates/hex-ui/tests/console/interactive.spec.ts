import { startConsole } from "./harness.ts";
import { expect, test } from "./fixtures.ts";
import {
  PARAGRAPH,
  RECORD_PATH,
  ackOf,
  dataOf,
  framesIn,
  idOf,
  isJson,
  lastSent,
  peerSend,
  recordText,
  select,
  watch,
} from "./wire.ts";
import type { Json, Wire } from "./wire.ts";

const COMPOSER = "hex-composer:not([data-thread])";

async function sentAction(wire: Wire, type: string): Promise<Json> {
  await expect.poll(() => lastSent(wire, type) !== undefined, { message: `a ${type} frame` }).toBe(true);
  return lastSent(wire, type) ?? {};
}

async function expectApplied(wire: Wire, action: Json): Promise<void> {
  await expect
    .poll(() => ackOf(wire, idOf(action)), { message: `the ack of ${String(action["type"])}` })
    .toMatchObject({ ok: true, outcome: "applied" });
}

test("comment, button and choice reach the session without a model call", async ({ hex, page }) => {
  hex.editRecord(RECORD_PATH, recordText());
  hex.commit("interactive record");
  const wire = await watch(page);
  // The first hook call binds the session; input waits for it as it would in a real run.
  // It comes before the page, whose "Send to" names the bound session (C-3436).
  expect((await hex.ingest("SessionStart")).isError).toBe(false);
  await hex.open(page, `/r/${RECORD_PATH}`);
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");

  await page.locator("#x-approve button").click();
  const press = await sentAction(wire, "press");
  expect(dataOf(press)).toEqual({ path: RECORD_PATH, control: "x-approve" });
  await expectApplied(wire, press);
  await expect(page.locator("#x-approve .outcome")).toHaveText("Applied");

  await page.locator('#x-pick input[value="a"]').check();
  await page.locator("#x-pick button[type=submit]").click();
  const choose = await sentAction(wire, "choose");
  expect(dataOf(choose)).toEqual({ path: RECORD_PATH, control: "x-pick", values: ["a"] });
  await expectApplied(wire, choose);
  await expect(page.locator("#x-pick")).toHaveAttribute("data-s", "answered");

  await select(page, "#record p[data-block]", "this paragraph");
  await expect(page.locator('footer.bar [data-act="comment.open"]'), "the page's Comment button").toBeVisible();
  await page.keyboard.press("c");
  await page.locator(`${COMPOSER} textarea`).fill("Which paragraph?");
  await page.keyboard.press("Control+Enter");
  const create = await sentAction(wire, "comment.create");
  expect(dataOf(create)).toMatchObject({ path: RECORD_PATH, exact: "this paragraph", body: "Which paragraph?" });
  await expectApplied(wire, create);
  await expect(page.locator(`${COMPOSER} form`)).toBeHidden();
  await expect(page.locator("#margin hex-thread")).toHaveCount(1);

  // The three inputs now wait in the inbox; no tool call fetches them, the hook outputs carry them.
  const batch = framesIn((await hex.ingest("PostToolBatch")).body);
  expect(batch.map((frame) => frame.kind).sort()).toEqual(["choice", "comment", "press"]);
  expect(new Set(batch.map((frame) => frame.id)).size).toBe(3);
  for (const frame of batch) {
    expect(frame.credential).toBe("link");
    expect(frame.state).toBe("new");
  }
  const text = (kind: string): string => batch.find((frame) => frame.kind === kind)?.text ?? "";
  expect(text("press")).toContain("Control: x-approve");
  expect(text("choice")).toContain("Control: x-pick");
  expect(text("comment")).toContain("this paragraph");
  expect(text("comment")).toContain("Which paragraph?");

  // Unacknowledged, each is offered once more at the next prompt, still one frame per input.
  const prompt = framesIn((await hex.ingest("UserPromptSubmit", { prompt: "go on" })).body);
  expect(prompt.map((frame) => frame.id).sort()).toEqual(batch.map((frame) => frame.id).sort());
  for (const frame of prompt) {
    expect(frame.credential).toBe("link");
    expect(frame.state).toBe("redelivery");
  }
});

test("a comment on a record that changed is refused as a conflict", async ({ hex, page }) => {
  hex.editRecord(RECORD_PATH, recordText());
  hex.commit("interactive record");
  await hex.open(page, `/r/${RECORD_PATH}`);
  const record = page.locator("#record");
  const rev = await record.getAttribute("data-rev");
  const block = await page.locator("#record p[data-block]").getAttribute("data-block");
  if (rev === null || block === null) throw new Error("the page has no rev or block key");

  hex.editRecord(RECORD_PATH, recordText(`${PARAGRAPH} More words.`));
  await expect(record).not.toHaveAttribute("data-rev", rev);

  const start = PARAGRAPH.indexOf("this paragraph");
  const [ack] = await peerSend(page, [
    {
      type: "comment.create",
      data: {
        path: RECORD_PATH,
        rev,
        proj_version: 1,
        block,
        exact: "this paragraph",
        prefix: PARAGRAPH.slice(0, start),
        suffix: PARAGRAPH.slice(start + "this paragraph".length),
        start,
        end: start + "this paragraph".length,
        body: "Stale",
      },
    },
  ]);
  expect(ack).toMatchObject({ ok: false, outcome: "not_applied", error: { class: "conflict" } });
});

test("a record edited before the socket subscribes still reaches the page", async ({ hex, page }) => {
  // The edit lands between the page load and the `hello`; the snapshot then carries the new rev.
  const held: Array<() => void> = [];
  await page.routeWebSocket(/\/ws\/v1/, (ws) => {
    held.push(() => {
      ws.connectToServer();
    });
  });
  hex.editRecord(RECORD_PATH, recordText());
  hex.commit("interactive record");
  await hex.open(page, `/r/${RECORD_PATH}`);
  const record = page.locator("#record");
  const rev = await record.getAttribute("data-rev");
  expect(rev).not.toBeNull();
  hex.editRecord(RECORD_PATH, recordText(`${PARAGRAPH} More words.`));
  for (const release of held) release();
  await expect(record).not.toHaveAttribute("data-rev", rev ?? "");
});

test("a record snapshot swaps only the block that changed", async ({ hex, page }) => {
  const held: Array<() => void> = [];
  await page.routeWebSocket(/\/ws\/v1/, (ws) => {
    held.push(() => {
      ws.connectToServer();
    });
  });
  hex.editRecord(RECORD_PATH, recordText());
  hex.commit("interactive record");
  await hex.open(page, `/r/${RECORD_PATH}`);
  const record = page.locator("#record");
  const rev = await record.getAttribute("data-rev");
  // Client state on an unchanged block: a snapshot that replaced it would lose both.
  const choice = page.locator("#x-pick");
  await choice.locator('input[value="b"]').check();
  await page.evaluate(() => document.querySelector("#x-pick")?.setAttribute("data-kept", "yes"));
  const edited = `${PARAGRAPH} Edited on disk.`;
  hex.editRecord(RECORD_PATH, recordText(edited));
  for (const release of held) release();
  await expect(record).not.toHaveAttribute("data-rev", rev ?? "");
  await expect(page.locator("#record p[data-block]")).toHaveText(edited);
  await expect(choice).toHaveAttribute("data-kept", "yes");
  await expect(choice.locator('input[value="b"]')).toBeChecked();
});

test("an action resent under its id applies once and makes one inbox item", async ({ hex, page }) => {
  hex.editRecord(RECORD_PATH, recordText());
  hex.commit("interactive record");
  await hex.open(page, `/r/${RECORD_PATH}`);
  expect((await hex.ingest("SessionStart")).isError).toBe(false);

  const action = { type: "press", data: { path: RECORD_PATH, control: "x-approve" }, id: "01JABCDEFGHJKMNPQRSTVWXYZ0" };
  const [first] = await peerSend(page, [action]);
  expect(first).toMatchObject({ ok: true, outcome: "applied" });
  // A second socket stands in for the page after a reconnect: it sends the same id again.
  const [again] = await peerSend(page, [action]);
  expect(again).toMatchObject({ ok: true, outcome: "applied" });

  const frames = framesIn((await hex.ingest("PostToolBatch")).body);
  expect(frames.filter((frame) => frame.kind === "press")).toHaveLength(1);
});

test("actions over the rate limit are refused as rate_limited with a retry time", async ({ hex, page }) => {
  hex.editRecord(RECORD_PATH, recordText());
  hex.commit("interactive record");
  await hex.open(page, `/r/${RECORD_PATH}`);
  const burst = Array.from({ length: 30 }, () => ({
    type: "press",
    data: { path: RECORD_PATH, control: "x-approve" },
  }));
  const acks = await peerSend(page, burst);
  const refused = acks.filter((ack) => isJson(ack["error"]) && ack["error"]["class"] === "rate_limited");
  expect(refused.length, "refused actions of a burst of 30").toBeGreaterThan(0);
  expect(refused[0]).toMatchObject({ ok: false, error: { retryable: true, retry_after_seconds: 1 } });
  expect(acks.some((ack) => ack["ok"] === true), "an action of the burst applied").toBe(true);
});

test("a read-only console answers a press with policy and the reason on the control", async ({ page }) => {
  const readOnly = await startConsole(["--read-only"]);
  try {
    readOnly.editRecord(RECORD_PATH, recordText());
    readOnly.commit("interactive record");
    const wire = await watch(page);
    await readOnly.open(page, `/r/${RECORD_PATH}`);
    await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");

    await page.locator("#x-approve button").click();
    const press = await sentAction(wire, "press");
    await expect
      .poll(() => ackOf(wire, idOf(press)), { message: "the ack of the press" })
      .toMatchObject({ ok: false, outcome: "not_applied", error: { class: "policy" } });
    const error = ackOf(wire, idOf(press))?.["error"];
    const message = isJson(error) ? error["message"] : undefined;
    if (typeof message !== "string" || message === "") throw new Error("the policy ack carries no reason");
    const outcome = page.locator("#x-approve .outcome");
    await expect(outcome).toHaveAttribute("data-outcome", "not_applied");
    await expect(outcome).toContainText(message);
  } finally {
    await readOnly.stop();
  }
});
