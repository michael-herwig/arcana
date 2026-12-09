import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";

const PATH = "records/example.md";

// The gallery's server-rendered texts differ, so the seed is read off the first open decision.
const phrase = (n: number): string => (n === 0 ? "Nothing needs you" : n === 1 ? "1 needs you" : `${String(n)} need you`);
async function base(text: Promise<string | null>): Promise<number> {
  return Number.parseInt((await text) ?? "0", 10) - 1;
}

function planState(seq: number, path: string, steps: Record<string, string>): unknown {
  return {
    seq,
    type: "plan.state",
    data: {
      path,
      rev: `r${String(seq)}`,
      pipelines: {},
      steps: Object.fromEntries(Object.entries(steps).map(([id, state]) => [id, { state }])),
      critical_path: [],
    },
  };
}

// The gallery's records list announces its count once, 500 ms after load; only that text may be in the region, never one from a socket event.
const LOAD_NOTICE = "Showing 2 of 2";

test.describe("hex-record-header", () => {
  test("shows the title, type pill, status pill, date and breadcrumb", async ({ page }) => {
    await page.goto("/gallery");
    const header = page.locator("#ex-record-header");
    await expect(header.getByRole("heading", { name: "hex web console" })).toBeVisible();
    await expect(header.locator("p .chip")).toHaveText("plan");
    const status = header.locator("hex-pill");
    await expect(status).toHaveText("Running");
    await expect(status).toHaveAttribute("data-s", "active");
    await expect(header).toContainText("Updated 2026-12-05");
    const crumbs = header.getByRole("navigation", { name: "Breadcrumb" });
    await expect(crumbs.getByRole("link", { name: "Plans" })).toBeVisible();
    await expect(crumbs.locator("[aria-current=page]")).toHaveText("hex web console");
  });

  test("the gallery title is not a second h1", async ({ page }) => {
    await page.goto("/gallery");
    await expect(page.locator("#g-hex-record-header h1")).toHaveCount(0);
  });

  test("shows the readouts merged, active, failed, needs-you and elapsed", async ({ page }) => {
    await page.goto("/gallery");
    const header = page.locator("#ex-record-header");
    await expect(header.locator("[data-readout=merged]")).toHaveText("3");
    await expect(header.locator("[data-readout=active]")).toHaveText("2");
    await expect(header.locator("[data-readout=failed]")).toHaveText("1");
    await expect(header.locator("[data-readout=needs-you]")).toHaveText("2 need you");
    await expect(header.locator("[data-readout=elapsed]")).toHaveText("02:14:09");
  });

  test("the needs-you readout is a link to the inbox", async ({ page }) => {
    await page.goto("/gallery");
    const link = page.locator("#ex-record-header [data-readout=needs-you] a");
    await expect(link).toHaveAttribute("href", /inbox/);
    await expect(link).toBeVisible();
    const box = await link.boundingBox();
    expect(box?.height ?? 0).toBeGreaterThanOrEqual(24);
  });

  test("a plan.state event patches the readouts and leaves elapsed alone", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const header = page.locator("#ex-record-header");

    socket.send(
      planState(1, PATH, { A: "merged", B: "done", C: "active", D: "failed", E: "blocked", F: "blocked", G: "pending" }),
    );
    await expect(header.locator("[data-readout=merged]")).toHaveText("2");
    await expect(header.locator("[data-readout=active]")).toHaveText("1");
    await expect(header.locator("[data-readout=failed]")).toHaveText("1");
    await expect(header.locator("[data-readout=needs-you] a")).toHaveAttribute("href", /inbox/);
    await expect(header.locator("[data-readout=elapsed]")).toHaveText("02:14:09");

    socket.send(planState(2, PATH, { A: "merged", B: "merged", C: "merged", D: "merged" }));
    await expect(header.locator("[data-readout=merged]")).toHaveText("4");
    await expect(header.locator("[data-readout=failed]")).toHaveText("0");
  });

  test("needs-you counts open and proceeded decisions, never blocked steps", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const header = page.locator("#ex-record-header [data-readout=needs-you]");
    const status = page.locator("footer a[data-needs]");
    const decision = (seq: number, id: string, state: string): unknown => ({ seq, type: "decision", data: { id, state } });

    // A new open decision counts: both readouts agree on one session-wide value.
    socket.send(decision(1, "d-new-1", "open"));
    await expect(status).toHaveText(/^\d+ needs? you$/);
    const seed = await base(status.textContent());
    socket.send(decision(2, "d-new-2", "open"));
    await expect(header).toHaveText(phrase(seed + 2));
    await expect(status).toHaveText(phrase(seed + 2));

    // Blocked steps never count.
    socket.send(planState(3, PATH, { A: "blocked", B: "blocked", C: "merged" }));
    await expect(header).toHaveText(phrase(seed + 2));

    // Proceeded still counts, so the repeat of a counted decision moves nothing.
    socket.send(decision(4, "d-new-1", "proceeded"));
    await expect(header).toHaveText(phrase(seed + 2));

    socket.send(decision(5, "d-new-1", "answered"));
    await expect(header).toHaveText(phrase(seed + 1));
    await expect(status).toHaveText(phrase(seed + 1));
    socket.send(decision(6, "d-new-2", "expired"));
    await expect(header).toHaveText(phrase(seed));
    await expect(status).toHaveText(phrase(seed));
  });

  test("a payload without steps falls back to its pipelines", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const header = page.locator("#ex-record-header");

    socket.send({
      seq: 1,
      type: "plan.state",
      data: {
        path: PATH,
        rev: "r1",
        pipelines: { P1: "merged", P2: "merged", P3: "active", P4: "failed", P5: "blocked" },
        steps: {},
        critical_path: [],
      },
    });
    await expect(header.locator("[data-readout=merged]")).toHaveText("2");
    await expect(header.locator("[data-readout=active]")).toHaveText("1");
    await expect(header.locator("[data-readout=failed]")).toHaveText("1");
  });

  test("other records and malformed payloads leave the readouts alone", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const merged = page.locator("#ex-record-header [data-readout=merged]");
    await expect(page.locator("hex-status")).toHaveText(LOAD_NOTICE);

    socket.send(planState(1, "records/other.md", { A: "merged" }));
    socket.send({ seq: 2, type: "plan.state", data: "not an object" });
    socket.send(planState(3, PATH, { A: "merged", B: "merged", C: "merged", D: "merged", E: "merged" }));
    await expect(merged).toHaveText("5");
    await expect(page.locator("hex-status")).toHaveText(LOAD_NOTICE);
  });
});

