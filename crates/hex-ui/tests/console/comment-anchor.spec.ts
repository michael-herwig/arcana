import { expect, test } from "./fixtures.ts";
import { ackOf, idOf, lastSent, select, watch } from "./wire.ts";

const PATH = "docs/anchor.md";
const TEXT = [
  "# Anchors",
  "",
  "- [ ] Task after the box",
  "- [x] Second task",
  "",
  "Line one\nline two with a [link](https://example.com/x) then tail words.",
  "",
].join("\n");

// The server projects the text the page shows: the task box space, soft breaks and the skipped host chip.
for (const [selector, needle] of [
  ["#record ul[data-block]", "Second task"],
  ["#record p[data-block]", "tail words"],
] as const) {
  test(`a comment on "${needle}" is not a false conflict`, async ({ hex, page }) => {
    hex.editRecord(PATH, TEXT);
    hex.commit("anchor record");
    const wire = await watch(page);
    expect((await hex.ingest("SessionStart")).isError).toBe(false);
    await hex.open(page, `/r/${PATH}`);
    await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
    await select(page, selector, needle);
    await page.keyboard.press("c");
    await page.locator("hex-composer:not([data-thread]) textarea").fill("hi");
    await page.keyboard.press("Control+Enter");
    await expect.poll(() => lastSent(wire, "comment.create") !== undefined).toBe(true);
    const sent = lastSent(wire, "comment.create") ?? {};
    await expect.poll(() => ackOf(wire, idOf(sent))).toMatchObject({ ok: true, outcome: "applied" });
  });
}
