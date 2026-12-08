import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";
import type { Page } from "@playwright/test";

const PILLS = [
  ["pending", "Waiting"],
  ["active", "Running"],
  ["done", "Done"],
  ["failed", "Failed"],
  ["blocked", "Blocked"],
  ["parked", "Parked"],
  ["info", "Note"],
] as const;

const KINDS = ["note", "tip", "important", "warning", "caution"] as const;

// The glyph is clipped from currentColor on ::before, so it shows as a shape.
async function glyph(page: Page, selector: string): Promise<{ clip: string; width: string }> {
  return page.locator(selector).evaluate((element) => {
    const style = getComputedStyle(element, "::before");
    return { clip: style.clipPath, width: style.width };
  });
}

test.describe("hex-pill", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/gallery");
  });

  test("every state of the enum shows its glyph and its word", async ({ page }) => {
    const clips = new Set<string>();
    for (const [state, word] of PILLS) {
      const pill = page.locator(`#ex-pill-${state}`);
      await expect(pill).toHaveAttribute("data-s", state);
      await expect(pill).toHaveText(word);
      const shape = await glyph(page, `#ex-pill-${state}`);
      expect(shape.clip, `${state} glyph`).not.toBe("none");
      expect(shape.width).toBe("12px");
      clips.add(shape.clip);
    }
    expect(clips.size, "each state has its own glyph").toBe(PILLS.length);
    await expectThemes(page.locator("#ex-pill-states"), "pill-states");
  });

  test("a pill without a label shows the state name", async ({ page }) => {
    const pill = page.locator("#ex-pill-fallback");
    await expect(pill).toHaveText("");
    const word = await pill.evaluate((element) => getComputedStyle(element, "::after").content);
    expect(word).toBe('"done"');
  });

  test("a server pill without data-s takes it from state", async ({ page }) => {
    await page.evaluate(() => {
      const pill = document.createElement("hex-pill");
      pill.id = "ex-pill-late";
      pill.setAttribute("state", "failed");
      document.body.append(pill);
    });
    await expect(page.locator("#ex-pill-late")).toHaveAttribute("data-s", "failed");
  });

  test("a pill with data-step updates its data-s from plan.state", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const pill = page.locator("#ex-pill-step");
    await expect(pill).toHaveAttribute("data-s", "active");

    socket.send({
      seq: 1,
      type: "plan.state",
      data: { path: "plans/p.md", rev: "r1", pipelines: { P4: "done" }, steps: {}, critical_path: [] },
    });
    await expect(pill).toHaveAttribute("data-s", "done");
    await expect(pill).toHaveText("");
    expect(await pill.evaluate((element) => getComputedStyle(element, "::after").content)).toBe('"done"');

    socket.send({
      seq: 2,
      type: "plan.state",
      data: {
        path: "plans/p.md",
        rev: "r2",
        pipelines: {},
        steps: { P4: { state: "failed", agent: "builder" } },
        critical_path: [],
      },
    });
    await expect(pill).toHaveAttribute("data-s", "failed");

    // another step, and a pill without data-step, stay as they are
    socket.send({
      seq: 3,
      type: "plan.state",
      data: { path: "plans/p.md", rev: "r3", pipelines: { P9: "parked" }, steps: {}, critical_path: [] },
    });
    socket.send({ seq: 4, type: "plan.state", data: "not an object" });
    await expect(pill).toHaveAttribute("data-s", "failed");
    await expect(page.locator("#ex-pill-active")).toHaveAttribute("data-s", "active");
  });
});