test.describe("hex-activity", () => {
  test("shows the agent and its current tool", async ({ page }) => {
    await page.goto("/gallery");
    const active = page.locator("#ex-activity-active");
    await expect(active).toHaveAttribute("data-s", "active");
    await expect(active.locator("[data-field=agent]")).toHaveText("builder");
    await expect(active.locator("[data-field=tool]")).toHaveText("Edit hex-shell.ts");
    const shape = await active.evaluate((element) => getComputedStyle(element, "::before").clipPath);
    expect(shape).not.toBe("none");
    await expect(page.locator("#ex-activity-idle")).toHaveAttribute("data-s", "idle");
  });

  test("the active glyph blinks for at most five seconds", async ({ browser }) => {
    const context = await browser.newContext({ reducedMotion: "no-preference" });
    const page = await context.newPage();
    await page.goto("/gallery");
    const blink = await page.locator("#ex-activity-active").evaluate((element) => {
      const style = getComputedStyle(element, "::before");
      return { name: style.animationName, iterations: style.animationIterationCount, duration: style.animationDuration };
    });
    await context.close();
    expect(blink.name).toBe("hex-blink");
    const iterations = Number(blink.iterations);
    expect(Number.isFinite(iterations), "a finite iteration count").toBe(true);
    expect(iterations * parseFloat(blink.duration)).toBeLessThanOrEqual(5);
  });

  test("an agent event patches data-s and the agent text", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const idle = page.locator("#ex-activity-idle");

    socket.send({
      seq: 1,
      type: "agent",
      data: { agent_id: "ag-3", agent_type: "builder", phase: "started" },
    });
    await expect(idle).toHaveAttribute("data-s", "active");
    await expect(idle.locator("[data-field=agent]")).toHaveText("builder");

    socket.send({ seq: 2, type: "agent", data: { agent_id: "ag-3", agent_type: "builder", phase: "stopped" } });
    await expect(idle).toHaveAttribute("data-s", "idle");
    await expect(idle.locator("[data-field=tool]")).toHaveText("idle");
    await expect(page.locator("#ex-activity-active")).toHaveAttribute("data-s", "active");
  });

  test("an activity event patches the tool text", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const active = page.locator("#ex-activity-active");
    const tool = active.locator("[data-field=tool]");

    socket.send({
      seq: 1,
      type: "activity",
      data: { tool_use_id: "t1", agent_id: "ag-2", tool_name: "Bash", phase: "started", summary: "cargo test" },
    });
    await expect(tool).toHaveText("cargo test");
    await expect(active).toHaveAttribute("data-s", "active");

    socket.send({
      seq: 2,
      type: "activity",
      data: { tool_use_id: "t1", agent_id: "ag-2", tool_name: "Bash", phase: "failed", summary: "cargo test failed" },
    });
    await expect(active).toHaveAttribute("data-s", "failed");
    await expect(tool).toHaveText("cargo test failed");

    socket.send({
      seq: 3,
      type: "activity",
      data: { tool_use_id: "t2", agent_id: "ag-9", tool_name: "Read", phase: "started", summary: "other agent" },
    });
    socket.send({ seq: 4, type: "activity", data: [] });
    socket.send({
      seq: 5,
      type: "activity",
      data: { tool_use_id: "t3", agent_id: "ag-2", tool_name: "Read", phase: "finished", summary: "Read a.ts" },
    });
    await expect(active).toHaveAttribute("data-s", "idle");
    await expect(tool).toHaveText("idle");
  });

  test("an event with neither summary nor tool_name blanks the tool text", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    const active = page.locator("#ex-activity-active");
    socket.send({
      seq: 1,
      type: "activity",
      data: { tool_use_id: "t1", agent_id: "ag-2", phase: "started" },
    });
    await expect(active.locator("[data-field=tool]")).toHaveText("");
    await expect(active).toHaveAttribute("data-s", "active");
  });

  test("nothing is announced through the live region", async ({ page }) => {
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await expect(page.locator("hex-status")).toHaveText(LOAD_NOTICE);
    socket.send({ seq: 1, type: "agent", data: { agent_id: "ag-3", agent_type: "builder", phase: "started" } });
    socket.send({
      seq: 2,
      type: "activity",
      data: { tool_use_id: "t1", agent_id: "ag-3", tool_name: "Bash", phase: "started", summary: "cargo test" },
    });
    await expect(page.locator("#ex-activity-idle [data-field=tool]")).toHaveText("cargo test");
    await expect(page.locator("hex-status")).toHaveText(LOAD_NOTICE);
    await expect(page.locator("#ex-activity-idle")).not.toHaveAttribute("aria-live", /.+/);
    await expect(page.locator("#ex-activity-idle")).not.toHaveAttribute("role", /.+/);
  });
});

