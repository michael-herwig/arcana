import type { Page } from "@playwright/test";
import { startConsole } from "./harness.ts";
import type { Console } from "./harness.ts";
import { expect, test } from "./fixtures.ts";
import { PARAGRAPH, RECORD_PATH, isJson, peerSend, recordText } from "./wire.ts";
import type { Json } from "./wire.ts";

const PLAN = ".agents/plans/plan_pipelines.md";
const ADR = ".agents/adrs/adr_0099_options.md";
const DISCUSSION = ".agents/discussions/tagged.md";

interface Link {
  readonly url: string;
  readonly anchor: string | null;
  readonly anchorState: string;
  readonly firstHop: string | null;
}

/** One `hex_console_link` call, its structured output read into a `Link`. */
async function linkTo(hex: Console, args: Json): Promise<Link> {
  const { isError, body } = await hex.callTool("hex_console_link", args);
  if (isError || !isJson(body)) throw new Error(`hex_console_link ${JSON.stringify(args)} failed: ${JSON.stringify(body)}`);
  const { url, anchor, anchor_state: anchorState, first_hop_url: firstHop } = body;
  if (typeof url !== "string" || typeof anchorState !== "string") {
    throw new Error(`hex_console_link gave no url or anchor_state: ${JSON.stringify(body)}`);
  }
  return {
    url,
    anchor: typeof anchor === "string" ? anchor : null,
    anchorState,
    firstHop: typeof firstHop === "string" ? firstHop : null,
  };
}

interface Case {
  readonly name: string;
  readonly args: Json;
  /** Origin-relative path the link must have, before its fragment. */
  readonly path: string;
  /** The anchor id the call asks for; absent when the tool resolves it from a quote or there is none. */
  readonly anchor?: string;
  readonly state: "exact" | "from_quote" | "none";
  /** What the opened page must show besides the anchored element. */
  view(page: Page): Promise<void>;
}

const recordView = async (page: Page): Promise<void> => {
  await expect.soft(page.locator("#record")).toBeVisible();
};

const CASES: readonly Case[] = [
  { name: "a heading", args: { record: PLAN, anchor: "parallelization" }, path: `/r/${PLAN}`, anchor: "parallelization", state: "exact", view: recordView },
  { name: "a plan step", args: { record: PLAN, anchor: "step-p1-2" }, path: `/r/${PLAN}`, anchor: "step-p1-2", state: "exact", view: recordView },
  { name: "a pipeline row", args: { record: PLAN, anchor: "pipe-p1" }, path: `/r/${PLAN}`, anchor: "pipe-p1", state: "exact", view: recordView },
  { name: "a contract card", args: { record: ADR, anchor: "c-3022" }, path: `/r/${ADR}`, anchor: "c-3022", state: "exact", view: recordView },
  { name: "a decision option", args: { record: ADR, anchor: "option-2" }, path: `/r/${ADR}`, anchor: "option-2", state: "exact", view: recordView },
  {
    name: "a discussion item from a quote",
    args: { record: DISCUSSION, quote: "Threads live in the margin" },
    path: `/r/${DISCUSSION}`,
    state: "from_quote",
    view: recordView,
  },
  {
    name: "the DAG",
    args: { record: PLAN, view: "dag" },
    path: `/r/${PLAN}/dag`,
    state: "none",
    view: async (page) => {
      await expect.soft(page.locator("main h1")).toContainText("Graph of");
      await expect.soft(page.locator('#plan-graph a[data-id="P1"]')).toBeVisible();
    },
  },
  {
    name: "a step",
    args: { record: PLAN, view: "step", step: "P1.2" },
    path: `/r/${PLAN}/step/P1.2`,
    state: "none",
    view: async (page) => {
      await expect.soft(page.locator("main h1")).toHaveText("Step P1.2");
      await expect.soft(page.locator("#step-card")).toHaveAttribute("ref", "P1.2");
    },
  },
  {
    name: "the inbox",
    args: { view: "inbox" },
    path: "/inbox",
    state: "none",
    view: async (page) => {
      await expect.soft(page.locator("main h1")).toHaveText("Inbox");
    },
  },
];

// Opens the link the tool returns and checks the URL, the anchor in view and the view's own marks.
async function lands(page: Page, hex: Console, link: Case): Promise<void> {
  const got = await linkTo(hex, link.args);
  const anchor = link.anchor ?? got.anchor;
  expect.soft(got.anchorState, `${link.name}: anchor_state`).toBe(link.state);
  if (link.state === "from_quote") expect.soft(anchor, `${link.name}: anchor from the quote`).not.toBeNull();
  const target = `${hex.origin}${link.path}${anchor === null ? "" : `#${anchor}`}`;
  expect.soft(got.url, `${link.name}: url`).toBe(target);
  await page.goto(target);
  expect.soft(page.url(), `${link.name}: where the page landed`).toBe(target);
  await link.view(page);
  if (anchor !== null) await expect.soft(page.locator(`[id="${anchor}"]`), `${link.name}: the anchor in view`).toBeInViewport();
}

