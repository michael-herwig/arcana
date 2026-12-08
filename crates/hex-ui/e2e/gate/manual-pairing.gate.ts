// The browser half of `hex gate pair --manual`, in each engine, against the
// real daemon: the code is typed into the pairing page, the terminal asks
// `[y/N]`, `y` pairs the browser and `N` refuses it. The terminal is a
// pseudo-terminal, because the command refuses a stdin that is no terminal.
import { spawn } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import type { Page } from "@playwright/test";
import { expect, test, waitForPort } from "./fixtures.ts";
import type { GateHome, Ledger } from "./fixtures.ts";

const hexBin = process.env["HEX_BIN"] ?? join(process.env["CARGO_TARGET_DIR"] ?? join(import.meta.dirname, "../../../../target"), "debug", "hex");
const port = process.env["GATE_E2E_PORT"] ?? "7741";
const WAIT_MS = 30_000;

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

/** The daemon's port in the user's config, so no spec depends on the default. */
async function configurePort(home: GateHome): Promise<void> {
  const dir = join(home.env["XDG_CONFIG_HOME"] ?? "", "hex");
  await mkdir(dir, { mode: 0o700, recursive: true });
  await writeFile(join(dir, "gate.toml"), `port = ${port}\n`, { mode: 0o600 });
}

/** The daemon has written `gate.json`: the commands that talk to it can read its state. */
async function waitForDaemon(home: GateHome): Promise<void> {
  const file = join(home.env["XDG_RUNTIME_DIR"] ?? "", "hex-gate", "gate.json");
  for (let waited = 0; waited < WAIT_MS; waited += 50) {
    if (await readFile(file).then(() => true, () => false)) return;
    await sleep(50);
  }
  throw new Error("the daemon wrote no gate.json");
}

/** How many browsers the daemon has paired. */
async function pairedCount(home: GateHome): Promise<number> {
  try {
    const file: unknown = JSON.parse(await readFile(join(home.env["XDG_STATE_HOME"] ?? "", "hex-gate", "pairings.json"), "utf8"));
    return isObject(file) && Array.isArray(file["pairings"]) ? file["pairings"].length : 0;
  } catch {
    return 0;
  }
}

interface Terminal {
  waitFor(pattern: RegExp): Promise<RegExpExecArray>;
  write(text: string): void;
  exitCode(): Promise<number | null>;
  stop(): Promise<void>;
}

/** `hex gate <args>` on a pseudo-terminal, as a person types it. */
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
  const closed = new Promise<number | null>((done) => {
    child.once("close", done);
  });
  return {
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
    exitCode: () => closed,
    async stop() {
      if (exited()) return;
      child.kill("SIGTERM");
      for (let waited = 0; !exited() && waited < 5000; waited += 25) await sleep(25);
      if (!exited()) child.kill("SIGKILL");
    },
  };
}

/** The pairing page the terminal named, with the code it printed. */
async function typeCode(page: Page, terminal: Terminal, code?: string): Promise<string> {
  const shown = await terminal.waitFor(/pairing code (\S+), valid[\s\S]*?open (\S+) in the browser/);
  const printed = shown[1] ?? "";
  await page.goto(shown[2] ?? "");
  await page.locator("#code").fill(code ?? printed);
  await page.locator("button[type=submit]").click();
  return printed;
}

const gateCookies = async (page: Page): Promise<number> =>
  (await page.context().cookies()).filter((cookie) => cookie.name === "hex_gate").length;

test("a code typed in the browser and y at the terminal pair the browser", async ({ page, launch, gateHome, ledger }) => {
  test.setTimeout(90_000);
  await configurePort(gateHome);
  await launch.gate();
  await waitForPort(Number(port));
  await waitForDaemon(gateHome);
  const terminal = spawnTerminal(ledger, gateHome, ["pair", "--manual"]);
  try {
    await typeCode(page, terminal);
    // The terminal asks about this browser by its user agent and address.
    await terminal.waitFor(/Pair browser ".+" on http:\/\/\S+\? \[y\/N\]/);
    expect(await pairedCount(gateHome)).toBe(0);
    terminal.write("y\n");
    await page.waitForURL((url) => url.pathname === "/" && url.hostname === "hex-gate.localhost");
    expect(await terminal.exitCode()).toBe(0);
    expect(await pairedCount(gateHome)).toBe(1);
    expect(await gateCookies(page)).toBe(1);
  } finally {
    await terminal.stop();
  }
});

test("n at the terminal refuses the browser and burns the code", async ({ page, launch, gateHome, ledger }) => {
  test.setTimeout(90_000);
  await configurePort(gateHome);
  await launch.gate();
  await waitForPort(Number(port));
  await waitForDaemon(gateHome);
  const terminal = spawnTerminal(ledger, gateHome, ["pair", "--manual"]);
  try {
    await typeCode(page, terminal);
    await terminal.waitFor(/\[y\/N\]/);
    terminal.write("n\n");
    await expect(page.locator("#status")).toHaveText("The pairing was refused at the terminal.", { timeout: WAIT_MS });
    expect(await terminal.exitCode()).not.toBe(0);
    expect(await pairedCount(gateHome)).toBe(0);
    expect(await gateCookies(page)).toBe(0);
    expect(new URL(page.url()).pathname).not.toBe("/");
  } finally {
    await terminal.stop();
  }
});

test("a wrong code pairs nothing and asks the terminal nothing", async ({ page, launch, gateHome, ledger }) => {
  test.setTimeout(90_000);
  await configurePort(gateHome);
  await launch.gate();
  await waitForPort(Number(port));
  await waitForDaemon(gateHome);
  const terminal = spawnTerminal(ledger, gateHome, ["pair", "--manual"]);
  try {
    await typeCode(page, terminal, "NOTTHECODE");
    await expect(page.locator("#status")).toHaveText("That code is not valid. Check the terminal and type it again.", { timeout: WAIT_MS });
    await expect(page.locator("#manual")).toBeVisible();
    expect(await pairedCount(gateHome)).toBe(0);
    expect(await gateCookies(page)).toBe(0);
  } finally {
    await terminal.stop();
  }
});