test.describe("header strip", () => {
  const STRIP = "#ex-record-strip";

  test("chips, links and Contents are at least 24 px high and wrap inside the strip at 320 px", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 900 });
    await page.goto("/gallery");
    const strip = page.locator(STRIP);
    await expect(strip.getByRole("link", { name: "Needs you: 2" })).toHaveAttribute("href", /^#/);
    await expect(strip.getByRole("link", { name: "Comments · 3 open" })).toBeVisible();
    await expect(strip.getByRole("button", { name: "Contents" })).toBeVisible();
    const small = await strip.locator("a, button, summary").evaluateAll((controls) =>
      controls.filter((el) => el.getBoundingClientRect().height < 24).map((el) => el.textContent),
    );
    expect(small, "controls under 24 px high").toEqual([]);
    const overflow = await strip.evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(overflow, "strip overflow in px").toBeLessThanOrEqual(0);
  });

  test("the superseded banner is a note with its own treatment and the status note starts closed", async ({ page }) => {
    await page.goto("/gallery");
    const banner = page.locator(`${STRIP} p.banner`);
    await expect(banner).toHaveAttribute("role", "note");
    await expect(banner).toHaveText("Superseded by 0035");
    expect(await banner.evaluate((el) => parseFloat(getComputedStyle(el).borderLeftWidth))).toBeGreaterThan(0);
    await expect(page.locator(`${STRIP} details.note`)).not.toHaveAttribute("open", "");
  });
});

test.describe("header sections", () => {
  test("g-hex-record-header and g-hex-activity have no axe violation or incomplete check in both schemes", async ({
    page,
  }) => {
    await page.goto("/gallery");
    await expectAxeClean(page, ["#g-hex-record-header", "#g-hex-activity"]);
  });

  test("baselines: record header and activity badges", async ({ page }) => {
    await page.goto("/gallery");
    await expectThemes(page.locator("#ex-record-header-panel"), "record-header");
    await expectThemes(page.locator("#ex-activity-panel"), "activity");
  });
});
