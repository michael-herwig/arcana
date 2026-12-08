// The confirm view in each engine: what the daemon refuses to show, what leads
// the page, the box the agent's words sit in, the focus and arming rules of
// the controls, and which clicks count.
//
// The page server must serve a confirm view of a subject chosen here. Its
// contract, with `HEX_GATE_PAGES_SUBJECTS=<dir>` set: every `<id>.json` in
// the directory is the `question.json` of a decision `<id>` of one registered
// session `srv-confirm`, in state `assumed`; a request carrying the cookie
// `hex_gate=paired` is a paired browser; `GET /confirm/srv-confirm/<id>` is
// answered by the real consent module. The spec never lets the daemon see a
// click: it answers the challenge and the consent routes itself and counts
// what the page sent, so it checks the page's rules and not the daemon's
// (`consent_click.rs` checks those).
import { spawn } from "node:child_process";
import type { ChildProcess } from "node:child_process";
import { once } from "node:events";
import { mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import type { Page } from "@playwright/test";
import { expect, test as base, waitForPort } from "./fixtures.ts";

const SESSION = "srv-confirm";
const ARM_MS = 1000;
const BASE_ID = "d01J8K5M3N7P9Q2R4S6T8V0W1X";
const AGENT_BOX_LABEL = "Written by the agent, not verified";

const repoRoot = resolve(import.meta.dirname, "../../../..");
const targetDir = process.env["CARGO_TARGET_DIR"] ?? join(repoRoot, "target");

type Record = { [key: string]: unknown };

/** A valid `question.json`; `edit` changes the record before it is written. */
function question(id: string, edit: (record: Record) => void = () => undefined): string {
  const record: Record = {
    schema_version: 1,
    id,
    kind: "decision",
    artifact: null,
    goal: ".agents/goals/goal.md",
    raised_by: "meta",
    branch: "feature/confirm-branch",
    worktree: "/work/confirm-tree",
    created: "2027-01-15T08:00:00Z",
    expires_at: "2027-01-22T08:00:00Z",
    question: "QTEXT-7f3a: drop the legacy table?",
    options: [
      { key: "a", label: "LABEL-a-4d2e drop it", consequence: "CONSEQ-a-1 gone for good" },
      { key: "b", label: "LABEL-b-9c01 keep it", consequence: "CONSEQ-b-2 stays" },
    ],
    recommended: "b",
    rationale: "RATIONALE-91bc the table is unused",
    blocks: { steps: ["plan/s1"], tracks: [], paths: [], symbols: [] },
    acts: [],
    supersedes: null,
    caused_by: null,
    class: "one_way",
    class_reasons: ["door.data_loss"],
    doors_sha: null,
  };
  edit(record);
  return JSON.stringify(record);
}

let counter = 0;
const nextId = (): string => `${BASE_ID}${"123456789ABCDEFGHJKMNPQRSTVWXYZ"[counter++ % 31] ?? "1"}`;

interface Confirm {
  /** The decision id of a subject the page server now serves. */
  subject(edit?: (record: Record) => void): Promise<string>;
  /** A started server's address, after the first subject. */
  open(page: Page, id: string): Promise<number>;
  /** The consent posts the page sent, and how many challenges it asked for. */
  posts: { consent: number; challenge: number };
}

const test = base.extend<{ confirm: Confirm }>({
  confirm: async ({ gateHome, ledger, baseURL, context }, use) => {
    const dir = join(gateHome.root, "subjects");
    await mkdir(dir);
    let server: ChildProcess | undefined;
    const posts = { consent: 0, challenge: 0 };
    const start = async (): Promise<void> => {
      if (server !== undefined) return;
      const port = new URL(baseURL ?? "http://hex-gate.localhost:7741").port;
      const binary = process.env["HEX_GATE_PAGES_BIN"] ?? join(targetDir, "debug", "examples", "gate_pages");
      const child = spawn(binary, [port], {
        env: { PATH: process.env["PATH"] ?? "", ...gateHome.env, HEX_GATE_PAGES_SUBJECTS: dir },
        stdio: ["ignore", "ignore", "pipe"],
      });
      ledger.recordProcess({ command: binary, args: [port], pid: child.pid });
      let stderr = "";
      child.stderr.setEncoding("utf8");
      child.stderr.on("data", (chunk: string) => {
        stderr += chunk;
      });
      server = child;
      for (let waited = 0; !/pages: listening on /.test(stderr); waited += 25) {
        if (child.exitCode !== null || waited > 15_000) throw new Error(`the page server did not start:\n${stderr}`);
        await sleep(25);
      }
      await waitForPort(Number(port));
    };
    await context.addCookies([{ name: "hex_gate", value: "paired", domain: "hex-gate.localhost", path: "/" }]);
    await use({
      posts,
      async subject(edit) {
        const id = nextId();
        await writeFile(join(dir, `${id}.json`), question(id, edit));
        await start();
        return id;
      },
      async open(page, id) {
        const response = await page.goto(`/confirm/${SESSION}/${id}`);
        return response?.status() ?? 0;
      },
    });
    // Every test binds the same port: the next one starts only after this process has exited.
    if (server !== undefined && server.exitCode === null) {
      const exited = once(server, "exit");
      server.kill("SIGTERM");
      const gone = await Promise.race([exited.then(() => true), sleep(5000).then(() => false)]);
      if (!gone) {
        server.kill("SIGKILL");
        await exited;
      }
    }
  },
});

/** Answers the challenge and consent routes and counts the calls. */
async function stubDaemon(page: Page, posts: { consent: number; challenge: number }, delayMs = 0): Promise<void> {
  await page.route("**/api/v1/challenge", async (route) => {
    posts.challenge += 1;
    await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ nonce: "test-challenge" }) });
  });
  await page.route("**/api/v1/consent", async (route) => {
    posts.consent += 1;
    if (delayMs > 0) await sleep(delayMs);
    await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ outcome: "applied" }) });
  });
}

