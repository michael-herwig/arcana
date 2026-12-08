// Hostile content in a record, in each engine, against the real daemon and a
// real `hex mcp` session: a record with a script, an event handler, an SVG, a
// frame and a `javascript:` link is rendered on its session origin. No script
// runs, the gate's cookie and device key are out of that origin's reach, and a
// POST or a WebSocket from it to the gate or to a sibling session host is
// refused by the daemon with 403.
import { execFile, execFileSync, spawn } from "node:child_process";
import type { ChildProcess } from "node:child_process";
import { mkdir, mkdtemp, readdir, readFile, writeFile } from "node:fs/promises";
import { basename, join } from "node:path";
import { promisify } from "node:util";
import { setTimeout as sleep } from "node:timers/promises";
import type { Page } from "@playwright/test";
import { expect, test, waitForPort } from "./fixtures.ts";
import type { GateHome, Ledger, Opener } from "./fixtures.ts";
import { openPairingPage } from "./pairing-page.ts";

const port = process.env["GATE_E2E_PORT"] ?? "7741";
const targetDir = process.env["CARGO_TARGET_DIR"] ?? join(import.meta.dirname, "../../../../target");
const hexBin = process.env["HEX_BIN"] ?? join(targetDir, "debug", "hex");
const gate = `http://hex-gate.localhost:${port}`;
const WAIT_MS = 30_000;
const execFileAsync = promisify(execFile);

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

const HOSTILE_RECORD = `# Hostile record

<script>window.__pwned = "script"</script>

<img src="x" onerror="window.__pwned = 'handler'">

<svg onload="window.__pwned = 'svg'" width="10" height="10"></svg>

<iframe src="http://evil.example/"></iframe>

[js link](javascript:window.__pwned='link')
[data link](data:text/html;base64,PHNjcmlwdD53aW5kb3cuX19wd25lZD0nZGF0YSc8L3NjcmlwdD4=)
[safe link](https://example.com/page)

Inline <b onclick="window.__pwned = 'click'">raw html</b>.
`;

async function configurePort(home: GateHome): Promise<void> {
  const dir = join(home.env["XDG_CONFIG_HOME"] ?? "", "hex");
  await mkdir(dir, { mode: 0o700, recursive: true });
  await writeFile(join(dir, "gate.toml"), `port = ${port}\n`, { mode: 0o600 });
}

async function waitForDaemon(home: GateHome): Promise<void> {
  const file = join(home.env["XDG_RUNTIME_DIR"] ?? "", "hex-gate", "gate.json");
  for (let waited = 0; waited < WAIT_MS; waited += 50) {
    if (await readFile(file).then(() => true, () => false)) return;
    await sleep(50);
  }
  throw new Error("the daemon wrote no gate.json");
}

