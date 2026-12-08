import { expect, expectAxeClean, expectThemes, mockSocket, test } from "./fixtures.ts";
import type { Page } from "@playwright/test";

const NODES = ["P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8"];
const NODE_STATES: Record<string, string> = {
  P1: "merged",
  P2: "merged",
  P3: "active",
  P4: "failed",
  P5: "parked",
  P6: "pending",
  P7: "pending",
  P8: "pending",
};

function node(page: Page, id: string) {
  return page.locator(`#ex-dag ol a[data-id="${id}"]`);
}

function edge(page: Page, from: string, to: string) {
  return page.locator(`#ex-dag > svg path[data-from="${from}"][data-to="${to}"]`);
}

async function planState(page: Page, data: unknown): Promise<void> {
  const socket = await mockSocket(page);
  await page.goto("/gallery?ws=1");
  await socket.waitForConnection();
  await expect.poll(() => page.evaluate(() => document.querySelector("hex-dag")?.hasAttribute("data-ready"))).toBe(true);
  socket.send({ type: "plan.state", seq: 1, data });
}

test.describe("hex-dag", () => {
  test("nodes show the states pending, active, merged, failed, parked and selected", async ({ page }) => {
    await page.goto("/gallery");
    for (const id of NODES) {
      const link = node(page, id);
      await expect(link).toHaveAttribute("data-s", NODE_STATES[id] ?? "");
      await expect(link.locator(".glyph")).toHaveAttribute("data-s", NODE_STATES[id] ?? "");
      const box = await link.boundingBox();
      expect(box?.height ?? 0, `${id} hit height`).toBeGreaterThanOrEqual(24);
      expect(box?.width ?? 0, `${id} hit width`).toBeGreaterThanOrEqual(24);
    }
    await expect(node(page, "P3")).toHaveAttribute("aria-current", "true");
    await expect(page.locator("#ex-dag ol a[aria-current]")).toHaveCount(1);
    if (test.info().project.name === "forced-colors") {
      expect(await node(page, "P5").evaluate((el) => getComputedStyle(el).borderTopStyle), "parked is dashed").toBe("dashed");
    } else {
      const hatch = await node(page, "P5").evaluate((el) => getComputedStyle(el).borderImageSource);
      expect(hatch, "parked is hatched").toContain("repeating-linear-gradient");
      const plain = await node(page, "P7").evaluate((el) => getComputedStyle(el).borderImageSource);
      expect(plain).toBe("none");
    }
    await expect(node(page, "P3")).toHaveAccessibleName(/^P3 Shell and status\s*,\s*active/);
  });

  test("edges done, feed, wait and block differ by dash pattern", async ({ page }) => {
    await page.goto("/gallery");
    const dashes = new Map<string, string>();
    for (const [from, to, kind] of [
      ["P2", "P4", "done"],
      ["P1", "P3", "feed"],
      ["P2", "P5", "wait"],
      ["P4", "P7", "block"],
    ] as const) {
      const path = edge(page, from, to);
      await expect(path).toHaveAttribute("data-s", kind);
      dashes.set(kind, await path.evaluate((el) => getComputedStyle(el).strokeDasharray));
    }
    expect(dashes.get("done")).toBe("none");
    expect(new Set(dashes.values()).size, "four distinct dash patterns").toBe(4);
  });

  for (const width of [1280, 480]) {
    test(`every edge runs from the centre of its first node to the centre of its second at ${String(width)}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto("/gallery");
      await expect.poll(() => page.evaluate(() => document.querySelector("hex-dag")?.hasAttribute("data-ready"))).toBe(true);
      const centre = async (id: string) => {
        const box = await node(page, id).boundingBox();
        if (box === null) throw new Error(`${id} has no box`);
        return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
      };
      const pairs = await page.locator("#ex-dag > svg path[data-from]").evaluateAll((paths) =>
        paths.map((p) => [p.getAttribute("data-from") ?? "", p.getAttribute("data-to") ?? ""] as const),
      );
      expect(pairs.length).toBeGreaterThanOrEqual(7);
      for (const [fromId, toId] of pairs) {
        const line = await edge(page, fromId, toId).evaluate((el) => {
          const r = el.getBoundingClientRect();
          return { left: r.left, right: r.right, top: r.top, bottom: r.bottom };
        });
        const from = await centre(fromId);
        const to = await centre(toId);
        const name = `${fromId} to ${toId}`;
        expect(Math.abs(line.left - Math.min(from.x, to.x)), `${name} left`).toBeLessThan(4);
        expect(Math.abs(line.right - Math.max(from.x, to.x)), `${name} right`).toBeLessThan(4);
        expect(Math.abs(line.top - Math.min(from.y, to.y)), `${name} top`).toBeLessThan(4);
        expect(Math.abs(line.bottom - Math.max(from.y, to.y)), `${name} bottom`).toBeLessThan(4);
      }
    });
  }

  test("the inline legend names every node state and edge kind", async ({ page }) => {
    await page.goto("/gallery");
    const legend = page.locator("#ex-dag ul[aria-label=Legend]");
    for (const word of ["Merged", "Active", "Failed", "Pending", "Parked", "Done", "Feeds", "Waits", "Blocked", "Critical path"]) {
      await expect(legend, word).toContainText(word);
    }
    const dashes = await legend.locator("svg path").evaluateAll((paths) =>
      paths.map((p) => getComputedStyle(p).strokeDasharray),
    );
    expect(new Set(dashes).size, "legend samples differ").toBeGreaterThanOrEqual(4);
  });

  test("the critical path is marked by stroke and by a text label", async ({ page }) => {
    await page.goto("/gallery");
    const tags = page.locator("#ex-dag ol .tag:visible");
    await expect(tags).toHaveText(["critical path", "critical path", "critical path", "critical path"]);
    const width = (from: string, to: string) =>
      edge(page, from, to).evaluate((el) => parseFloat(getComputedStyle(el).strokeWidth));
    expect(await width("P1", "P3")).toBeGreaterThan(await width("P2", "P4"));
    expect(await width("P3", "P6")).toBeGreaterThan(await width("P7", "P8"));
  });

  test("j and k move through the nodes in topological order and Enter opens one", async ({ page }) => {
    await page.goto("/gallery");
    await node(page, "P1").focus();
    await page.keyboard.press("k");
    await expect(node(page, "P1"), "k stops at the first node").toBeFocused();
    for (const id of NODES.slice(1)) {
      await page.keyboard.press("j");
      await expect(node(page, id)).toBeFocused();
    }
    await page.keyboard.press("j");
    await expect(node(page, "P8")).toBeFocused();
    await page.keyboard.press("k");
    await expect(node(page, "P7")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/#ex-step-p7$/);
    await expect(node(page, "P7")).toHaveAttribute("aria-current", "true");
    await expect(node(page, "P3")).not.toHaveAttribute("aria-current");
    await expect(page.locator("#ex-dag ol a[aria-current]")).toHaveCount(1);
  });

  test("j from inside the graph but off a node goes to the first node, k to the last", async ({ page }) => {
    await page.goto("/gallery");
    const legend = page.locator("#ex-dag ul[aria-label=Legend]");
    await legend.evaluate((el) => {
      el.setAttribute("tabindex", "-1");
      el.focus();
    });
    await page.keyboard.press("j");
    await expect(node(page, "P1")).toBeFocused();
    await legend.evaluate((el) => {
      el.focus();
    });
    await page.keyboard.press("k");
    await expect(node(page, "P8")).toBeFocused();
  });

  test("j does nothing while shortcuts are off", async ({ page }) => {
    await page.goto("/gallery");
    await page.evaluate(() => {
      document.querySelector("hex-shell")?.setAttribute("data-prefs", JSON.stringify({ shortcuts: false }));
    });
    await node(page, "P1").focus();
    await page.keyboard.press("j");
    await expect(node(page, "P1")).toBeFocused();
  });

  test("a plan.state event patches the data-s of nodes and edges", async ({ page }) => {
    await planState(page, {
      path: "records/example.md",
      rev: "r2",
      pipelines: { P3: "merged", P6: "active", P4: "parked" },
      steps: {},
      critical_path: ["P1", "P2", "P4"],
    });
    await expect(node(page, "P3")).toHaveAttribute("data-s", "merged");
    await expect(node(page, "P3").locator(".glyph")).toHaveAttribute("data-s", "merged");
    await expect(node(page, "P6")).toHaveAttribute("data-s", "active");
    await expect(node(page, "P1")).toHaveAttribute("data-s", "merged");
    await expect(edge(page, "P3", "P6")).toHaveAttribute("data-s", "feed");
    await expect(edge(page, "P1", "P3")).toHaveAttribute("data-s", "done");
    await expect(edge(page, "P4", "P7")).toHaveAttribute("data-s", "wait");
    await expect(node(page, "P4")).toHaveAttribute("data-critical", "");
    await expect(node(page, "P6")).not.toHaveAttribute("data-critical");
    await expect(node(page, "P6").locator(".tag")).toBeHidden();
    await expect(node(page, "P4").locator(".tag")).toBeVisible();
    await expect(node(page, "P3")).not.toHaveAttribute("data-critical");
    await expect(node(page, "P3").locator(".tag")).toBeHidden();
    await expect(edge(page, "P2", "P4")).toHaveAttribute("data-critical", "");
    await expect(edge(page, "P1", "P3")).not.toHaveAttribute("data-critical");
    await expect(edge(page, "P3", "P6")).not.toHaveAttribute("data-critical");
  });

  test("a node that fails turns its outgoing edges to block", async ({ page }) => {
    await planState(page, {
      path: "records/example.md",
      rev: "r2",
      pipelines: { P3: "failed" },
      steps: {},
      critical_path: [],
    });
    await expect(edge(page, "P3", "P6")).toHaveAttribute("data-s", "block");
    await expect(edge(page, "P4", "P7")).toHaveAttribute("data-s", "block");
  });

  test("a plan.state event restarts the 4 s live window", async ({ page }) => {
    await page.clock.install();
    const socket = await mockSocket(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await expect.poll(() => page.evaluate(() => document.querySelector("hex-dag")?.hasAttribute("data-ready"))).toBe(true);
    const dag = page.locator("#ex-dag");
    await page.clock.fastForward(4_500);
    await expect(dag).not.toHaveAttribute("data-live");
    socket.send({ type: "plan.state", seq: 1, data: { path: "records/example.md", rev: "r2", pipelines: { P3: "merged" }, steps: {}, critical_path: [] } });
    await expect(dag).toHaveAttribute("data-live", "");
    await page.clock.fastForward(3_000);
    await expect(dag).toHaveAttribute("data-live", "");
    await page.clock.fastForward(1_500);
    await expect(dag).not.toHaveAttribute("data-live");
  });

  test("a graph moved in the DOM keeps patching and keys; a removed one stops", async ({ page }) => {
    const socket = await liveSocket(page);
    await page.evaluate(() => {
      const dag = document.querySelector("hex-dag");
      const parent = dag?.parentElement ?? null;
      if (dag === null || parent === null) throw new Error("no dag");
      dag.remove();
      parent.append(dag);
    });
    socket.send({ type: "plan.state", seq: 1, data: { path: "records/example.md", rev: "r2", pipelines: { P3: "merged" }, steps: {}, critical_path: [] } });
    await expect(node(page, "P3")).toHaveAttribute("data-s", "merged");
    await node(page, "P1").focus();
    await page.keyboard.press("j");
    await expect(node(page, "P2")).toBeFocused();
    await page.evaluate(() => {
      window.location.hash = "#ex-step-p5";
    });
    await expect(node(page, "P5")).toHaveAttribute("aria-current", "true");

    await page.evaluate(() => {
      (window as unknown as { gone: Element | null }).gone = document.querySelector("hex-dag");
      document.querySelector("hex-dag")?.remove();
    });
    // The step card is the live marker: once it patches, the removed graph has seen the same event.
    socket.send({
      type: "plan.state",
      seq: 2,
      data: { path: "records/example.md", rev: "r3", pipelines: { P6: "active" }, steps: { P6: { state: "active" } }, critical_path: [] },
    });
    await expect(step(page, "p6")).toHaveAttribute("data-s", "active");
    await page.evaluate(() => {
      window.location.hash = "#ex-step-p7";
    });
    const gone = await page.evaluate(() => {
      const el = (window as unknown as { gone: Element }).gone;
      return {
        p6: el.querySelector('a[data-id="P6"]')?.getAttribute("data-s"),
        current: el.querySelector("a[aria-current]")?.getAttribute("data-id"),
        live: el.hasAttribute("data-live"),
      };
    });
    expect(gone).toEqual({ p6: "pending", current: "P5", live: false });
  });

  test("a plan.state event for another plan is ignored", async ({ page }) => {
    await planState(page, {
      path: "records/other.md",
      rev: "r2",
      pipelines: { P3: "failed" },
      steps: {},
      critical_path: [],
    });
    await page.waitForTimeout(200);
    await expect(node(page, "P3")).toHaveAttribute("data-s", "active");
  });

  test("the live node's glow and the edge flow stop after 4 s", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await page.clock.install();
    await page.goto("/gallery");
    const running = () =>
      page.evaluate(
        () => document.querySelector("#ex-dag")?.getAnimations({ subtree: true }).filter((a) => a.playState === "running").length ?? -1,
      );
    await expect.poll(running).toBeGreaterThanOrEqual(2);
    await page.clock.fastForward(1_000);
    expect(await running()).toBeGreaterThanOrEqual(2);
    await page.clock.fastForward(3_200);
    await expect.poll(running).toBe(0);
    await expect(page.locator("#ex-dag")).not.toHaveAttribute("data-live");
  });

  test("no glow or flow runs under reduced motion", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto("/gallery");
    await expect(page.locator("#ex-dag")).toHaveAttribute("data-live", "");
    const count = await page.evaluate(() => document.querySelector("#ex-dag")?.getAnimations({ subtree: true }).length ?? -1);
    expect(count).toBe(0);
  });

  test("without script the node list reads in topological order", async ({ browser, baseURL }) => {
    const context = await browser.newContext({ javaScriptEnabled: false, baseURL: baseURL ?? "" });
    const page = await context.newPage();
    await page.goto("/gallery");
    const ids = await page.locator("#ex-dag ol li a .id").allTextContents();
    expect(ids).toEqual(NODES);
    await expect(page.locator("#ex-dag > svg")).toBeHidden();
    await context.close();
  });

  test("under forced colours nodes have real borders", async ({ page }) => {
    await page.emulateMedia({ forcedColors: "active" });
    await page.goto("/gallery");
    for (const id of NODES) {
      const border = await node(page, id).evaluate((el) => {
        const style = getComputedStyle(el);
        return { width: parseFloat(style.borderTopWidth), style: style.borderTopStyle };
      });
      expect(border.width, `${id} border`).toBeGreaterThanOrEqual(1);
      expect(border.style).not.toBe("none");
    }
    const border = (id: string) =>
      node(page, id).evaluate((el) => {
        const style = getComputedStyle(el);
        return { width: parseFloat(style.borderTopWidth), style: style.borderTopStyle };
      });
    expect(await border("P3")).toEqual({ width: 3, style: "solid" });
    expect(await border("P5"), "parked alone").toEqual({ width: 2, style: "dashed" });
    await page.evaluate(() => {
      window.location.hash = "#ex-step-p5";
    });
    await expect(node(page, "P5")).toHaveAttribute("aria-current", "true");
    expect(await border("P5"), "parked and selected").toEqual({ width: 3, style: "dashed" });
    const stroke = await edge(page, "P1", "P3").evaluate((el) => {
      const probe = document.createElement("span");
      probe.style.color = "CanvasText";
      document.body.append(probe);
      const text = getComputedStyle(probe).color;
      probe.remove();
      return { stroke: getComputedStyle(el).stroke, text };
    });
    expect(stroke.stroke).toBe(stroke.text);
  });
});

function step(page: Page, id: string) {
  return page.locator(`#ex-step-${id}`);
}

async function liveSocket(page: Page) {
  const socket = await mockSocket(page);
  await page.goto("/gallery?ws=1");
  await socket.waitForConnection();
  await expect.poll(() => page.evaluate(() => document.querySelector("hex-dag")?.hasAttribute("data-ready"))).toBe(true);
  return socket;
}

test.describe("hex-step", () => {
  test("the card shows id, title, state pill, agent, tool, elapsed time, covers links and checklist", async ({ page }) => {
    await page.goto("/gallery");
    const card = step(page, "p3");
    await expect(card.locator("h4")).toHaveText("P3 Shell and status");
    await expect(card.locator("hex-pill")).toHaveAttribute("data-s", "active");
    const word = await card.locator("hex-pill").evaluate((el) => getComputedStyle(el, "::after").content);
    expect(word).toBe('"active"');
    await expect(card.locator('[data-field="agent"]')).toHaveText("builder-2");
    await expect(card.locator('[data-field="tool"]')).toContainText("hex-shell.ts");
    await expect(card.locator('[data-field="elapsed"]')).toHaveText("00:14:32");
    await expect(card.locator("dd a")).toHaveText(["hex-shell", "hex-status"]);
    await expect(card.locator(".tasklist input[type=checkbox]")).toHaveCount(2);
    await expect(card.getByLabel("Write the spec")).toBeChecked();
    await expect(step(page, "p6").locator('[data-row="agent"]')).toBeHidden();
  });

  test("the tool is on its own wrapping line", async ({ page }) => {
    await page.goto("/gallery");
    const card = step(page, "p3");
    await card.locator('[data-field="tool"]').evaluate((el) => {
      el.textContent = `Edit ${"crates/hex-ui/web/elements/".repeat(8)}hex-shell.ts`;
    });
    const dl = await card.locator("dl").boundingBox();
    const tool = await card.locator('[data-row="tool"]').boundingBox();
    const agent = await card.locator('[data-row="agent"]').boundingBox();
    expect(tool?.y ?? 0, "below the agent row").toBeGreaterThan((agent?.y ?? 0) + (agent?.height ?? 0) - 1);
    expect(tool?.width ?? 0).toBeGreaterThan((dl?.width ?? 1) * 0.95);
    expect(tool?.height ?? 0, "wrapped onto several lines").toBeGreaterThan(30);
    const overflow = await card.evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(overflow).toBeLessThanOrEqual(0);
  });

  test("under forced colours the card keeps a real border and the tool row stays visible", async ({ page }) => {
    await page.emulateMedia({ forcedColors: "active" });
    await page.goto("/gallery");
    const card = step(page, "p3");
    const border = await card.evaluate((el) => {
      const style = getComputedStyle(el);
      return { width: parseFloat(style.borderTopWidth), style: style.borderTopStyle, left: parseFloat(style.borderLeftWidth) };
    });
    expect(border.width).toBeGreaterThanOrEqual(1);
    expect(border.style).not.toBe("none");
    expect(border.left, "the state edge stays wider than the outline").toBeGreaterThan(border.width);
    await expect(card.locator("hex-pill")).toHaveAttribute("data-s", "active");
    const word = await card.locator("hex-pill").evaluate((el) => getComputedStyle(el, "::after").content);
    expect(word, "the state word survives").toBe('"active"');
  });

  test("the elapsed time is static", async ({ page }) => {
    await page.clock.install();
    await page.goto("/gallery");
    const elapsed = step(page, "p3").locator('[data-field="elapsed"]');
    await expect(elapsed).toHaveText("00:14:32");
    await page.clock.fastForward(120_000);
    await expect(elapsed).toHaveText("00:14:32");
  });

  test("a plan.state event patches the state and the agent", async ({ page }) => {
    const socket = await liveSocket(page);
    socket.send({
      type: "plan.state",
      seq: 1,
      data: {
        path: "records/example.md",
        rev: "r2",
        pipelines: {},
        steps: { P3: { state: "failed", agent: "builder-9" }, P6: { state: "active", agent: "builder-4" } },
        critical_path: [],
      },
    });
    const p3 = step(page, "p3");
    await expect(p3).toHaveAttribute("data-s", "failed");
    await expect(p3.locator("hex-pill")).toHaveAttribute("data-s", "failed");
    await expect(p3.locator("hex-pill")).toHaveAttribute("state", "failed");
    await expect(p3.locator('[data-field="agent"]')).toHaveText("builder-9");
    const p6 = step(page, "p6");
    await expect(p6).toHaveAttribute("data-s", "active");
    await expect(p6.locator('[data-row="agent"]')).toBeVisible();
    await expect(p6.locator('[data-field="agent"]')).toHaveText("builder-4");
    await expect(step(page, "p1")).toHaveAttribute("data-s", "merged");
  });

  test("an activity event naming the step patches the tool line", async ({ page }) => {
    const socket = await liveSocket(page);
    const tool = step(page, "p6").locator('[data-field="tool"]');
    await expect(step(page, "p6").locator('[data-row="tool"]')).toBeHidden();
    socket.send({
      type: "activity",
      seq: 1,
      data: { tool_use_id: "t1", step: "P6", tool_name: "Edit", phase: "started", summary: "Edit hex-thread.ts" },
    });
    await expect(tool).toHaveText("Edit hex-thread.ts");
    await expect(step(page, "p6").locator('[data-row="tool"]')).toBeVisible();
    await expect(step(page, "p3").locator('[data-field="tool"]')).toContainText("hex-shell.ts");
    socket.send({ type: "activity", seq: 2, data: { tool_use_id: "t9", step: "P6", tool_name: "Read", phase: "finished", summary: "" } });
    socket.send({ type: "activity", seq: 3, data: { tool_use_id: "t1", step: "P6", tool_name: "Edit", phase: "finished", summary: "" } });
    await expect(step(page, "p6").locator('[data-row="tool"]')).toBeHidden();
  });

  test("a failed tool call keeps its text marked failed, and the tool name stands in for an empty summary", async ({ page }) => {
    const socket = await liveSocket(page);
    const row = step(page, "p6").locator('[data-row="tool"]');
    const tool = step(page, "p6").locator('[data-field="tool"]');
    socket.send({ type: "activity", seq: 1, data: { tool_use_id: "t1", step: "P6", tool_name: "Grep", phase: "started", summary: "" } });
    await expect(tool).toHaveText("Grep");
    await expect(row).toBeVisible();
    socket.send({ type: "activity", seq: 2, data: { tool_use_id: "t1", step: "P6", tool_name: "Grep", phase: "failed", summary: "" } });
    await expect(tool).toHaveText("Grep (failed)");
    await expect(row).toBeVisible();
  });

  test("a plan.state event for another plan is ignored", async ({ page }) => {
    const socket = await liveSocket(page);
    socket.send({
      type: "plan.state",
      seq: 1,
      data: { path: "records/other.md", rev: "r2", pipelines: {}, steps: { P3: { state: "failed", agent: "intruder" } }, critical_path: [] },
    });
    socket.send({
      type: "plan.state",
      seq: 2,
      data: { path: "records/example.md", rev: "r3", pipelines: {}, steps: { P6: { state: "active" } }, critical_path: [] },
    });
    await expect(step(page, "p6")).toHaveAttribute("data-s", "active");
    await expect(step(page, "p3")).toHaveAttribute("data-s", "active");
    await expect(step(page, "p3").locator('[data-field="agent"]')).toHaveText("builder-2");
  });

  test("a merged step shows a done pill", async ({ page }) => {
    const socket = await liveSocket(page);
    socket.send({
      type: "plan.state",
      seq: 1,
      data: { path: "records/example.md", rev: "r2", pipelines: {}, steps: { P3: { state: "merged" } }, critical_path: [] },
    });
    const pill = step(page, "p3").locator("hex-pill");
    await expect(step(page, "p3")).toHaveAttribute("data-s", "merged");
    await expect(pill).toHaveAttribute("state", "done");
    await expect(pill).toHaveAttribute("data-s", "done");
  });

  test("a card moved in the DOM keeps updating; a removed one stops", async ({ page }) => {
    const socket = await liveSocket(page);
    await page.evaluate(() => {
      const card = document.querySelector("#ex-step-p3");
      const parent = card?.parentElement ?? null;
      if (card === null || parent === null) throw new Error("no card");
      card.remove();
      parent.append(card);
    });
    const plan = (rev: string, steps: object) => ({ path: "records/example.md", rev, pipelines: {}, steps, critical_path: [] });
    socket.send({ type: "plan.state", seq: 1, data: plan("r2", { P3: { state: "failed" } }) });
    await expect(step(page, "p3")).toHaveAttribute("data-s", "failed");
    socket.send({ type: "activity", seq: 2, data: { tool_use_id: "t1", step: "P3", tool_name: "Edit", phase: "started", summary: "after the move" } });
    await expect(step(page, "p3").locator('[data-field="tool"]')).toHaveText("after the move");

    await page.evaluate(() => {
      (window as unknown as { gone: Element | null }).gone = document.querySelector("#ex-step-p3");
      document.querySelector("#ex-step-p3")?.remove();
    });
    socket.send({ type: "plan.state", seq: 3, data: plan("r3", { P3: { state: "merged", agent: "x" }, P6: { state: "active" } }) });
    socket.send({ type: "activity", seq: 4, data: { tool_use_id: "t2", step: "P3", tool_name: "Edit", phase: "started", summary: "after the removal" } });
    await expect(step(page, "p6")).toHaveAttribute("data-s", "active");
    const gone = await page.evaluate(() => {
      const el = (window as unknown as { gone: Element }).gone;
      return { s: el.getAttribute("data-s"), tool: el.querySelector('[data-field="tool"]')?.textContent };
    });
    expect(gone).toEqual({ s: "failed", tool: "after the move" });
  });
});

test.describe("graph sections", () => {
  for (const id of ["g-hex-dag", "g-hex-step"]) {
    test(`${id} has no axe violation or incomplete check`, async ({ page }) => {
      await page.goto("/gallery");
      await expectAxeClean(page, `#${id}`);
    });
  }

  test("snapshots of the two sections", async ({ page }) => {
    await page.goto("/gallery");
    await page.emulateMedia({ reducedMotion: "reduce" });
    await expectThemes(page.locator("#ex-dag-plan"), "dag");
    await expectThemes(page.locator("#ex-step-cards"), "step-cards");
  });
});