/** Puts a device key where the page looks for it, as pairing would have. */
async function seedKey(page: Page): Promise<void> {
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        void crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, false, ["sign", "verify"]).then((pair) => {
          const opening = indexedDB.open("hex-gate", 1);
          opening.onupgradeneeded = (): void => {
            opening.result.createObjectStore("keys");
          };
          opening.onerror = (): void => {
            reject(opening.error ?? new Error("indexedDB"));
          };
          opening.onsuccess = (): void => {
            const db = opening.result;
            const transaction = db.transaction("keys", "readwrite");
            transaction.objectStore("keys").put(pair, "device");
            transaction.oncomplete = (): void => {
              db.close();
              resolve();
            };
            transaction.onerror = (): void => {
              reject(transaction.error ?? new Error("indexedDB"));
            };
          };
        });
      }),
  );
}

const approve = (page: Page): ReturnType<Page["locator"]> => page.locator("button.approve").first();

/** Waits for the page to arm: the first Approve is enabled. */
async function armed(page: Page): Promise<void> {
  await expect(approve(page)).toBeEnabled({ timeout: 10_000 });
}

/** Moves the pointer over `target`, then presses and releases on it, trusted. */
async function click(page: Page, target: ReturnType<Page["locator"]>): Promise<void> {
  await target.click();
}

/** How long from `trigger` until Approve, disabled by it, enabled again, in the page's own clock. */
async function armDelay(page: Page, trigger: () => Promise<void>): Promise<number> {
  await page.evaluate(() => {
    const button = document.querySelector<HTMLButtonElement>("button.approve");
    (window as unknown as { __armed: Promise<number> }).__armed = new Promise<number>((resolve) => {
      const started = performance.now();
      let disarmed = false;
      const watch = setInterval(() => {
        if (button?.disabled === true) disarmed = true;
        if (disarmed && button !== null && !button.disabled) {
          clearInterval(watch);
          resolve(performance.now() - started);
        }
      }, 5);
    });
  });
  await trigger();
  await expect(approve(page)).toBeDisabled();
  return page.evaluate(() => (window as unknown as { __armed: Promise<number> }).__armed);
}

// ---- what the page refuses to show ------------------------------------------

/** Option `index` of a record, which the writer of the record guarantees exists. */
function option(record: Record, index: number): Record {
  const found = (record["options"] as Record[])[index];
  if (found === undefined) throw new Error(`no option ${String(index)}`);
  return found;
}

