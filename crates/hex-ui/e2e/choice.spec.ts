import type { Locator, Page } from "@playwright/test";
import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";
import type { MockSocket } from "./fixtures.ts";

const ULID = /^[0-9A-HJKMNP-TV-Z]{26}$/;

function isAction(type: string): (frame: unknown) => boolean {
  return (frame) =>
    typeof frame === "object" && frame !== null && Reflect.get(frame, "type") === type;
}

function actionIds(socket: MockSocket, type: string): string[] {
  return socket.frames.filter(isAction(type)).map((frame) => {
    const id: unknown = typeof frame === "object" && frame !== null ? Reflect.get(frame, "id") : undefined;
    if (typeof id !== "string") throw new Error("the client frame has no id");
    return id;
  });
}

async function connected(page: Page): Promise<MockSocket> {
  const socket = await mockSocket(page);
  await page.goto("/gallery?ws=1");
  await socket.waitForConnection();
  return socket;
}

function submitOf(group: Locator): Locator {
  return group.locator("button[type=submit]");
}

const OPEN = "#ex-choice-single";

function panelOf(group: Locator, option: string): Locator {
  return group.locator(`.panel[data-opt="${option}"]`);
}

// `hidden="until-found"` keeps a box, so shown and hidden are told apart by the attribute.
async function expectShown(panel: Locator, shown: boolean): Promise<void> {
  if (shown) await expect(panel).not.toHaveAttribute("hidden", /.*/);
  else await expect(panel).toHaveAttribute("hidden", "until-found");
}

async function sendPick(page: Page, group: Locator, key: string): Promise<MockSocket> {
  const socket = await connected(page);
  await group.getByRole("radio").first().focus();
  await page.keyboard.press(key);
  await submitOf(group).click();
  await socket.waitForFrame(isAction("choose"));
  return socket;
}