test("random ports and every console link land on the right view", async ({ hex, page }) => {
  const other = await startConsole();
  try {
    expect(other.port, "two servers on two ports").not.toBe(hex.port);
    for (const server of [hex, other]) {
      expect(server.instructions, "the base URL in the instructions").toContain(`${server.origin}/`);
      expect(server.instructions, "the link form in the instructions").toContain(`${server.origin}/r/<repo-relative path>#<anchor>`);
      expect(server.instructions, "the tool in the instructions").toContain("hex_console_link");
    }
    expect(hex.instructions, "the other server's base").not.toContain(other.origin);

    // The second server is signed in through its own first-hop link; each cookie carries its port.
    await other.open(page);
    for (const link of [CASES[0], CASES[6]]) if (link !== undefined) await lands(page, other, link);

    await hex.open(page);
    for (const link of CASES) await lands(page, hex, link);

    // A thread to link to: a comment on a record, made as a peer client would.
    hex.editRecord(RECORD_PATH, recordText());
    hex.commit("interactive record");
    await page.goto(`${hex.origin}/r/${RECORD_PATH}`);
    const record = page.locator("#record");
    const rev = await record.getAttribute("data-rev");
    const block = await page.locator("#record p[data-block]").getAttribute("data-block");
    if (rev === null || block === null) throw new Error("the page has no rev or block key");
    const exact = "this paragraph";
    const start = PARAGRAPH.indexOf(exact);
    const [ack] = await peerSend(page, [
      {
        type: "comment.create",
        data: {
          path: RECORD_PATH,
          rev,
          proj_version: 1,
          block,
          exact,
          prefix: PARAGRAPH.slice(0, start),
          suffix: PARAGRAPH.slice(start + exact.length),
          start,
          end: start + exact.length,
          body: "Where does this go?",
        },
      },
    ]);
    expect(ack).toMatchObject({ ok: true, outcome: "applied" });
    // stream.spec owns the thread appearing live; here a reload is enough to learn its id.
    await page.reload();
    await expect(page.locator("#margin hex-thread")).toHaveCount(1);
    const thread = await page.locator("#margin hex-thread").getAttribute("data-thread");
    if (thread === null) throw new Error("the thread has no id");
    const marked = page.locator(`hex-thread[data-thread="${thread}"]`);

    const threads = await linkTo(hex, { record: RECORD_PATH, view: "threads" });
    expect.soft(threads.url, "the threads link").toBe(`${hex.origin}/r/${RECORD_PATH}/threads`);
    await page.goto(threads.url);
    await expect.soft(page.locator("main h1")).toContainText("Comments on");
    await expect.soft(marked, "the thread on the threads page").toBeInViewport();

    // `/t/<thread>` is not a tool view: the console redirects it into the record.
    await page.goto(`${hex.origin}/t/${thread}`);
    await expect
      .poll(() => {
        const at = new URL(page.url());
        return `${at.pathname}${at.hash}`.toLowerCase();
      }, { message: "where /t/<thread> landed" })
      .toBe(`/r/${RECORD_PATH}#thread-${thread}`.toLowerCase());
    await expect(marked, "the thread in its record").toBeInViewport();
  } finally {
    await other.stop();
  }
});

test("S-001: without a cookie the console says where to get a link, and a first-hop token works once", async ({ hex, request }) => {
  const bare = await request.get(`${hex.origin}/`, { headers: { Accept: "text/html" } });
  expect(bare.status(), "a page without the cookie").toBe(401);
  expect(await bare.text()).toContain("hex_console_link");

  const { firstHop } = await linkTo(hex, { record: PLAN, first_hop: true });
  if (firstHop === null) throw new Error("hex_console_link gave no first_hop_url");
  const first = await request.get(firstHop, { maxRedirects: 0 });
  expect(first.status(), "the exchange").toBe(303);
  expect(first.headers()["location"], "where the exchange sends the browser").toBe(`/r/${PLAN}`);
  const again = await request.get(firstHop, { maxRedirects: 0 });
  expect(again.status(), "a token used twice").toBe(401);
  expect(await again.text()).toContain("hex_console_link");
});

test("S-001: a first-hop link lands on its anchor with focus on the heading", async ({ hex, page }) => {
  const { firstHop, url } = await linkTo(hex, { record: PLAN, anchor: "parallelization", first_hop: true });
  if (firstHop === null) throw new Error("hex_console_link gave no first_hop_url");
  // WebKit leaves redirectedFrom() empty on this navigation, so the 303 is read from its own response event.
  const exchange = page.waitForResponse((response) => response.url() === firstHop);
  await page.goto(firstHop);
  expect((await exchange).status(), "the exchange redirect").toBe(303);
  expect(page.url(), "where the redirect landed").toBe(url);
  const heading = page.locator("#parallelization");
  await expect(heading).toBeInViewport();
  await expect(heading).toBeFocused();
});

test("S-001: an anchor that no longer resolves lands on the record with a notice", async ({ hex, page }) => {
  await hex.open(page, `/r/${PLAN}#removed-since-the-link-was-made`);
  await expect(page.locator("#record")).toBeVisible();
  await expect(page.getByText("this item changed since the link was made", { exact: false })).toBeVisible();
});