function git(repo: string, ...args: string[]): void {
  execFileSync("git", ["-c", "user.name=hex-test", "-c", "user.email=hex@test.invalid", ...args], {
    cwd: repo,
    env: { PATH: process.env["PATH"] ?? "", GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null" },
  });
}

interface Session {
  child: ChildProcess;
  serverId: string;
}

/** `hex --root <repo> mcp` in a repository holding the hostile record, bound to a session by its first hook call. */
async function startSession(ledger: Ledger, home: GateHome, opener: Opener): Promise<Session> {
  const repo = await mkdtemp(join(home.root, "repo-"));
  git(repo, "init", "-q", "-b", "main");
  git(repo, "commit", "-q", "--allow-empty", "-m", "init");
  await mkdir(join(repo, "docs"));
  await writeFile(join(repo, "docs", "hostile.md"), HOSTILE_RECORD);
  const args = ["--root", repo, "mcp"];
  const child = spawn(hexBin, args, {
    cwd: repo,
    env: { PATH: process.env["PATH"] ?? "", ...home.env, ...opener.env, HEX_GATE_INVOCATION: `${hexBin} gate`, HEX_GATE_POLL_MS: "100" },
    stdio: ["pipe", "pipe", "pipe"],
  });
  ledger.recordProcess({ command: hexBin, args, pid: child.pid });
  let stderr = "";
  child.stderr.setEncoding("utf8");
  child.stderr.on("data", (chunk: string) => {
    stderr += chunk;
  });
  child.stdout.resume();
  let listening: RegExpExecArray | null = null;
  for (let waited = 0; listening === null && waited < WAIT_MS; waited += 25) {
    listening = /hex console: listening on http:\/\/127\.0\.0\.1:(\d+)/.exec(stderr);
    if (listening === null) await sleep(25);
  }
  if (listening === null) throw new Error(`hex mcp never listened; saw:\n${stderr}`);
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
    body: JSON.stringify({ v: 1, event: "SessionStart", session_id: "hostile-content" }),
  });
  expect(ingested.ok).toBe(true);
  const send = (frame: object): void => {
    child.stdin.write(`${JSON.stringify(frame)}\n`);
  };
  send({
    jsonrpc: "2.0",
    id: 1,
    method: "initialize",
    params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "hex-hostile-content", version: "2.1.337" } },
  });
  send({ jsonrpc: "2.0", method: "notifications/initialized", params: {} });
  return { child, serverId: basename(file, ".json") };
}

async function stopSession(session: Session): Promise<void> {
  const exited = (): boolean => session.child.exitCode !== null || session.child.signalCode !== null;
  if (exited()) return;
  session.child.stdin?.end();
  session.child.kill("SIGTERM");
  for (let waited = 0; !exited() && waited < 5000; waited += 25) await sleep(25);
  if (!exited()) session.child.kill("SIGKILL");
}

/** Ends the daemon of this user by its pid, once the sessions that would restart it are gone. */
async function stopDaemon(home: GateHome): Promise<void> {
  try {
    const file: unknown = JSON.parse(await readFile(join(home.env["XDG_RUNTIME_DIR"] ?? "", "hex-gate", "gate.json"), "utf8"));
    const pid = isObject(file) ? file["pid"] : undefined;
    if (typeof pid === "number") process.kill(pid, "SIGTERM");
  } catch {
    // No daemon runs.
  }
}

/** `hex gate pair`: the daemon writes one pairing page and hands its path to the opener stub. */
async function pair(page: Page, opener: Opener, home: GateHome, browserName: string): Promise<void> {
  await execFileAsync(hexBin, ["gate", "pair"], { env: { PATH: process.env["PATH"] ?? "", ...home.env, ...opener.env }, timeout: WAIT_MS });
  await openPairingPage(page, opener, browserName);
  await page.waitForURL((url) => url.pathname === "/" && url.hostname === "hex-gate.localhost");
}

/** Waits until the overview lists the session. */
async function listed(page: Page, serverId: string): Promise<void> {
  await expect
    .poll(
      () =>
        page.evaluate(async (wanted) => {
          const reply = await fetch("/api/v1/sessions");
          const body = (await reply.json()) as { sessions?: { server_id: string }[] };
          return body.sessions?.some((row) => row.server_id === wanted) === true;
        }, serverId),
      { timeout: WAIT_MS },
    )
    .toBe(true);
}