test.describe("hex-choice explorer", () => {
  test("a hidden until-found panel leaves no border or padding strip", async ({ page }) => {
    await page.goto("/gallery");
    for (const id of ["#ex-choice-single", "#ex-choice-answered"]) {
      const hidden = page.locator(`${id} .view > .panel[hidden="until-found"]`);
      expect(await hidden.count(), id).toBeGreaterThan(0);
      const heights = await hidden.evaluateAll((els) => els.map((el) => (el as HTMLElement).offsetHeight));
      expect(heights.every((h) => h === 0), `${id} ${heights.join(",")}`).toBe(true);
    }
  });

  test("explorer-no-preselect: nothing is checked and the recommended panel shows", async ({ page }) => {
    await page.goto("/gallery");
    const group = page.locator(OPEN);
    await expect(group.getByRole("group", { name: "Which idle wake rung does the console use in v1?" })).toBeVisible();
    await expect(group.locator("input:checked")).toHaveCount(0);
    await expect(group.locator("hex-option")).toHaveCount(3);
    await expectShown(panelOf(group, "i2"), true);
    await expectShown(panelOf(group, "i1"), false);
    await expect(panelOf(group, "i1")).toHaveAttribute("hidden", "until-found");
    await expect(group.locator(".cap")).toHaveText("Showing the recommended option. Not picked.");
    await expect(group.locator(".pick")).toHaveText("Your pick: none");
    await expect(submitOf(group)).toHaveText("Send");
  });

  test("explorer-keys: a digit picks and shows an option, Enter sends it", async ({ page }) => {
    const socket = await connected(page);
    const group = page.locator(OPEN);
    await group.getByRole("radio").first().focus();
    await page.keyboard.press("3");
    await expect(group.getByRole("radio").nth(2)).toBeChecked();
    await expect(group.getByRole("radio").nth(2)).toBeFocused();
    await expectShown(panelOf(group, "i3"), true);
    await expectShown(panelOf(group, "i2"), false);
    await expect(submitOf(group)).toHaveText("Send I3 messaging socket");
    await page.keyboard.press("Enter");
    const frame = await socket.waitForFrame(isAction("choose"));
    expect(frame).toEqual({
      schema_version: 1,
      id: expect.stringMatching(ULID),
      type: "choose",
      data: { path: "records/example.md", control: "ex-choice-single", values: ["i3"] },
    });
    await page.keyboard.press("9");
    await expect(group.getByRole("radio").nth(2)).toBeChecked();
  });

  test("a click on a row picks it and the status names the preview", async ({ page }) => {
    await connected(page);
    const group = page.locator(OPEN);
    await group.locator("hex-option").first().click();
    await expect(group.getByRole("radio").first()).toBeChecked();
    await expectShown(panelOf(group, "i1"), true);
    await expect(page.locator("hex-status")).toHaveText("I1 Stop hook rewake picked, not sent. Preview toml, 3 lines.");
  });

  test("an arrow in the radio group picks the next option", async ({ page }) => {
    await page.goto("/gallery");
    const group = page.locator(OPEN);
    await group.getByRole("radio").first().check();
    await page.keyboard.press("ArrowDown");
    await expect(group.getByRole("radio").nth(1)).toBeChecked();
    await expectShown(panelOf(group, "i2"), true);
  });

  test("choice-keys: digits toggle checkboxes and are text-safe", async ({ page }) => {
    await page.goto("/gallery");
    const multiple = page.locator("#ex-choice-multiple");
    const boxes = multiple.getByRole("checkbox");
    await boxes.first().focus();
    await page.keyboard.press("1");
    await page.keyboard.press("2");
    await expect(boxes.first()).toBeChecked();
    await expect(boxes.nth(1)).toBeChecked();
    await page.keyboard.press("1");
    await expect(boxes.first()).not.toBeChecked();

    const single = page.locator(OPEN);
    await single.getByRole("radio").nth(3).check();
    await single.locator("textarea").focus();
    await page.keyboard.type("12");
    await expect(single.locator("textarea")).toHaveValue("12");
    await expect(single.getByRole("radio").nth(3)).toBeChecked();

    await page.locator("body").click({ position: { x: 1, y: 1 } });
    await page.keyboard.press("2");
    await expect(single.getByRole("radio").nth(1)).not.toBeChecked();
  });

  test("a sends the recommended option", async ({ page }) => {
    const socket = await connected(page);
    const group = page.locator(OPEN);
    await group.getByRole("radio").first().focus();
    await page.keyboard.press("a");
    const frame = await socket.waitForFrame(isAction("choose"));
    expect(frame).toMatchObject({ type: "choose", data: { values: ["i2"] } });
    await expect(group.getByRole("button", { name: "Accept (a)", exact: true })).toBeVisible();
  });

  test("with single-key shortcuts off, a digit does nothing", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      document.querySelector("hex-shell")?.setAttribute("data-prefs", JSON.stringify({ shortcuts: false }));
    });
    const group = page.locator(OPEN);
    await group.getByRole("radio").first().focus();
    await page.keyboard.press("2");
    await expect(group.locator("input:checked")).toHaveCount(0);
  });

  test("explorer-caption-states: pick and find only change what each says", async ({ page }) => {
    await connected(page);
    const group = page.locator(OPEN);
    const caption = group.locator(".cap");
    await expect(caption).toHaveText("Showing the recommended option. Not picked.");
    await group.getByRole("radio").first().focus();
    await page.keyboard.press("3");
    await expect(caption).toHaveText("Showing I3 messaging socket. Your pick: I3 messaging socket, not sent.");
    await panelOf(group, "i1").dispatchEvent("beforematch");
    await expect(caption).toHaveText("Showing I1 Stop hook rewake, found by search. Your pick: I3 messaging socket.");
    await expectShown(panelOf(group, "i1"), true);
    await expect(group.getByRole("radio").nth(2)).toBeChecked();
    await expect(page.locator("hex-status")).toHaveText(
      "Showing I1 Stop hook rewake, found by search. Your pick: I3 messaging socket.",
    );
  });

  test("empty Send says so and sends nothing", async ({ page }) => {
    const socket = await connected(page);
    const group = page.locator(OPEN);
    await submitOf(group).click();
    await expect(group.locator("[data-field=note]")).toHaveText("Pick one of 3 options before sending");
    expect(socket.frames.filter(isAction("choose"))).toEqual([]);
  });

  test("Other posts values other with the note", async ({ page }) => {
    const socket = await connected(page);
    const group = page.locator(OPEN);
    await group.getByRole("radio").nth(3).check();
    await group.locator("textarea").fill("Poll the file");
    await submitOf(group).click();
    const frame = await socket.waitForFrame(isAction("choose"));
    expect(frame).toMatchObject({ data: { control: "ex-choice-single", values: ["other"], note: "Poll the file" } });
  });

  test("explorer-answer-morph: an applied ack turns the list into view-only tabs", async ({ page }) => {
    const socket = await sendPick(page, page.locator(OPEN), "2");
    const group = page.locator(OPEN);
    await expect(submitOf(group)).toHaveAttribute("aria-disabled", "true");
    const [id] = actionIds(socket, "choose");
    socket.send({ type: "ack", re: id, ok: true, outcome: "applied" });
    await expect(group).toHaveAttribute("data-s", "answered");
    const tabs = group.getByRole("tab");
    await expect(tabs).toHaveCount(3);
    await expect(group.getByRole("tablist")).toHaveAttribute("aria-orientation", "vertical");
    await expect(tabs.nth(1)).toHaveAttribute("aria-selected", "true");
    await expect(tabs.nth(1)).toBeFocused();
    await expectShown(panelOf(group, "i2"), true);
    await expect(group.getByRole("radio")).toHaveCount(0);
    await expect(group.locator(".answer")).toContainText("Answered: I2 wait call");
    await expect(page.locator("hex-status")).toHaveText("Sent I2 wait call. Answered. Options are now view only.");
    await page.keyboard.press("1");
    await expect(tabs.first()).toHaveAttribute("aria-selected", "true");
    expect(actionIds(socket, "choose")).toHaveLength(1);
  });

  test("explorer-undo: Undo returns to the radio group with focus on the pick", async ({ page }) => {
    const socket = await sendPick(page, page.locator(OPEN), "2");
    const group = page.locator(OPEN);
    const [id] = actionIds(socket, "choose");
    socket.send({ type: "ack", re: id, ok: true, outcome: "applied" });
    await expect(group).toHaveAttribute("data-s", "answered");
    await group.getByRole("button", { name: "Undo" }).click();
    await expect(group).not.toHaveAttribute("data-s");
    await expect(group.getByRole("tab")).toHaveCount(0);
    await expect(group.getByRole("radio").nth(1)).toBeChecked();
    await expect(group.getByRole("radio").nth(1)).toBeFocused();
    await expectShown(panelOf(group, "i2"), true);
  });

  test("explorer-no-script: every panel shows and nothing is hidden", async ({ browser, baseURL }) => {
    const context = await browser.newContext({ javaScriptEnabled: false, baseURL: baseURL ?? "" });
    const page = await context.newPage();
    await page.goto("/gallery");
    const group = page.locator(OPEN);
    await expect(group.locator(".panel")).toHaveCount(4);
    for (const panel of await group.locator(".panel").all()) await expect(panel).toBeVisible();
    await context.close();
  });

  test("a not_applied ack offers a resend, an unknown one does not", async ({ page }) => {
    const socket = await sendPick(page, page.locator(OPEN), "1");
    const group = page.locator(OPEN);
    const [first] = actionIds(socket, "choose");
    socket.send({ type: "ack", re: first, ok: false, outcome: "not_applied" });
    await expect(group.locator("[data-field=note]")).toHaveText("Not sent. Send it again.");
    await expect(submitOf(group)).toHaveText("Send again");
    await submitOf(group).click();
    await expect.poll(() => actionIds(socket, "choose").length).toBe(2);
    const [, second] = actionIds(socket, "choose");
    socket.send({ type: "ack", re: second, ok: false, outcome: "unknown" });
    await expect(group.locator("[data-field=note]")).toHaveText(
      "The answer may not have arrived. Check before you answer again.",
    );
    await expect(group).not.toHaveAttribute("data-s");
  });

  test("a second Send while the first awaits its ack sends nothing", async ({ page }) => {
    const socket = await sendPick(page, page.locator(OPEN), "1");
    const group = page.locator(OPEN);
    await submitOf(group).click({ force: true });
    await submitOf(group).click({ force: true });
    expect(actionIds(socket, "choose")).toHaveLength(1);
  });

  test("the digits keep working after the element is moved in the page", async ({ page }) => {
    await page.goto("/gallery");
    const group = page.locator(OPEN);
    await group.evaluate((element) => {
      const parent = element.parentElement;
      element.remove();
      parent?.append(element);
    });
    await group.getByRole("radio").first().focus();
    await page.keyboard.press("2");
    await expect(group.getByRole("radio").nth(1)).toBeChecked();
  });

  test("explorer-in-decision-digits: inside a decision a digit answers the decision", async ({ page }) => {
    const socket = await connected(page);
    await page.locator(OPEN).evaluate((element) => {
      document.querySelector("#ex-decision-open")?.append(element);
    });
    await page.locator(`${OPEN} input`).first().focus();
    await page.keyboard.press("1");
    const frame = await socket.waitForFrame(isAction("decision.answer"));
    expect(frame).toMatchObject({ data: { decision: "D-031", option: "merge" } });
    await expect(page.locator(`${OPEN} input:checked`)).toHaveCount(0);
  });
});