const REFUSED: [string, (record: Record) => void][] = [
  ["a question over its bound", (record) => (record["question"] = "Q".repeat(2001))],
  ["a rationale over its bound", (record) => (record["rationale"] = "R".repeat(2001))],
  ["an option label over its bound", (record) => (option(record, 0)["label"] = "L".repeat(201))],
  ["an option consequence over its bound", (record) => (option(record, 0)["consequence"] = "C".repeat(501))],
  ["a bidi override", (record) => (record["question"] = "ship \u202Etable\u202C it")],
  ["a bidi isolate", (record) => (record["rationale"] = "fine \u2066hidden\u2069 text")],
  ["a zero-width space", (record) => (option(record, 1)["label"] = "keep\u200B it")],
  ["a C0 control", (record) => (record["question"] = "drop\u0007 it")],
  ["a C1 control", (record) => (record["question"] = "drop\u0085 it")],
];

for (const [name, edit] of REFUSED) {
  test(`a subject with ${name} is refused: no text, no control, no nonce`, async ({ page, confirm }) => {
    const id = await confirm.subject(edit);
    const status = await confirm.open(page, id);
    expect(status).toBeGreaterThanOrEqual(400);
    expect(status).toBeLessThan(500);
    await expect(page.locator("meta[name=hex-display-nonce]")).toHaveCount(0);
    await expect(page.locator("button.approve")).toHaveCount(0);
    await expect(page.locator("#agent")).toHaveCount(0);
    const text = await page.locator("body").innerText();
    for (const word of ["QTEXT", "RATIONALE", "LABEL", "CONSEQ", "QQQQ", "RRRR", "LLLL", "CCCC", "hidden", "table"]) {
      expect(text).not.toContain(word);
    }
  });
}

test("a subject at its bounds is shown whole", async ({ page, confirm }) => {
  const id = await confirm.subject((record) => {
    record["question"] = `Q${"q".repeat(1999)}`;
    record["rationale"] = `R${"r".repeat(1999)}`;
    option(record, 0)["label"] = `L${"l".repeat(199)}`;
    option(record, 0)["consequence"] = `C${"c".repeat(499)}`;
  });
  expect(await confirm.open(page, id)).toBe(200);
  await expect(page.locator("#question")).toHaveText(`Q${"q".repeat(1999)}`);
  await expect(page.locator("#rationale")).toHaveText(`R${"r".repeat(1999)}`);
  await expect(page.locator("meta[name=hex-display-nonce]")).toHaveCount(1);
});

// ---- what leads, and the box ---------------------------------------------------

test("spine facts lead the page, the agent's words sit in one labelled box, and nothing in the facts is the agent's", async ({ page, confirm }) => {
  const id = await confirm.subject((record) => {
    record["question"] = "QTEXT-7f3a <img src=x onerror=alert(1)> & https://evil.example/x [steal](https://evil.example/y)";
  });
  expect(await confirm.open(page, id)).toBe(200);

  const facts = page.locator("#facts");
  const agent = page.locator("#agent");
  await expect(facts).toContainText("one_way");
  await expect(facts).toContainText("door.data_loss");
  await expect(facts).toContainText("plan/s1");
  await expect(facts).toContainText("feature/confirm-branch");
  await expect(facts).toContainText(SESSION);
  for (const word of ["QTEXT", "RATIONALE", "LABEL", "CONSEQ"]) await expect(facts).not.toContainText(word);

  const order = await page.evaluate(() => {
    const first = document.querySelector("#facts");
    const second = document.querySelector("#agent");
    if (first === null || second === null) return 0;
    return first.compareDocumentPosition(second);
  });
  expect(order & 4, "the facts come before the agent box").toBe(4);

  await expect(page.getByText(AGENT_BOX_LABEL)).toHaveCount(1);
  await expect(agent).toContainText(AGENT_BOX_LABEL);
  for (const word of ["QTEXT-7f3a", "RATIONALE-91bc", "LABEL-a-4d2e", "CONSEQ-a-1", "LABEL-b-9c01", "CONSEQ-b-2"]) {
    await expect(agent).toContainText(word);
  }
  // Escaped: the markup is text, a link is text, and no image was made.
  await expect(agent).toContainText("<img src=x onerror=alert(1)>");
  await expect(agent.locator("img, a, script, iframe")).toHaveCount(0);
  await expect(page.locator("img")).toHaveCount(0);
  await expect(agent).toContainText("https://evil.example/x");
});

