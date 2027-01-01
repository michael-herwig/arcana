// First use on a clean machine, in each engine: a session starts the daemon,
// an agent raises a one-way decision, the human pairs a clean browser with no
// terminal step and answers in the browser, and a restart of the daemon, the
// session and the browser profile needs no setup at all.
//
// Everything runs as the product runs it: the session starts the daemon
// itself (HEX_GATE_INVOCATION), so the process ledger never holds a `hex gate`
// command line, and the browser profile is persistent, so the pairing cookie
// and the device key survive the restart. The daemon listens on the port of
// GATE_E2E_PORT, 7741 unless set.
import { execFileSync, spawn } from "node:child_process";
import type { ChildProcess } from "node:child_process";
import { mkdir, mkdtemp, readdir, readFile, writeFile } from "node:fs/promises";
import { basename, join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import type { BrowserContext, Page } from "@playwright/test";
import { expect, test, waitForPort } from "./fixtures.ts";
import type { GateHome, InputRecord, Ledger, Opener, ProcessRecord } from "./fixtures.ts";
import { openPairingPage } from "./pairing-page.ts";

const repoRoot = resolve(import.meta.dirname, "../../../..");
const targetDir = process.env["CARGO_TARGET_DIR"] ?? join(repoRoot, "target");
const hexBin = process.env["HEX_BIN"] ?? join(targetDir, "debug", "hex");
const port = process.env["GATE_E2E_PORT"] ?? "7741";
const origin = `http://hex-gate.localhost:${port}`;

const WAIT_MS = 30_000;
const ALLOWED_VERBS = ["mcp", "queue add", "consent verify"];

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

// ---- the checks the owner's condition names ---------------------------------

/** The browser took at most one input before the paired gate page. */
function expectAtMostOneSetupInput(inputs: readonly InputRecord[]): void {
  expect(inputs.length, `setup inputs: ${JSON.stringify(inputs)}`).toBeLessThanOrEqual(1);
}

/** The words after the program of a started process, `--root <dir>` dropped. */
function verbOf(record: ProcessRecord): string {
  const args = [...record.args];
  if (args[0] === "--root") args.splice(0, 2);
  const [first, second] = args;
  return first === "mcp" ? "mcp" : `${first ?? ""} ${second ?? ""}`.trim();
}

/** No `hex gate` command line was run by hand, and nothing else than the three verbs was started. */
function expectOnlyTheAgentsProcesses(processes: readonly ProcessRecord[]): void {
  const gateCalls = processes.filter((record) => record.args[0] === "gate");
  expect(gateCalls, "hex gate command lines").toEqual([]);
  const verbs = processes.map(verbOf);
  expect(
    verbs.filter((verb) => !ALLOWED_VERBS.includes(verb)),
    "processes outside hex mcp, hex queue add and hex consent verify",
  ).toEqual([]);
}

// ---- processes and files ----------------------------------------------------

/** A started `hex` verb; `code` is its exit status. */
async function hex(ledger: Ledger, home: GateHome, repo: string, args: readonly string[]): Promise<{ code: number | null; out: string }> {
  const full = ["--root", repo, ...args];
  const child = spawn(hexBin, full, {
    cwd: repo,
    env: { PATH: process.env["PATH"] ?? "", ...home.env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  ledger.recordProcess({ command: hexBin, args: full, pid: child.pid });
  let out = "";
  child.stdout.setEncoding("utf8");
  child.stdout.on("data", (chunk: string) => {
    out += chunk;
  });
  child.stderr.resume();
  const code = await new Promise<number | null>((done) => {
    child.once("close", done);
  });
  return { code, out };
}

function git(repo: string, ...args: string[]): string {
  return execFileSync("git", ["-c", "user.name=hex-test", "-c", "user.email=hex@test.invalid", ...args], {
    cwd: repo,
    encoding: "utf8",
    env: { PATH: process.env["PATH"] ?? "", GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null" },
  }).trim();
}

/** The daemon's port in the user's config, so no spec depends on the default. */
async function configurePort(home: GateHome): Promise<void> {
  const dir = join(home.env["XDG_CONFIG_HOME"] ?? "", "hex");
  await mkdir(dir, { mode: 0o700, recursive: true });
  await writeFile(join(dir, "gate.toml"), `port = ${port}\n`, { mode: 0o600 });
}

interface Mcp {
  child: ChildProcess;
  stderr(): string;
  stop(): Promise<void>;
}

/** `hex --root <repo> mcp` in the repository, as a client starts it; the fixture launcher cannot pass the global `--root`. */
function spawnMcp(ledger: Ledger, home: GateHome, opener: Opener, repo: string, env: Record<string, string>): Mcp {
  const args = ["--root", repo, "mcp"];
  const child = spawn(hexBin, args, {
    cwd: repo,
    env: { PATH: process.env["PATH"] ?? "", ...home.env, ...opener.env, ...env },
    stdio: ["pipe", "pipe", "pipe"],
  });
  ledger.recordProcess({ command: hexBin, args, pid: child.pid });
  let stderr = "";
  child.stderr.setEncoding("utf8");
  child.stderr.on("data", (chunk: string) => {
    stderr += chunk;
  });
  child.stdout.resume();
  const exited = (): boolean => child.exitCode !== null || child.signalCode !== null;
  return {
    child,
    stderr: () => stderr,
    async stop() {
      if (exited()) return;
      child.stdin.end();
      child.kill("SIGTERM");
      for (let waited = 0; !exited() && waited < 5000; waited += 25) await sleep(25);
      if (!exited()) child.kill("SIGKILL");
    },
  };
}

interface Session {
  mcp: Mcp;
  repo: string;
  serverId: string;
}

/** A session in a new repository: `hex mcp` started as a client starts it, bound by its first hook call. */
async function startSession(
  ledger: Ledger,
  home: GateHome,
  opener: Opener,
  name: string,
  env: Record<string, string> = {},
): Promise<Session> {
  const repo = await mkdtemp(join(home.root, "repo-"));
  git(repo, "init", "-q", "-b", "main");
  git(repo, "commit", "-q", "--allow-empty", "-m", "init");
  const mcp = spawnMcp(ledger, home, opener, repo, { HEX_GATE_INVOCATION: `${hexBin} gate`, HEX_GATE_POLL_MS: "100", ...env });
  let listening: RegExpExecArray | null = null;
  for (let waited = 0; listening === null && waited < WAIT_MS; waited += 25) {
    listening = /hex console: listening on http:\/\/127\.0\.0\.1:(\d+)/.exec(mcp.stderr());
    if (listening === null) await sleep(25);
  }
  if (listening === null) throw new Error(`hex mcp never listened; saw:\n${mcp.stderr()}`);
  const servers = join(repo, ".git", "hex", "console", "servers");
  let file: string | undefined;
  for (let waited = 0; file === undefined && waited < WAIT_MS; waited += 50) {
    file = (await readdir(servers).catch(() => [])).find((entry) => entry.endsWith(".json"));
    if (file === undefined) await sleep(50);
  }
  if (file === undefined) throw new Error("hex mcp wrote no registration");
  const record: unknown = JSON.parse(await readFile(join(servers, file), "utf8"));
  const secret = isObject(record) ? record["hook_secret"] : undefined;
  if (typeof secret !== "string") throw new Error("the registration has no hook secret");
  const ingested = await fetch(`http://127.0.0.1:${listening[1] ?? ""}/hook/v1/ingest`, {
    method: "POST",
    headers: { "X-Hex-Hook": secret, "Content-Type": "application/json" },
    body: JSON.stringify({ v: 1, event: "SessionStart", session_id: name }),
  });
  expect(ingested.ok).toBe(true);
  const stdin = mcp.child.stdin;
  if (stdin === null) throw new Error("hex mcp has no stdin");
  const send = (frame: object): void => {
    stdin.write(`${JSON.stringify(frame)}\n`);
  };
  send({
    jsonrpc: "2.0",
    id: 1,
    method: "initialize",
    params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "hex-first-use", version: "2.1.337" } },
  });
  send({ jsonrpc: "2.0", method: "notifications/initialized", params: {} });

  // The goal session and queue a decision is raised into.
  const hexDir = join(repo, ".git", "hex");
  await mkdir(join(hexDir, "queue"), { mode: 0o700 });
  await writeFile(
    join(hexDir, "goal-session.json"),
    JSON.stringify({
      v: 1,
      session_id: name,
      goal_file: ".agents/goals/g.md",
      state: "running",
      protected: [],
      base: git(repo, "rev-parse", "HEAD"),
      dod_sha: "0".repeat(64),
      queue: 1,
    }),
    { mode: 0o600 },
  );
  return { mcp, repo, serverId: basename(file, ".json") };
}

/** The agent raises a one-way decision with `hex queue add`; its id. */
async function raise(ledger: Ledger, home: GateHome, session: Session, question: string): Promise<string> {
  const file = join(home.root, `decision-${String(ledger.processes.length)}.json`);
  await writeFile(
    file,
    JSON.stringify({
      raised_by: "meta",
      question,
      options: [
        { key: "a", label: "Publish it", consequence: "The version is public for good." },
        { key: "b", label: "Wait", consequence: "Nothing is published." },
      ],
      recommended: "b",
      rationale: "The version is not reviewed yet.",
      blocks: { paths: ["notes.txt"] },
      acts: ["cargo publish"],
    }),
  );
  const added = await hex(ledger, home, session.repo, ["queue", "add", "--file", file, "--json"]);
  expect(added.code, added.out).toBe(0);
  const body: unknown = JSON.parse(added.out);
  const id = isObject(body) ? body["id"] : undefined;
  if (typeof id !== "string") throw new Error(`queue add named no id: ${added.out}`);
  return id;
}

/** The daemon of this user has written `gate.json`: its pid and its control address are readable. */
async function waitForDaemon(home: GateHome): Promise<void> {
  const file = join(home.env["XDG_RUNTIME_DIR"] ?? "", "hex-gate", "gate.json");
  for (let waited = 0; waited < WAIT_MS; waited += 50) {
    if (await readFile(file).then(() => true, () => false)) return;
    await sleep(50);
  }
  throw new Error("the daemon wrote no gate.json");
}

/** Ends the daemon of this user as a finished test run does: by its pid, never by `hex gate`. */
async function stopDaemon(home: GateHome): Promise<void> {
  let pid: unknown;
  try {
    const file: unknown = JSON.parse(await readFile(join(home.env["XDG_RUNTIME_DIR"] ?? "", "hex-gate", "gate.json"), "utf8"));
    pid = isObject(file) ? file["pid"] : undefined;
  } catch {
    return;
  }
  if (typeof pid !== "number") return;
  try {
    process.kill(pid, "SIGTERM");
  } catch {
    return;
  }
  for (let waited = 0; waited < 5000; waited += 50) {
    try {
      process.kill(pid, 0);
    } catch {
      return;
    }
    await sleep(50);
  }
  process.kill(pid, "SIGKILL");
}

// ---- the browser ------------------------------------------------------------

interface Browser {
  context: BrowserContext;
  page: Page;
}

/**
 * A persistent profile: the cookie and the device key a pairing leaves in it outlive `close`.
 * The page is a new one, never the window the profile opens with: Firefox focuses that window for
 * real on the first mouse press although `document.hasFocus()` is already true, the confirm page
 * takes the window `focus` event for a focus change, disarms mid-click and drops the answer.
 */
async function openProfile(
  type: { launchPersistentContext(dir: string, options: { baseURL: string }): Promise<BrowserContext> },
  profile: string,
): Promise<Browser> {
  const context = await type.launchPersistentContext(profile, { baseURL: origin });
  const page = await context.newPage();
  for (const stale of context.pages()) if (stale !== page) await stale.close();
  return { context, page };
}

/** Closing a profile that failed to start, or one already closed, is no error. */
async function closeProfile(browser: Browser): Promise<void> {
  try {
    await browser.context.close();
  } catch {
    // The context is already gone.
  }
}

interface Row {
  serverId: string;
}

/** The session row of the overview that lists decision `id`, once the gate lists it. */
async function rowWith(page: Page, id: string): Promise<Row> {
  const end = Date.now() + WAIT_MS;
  while (Date.now() < end) {
    const found = await page.evaluate(async (wanted) => {
      const reply = await fetch("/api/v1/sessions", { signal: AbortSignal.timeout(10_000) });
      const body = (await reply.json()) as { sessions?: { server_id: string; decisions?: { id: string }[] }[] };
      return body.sessions?.find((row) => row.decisions?.some((one) => one.id === wanted) === true)?.server_id;
    }, id);
    if (found !== undefined) return { serverId: found };
    await sleep(100);
  }
  throw new Error(`the overview never listed decision ${id}`);
}

/** The human answers `id`: the confirm view, then the Approve button of option b. */
async function approve(page: Page, row: Row, id: string): Promise<void> {
  await page.goto(`/confirm/${row.serverId}/${id}`);
  const approveB = page.locator('button.approve[data-option="b"]');
  await expect(approveB).toBeEnabled({ timeout: WAIT_MS });
  await approveB.click();
  await expect(page.locator("#status")).toHaveText(/^Done\./, { timeout: WAIT_MS });
}

/** `hex consent verify` until it exits 0: the session applies the signed answer after the click. */
async function expectVerified(ledger: Ledger, home: GateHome, session: Session, id: string): Promise<void> {
  const end = Date.now() + WAIT_MS;
  let verified = await hex(ledger, home, session.repo, ["consent", "verify", id, "--decision", id, "--json"]);
  while (verified.code !== 0 && Date.now() < end) {
    await sleep(200);
    verified = await hex(ledger, home, session.repo, ["consent", "verify", id, "--decision", id, "--json"]);
  }
  expect(verified.code, verified.out).toBe(0);
}

async function stopSession(session: Session): Promise<void> {
  const child: ChildProcess = session.mcp.child;
  child.stdin?.end();
  await session.mcp.stop();
}

// ---- the specs --------------------------------------------------------------

test("first use needs at most one setup action, a restart needs none", async ({ playwright, browserName, opener, gateHome, ledger }) => {
  test.setTimeout(180_000);
  await configurePort(gateHome);
  const profile = await mkdtemp(join(gateHome.root, "profile-"));
  let browser = await openProfile(playwright[browserName], profile);
  const sessions: Session[] = [];
  const begin = async (name: string): Promise<Session> => {
    const started = await startSession(ledger, gateHome, opener, name);
    sessions.push(started);
    return started;
  };
  try {
    // First use: a session, a one-way decision, a browser nobody has paired.
    const first = await begin("first-use");
    const firstId = await raise(ledger, gateHome, first, "Publish the first version?");

    // The daemon offers one pairing page; the opened file page pairs the browser by itself.
    await openPairingPage(browser.page, opener, browserName);
    await browser.page.waitForURL((url) => url.pathname === "/" && url.hostname === "hex-gate.localhost");
    expectAtMostOneSetupInput(ledger.inputs);
    expect(ledger.inputs).toEqual([]);

    // The answer is the human's alone: the confirm view and the click on Approve.
    const row = await rowWith(browser.page, firstId);
    const beforeAnswer = ledger.inputs.length;
    await approve(browser.page, row, firstId);
    await expectVerified(ledger, gateHome, first, firstId);
    expect(ledger.inputs.slice(beforeAnswer).map((input) => input.method)).toEqual(["Locator.click"]);
    expectOnlyTheAgentsProcesses(ledger.processes);

    // A restart of the daemon, the session and the browser profile.
    await stopSession(first);
    await stopDaemon(gateHome);
    await browser.context.close();
    browser = await openProfile(playwright[browserName], profile);
    const second = await begin("second-use");
    const secondId = await raise(ledger, gateHome, second, "Publish the second version?");

    // The browser is paired still: no page opens, and the overview loads with no input.
    const inputsBeforeRestart = ledger.inputs.length;
    await waitForPort(Number(port));
    await browser.page.goto("/");
    const secondRow = await rowWith(browser.page, secondId);
    await expect(opener.next(1500)).rejects.toThrow("the opener stub received no path");
    expect(ledger.inputs.length - inputsBeforeRestart).toBe(0);

    await approve(browser.page, secondRow, secondId);
    await expectVerified(ledger, gateHome, second, secondId);
    expect(ledger.inputs.slice(inputsBeforeRestart).map((input) => input.method)).toEqual(["Locator.click"]);
    expectOnlyTheAgentsProcesses(ledger.processes);
  } finally {
    for (const started of sessions) await stopSession(started);
    await closeProfile(browser);
    await stopDaemon(gateHome);
  }
});

test("the setup check fails a manual pairing: two inputs and a hex gate command line", () => {
  const typed: InputRecord[] = [
    { seq: 1, method: "Locator.fill", target: "#code" },
    { seq: 2, method: "Locator.click", target: "button[type=submit]" },
  ];
  expect(() => {
    expectAtMostOneSetupInput(typed);
  }).toThrow();
  expect(() => {
    expectOnlyTheAgentsProcesses([{ command: hexBin, args: ["gate", "pair", "--manual"], pid: 1 }]);
  }).toThrow();
  // The check is no stricter than it says: one input and the three verbs pass.
  expectAtMostOneSetupInput(typed.slice(0, 1));
  expectOnlyTheAgentsProcesses([
    { command: hexBin, args: ["mcp", "--root", "/repo"], pid: 1 },
    { command: hexBin, args: ["--root", "/repo", "queue", "add", "--file", "f"], pid: 2 },
    { command: hexBin, args: ["--root", "/repo", "consent", "verify", "id"], pid: 3 },
  ]);
});

interface Terminal {
  output(): string;
  waitFor(pattern: RegExp): Promise<RegExpExecArray>;
  write(text: string): void;
  stop(): Promise<void>;
}

/**
 * `hex gate <args>` on a pseudo-terminal, as a person types it: `pair --manual`
 * refuses a stdin that is no terminal. The ledger records the `hex gate` command
 * line itself, not the `script` that lends the terminal.
 */
function spawnTerminal(ledger: Ledger, home: GateHome, args: readonly string[]): Terminal {
  const child = spawn("script", ["-qefc", [hexBin, "gate", ...args].join(" "), "/dev/null"], {
    env: { PATH: process.env["PATH"] ?? "", ...home.env },
    stdio: ["pipe", "pipe", "pipe"],
  });
  ledger.recordProcess({ command: hexBin, args: ["gate", ...args], pid: child.pid });
  let output = "";
  child.stdout.setEncoding("utf8");
  child.stdout.on("data", (chunk: string) => {
    output += chunk;
  });
  child.stderr.resume();
  const exited = (): boolean => child.exitCode !== null || child.signalCode !== null;
  return {
    output: () => output,
    async waitFor(pattern) {
      for (let waited = 0; waited < WAIT_MS; waited += 25) {
        const found = pattern.exec(output);
        if (found !== null) return found;
        await sleep(25);
      }
      throw new Error(`hex gate: no ${String(pattern)} on the terminal; saw:\n${output}`);
    },
    write(text) {
      child.stdin.write(text);
    },
    async stop() {
      if (exited()) return;
      child.kill("SIGTERM");
      for (let waited = 0; !exited() && waited < 5000; waited += 25) await sleep(25);
      if (!exited()) child.kill("SIGKILL");
    },
  };
}

test("a pairing forced onto the manual path fails the at-most-one check", async ({ playwright, browserName, opener, gateHome, ledger }) => {
  test.setTimeout(120_000);
  await configurePort(gateHome);
  const profile = await mkdtemp(join(gateHome.root, "profile-"));
  const browser = await openProfile(playwright[browserName], profile);
  let session: Session | undefined;
  let terminal: Terminal | undefined;
  try {
    session = await startSession(ledger, gateHome, opener, "manual");
    await waitForDaemon(gateHome);

    // The person runs `hex gate pair --manual`, types the code it prints and answers y.
    terminal = spawnTerminal(ledger, gateHome, ["pair", "--manual"]);
    const shown = await terminal.waitFor(/pairing code (\S+), valid[\s\S]*?open (\S+) in the browser/);
    await browser.page.goto(shown[2] ?? "");
    await browser.page.locator("#code").fill(shown[1] ?? "");
    await browser.page.locator("button[type=submit]").click();
    await terminal.waitFor(/\[y\/N\]/);
    terminal.write("y\n");
    await browser.page.waitForURL((url) => url.pathname === "/" && url.hostname === "hex-gate.localhost");

    expect(ledger.inputs.map((input) => input.method)).toEqual(["Locator.fill", "Locator.click"]);
    expect(() => {
      expectAtMostOneSetupInput(ledger.inputs);
    }).toThrow();
    expect(() => {
      expectOnlyTheAgentsProcesses(ledger.processes);
    }).toThrow();
  } finally {
    await terminal?.stop();
    if (session !== undefined) await stopSession(session);
    await closeProfile(browser);
    await stopDaemon(gateHome);
  }
});