test.describe("hex-pill subscriptions", () => {
  // A pill built in the page, inside a wrapper that names its plan.
  async function mount(page: Page, plan: string | null, id: string, step: string | null): Promise<void> {
    await page.evaluate(
      ({ plan: path, id: pillId, step: stepId }) => {
        const host = document.createElement("div");
        if (path !== null) host.setAttribute("data-path", path);
        const pill = document.createElement("hex-pill");
        pill.id = pillId;
        pill.setAttribute("state", "active");
        if (stepId !== null) pill.setAttribute("data-step", stepId);
        host.append(pill);
        document.body.append(host);
      },
      { plan, id, step },
    );
  }

  const done = (path: string, steps: Record<string, string>, seq = 1): unknown => ({
    seq,
    type: "plan.state",
    data: {
      path,
      rev: `r${String(seq)}`,
      pipelines: {},
      steps: Object.fromEntries(Object.entries(steps).map(([key, state]) => [key, { state }])),
      critical_path: [],
    },
  });

  test("a pill ignores plan.state for another plan path and shows merged as done", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await mount(page, "plans/a.md", "pill-a", "S1");
    await mount(page, "plans/b.md", "pill-b", "S1");

    socket.send(done("plans/a.md", { S1: "merged" }));
    await expect(page.locator("#pill-a")).toHaveAttribute("state", "done");
    await expect(page.locator("#pill-a")).toHaveAttribute("data-s", "done");
    await expect(page.locator("#pill-b")).toHaveAttribute("data-s", "active");
  });

  test("a pill keeps its subscription across a detach and re-append", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await mount(page, null, "pill-move", "S1");
    await page.locator("#pill-move").evaluate((pill) => {
      const parent = pill.parentElement as HTMLElement;
      pill.remove();
      parent.append(pill);
    });

    socket.send(done("plans/p.md", { S1: "blocked" }));
    await expect(page.locator("#pill-move")).toHaveAttribute("data-s", "blocked");
  });

  test("a pill without data-step ignores plan.state, and a repeated state keeps the word", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await mount(page, null, "pill-plain", null);
    await mount(page, null, "pill-twice", "S2");
    await page.locator("#pill-twice").evaluate((pill) => {
      pill.textContent = "Working";
    });

    socket.send(done("plans/p.md", { S2: "active" }, 1));
    socket.send(done("plans/p.md", { S1: "failed", S2: "active" }, 2));
    await expect(page.locator("#pill-plain")).toHaveAttribute("data-s", "active");
    await expect(page.locator("#pill-twice")).toHaveText("Working");
    socket.send(done("plans/p.md", { S2: "failed" }, 3));
    await expect(page.locator("#pill-twice")).toHaveAttribute("data-s", "failed");
    await expect(page.locator("#pill-twice")).toHaveText("");
  });
});

test.describe("hex-callout", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/gallery");
  });

  test("kinds note, tip, important, warning and caution show their tones, and note is the default", async ({
    page,
  }) => {
    const tones: Record<string, string> = {};
    for (const kind of KINDS) {
      const callout = page.locator(`#ex-callout-${kind}`);
      await expect(callout).toHaveAttribute("kind", kind);
      tones[kind] = await callout.evaluate((element) => getComputedStyle(element).getPropertyValue("--tone").trim());
      expect(tones[kind], `${kind} tone`).not.toBe("");
    }
    expect(new Set(Object.values(tones)).size, "five distinct tones").toBe(5);
    const defaultTone = await page
      .locator("#ex-callout-default")
      .evaluate((element) => getComputedStyle(element).getPropertyValue("--tone").trim());
    expect(defaultTone).toBe(tones["note"]);
    await expectThemes(page.locator("#ex-callout-kinds"), "callout-kinds");
  });

  test("shows an optional title", async ({ page }) => {
    const titled = page.locator("#ex-callout-warning");
    await expect(titled.locator(".hex-callout-title")).toHaveText("Blocks P7");
    await expect(page.locator("#ex-callout-tip .hex-callout-title")).toHaveCount(0);
  });

  test("an unknown kind falls back to the note tone and glyph, and an empty title adds no heading", async ({ page }) => {
    const result = await page.evaluate(() => {
      const callout = document.createElement("hex-callout");
      callout.setAttribute("kind", "bogus");
      callout.setAttribute("title", "");
      callout.append(document.createElement("p"));
      document.body.append(callout);
      const note = document.querySelector("#ex-callout-note") as HTMLElement;
      return {
        tone: getComputedStyle(callout).getPropertyValue("--tone").trim(),
        noteTone: getComputedStyle(note).getPropertyValue("--tone").trim(),
        icons: callout.querySelectorAll("svg.icon").length,
        path: callout.querySelector("svg.icon path")?.getAttribute("d"),
        notePath: note.querySelector("svg.icon path")?.getAttribute("d"),
        titles: callout.querySelectorAll(".hex-callout-title").length,
      };
    });
    expect(result.tone).toBe(result.noteTone);
    expect(result.icons).toBe(1);
    expect(result.path).toBe(result.notePath);
    expect(result.titles).toBe(0);
  });

  test("the icon is aria-hidden and the callout is not a live region", async ({ page }) => {
    for (const kind of KINDS) {
      const callout = page.locator(`#ex-callout-${kind}`);
      const icon = callout.locator("svg.icon");
      await expect(icon).toHaveCount(1);
      await expect(icon).toHaveAttribute("aria-hidden", "true");
      await expect(callout).not.toHaveAttribute("role", /.+/);
      await expect(callout).not.toHaveAttribute("aria-live", /.+/);
    }
  });
});

