import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { hexBinary, startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";
import { expect, test } from "./fixtures.ts";
import { RECORD_PATH, framesIn, isJson, peerSend, recordText } from "./wire.ts";
import type { Action } from "./wire.ts";

// Action ids double as the ids of the inbox items they create; each is a valid ULID.
const ITEM_A = "01JABCDEFGHJKMNPQRSTVWXYZ1";
const ITEM_B = "01JABCDEFGHJKMNPQRSTVWXYZ2";
const ITEM_C = "01JABCDEFGHJKMNPQRSTVWXYZ3";
const ELSEWHERE = "another-session";

const press = (id: string): Action => ({ type: "press", id, data: { path: RECORD_PATH, control: "x-approve" } });
const withdraw = (id: string): Action => ({ type: "inbox.withdraw", data: { id } });
const reassign = (id: string, session?: string): Action => ({
  type: "inbox.reassign",
  data: session === undefined ? { id } : { id, session },
});

const row = (page: Page, id: string) => page.locator(`#inbox li[data-key="${id}"]`);
const control = (page: Page, id: string, act: "inbox.withdraw" | "inbox.reassign") =>
  page.locator(`#inbox [data-detail="${id}"] [data-act="${act}"]`);

/** A record with an `x-approve` control, the inbox page open and the agent's session bound. */
async function prepare(hex: Console, page: Page): Promise<void> {
  hex.editRecord(RECORD_PATH, recordText());
  hex.commit("interactive record");
  await hex.open(page, "/inbox");
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  expect((await hex.ingest("SessionStart")).isError).toBe(false);
}

async function handedOff(hex: Console, event: "PostToolBatch" | "UserPromptSubmit" = "PostToolBatch"): Promise<string[]> {
  return framesIn((await hex.ingest(event)).body).map((frame) => frame.id);
}

test("a new input is an open row on the inbox page, moves on at the hand-off and leaves when withdrawn (S-010)", async ({
  hex,
  page,
}) => {
  await prepare(hex, page);
  const [created] = await peerSend(page, [press(ITEM_A)]);
  expect(created).toMatchObject({ ok: true, outcome: "applied" });
  await expect(row(page, ITEM_A), "the row of a pending item").toHaveAttribute("data-s", "open");

  expect(await handedOff(hex)).toEqual([ITEM_A]);
  await expect(row(page, ITEM_A), "the row after the hand-off").toHaveAttribute("data-s", "proceeded");

  const [created2] = await peerSend(page, [press(ITEM_B)]);
  expect(created2).toMatchObject({ ok: true, outcome: "applied" });
  await expect(row(page, ITEM_B)).toHaveAttribute("data-s", "open");
  const [taken] = await peerSend(page, [withdraw(ITEM_B)]);
  expect(taken).toMatchObject({ ok: true, outcome: "applied", data: { item: { id: ITEM_B, state: "withdrawn" } } });
  await expect(row(page, ITEM_B), "a withdrawn item leaves the page").toHaveCount(0);
});

test("withdrawing a pending item from the page takes it out of the push queue (S-010)", async ({ hex, page }) => {
  await prepare(hex, page);
  const [created] = await peerSend(page, [press(ITEM_A)]);
  expect(created).toMatchObject({ ok: true, outcome: "applied" });
  // A row made live has no detail pane: the page that shows Withdraw is a fresh load.
  await page.reload();
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");

  await row(page, ITEM_A).locator("a").click();
  await control(page, ITEM_A, "inbox.withdraw").click();
  await expect(row(page, ITEM_A), "the row after Withdraw").toHaveCount(0);

  expect(await handedOff(hex), "frames handed to the agent").toEqual([]);
  expect(await handedOff(hex, "UserPromptSubmit"), "frames handed to the agent at the next prompt").toEqual([]);
});

test("an item already handed off cannot be withdrawn and stays offered (S-010)", async ({ hex, page }) => {
  await prepare(hex, page);
  const [created] = await peerSend(page, [press(ITEM_A)]);
  expect(created).toMatchObject({ ok: true, outcome: "applied" });
  expect(await handedOff(hex)).toEqual([ITEM_A]);
  await page.reload();
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");

  await row(page, ITEM_A).locator("a").click();
  const button = control(page, ITEM_A, "inbox.withdraw");
  await button.click();
  await expect(button, "the control that failed").toHaveAttribute("data-failed", "");
  await expect(page.locator("span.fail-note"), "the reason beside the control").toContainText(/cannot be withdrawn/);
  await expect(row(page, ITEM_A), "the row stays").toHaveCount(1);

  const [again] = await peerSend(page, [withdraw(ITEM_A)]);
  expect(again).toMatchObject({ ok: false, outcome: "not_applied", error: { class: "conflict" } });
  expect(await handedOff(hex, "UserPromptSubmit"), "the item is offered again, not withdrawn").toEqual([ITEM_A]);
});

// adr_0030 C-3050 (receiver rules): over the page's `link` socket another session is refused with
// `policy` "sending to another session needs the gate"; only `paired` may name one. The item stays here.
test("a reassign to another session is refused over the page socket; one without a target keeps the item here (S-010)", async ({
  hex,
  page,
}) => {
  await prepare(hex, page);
  const acks = await peerSend(page, [press(ITEM_A), press(ITEM_B), press(ITEM_C)]);
  for (const ack of acks) expect(ack).toMatchObject({ ok: true, outcome: "applied" });

  const [moved] = await peerSend(page, [reassign(ITEM_A, ELSEWHERE)]);
  expect(moved).toMatchObject({ ok: false, outcome: "not_applied", error: { class: "policy" } });
  expect(JSON.stringify(moved?.["error"])).toContain("needs the gate");
  // Without a target the item goes to the session the console serves, where it already is.
  const [kept] = await peerSend(page, [reassign(ITEM_B)]);
  expect(kept).toMatchObject({ ok: true, outcome: "applied", data: { item: { id: ITEM_B, state: "pending" } } });

  expect((await handedOff(hex)).sort(), "the refused item stayed in this session's queue").toEqual([ITEM_A, ITEM_B, ITEM_C]);
  // Handed off, an item cannot move: the state check answers `conflict` (no target, so the receiver rule is not reached).
  const [late] = await peerSend(page, [reassign(ITEM_B)]);
  expect(late).toMatchObject({ ok: false, outcome: "not_applied", error: { class: "conflict" } });
});

/** Seeds a decision with `hex queue add` into the goal session the console serves; its id. */
function raise(hex: Console, question: string, path: string): string {
  const env = { PATH: process.env["PATH"], HOME: join(hex.root, "..", "home"), GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1" };
  const run = (...args: string[]): string => execFileSync(hexBinary(),["--root", hex.root, ...args], { cwd: hex.root, env, encoding: "utf8" });
  const dir = join(hex.root, ".git", "hex");
  mkdirSync(join(dir, "queue"), { recursive: true, mode: 0o700 });
  const goal = join(dir, "goal-session.json");
  if (!existsSync(goal)) {
    const base = execFileSync("git", ["rev-parse", "HEAD"], { cwd: hex.root, env, encoding: "utf8" }).trim();
    writeFileSync(
      goal,
      JSON.stringify({ v: 1, session_id: "console-e2e", goal_file: ".agents/goals/g.md", state: "running", protected: [], base, dod_sha: "0".repeat(64), queue: 1 }),
      { mode: 0o600 },
    );
  }
  const file = join(hex.root, "..", `decision-${path.replace(/\W/g, "_")}.json`);
  writeFileSync(
    file,
    JSON.stringify({
      raised_by: "meta",
      question,
      options: [
        { key: "a", label: "Go", consequence: "It happens." },
        { key: "b", label: "Wait", consequence: "It waits." },
      ],
      recommended: "b",
      rationale: "Fixture.",
      blocks: { paths: [path] },
    }),
  );
  const added: unknown = JSON.parse(run("queue", "add", "--file", file, "--json"));
  const id = isJson(added) ? added["id"] : undefined;
  if (typeof id !== "string") throw new Error(`queue add named no id: ${JSON.stringify(added)}`);
  return id;
}

const answer = (decision: string): Action => ({ type: "decision.answer", data: { decision, option: "a", note: "because" } });

// adr_0031 C-3103 and adr_0030 C-3087 (answers and ratify), built by the T7 console-decisions step: the page socket
// is a `link` credential, so a `two_way` answer is a proposal that tells the agent through an inbox item, a
// `one_way` answer is refused, and an id the queue does not hold stays "no decision matches".
test("a decision answer from the page is a proposal for a two-way decision and refused for a one-way one (S-009)", async ({
  hex,
  page,
}) => {
  await prepare(hex, page);
  const twoWay = raise(hex, "Rename the helper?", "notes.txt");
  const oneWay = raise(hex, "Drop the legacy table?", "Cargo.toml");

  const [proposal] = await peerSend(page, [{ ...answer(twoWay), id: ITEM_A }]);
  expect(proposal).toMatchObject({ ok: true, outcome: "applied", data: { decision: twoWay, proposal: true } });
  const told = JSON.stringify((await hex.ingest("PostToolBatch")).body);
  expect(told, "the agent is told through an inbox item").toContain(ITEM_A);
  expect(told).toContain("kind=decision_answer");
  expect(told, "a link answer is a proposal").toContain("proposal=true");

  const [refused] = await peerSend(page, [{ ...answer(oneWay), id: ITEM_B }]);
  expect(refused).toMatchObject({ ok: false, outcome: "not_applied", error: { class: "policy" } });
  expect(JSON.stringify(refused?.["error"])).toContain("cannot touch a one_way decision");

  const [unknown] = await peerSend(page, [{ ...answer("d-nobody"), id: ITEM_C }]);
  expect(unknown).toMatchObject({ ok: false, outcome: "not_applied", error: { class: "policy" } });
  expect(JSON.stringify(unknown?.["error"])).toContain("no decision matches");
  // The accepted proposal (ITEM_A) is still offered at the next hook; only the refused ids must stay out.
  const later = await handedOff(hex, "UserPromptSubmit");
  expect(later, "a refused answer reaches no agent").not.toContain(ITEM_B);
  expect(later, "an unknown decision reaches no agent").not.toContain(ITEM_C);
});

test("a read-only console refuses every input and hands nothing to the agent (S-010)", async ({ page }) => {
  const readOnly = await startConsole(["--read-only"]);
  try {
    await prepare(readOnly, page);
    const refused = await peerSend(page, [
      press(ITEM_A),
      withdraw(ITEM_A),
      reassign(ITEM_A, ELSEWHERE),
      { type: "decision.answer", data: { decision: "d-one-way", option: "a", note: "because" } },
    ]);
    expect(refused).toHaveLength(4);
    for (const ack of refused) {
      expect(ack).toMatchObject({ ok: false, outcome: "not_applied", error: { class: "policy" } });
    }
    await expect(row(page, ITEM_A)).toHaveCount(0);
    expect(await handedOff(readOnly), "frames handed to the agent").toEqual([]);
    expect(await handedOff(readOnly, "UserPromptSubmit"), "frames handed to the agent at a prompt").toEqual([]);
  } finally {
    await readOnly.stop();
  }
});