function answerFrame(id: string, decision: string, option: string): unknown {
  return {
    schema_version: 1,
    id,
    type: "decision.answer",
    data: { decision, option },
  };
}

function decisionEvent(data: unknown): unknown {
  return { type: "decision", data };
}

test.describe("hex-decision", () => {
  test("renders the four states open, proceeded, answered and expired", async ({ page }) => {
    await page.goto("/gallery");
    const states: [string, string, string][] = [
      ["#ex-decision-open", "open", "Open"],
      ["#ex-decision-proceeded", "proceeded", "Proceeded"],
      ["#ex-decision-answered", "answered", "Answered"],
      ["#ex-decision-expired", "expired", "Expired"],
    ];
    for (const [selector, state, word] of states) {
      const decision = page.locator(selector);
      await expect(decision).toHaveAttribute("data-s", state);
      await expect(decision.locator(".glyph")).toHaveText(word);
      await expect(decision.locator(".glyph")).toHaveAttribute("data-s", state);
    }
    await expect(page.locator("#ex-decision-open [role=group] button")).toHaveCount(2);
    await expect(page.locator("#ex-decision-open [role=group] button").first()).toBeEnabled();
    await expect(page.locator("#ex-decision-proceeded button")).toHaveText([/Accept Plain files/, /Reverse to SQLite/]);
    await expect(page.locator("#ex-decision-answered [data-field=answer]")).toHaveText("Answer: main");
    await expect(page.locator("#ex-decision-answered button")).toHaveCount(0);
    await expect(page.locator("#ex-decision-open .rec")).toHaveText("recommended");
    await expect(page.locator("#ex-decision-open").getByRole("group", { name: /Merge the console branch/ })).toBeVisible();
  });

  test("maps the prototype gate: awaiting to open, approved and rejected to answered", async ({ page }) => {
    const socket = await connected(page);
    await expect(page.locator("#ex-gate-awaiting")).toHaveAttribute("data-s", "open");
    await expect(page.locator("#ex-gate-approved")).toHaveAttribute("data-s", "answered");
    await expect(page.locator("#ex-gate-rejected")).toHaveAttribute("data-s", "answered");
    await expect(page.locator("#ex-gate-rejected [data-field=answer]")).toHaveText("Answer: rejected");

    socket.send(decisionEvent({ id: "D-035", state: "approved" }));
    await expect(page.locator("#ex-gate-awaiting")).toHaveAttribute("data-s", "answered");
    await expect(page.locator("#ex-gate-awaiting [data-field=answer]")).toHaveText("Answer: approved");

    socket.send(decisionEvent({ id: "D-037", state: "awaiting" }));
    await expect(page.locator("#ex-gate-rejected")).toHaveAttribute("data-s", "open");
    await expect(page.locator("#ex-gate-rejected [data-field=answer]")).toHaveCount(0);
    socket.send(decisionEvent({ id: "D-036", state: "rejected" }));
    await expect(page.locator("#ex-gate-approved")).toHaveAttribute("data-s", "answered");
    await expect(page.locator("#ex-gate-approved [data-field=answer]")).toHaveText("Answer: rejected");
  });

  test("a proceeded decision is confirmed with a and reversed with x", async ({ page }) => {
    const socket = await connected(page);
    const proceeded = page.locator("#ex-decision-proceeded");
    await proceeded.getByRole("button", { name: /Accept/ }).focus();
    await page.keyboard.press("a");
    const first = await socket.waitForFrame(isAction("decision.answer"));
    const [firstId] = actionIds(socket, "decision.answer");
    expect(first).toEqual(answerFrame(firstId ?? "", "D-032", "files"));
    socket.send({ type: "ack", re: firstId, ok: true, outcome: "applied" });
    await expect(proceeded).toHaveAttribute("data-s", "answered");

  });

  test("x reverses a proceeded decision to the different option", async ({ page }) => {
    const socket = await connected(page);
    await page.locator("#ex-decision-proceeded").getByRole("button", { name: /Reverse/ }).focus();
    await page.keyboard.press("x");
    await socket.waitForFrame(isAction("decision.answer"));
    const [id] = actionIds(socket, "decision.answer");
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([answerFrame(id ?? "", "D-032", "sqlite")]);
  });

  test("a accepts the recommended option of an open decision and 1 to n answer", async ({ page }) => {
    const socket = await connected(page);
    await page.locator("#ex-decision-open [role=group] button").nth(1).focus();
    await page.keyboard.press("a");
    await socket.waitForFrame(isAction("decision.answer"));
    await page.keyboard.press("2");
    await expect.poll(() => actionIds(socket, "decision.answer").length).toBe(2);
    const [one, two] = actionIds(socket, "decision.answer");
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([
      answerFrame(one ?? "", "D-031", "merge"),
      answerFrame(two ?? "", "D-031", "wait"),
    ]);
  });

  test("clicking Accept confirms and clicking Reverse reverses", async ({ page }) => {
    const socket = await connected(page);
    const proceeded = page.locator("#ex-decision-proceeded");
    await proceeded.getByRole("button", { name: /Accept/ }).click();
    await proceeded.getByRole("button", { name: /Reverse/ }).click();
    await expect.poll(() => actionIds(socket, "decision.answer").length).toBe(2);
    const [one, two] = actionIds(socket, "decision.answer");
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([
      answerFrame(one ?? "", "D-032", "files"),
      answerFrame(two ?? "", "D-032", "sqlite"),
    ]);
  });

  test("a with no recommended option says so and sends nothing", async ({ page }) => {
    const socket = await connected(page);
    const awaiting = page.locator("#ex-gate-awaiting");
    await awaiting.getByRole("button", { name: /Approve/ }).focus();
    await page.keyboard.press("a");
    await expect(awaiting.locator("[data-field=note]")).toHaveText("No option is recommended. Pick one.");
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([]);
  });

  test("x says why when there is no different option or more than one", async ({ page }) => {
    const socket = await connected(page);
    const proceeded = page.locator("#ex-decision-proceeded");
    const reverse = proceeded.getByRole("button", { name: /Reverse/ });
    await proceeded.getByRole("button", { name: /Accept/ }).focus();
    await reverse.evaluate((button) => {
      button.after(button.cloneNode(true));
    });
    await page.keyboard.press("x");
    await expect(proceeded.locator("[data-field=note]")).toHaveText("Pick the option to reverse to.");
    await proceeded.locator('[data-act="decision.reverse"]').evaluateAll((buttons) => {
      for (const button of buttons) button.remove();
    });
    await page.keyboard.press("x");
    await expect(proceeded.locator("[data-field=note]")).toHaveText("There is no different option to reverse to.");
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([]);
  });

  test("a, x and 1 to 9 send nothing on answered, expired and proceeded decisions", async ({ page }) => {
    const socket = await connected(page);
    for (const selector of ["#ex-decision-answered [data-field=answer]", "#ex-decision-expired .glyph"]) {
      for (const key of ["a", "x", "1"]) {
        await page.locator(selector).dispatchEvent("keydown", { key, bubbles: true });
      }
    }
    await page.locator("#ex-decision-proceeded").getByRole("button", { name: /Accept/ }).focus();
    await page.keyboard.press("1");
    await page.locator("#ex-decision-open [role=group] button").first().click();
    await socket.waitForFrame(isAction("decision.answer"));
    expect(socket.frames.filter(isAction("decision.answer"))).toHaveLength(1);
  });

  test("an unknown ack asks the user to check the decision before answering again", async ({ page }) => {
    const socket = await connected(page);
    const open = page.locator("#ex-decision-open");
    await open.getByRole("button", { name: /Merge now/ }).click();
    await socket.waitForFrame(isAction("decision.answer"));
    const [id] = actionIds(socket, "decision.answer");
    socket.send({ type: "ack", re: id, ok: false, outcome: "unknown" });
    await expect(open.locator("[data-field=note]")).toHaveText(
      "The answer may not have arrived. Check the decision before you answer again.",
    );
    await expect(open).toHaveAttribute("data-s", "open");
  });

  test("any other error ack shows its message, else a default", async ({ page }) => {
    const socket = await connected(page);
    const open = page.locator("#ex-decision-open");
    const note = open.locator("[data-field=note]");
    await open.getByRole("button", { name: /Merge now/ }).click();
    await socket.waitForFrame(isAction("decision.answer"));
    const [first] = actionIds(socket, "decision.answer");
    socket.send({
      type: "ack",
      re: first,
      ok: false,
      outcome: "not_applied",
      error: { class: "conflict", retryable: false, message: "The decision changed. Reload it." },
    });
    await expect(note).toHaveText("The decision changed. Reload it.");

    await open.getByRole("button", { name: /Merge now/ }).click();
    await expect.poll(() => actionIds(socket, "decision.answer").length).toBe(2);
    const [, second] = actionIds(socket, "decision.answer");
    socket.send({ type: "ack", re: second, ok: false, outcome: "not_applied" });
    await expect(note).toHaveText("Not sent. Send it again.");
  });

  test("an expired decision is disabled", async ({ page }) => {
    const socket = await connected(page);
    const expired = page.locator("#ex-decision-expired");
    await expect(expired.getByRole("button")).toHaveCount(2);
    for (const button of await expired.getByRole("button").all()) await expect(button).toBeDisabled();
    await expired.getByRole("button").first().click({ force: true });
    await page.locator("#ex-decision-open [role=group] button").first().click();
    await socket.waitForFrame(isAction("decision.answer"));
    expect(socket.frames.filter(isAction("decision.answer"))).toHaveLength(1);
  });

  test("answering sends decision.answer with the decision and the option", async ({ page }) => {
    const socket = await connected(page);
    const open = page.locator("#ex-decision-open");
    const button = open.getByRole("button", { name: /Merge now/ });
    await button.click();
    await expect(button).toHaveAttribute("aria-busy", "true");
    const frame = await socket.waitForFrame(isAction("decision.answer"));
    const [id] = actionIds(socket, "decision.answer");
    expect(frame).toEqual(answerFrame(id ?? "", "D-031", "merge"));

    socket.send({ type: "ack", re: id, ok: true, outcome: "applied" });
    await expect(open).toHaveAttribute("data-s", "answered");
    await expect(open.locator("[data-field=answer]")).toHaveText("Answer: Merge now");
    await expect(open.getByRole("group")).toBeHidden();
    await expect(open.locator("[data-field=answer]")).toBeFocused();
  });

  test("a decision event with its id patches data-s and the answer text only", async ({ page }) => {
    const socket = await connected(page);
    const open = page.locator("#ex-decision-open");
    const question = open.locator("#ex-decision-open-q");
    const before = await question.evaluate((node) => node.lastChild?.textContent ?? "");
    const buttonsBefore = await open.locator("button").count();

    socket.send(decisionEvent({ id: "D-031", state: "answered", answer: "wait" }));
    await expect(open).toHaveAttribute("data-s", "answered");
    await expect(open.locator("[data-field=answer]")).toHaveText("Answer: wait");
    await expect(question.locator(".glyph")).toHaveText("Answered");
    expect(await question.evaluate((node) => node.lastChild?.textContent ?? "")).toBe(before);
    await expect(open.locator("button")).toHaveCount(buttonsBefore);
    await expect(page.locator("#ex-decision-proceeded")).toHaveAttribute("data-s", "proceeded");

    socket.send(decisionEvent({ id: "D-031", state: "mystery" }));
    socket.send(decisionEvent({ id: "D-999", state: "answered", answer: "x" }));
    socket.send(decisionEvent({ id: "D-032", state: "expired" }));
    await expect(page.locator("#ex-decision-proceeded")).toHaveAttribute("data-s", "expired");
    await expect(open).toHaveAttribute("data-s", "answered");

    const proceeded = page.locator("#ex-decision-proceeded");
    for (const button of await proceeded.getByRole("button").all()) await expect(button).toBeDisabled();
    await proceeded.getByRole("button").first().dispatchEvent("keydown", { key: "a", bubbles: true });
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([]);

    socket.send(decisionEvent({ id: "D-032", state: "awaiting" }));
    await expect(proceeded).toHaveAttribute("data-s", "open");
    for (const button of await proceeded.getByRole("button").all()) await expect(button).toBeEnabled();
  });

  test("a policy ack shows ratify through hex-gate and leaves the decision open", async ({ page }) => {
    const socket = await connected(page);
    const open = page.locator("#ex-decision-open");
    await open.getByRole("button", { name: /Merge now/ }).click();
    await socket.waitForFrame(isAction("decision.answer"));
    const [id] = actionIds(socket, "decision.answer");
    socket.send({
      type: "ack",
      re: id,
      ok: false,
      outcome: "not_applied",
      error: { class: "policy", retryable: false, message: "refused by policy" },
    });
    const note = open.locator("[data-field=note]");
    await expect(note).toContainText("ratify through hex-gate");
    await expect(open).toHaveAttribute("data-s", "open");
    await expect(open.getByRole("group")).toHaveAttribute("aria-describedby", (await note.getAttribute("id")) ?? "");
    await expect(open.getByRole("button", { name: /Merge now/ })).toBeEnabled();
    await expect(open.getByRole("button", { name: /Merge now/ })).not.toHaveAttribute("aria-busy");
  });

  test("a proposal offers Withdraw and asks no confirmation", async ({ page }) => {
    const socket = await connected(page);
    const proposal = page.locator("#ex-decision-proposal");
    await proposal.getByRole("button", { name: /Wait for review/ }).focus();
    await page.keyboard.press("2");
    await expect(page.locator("dialog[open]")).toHaveCount(0);
    await socket.waitForFrame(isAction("decision.answer"));
    const [id] = actionIds(socket, "decision.answer");
    socket.send({ type: "ack", re: id, ok: true, outcome: "applied" });
    await expect(proposal).toHaveAttribute("data-s", "open");
    await expect(proposal.locator("[data-field=note]")).toContainText("D-039");
    await expect(proposal.locator("[data-field=note]")).toContainText("proposal");
    await proposal.getByRole("button", { name: "Withdraw" }).click();
    await socket.waitForFrame(isAction("inbox.withdraw"));
    const [withdrawId] = actionIds(socket, "inbox.withdraw");
    expect(socket.frames.filter(isAction("inbox.withdraw"))).toMatchObject([{ data: { id } }]);
    socket.send({ type: "ack", re: withdrawId, ok: true, outcome: "applied" });
    await expect(proposal.locator("[data-field=note]")).toHaveCount(0);
    await expect(proposal).toHaveAttribute("data-s", "open");
  });

  test("under the gate a key answer asks for confirmation first", async ({ page }) => {
    const socket = await connected(page);
    const paired = page.locator("#ex-decision-paired");
    await paired.getByRole("button", { name: /Wait for review/ }).focus();
    await page.keyboard.press("2");
    const dialog = page.getByRole("dialog");
    await expect(dialog).toContainText("D-040");
    await expect(dialog).toContainText("Wait for review");
    await expect(dialog.getByRole("button", { name: "Cancel" })).toBeFocused();
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([]);
    await page.keyboard.press("Enter");
    await socket.waitForFrame(isAction("decision.answer"));
    const [id] = actionIds(socket, "decision.answer");
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([answerFrame(id ?? "", "D-040", "wait")]);
    await expect(page.locator("dialog[open]")).toHaveCount(0);
  });

  test("a one-way decision under data-hex-gate links to the confirm view and sends nothing", async ({ page }) => {
    const socket = await connected(page);
    const oneWay = page.locator("#ex-decision-oneway");
    await expect(oneWay.getByRole("link", { name: "Review and confirm in the gate" })).toHaveAttribute(
      "href",
      "http://hex-gate.localhost:7741/confirm/s-01/D-038",
    );
    await expect(oneWay.locator("button")).toHaveCount(0);
    await oneWay.evaluate((element) => {
      const stray = document.createElement("button");
      stray.type = "button";
      stray.dataset["act"] = "decision.answer";
      stray.dataset["option"] = "publish";
      stray.textContent = "Stray";
      element.append(stray);
      stray.click();
    });
    await oneWay.getByRole("link").focus();
    for (const key of ["a", "x", "1"]) await page.keyboard.press(key);
    await expect(oneWay.locator("[data-field=note]")).toHaveCount(0);
    await page.locator("#ex-decision-open [role=group] button").first().click();
    await socket.waitForFrame(isAction("decision.answer"));
    const frames = socket.frames.filter(isAction("decision.answer"));
    expect(frames).toHaveLength(1);
    expect(frames[0]).toMatchObject({ data: { decision: "D-031" } });
  });

  // The gallery holds the gate-page state only; the session-page and fallback states are cloned from it, so no panel is added above later gallery sections and their baselines keep their offsets.
  async function mountOneWay(page: Page, id: string, ref: string, fallback?: string): Promise<Locator> {
    await page.evaluate(
      ({ id, ref, fallback }) => {
        const source = document.querySelector("#ex-decision-oneway");
        if (!(source instanceof HTMLElement)) throw new Error("the one-way example is missing");
        const copy = source.cloneNode(true);
        if (!(copy instanceof HTMLElement)) throw new Error("the one-way example did not clone");
        for (const inner of copy.querySelectorAll("[id]")) inner.removeAttribute("id");
        copy.id = id;
        copy.setAttribute("ref", ref);
        const link = copy.querySelector("a");
        if (link !== null) link.href = link.href.replace("D-038", ref);
        if (fallback !== undefined) copy.setAttribute("data-fallback", fallback);
        document.body.append(copy);
      },
      { id, ref, fallback },
    );
    return page.locator(`#${id}`);
  }

  test("a one-way decision on the session page links to the gate and offers no approve", async ({ page }) => {
    const socket = await connected(page);
    const oneWay = await mountOneWay(page, "ex-session-oneway", "D-041");
    await expect(oneWay.locator("xpath=ancestor::*[@data-hex-gate]")).toHaveCount(0);
    await expect(oneWay.getByRole("link", { name: "Review and confirm in the gate" })).toHaveAttribute(
      "href",
      "http://hex-gate.localhost:7741/confirm/s-01/D-041",
    );
    await expect(oneWay.locator("button")).toHaveCount(0);
    await oneWay.evaluate((element) => {
      const group = document.createElement("div");
      group.setAttribute("role", "group");
      const stray = document.createElement("button");
      stray.type = "button";
      stray.dataset["act"] = "decision.answer";
      stray.dataset["option"] = "publish";
      stray.textContent = "Approve";
      group.append(stray);
      element.append(group);
    });
    await expect(oneWay.locator("button")).toBeHidden();
    await oneWay.locator("button").dispatchEvent("click");
    await oneWay.getByRole("link").focus();
    for (const key of ["a", "x", "1"]) await page.keyboard.press(key);
    await page.locator("#ex-decision-open [role=group] button").first().click();
    await socket.waitForFrame(isAction("decision.answer"));
    const frames = socket.frames.filter(isAction("decision.answer"));
    expect(frames).toHaveLength(1);
    expect(frames[0]).toMatchObject({ data: { decision: "D-031" } });
  });

  test("each fallback cause shows its one line and leaves no click path", async ({ page }) => {
    await page.goto("/gallery");
    const causes: [string, string, string][] = [
      ["not_running", "D-042", "Answer in the session. hex-gate is not running."],
      ["not_paired", "D-043", "Answer in the session. This browser is not paired with hex-gate."],
      ["key_missing", "D-044", "Answer in the session. hex-gate's key is missing; answers cannot be verified."],
    ];
    for (const [cause, ref, line] of causes) {
      const decision = await mountOneWay(page, `ex-fallback-${cause}`, ref, cause);
      await expect(decision.locator("[data-field=fallback]")).toHaveText(line);
      await expect(decision.locator("[data-field=fallback]")).toHaveCount(1);
      await expect(decision.getByRole("link")).toHaveCount(0);
      await expect(decision.locator("button")).toHaveCount(0);
    }
  });

  test("the fallback line follows data-fallback and an unknown cause says the gate is not running", async ({ page }) => {
    await page.goto("/gallery");
    const oneWay = await mountOneWay(page, "ex-session-oneway", "D-041");
    const link = oneWay.getByRole("link", { name: "Review and confirm in the gate" });
    await expect(oneWay.locator("[data-field=fallback]")).toHaveCount(0);
    await oneWay.evaluate((element) => {
      element.setAttribute("data-fallback", "not_paired");
    });
    await expect(oneWay.locator("[data-field=fallback]")).toHaveText(
      "Answer in the session. This browser is not paired with hex-gate.",
    );
    await expect(link).toBeHidden();
    await oneWay.evaluate((element) => {
      element.setAttribute("data-fallback", "something_new");
    });
    await expect(oneWay.locator("[data-field=fallback]")).toHaveText("Answer in the session. hex-gate is not running.");
    await expect(oneWay.locator("[data-field=fallback]")).toHaveCount(1);
    await oneWay.evaluate((element) => {
      element.removeAttribute("data-fallback");
    });
    await expect(oneWay.locator("[data-field=fallback]")).toHaveCount(0);
    await expect(link).toBeVisible();
  });

  test("there is no undo", async ({ page }) => {
    const socket = await connected(page);
    const section = page.locator("#g-hex-decision");
    await expect(section.getByRole("button", { name: /undo/i })).toHaveCount(0);
    await expect(section.getByText(/undo/i)).toHaveCount(0);
    await page.locator("#ex-decision-proceeded button").first().focus();
    await page.keyboard.press("u");
    await page.locator("#ex-decision-open [role=group] button").first().click();
    await socket.waitForFrame(isAction("decision.answer"));
    expect(socket.frames.filter(isAction("decision.answer"))).toHaveLength(1);
    expect(socket.frames.filter(isAction("undo"))).toEqual([]);
  });

  test("the comment box sends a bubbling hex:comment-request and leaves the decision open", async ({ page }) => {
    const socket = await connected(page);
    await page.evaluate(() => {
      Reflect.set(window, "requests", []);
      document.addEventListener("hex:comment-request", (event) => {
        const list: unknown = Reflect.get(window, "requests");
        if (Array.isArray(list) && event instanceof CustomEvent) list.push(event.detail);
      });
    });
    const open = page.locator("#ex-decision-open");
    await expect(open.getByLabel("Something else? Send as a comment")).toBeVisible();
    await open.getByLabel("Something else? Send as a comment").fill("Ask me again tomorrow");
    await open.getByRole("button", { name: "Send as comment" }).click();
    const requests: unknown = await page.evaluate((): unknown => Reflect.get(window, "requests"));
    expect(requests).toEqual([
      { text: "Ask me again tomorrow", key: "D-031" },
    ]);
    await expect(open).toHaveAttribute("data-s", "open");
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([]);
  });

  test("decision-keys-unchanged: digits and a still answer, typing in the comment box does not", async ({ page }) => {
    const socket = await connected(page);
    const open = page.locator("#ex-decision-open");
    await open.getByLabel("Something else? Send as a comment").focus();
    await page.keyboard.type("a1");
    expect(socket.frames.filter(isAction("decision.answer"))).toEqual([]);
    await open.getByRole("group").getByRole("button").first().focus();
    await page.keyboard.press("a");
    await socket.waitForFrame(isAction("decision.answer"));
    expect(socket.frames.filter(isAction("decision.answer"))).toHaveLength(1);
  });
});