test.describe("hex-error", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/gallery");
  });

  test("shows the source line, its number from data-line and one sentence", async ({ page }) => {
    const error = page.locator("#ex-error-line");
    await expect(error.locator("code")).toHaveText("::pill{state=bogus}");
    await expect(error.locator(".hex-error-line")).toHaveText("12");
    await expect(error.locator("p")).toContainText("is not one of pending");
    await expectThemes(page.locator("#ex-error-source"), "error-source");
  });

  test("without data-line it shows the source and the sentence and no line number", async ({ page }) => {
    await page.evaluate(() => {
      const error = document.createElement("hex-error");
      error.id = "ex-error-noline";
      const code = document.createElement("code");
      code.textContent = "::pill{}";
      const sentence = document.createElement("p");
      sentence.textContent = "The pill needs a state.";
      error.append(code, sentence);
      document.body.append(error);
    });
    const error = page.locator("#ex-error-noline");
    await expect(error.locator(".hex-error-line")).toHaveCount(0);
    await expect(error.locator("code")).toHaveText("::pill{}");
    await expect(error.locator("p")).toHaveText("The pill needs a state.");
  });

  test("is static and not role=alert", async ({ page }) => {
    const error = page.locator("#ex-error-line");
    await expect(error).not.toHaveAttribute("role", /.+/);
    await expect(error).not.toHaveAttribute("aria-live", /.+/);
  });
});

test.describe("forced colours", () => {
  test("pills, callout icons and the error border use CanvasText and keep their glyph and word", async ({ page }, info) => {
    test.skip(info.project.name !== "forced-colors", "forced-colors project only");
    await page.goto("/gallery");
    const canvasText = await page.evaluate(() => {
      const probe = document.createElement("span");
      probe.style.color = "CanvasText";
      document.body.append(probe);
      const value = getComputedStyle(probe).color;
      probe.remove();
      return value;
    });
    for (const [state, word] of PILLS) {
      const pill = page.locator(`#ex-pill-${state}`);
      await expect(pill).toHaveText(word);
      expect(await pill.evaluate((element) => getComputedStyle(element).color)).toBe(canvasText);
      expect(await pill.evaluate((element) => getComputedStyle(element).borderTopWidth)).toBe("1px");
      const shape = await glyph(page, `#ex-pill-${state}`);
      expect(shape.clip).not.toBe("none");
      expect(await pill.evaluate((element) => getComputedStyle(element, "::before").backgroundColor)).toBe(
        canvasText,
      );
    }
    expect(await page.locator("#ex-error-line").evaluate((e) => getComputedStyle(e).borderTopColor)).toBe(canvasText);
    for (const kind of KINDS) {
      const icon = page.locator(`#ex-callout-${kind} svg.icon`);
      expect(await icon.evaluate((element) => getComputedStyle(element).color)).toBe(canvasText);
      expect(await page.locator(`#ex-callout-${kind}`).evaluate((e) => getComputedStyle(e).borderTopWidth)).toBe(
        "1px",
      );
    }
  });
});

test.describe("basics sections", () => {
  test("g-hex-pill, g-hex-callout and g-hex-error have no axe violation or incomplete check in both schemes", async ({
    page,
  }) => {
    await page.goto("/gallery");
    await expectAxeClean(page, ["#g-hex-pill", "#g-hex-callout", "#g-hex-error"]);
  });
});