test("the page loads nothing from anywhere else and says it must not be framed or cached", async ({ page, confirm }) => {
  const id = await confirm.subject();
  const foreign: string[] = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.hostname !== "hex-gate.localhost" && !url.protocol.startsWith("data")) foreign.push(request.url());
  });
  const response = await page.goto(`/confirm/${SESSION}/${id}`);
  const headers = response?.headers() ?? {};
  expect(headers["content-security-policy"]).toContain("default-src 'none'");
  expect(headers["content-security-policy"]).toContain("frame-ancestors 'none'");
  expect(headers["x-frame-options"]).toBe("DENY");
  expect(headers["referrer-policy"]).toBe("no-referrer");
  expect(headers["cache-control"]).toContain("no-store");
  expect(foreign).toEqual([]);
});

// ---- focus ----------------------------------------------------------------------

test("nothing is focused at load, Deny is first and as large as Approve, and Enter does nothing until a control has focus", async ({ page, confirm }) => {
  await stubDaemon(page, confirm.posts);
  const id = await confirm.subject();
  expect(await confirm.open(page, id)).toBe(200);

  expect(await page.evaluate(() => document.activeElement === document.body || document.activeElement === null)).toBe(true);
  const deny = page.locator("#deny");
  const first = approve(page);
  const [a, b] = [await deny.boundingBox(), await first.boundingBox()];
  expect(a?.height).toBe(b?.height);
  expect(await deny.evaluate((node) => getComputedStyle(node).fontSize)).toBe(await first.evaluate((node) => getComputedStyle(node).fontSize));

  await armed(page);
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  expect(confirm.posts.consent).toBe(0);

  await page.keyboard.press("Tab");
  await expect(deny).toBeFocused();
});

// ---- arming -----------------------------------------------------------------------

test("Approve is disabled at load and arms after a second", async ({ page, confirm }) => {
  const id = await confirm.subject();
  const delay = await armDelayOnLoad(page, confirm, id);
  expect(delay).toBeGreaterThanOrEqual(ARM_MS - 50);
});

async function armDelayOnLoad(page: Page, confirm: Confirm, id: string): Promise<number> {
  await page.addInitScript(() => {
    (window as unknown as { __loaded: number }).__loaded = performance.now();
  });
  expect(await confirm.open(page, id)).toBe(200);
  await expect(approve(page)).toBeDisabled();
  await armed(page);
  return page.evaluate(() => performance.now() - (window as unknown as { __loaded: number }).__loaded);
}

const RESTARTS: [string, (page: Page) => Promise<void>][] = [
  ["a blur", (page) => page.evaluate(() => void window.dispatchEvent(new Event("blur")))],
  ["a visibility change", (page) => page.evaluate(() => void document.dispatchEvent(new Event("visibilitychange")))],
  ["a resize", (page) => page.setViewportSize({ width: 777, height: 555 })],
  ["a fullscreen change", (page) => page.evaluate(() => void document.dispatchEvent(new Event("fullscreenchange")))],
  [
    "a restore from the back-forward cache",
    (page) => page.evaluate(() => void window.dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true }))),
  ],
];

for (const [name, trigger] of RESTARTS) {
  test(`${name} disarms Approve and it arms again after a full second`, async ({ page, confirm }) => {
    const id = await confirm.subject();
    expect(await confirm.open(page, id)).toBe(200);
    await armed(page);
    const delay = await armDelay(page, () => trigger(page));
    expect(delay).toBeGreaterThanOrEqual(ARM_MS - 50);
  });
}

// ---- which clicks count -------------------------------------------------------------

test("a trusted click after arming, with the pointer moved, is the one that counts", async ({ page, confirm }) => {
  await stubDaemon(page, confirm.posts);
  const id = await confirm.subject();
  expect(await confirm.open(page, id)).toBe(200);
  await seedKey(page);
  await armed(page);
  await click(page, approve(page));
  await expect.poll(() => confirm.posts.consent).toBe(1);
  expect(confirm.posts.challenge).toBe(1);
  await expect(page.locator("#status")).toContainText("Done");
  await expect(approve(page)).toBeDisabled();
});

