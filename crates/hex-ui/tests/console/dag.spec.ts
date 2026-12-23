import { execFileSync } from "node:child_process";
import type { HookEvent } from "./harness.ts";
import { expect, test } from "./fixtures.ts";

const PLAN = ".agents/plans/plan_pipelines.md";
const AGENT = "ag-1";
const TESTS = "cargo test --workspace";
const BUILD = "cargo build";

// The plan names no feature branch, so the console reads the checked-out one, and a
// `Hex-Step:` trailer counts only on a branch other than the trunk.
function checkoutFeatureBranch(root: string): void {
  execFileSync("git", ["switch", "-q", "-c", "hex/plan-pipelines"], {
    cwd: root,
    env: { PATH: process.env["PATH"], GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null" },
    timeout: 30_000,
    maxBuffer: 1 << 20,
  });
}

test("running agent and tool show on the current DAG node", async ({ hex, page, context }) => {
  checkoutFeatureBranch(hex.root);
  await hex.open(page, `/r/${PLAN}`);
  const node = page.locator('#plan-graph a[data-id="P1"]');
  await expect(node).toHaveAttribute("data-s", "pending");

  const stepPage = await context.newPage();
  await stepPage.goto(`${hex.origin}/r/${PLAN}/step/P1.2`);
  const card = stepPage.locator("#step-card");
  await expect(card).toHaveAttribute("data-s", "pending");
  await expect(stepPage.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const tool = card.locator('[data-field="tool"]');
  const agent = card.locator('[data-field="agent"]');

  const ingest = async (event: HookEvent, fields: Record<string, string>): Promise<void> => {
    expect((await hex.ingest(event, fields)).isError, `${event} ingest`).toBe(false);
  };

  // The prompt of an Agent call names the step; the next subagent of that type takes it.
  await ingest("PreToolUse", {
    tool_name: "Agent",
    tool_use_id: "tu-agent",
    subagent_type: "builder",
    prompt: "Render the header.\nHex-Step: P1.2\nThen report.\n",
  });
  await ingest("SubagentStart", { agent_id: AGENT, agent_type: "builder" });
  await expect(node).toHaveAttribute("data-s", "active");
  await expect(node.locator(".agent")).toContainText(AGENT);
  await expect(card).toHaveAttribute("data-s", "active");
  await expect(agent).toHaveText(AGENT);

  const bash = (id: string, command: string): Record<string, string> => ({
    agent_id: AGENT,
    tool_name: "Bash",
    tool_use_id: id,
    command,
  });
  await ingest("PreToolUse", bash("t-test", TESTS));
  await expect(tool).toHaveText(TESTS);
  await expect(node.locator(".agent")).toContainText(TESTS);
  await ingest("PostToolUse", bash("t-test", TESTS));
  await expect(tool).toHaveText("");
  await expect(node.locator(".agent")).not.toContainText(TESTS);

  await ingest("PreToolUse", bash("t-build", BUILD));
  await ingest("PostToolUseFailure", bash("t-build", BUILD));
  await expect(tool).toHaveText(`${BUILD} (failed)`);

  await ingest("SubagentStop", { agent_id: AGENT, agent_type: "builder" });

  // The step card's list is server text: a reload shows every event with its phase.
  await stepPage.reload();
  const events = stepPage.locator('ul[aria-label="Tool events"] li');
  await expect(events).toHaveText([
    `Bash ${TESTS}, running`,
    `Bash ${TESTS}, finished`,
    `Bash ${BUILD}, running`,
    `Bash ${BUILD}, failed`,
  ]);

  // Both steps of P1 carry a trailer: the step is done and the pipeline, on the feature tip, complete.
  hex.commit(`Render the header\n\nHex-Step: P1.1\nHex-Step: P1.2\nHex-Plan: ${PLAN}`);
  await expect(node).toHaveAttribute("data-s", /^(done|merged)$/);
  await expect(card).toHaveAttribute("data-s", "done");
});