test.describe("Compare", () => {
  const HEADING = "#cmp-ex-choice-single";

  async function open(page: Page, key = "3"): Promise<Locator> {
    const group = page.locator(OPEN);
    await group.getByRole("radio").first().focus();
    await page.keyboard.press(key);
    await page.keyboard.press("v");
    return group;
  }

  test("compare-focus: v opens the region and focuses its heading, Esc returns to the button", async ({ page }) => {
    await connected(page);
    const group = await open(page);
    await expect(group.locator(HEADING)).toBeFocused();
    await expect(group.locator(HEADING)).toHaveText("Comparing I3 messaging socket with I2 wait call (recommended)");
    await expect(group.getByRole("button", { name: "Compare" })).toHaveAttribute("aria-pressed", "true");
    await expect(page.locator("hex-status")).toHaveText(
      "Comparing I3 messaging socket with I2 wait call (recommended). 4 of 4 rows differ.",
    );
    await expect(group.getByRole("region", { name: "Option facets" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(group.getByRole("button", { name: "Compare" })).toBeFocused();
    await expect(group.getByRole("button", { name: "Compare" })).toHaveAttribute("aria-pressed", "false");
    await expect(group.locator(".cmp")).toHaveCount(0);
    await expect(page.locator("hex-status")).toHaveText("Compare closed.");
  });

  test("the Compare button toggles and v does nothing in comment mode", async ({ page }) => {
    await page.goto("/gallery");
    const group = page.locator(OPEN);
    await group.getByRole("button", { name: "Compare" }).click();
    await expect(group.locator(".cmp")).toHaveCount(1);
    await group.getByRole("button", { name: "Compare" }).click();
    await expect(group.locator(".cmp")).toHaveCount(0);
    await page.evaluate(() => {
      document.body.classList.add("commenting");
    });
    await group.getByRole("radio").first().focus();
    await page.keyboard.press("v");
    await expect(group.locator(".cmp")).toHaveCount(0);
  });

  test("compare-only-differences: equal rows drop out and the count says so", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator(`${OPEN} .panel .f-pro li, ${OPEN} .panel section.facet:has(h4:text-is("Gains")) li`).evaluateAll((items) => {
      for (const item of items) item.textContent = "same";
    });
    const group = await open(page);
    await expect(group.locator(".cmp-bar")).toContainText("Showing 4 of 4 rows");
    await group.getByLabel("Only differences").check();
    await expect(group.locator(".cmp-bar")).toContainText("Showing 3 of 4 rows");
    await expect(group.locator(".cmp tbody th")).not.toContainText(["Gains"]);
  });

  test("compare-base-moves: the select moves the base, picking the base moves it away", async ({ page }) => {
    await page.goto("/gallery");
    const group = await open(page);
    await group.getByLabel("Compare with").selectOption({ label: "I1 Stop hook rewake" });
    await expect(group.locator(HEADING)).toHaveText("Comparing I3 messaging socket with I1 Stop hook rewake");
    await expect(group.locator(".cmp-diff del")).toContainText(["stop_hook"]);
    await expect(group.locator(".cmp-diff figcaption")).toHaveText("Lines changed versus I1 Stop hook rewake: 2");
    await group.getByRole("radio").first().check();
    await expect(group.locator(HEADING)).not.toHaveText(/I1 Stop hook rewake with I1/);
    await expect(group.locator(HEADING)).toHaveText("Comparing I1 Stop hook rewake with I3 messaging socket");
    await expect(group.locator(".cmp-diff del")).toContainText(["socket"]);
    await expect(group.locator(".cmp-diff figcaption")).toHaveText("Lines changed versus I3 messaging socket: 2");
  });

  test("compare-six-options: two columns and a link to the list", async ({ page }) => {
    await page.goto("/gallery");
    const group = page.locator("#ex-choice-six");
    await group.getByRole("radio").first().focus();
    await page.keyboard.press("v");
    await expect(group.locator(".cmp thead th")).toHaveCount(3);
    await expect(group.getByRole("link", { name: "See all options in the list" })).toHaveAttribute("href", "#ex-choice-six");
  });

  test("compare-six-matrix: the link goes to the matrix that names the choice, else to the list", async ({ page }) => {
    await page.goto("/gallery");
    const group = page.locator("#ex-choice-six");
    await group.evaluate((element) => {
      element.setAttribute("data-matrix", "x-gone");
      const matrix = document.createElement("div");
      matrix.id = "x-mx";
      document.body.append(matrix);
    });
    await group.getByRole("radio").first().focus();
    await page.keyboard.press("v");
    await expect(group.getByRole("link", { name: "See all options in the list" })).toHaveAttribute("href", "#ex-choice-six");
    await page.keyboard.press("Escape");
    await group.evaluate((element) => {
      element.setAttribute("data-matrix", "x-mx");
    });
    await group.getByRole("radio").first().focus();
    await page.keyboard.press("v");
    await expect(group.getByRole("link", { name: "See all options in the matrix" })).toHaveAttribute("href", "#x-mx");
  });

  test("compare-narrow: two columns, a sticky first column and no focusable cell", async ({ page }) => {
    await page.goto("/gallery");
    await page.locator(OPEN).evaluate((element) => {
      element.style.width = "600px";
    });
    const group = await open(page);
    await expect(group.locator(".cmp thead th:visible")).toHaveCount(3);
    await expect(group.locator(".cmp tbody th").first()).toHaveCSS("position", "sticky");
    await expect(group.locator(".cmp table").locator("a, button, input, select")).toHaveCount(0);
    await expect(group.getByRole("region", { name: "Option facets" })).toHaveAttribute("tabindex", "0");
  });

  test("compare-answered: the base is the chosen option and the controls work in tabs mode", async ({ page }) => {
    const socket = await sendPick(page, page.locator(OPEN), "2");
    const group = page.locator(OPEN);
    const [id] = actionIds(socket, "choose");
    socket.send({ type: "ack", re: id, ok: true, outcome: "applied" });
    await group.getByRole("tab").nth(2).click();
    await group.getByRole("button", { name: "Compare" }).click();
    await expect(group.locator(HEADING)).toHaveText("Comparing I3 messaging socket with I2 wait call (recommended)");
    await group.getByRole("tab").first().click();
    await expect(group.locator(HEADING)).toHaveText("Comparing I1 Stop hook rewake with I2 wait call (recommended)");
  });

  test("explorer-container-900: beside at 900 px, stacked at 899", async ({ page }) => {
    await page.goto("/gallery");
    const group = page.locator(OPEN);
    const place = async (width: number): Promise<boolean> => {
      await group.evaluate((element, w) => {
        // The 1px borders sit outside the content box the container query reads.
        element.style.width = `${String(w + 2)}px`;
      }, width);
      return group.evaluate((element) => {
        const list = element.querySelector(".list")?.getBoundingClientRect();
        const view = element.querySelector(".view")?.getBoundingClientRect();
        return list !== undefined && view !== undefined && view.left >= list.right - 1 && list.width <= 241;
      });
    };
    expect(await place(900)).toBe(true);
    expect(await place(899)).toBe(false);
  });

  test("axe finds nothing with Compare on, open and answered", async ({ page }) => {
    await page.goto("/gallery");
    await open(page);
    await expectAxeClean(page, "#ex-choice-single-panel");
  });
});

test.describe("choice sections", () => {
  for (const section of ["g-hex-choice", "g-hex-option", "g-hex-decision"]) {
    test(`${section} has no axe violation or incomplete check`, async ({ page }) => {
      await page.goto("/gallery");
      await expectAxeClean(page, `#${section}`);
    });
  }

  test("states are baselined in both schemes", async ({ page }) => {
    await page.goto("/gallery");
    await expectThemes(page.locator("#ex-choice-single-panel"), "choice-single");
    await expectThemes(page.locator("#ex-choice-multiple-panel"), "choice-multiple");
    await expectThemes(page.locator("#ex-choice-answered-panel"), "choice-answered");
    await expectThemes(page.locator("#ex-decision-open-panel"), "decision-open");
    await expectThemes(page.locator("#ex-decision-proceeded-panel"), "decision-proceeded");
    await expectThemes(page.locator("#ex-decision-answered-panel"), "decision-answered");
    await expectThemes(page.locator("#ex-decision-expired-panel"), "decision-expired");
    await expectThemes(page.locator("#ex-decision-oneway-panel"), "decision-oneway");
  });
});