test("a scripted click() does not count", async ({ page, confirm }) => {
  await stubDaemon(page, confirm.posts);
  const id = await confirm.subject();
  expect(await confirm.open(page, id)).toBe(200);
  await seedKey(page);
  await armed(page);
  await page.evaluate(() => {
    document.querySelector<HTMLButtonElement>("button.approve")?.click();
  });
  await page.evaluate(() => {
    document.querySelector<HTMLButtonElement>("button.approve")?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
  await sleep(300);
  expect(confirm.posts.consent).toBe(0);
  expect(confirm.posts.challenge).toBe(0);
});

test("a click with no pointer movement after arming does not count", async ({ page, confirm }) => {
  await stubDaemon(page, confirm.posts);
  const id = await confirm.subject();
  expect(await confirm.open(page, id)).toBe(200);
  await seedKey(page);
  const box = await approve(page).boundingBox();
  if (box === null) throw new Error("no box for Approve");
  // The pointer arrives before the page arms; after it arms, only press and release.
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await armed(page);
  await page.mouse.down();
  await page.mouse.up();
  await sleep(300);
  expect(confirm.posts.consent).toBe(0);
});

test("a press before arming does not count, though the pointer moved and released after", async ({ page, confirm }) => {
  await stubDaemon(page, confirm.posts);
  const id = await confirm.subject();
  expect(await confirm.open(page, id)).toBe(200);
  await seedKey(page);
  const box = await approve(page).boundingBox();
  if (box === null) throw new Error("no box for Approve");
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await armed(page);
  await page.mouse.move(box.x + box.width / 2 + 1, box.y + box.height / 2 + 1);
  await page.mouse.up();
  await sleep(300);
  expect(confirm.posts.consent).toBe(0);
});

test("a DOM node the page's script did not add disarms Approve for good", async ({ page, confirm }) => {
  await stubDaemon(page, confirm.posts);
  const id = await confirm.subject();
  expect(await confirm.open(page, id)).toBe(200);
  await seedKey(page);
  await armed(page);
  await page.evaluate(() => {
    const node = document.createElement("div");
    node.textContent = "injected";
    document.body.append(node);
  });
  await expect(approve(page)).toBeDisabled();
  await expect(page.locator("#status")).toContainText("changed");
  // Not even a second of quiet arms it again.
  await sleep(ARM_MS + 400);
  await expect(approve(page)).toBeDisabled();
  expect(confirm.posts.consent).toBe(0);
});

test("a back-forward restore does not count a click made before it arms again", async ({ page, confirm }) => {
  await stubDaemon(page, confirm.posts);
  const id = await confirm.subject();
  expect(await confirm.open(page, id)).toBe(200);
  await seedKey(page);
  await armed(page);
  await page.evaluate(() => void window.dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true })));
  await expect(approve(page)).toBeDisabled();
  await approve(page).click({ force: true, timeout: 500 }).catch(() => undefined);
  await sleep(200);
  expect(confirm.posts.consent).toBe(0);
});

test("a second activation while the answer is on its way is not a second answer", async ({ page, confirm }) => {
  await stubDaemon(page, confirm.posts, 800);
  const id = await confirm.subject();
  expect(await confirm.open(page, id)).toBe(200);
  await seedKey(page);
  await armed(page);
  const target = approve(page);
  await target.click();
  await target.click({ force: true, timeout: 500 }).catch(() => undefined);
  await page.keyboard.press("Enter");
  await expect(page.locator("#status")).toContainText("Done", { timeout: 10_000 });
  expect(confirm.posts.consent).toBe(1);
  expect(confirm.posts.challenge).toBe(1);
});

test("Deny sends nothing and leaves the question open", async ({ page, confirm }) => {
  await stubDaemon(page, confirm.posts);
  const id = await confirm.subject();
  expect(await confirm.open(page, id)).toBe(200);
  await armed(page);
  await page.locator("#deny").click();
  await expect(page.locator("#status")).toContainText("Nothing was sent");
  await page.keyboard.press("Escape");
  await sleep(200);
  expect(confirm.posts.consent).toBe(0);
  expect(confirm.posts.challenge).toBe(0);
});