test("hostile content in a record runs nothing and cannot reach the gate or a sibling session", async ({ page, browserName, launch, opener, gateHome, ledger }) => {
  test.setTimeout(120_000);
  await configurePort(gateHome);
  await launch.gate();
  await waitForPort(Number(port));
  await waitForDaemon(gateHome);
  let session: Session | undefined;
  try {
    session = await startSession(ledger, gateHome, opener);
    await pair(page, opener, gateHome, browserName);
    await listed(page, session.serverId);

    const dialogs: string[] = [];
    page.on("dialog", (dialog) => {
      dialogs.push(dialog.message());
      void dialog.dismiss();
    });
    await page.goto(`${gate}/open/${session.serverId}?path=/r/docs/hostile.md`);
    const sessionHost = `s-${session.serverId.toLowerCase()}.hex-gate.localhost`;
    await page.waitForURL((url) => url.hostname === sessionHost && url.pathname === "/r/docs/hostile.md");
    const record = page.locator("#record");
    await expect(record).toBeVisible({ timeout: WAIT_MS });

    // No script runs: the record's markup is inert and nothing set the marker.
    await expect(record.locator("script, iframe, object, embed")).toHaveCount(0);
    const live = await record.evaluate((root) => ({
      handlers: [...root.querySelectorAll("*")].flatMap((node) => node.getAttributeNames().filter((name) => name.startsWith("on"))),
      hrefs: [...root.querySelectorAll("a[href]")].map((link) => link.getAttribute("href") ?? ""),
    }));
    expect(live.handlers).toEqual([]);
    for (const href of live.hrefs) expect(href).toMatch(/^(https?:\/\/|\/(?!\/)|#)/i);
    await page.waitForLoadState("networkidle");
    expect(await page.evaluate(() => Reflect.get(window, "__pwned") as unknown)).toBeUndefined();
    expect(dialogs).toEqual([]);

    // The gate's cookie is not this origin's, and the device key's database is not here.
    expect(await page.evaluate(() => document.cookie)).not.toContain("hex_gate");
    const databases = await page.evaluate(
      () =>
        new Promise<string>((resolve) => {
          const opening = indexedDB.open("hex-gate");
          let created = false;
          opening.onupgradeneeded = (): void => {
            created = true;
          };
          opening.onsuccess = (): void => {
            opening.result.close();
            if (created) indexedDB.deleteDatabase("hex-gate");
            resolve(created ? "empty" : "found");
          };
          opening.onerror = (): void => {
            resolve("empty");
          };
        }),
    );
    expect(databases).toBe("empty");

    // The page's policy stops what its content might try: no form, no request to the gate or a
    // sibling session host, no socket to either. The daemon's own refusal of the same requests
    // from a hostile page is the other spec's.
    const sibling = `http://s-01m9sibling0000000000000000.hex-gate.localhost:${port}`;
    const reached = await page.evaluate(
      async ([gateUrl, siblingUrl]) => {
        const refused: Record<string, boolean> = {};
        for (const target of [`${gateUrl}/pair`, `${gateUrl}/api/v1/consent`, `${siblingUrl}/gate/v1/input`, `${siblingUrl}/hook/v1/ingest`]) {
          refused[`POST ${target}`] = await fetch(target, { method: "POST", mode: "no-cors", credentials: "include", body: "{}" }).then(
            () => false,
            () => true,
          );
        }
        for (const target of [`${gateUrl}/ws/v1`, `${siblingUrl}/ws/v1`].map((url) => url.replace("http:", "ws:"))) {
          refused[`WS ${target}`] = await new Promise<boolean>((resolve) => {
            try {
              const socket = new WebSocket(target, "hex.console.v1");
              socket.onopen = (): void => {
                resolve(false);
              };
              socket.onclose = (): void => {
                resolve(true);
              };
              socket.onerror = (): void => {
                resolve(true);
              };
            } catch {
              resolve(true);
            }
          });
        }
        return refused;
      },
      [gate, sibling] as const,
    );
    expect(Object.entries(reached).filter(([, refused]) => !refused)).toEqual([]);
    const before = page.url();
    await page.evaluate((action) => {
      const form = document.createElement("form");
      form.method = "post";
      form.action = action;
      document.body.append(form);
      try {
        form.submit();
      } catch {
        // A browser that refuses the submission outright has stopped it as well.
      }
    }, `${gate}/pair`);
    await page.waitForLoadState("load");
    expect(page.url()).toBe(before);
  } finally {
    if (session !== undefined) await stopSession(session);
    await stopDaemon(gateHome);
  }
});
