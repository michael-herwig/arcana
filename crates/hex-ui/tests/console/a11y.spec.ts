import { expectAxeClean, settle } from "../../e2e/fixtures.ts";
import { expect, test } from "./fixtures.ts";

const PLAN = ".agents/plans/plan_pipelines.md";

// Every typed-view fixture of `crates/hex/tests/fixtures/console/`, then the
// plan's sub-views and the session pages. Paths are what the page is opened at.
const VIEWS: ReadonlyArray<readonly [string, string]> = [
  ["plan", `/r/${PLAN}`],
  ["plan, legacy work-package table", "/r/.agents/plans/plan_legacy_wp.md"],
  ["plan without tables", "/r/.agents/plans/plan_no_tables.md"],
  ["plan, largest fixture", "/r/.agents/plans/plan_largest_real.md"],
  ["plan step", `/r/${PLAN}/step/P1.2`],
  ["plan DAG", `/r/${PLAN}/dag`],
  ["plan threads", `/r/${PLAN}/threads`],
  ["ADR with options", "/r/.agents/adrs/adr_0099_options.md"],
  ["ADR in the wrong home", "/r/.agents/adrs/adr_0098_misplaced_plan.md"],
  ["discussion", "/r/.agents/discussions/tagged.md"],
  ["goal", "/r/.agents/goals/goal.md"],
  ["research", "/r/.agents/research/research_expired.md"],
  ["spec", "/r/.agents/specs/spec_console.md"],
  ["generic record", "/r/docs/generic.md"],
  ["record with raw HTML and directive errors", "/r/hostile/hostile.md"],
  ["session home", "/"],
  ["inbox", "/inbox"],
  ["activity", "/activity"],
];

const SCHEMES = ["light", "dark"] as const;

test.describe("axe on every typed view in both schemes", () => {
  for (const [name, path] of VIEWS) {
    test(`${name} (${path})`, async ({ hex, page }) => {
      test.setTimeout(path.includes("largest") ? 180_000 : 60_000);
      await hex.open(page, path);
      await settle(page, () => document.querySelector("hex-shell")?.getAttribute("data-conn") === "open");
      for (const scheme of SCHEMES) {
        // No transition may still be running when axe reads the colours.
        await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
        const dark = await page.evaluate(() => matchMedia("(prefers-color-scheme: dark)").matches);
        expect(dark ? "dark" : "light", "colour scheme the page renders in").toBe(scheme);
        await expectAxeClean(page, "html");
      }
    });
  }
});

// The Firefox crash reproduces only on the console pages, which the typed-view test above covers.
test("axe passes after settle when the label text arrives late", async ({ page }) => {
  await page.setContent(
    '<main id="main"><section aria-labelledby="h"><h2 id="h"></h2></section></main>' +
      '<script>setTimeout(() => { document.getElementById("h").textContent = "x"; }, 300);</script>',
  );
  await settle(page, () => document.getElementById("h")?.textContent === "x");
  await expectAxeClean(page, "#main");
});
