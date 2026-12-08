// Fixtures of the gate specs: a temporary user environment, an opener stub
// that hands the pairing file to the page, launchers for the page server, the
// debug-built daemon and `hex mcp`, and a ledger of every Playwright input and
// every process a test starts, so a spec can assert how few inputs a flow took.
import { AsyncLocalStorage } from "node:async_hooks";
import { spawn } from "node:child_process";
import type { ChildProcess } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { pathToFileURL } from "node:url";
import { test as base } from "@playwright/test";
import type { Page } from "@playwright/test";

export { expect } from "@playwright/test";

/** One Playwright input call. `target` is a selector or locator text, never an argument value. */
export interface InputRecord {
  seq: number;
  method: string;
  target: string;
}

/** One process the fixtures started; env values are never recorded. */
export interface ProcessRecord {
  command: string;
  args: readonly string[];
  pid: number | undefined;
}

export class Ledger {
  readonly inputs: InputRecord[] = [];
  readonly processes: ProcessRecord[] = [];

  recordInput(method: string, target: string): void {
    this.inputs.push({ seq: this.inputs.length + 1, method, target });
  }

  recordProcess(record: ProcessRecord): void {
    this.processes.push(record);
  }
}

// Calls made by one wrapped method into another (`locator.click` runs
// `frame.click`) count once: the store marks a call already recorded.
const nesting = new AsyncLocalStorage<true>();
let active: Ledger | undefined;
const coverage = new Set<string>();
let patched = false;

type Method = (this: object, ...args: unknown[]) => unknown;

const ELEMENT_INPUTS = [
  "click",
  "dblclick",
  "tap",
  "press",
  "type",
  "fill",
  "check",
  "uncheck",
  "setChecked",
  "selectOption",
  "setInputFiles",
  "dispatchEvent",
];

function wrap(owner: string, proto: object, names: readonly string[]): void {
  const table = proto as Record<string, unknown>;
  for (const name of names) {
    const original = table[name];
    if (typeof original !== "function") continue;
    const call = original as Method;
    coverage.add(`${owner}.${name}`);
    table[name] = function (this: object, ...args: unknown[]): unknown {
      const ledger = active;
      if (ledger === undefined || nesting.getStore() === true) return call.apply(this, args);
      const selector = args[0];
      const target =
        owner === "Frame" && typeof selector === "string"
          ? selector
          : (this as { toString(): string }).toString();
      ledger.recordInput(`${owner}.${name}`, target);
      return nesting.run(true, () => call.apply(this, args));
    };
  }
}

// Page, Frame, Locator and ElementHandle expose one set of input methods; the
// keyboard, the mouse and the touchscreen expose every method they have.
async function patchInputs(page: Page): Promise<void> {
  if (patched) return;
  const handle = await page.$("html");
  const prototypes: [string, object | undefined][] = [
    ["Page", Object.getPrototypeOf(page) as object],
    ["Frame", Object.getPrototypeOf(page.mainFrame()) as object],
    ["Locator", Object.getPrototypeOf(page.locator("html")) as object],
    ["ElementHandle", handle ? (Object.getPrototypeOf(handle) as object) : undefined],
  ];
  for (const [owner, proto] of prototypes) {
    if (proto) wrap(owner, proto, ELEMENT_INPUTS);
  }
  const everyMethod = (target: object): string[] =>
    Object.getOwnPropertyNames(Object.getPrototypeOf(target)).filter(
      (name) => name !== "constructor" && !name.startsWith("_"),
    );
  wrap("Keyboard", Object.getPrototypeOf(page.keyboard) as object, everyMethod(page.keyboard));
  wrap("Mouse", Object.getPrototypeOf(page.mouse) as object, everyMethod(page.mouse));
  wrap("Touchscreen", Object.getPrototypeOf(page.touchscreen) as object, everyMethod(page.touchscreen));
  await handle?.dispose();
  for (const needed of ["Locator.click", "Locator.fill", "Locator.press", "Keyboard.press", "Mouse.click", "Touchscreen.tap"]) {
    if (!coverage.has(needed)) throw new Error(`input ledger: Playwright has no ${needed} to record`);
  }
  patched = true;
}

/** A temporary user environment: nothing a gate process reads or writes lies outside it. */
export interface GateHome {
  root: string;
  /** XDG_STATE_HOME, XDG_CONFIG_HOME, XDG_RUNTIME_DIR and HOME. */
  env: Record<string, string>;
}

/** The opener stub: it records the path the daemon would open instead of starting a browser. */
export interface Opener {
  /** The `HEX_GATE_OPENER` entry for a started process. */
  env: Record<string, string>;
  /** The next path the opener received. */
  next(timeoutMs?: number): Promise<string>;
  /** Hands the next pairing file to `page`, as a browser opened on it would. */
  open(page: Page): Promise<void>;
}

/** A process started by a fixture. */
export interface Running {
  child: ChildProcess;
  stderr(): string;
  waitFor(pattern: RegExp, timeoutMs?: number): Promise<RegExpMatchArray>;
  stop(): Promise<void>;
}

export interface Launcher {
  /** The debug-built page server (`cargo build -p hex --example gate_pages`) on the base URL's port. */
  pages(): Promise<Running>;
  /** The debug-built `hex gate`; `serve` unless told otherwise. */
  gate(args?: readonly string[], extraEnv?: Record<string, string>): Promise<Running>;
  /** The debug-built `hex mcp` with `args`. */
  mcp(args: readonly string[], extraEnv?: Record<string, string>): Promise<Running>;
}

const repoRoot = resolve(import.meta.dirname, "../../../..");
const targetDir = process.env["CARGO_TARGET_DIR"] ?? join(repoRoot, "target");

function binary(override: string, relative: string): string {
  return process.env[override] ?? join(targetDir, "debug", relative);
}

const DEADLINE_MS = 15_000;

/** Waits until something accepts a TCP connection on `127.0.0.1:port`. */
export async function waitForPort(port: number, timeoutMs = DEADLINE_MS): Promise<void> {
  const end = Date.now() + timeoutMs;
  while (Date.now() < end) {
    const open = await new Promise<boolean>((done) => {
      const socket = connect({ host: "127.0.0.1", port });
      socket.once("connect", () => {
        socket.destroy();
        done(true);
      });
      socket.once("error", () => {
        socket.destroy();
        done(false);
      });
    });
    if (open) return;
    await sleep(50);
  }
  throw new Error(`nothing listened on 127.0.0.1:${String(port)} within ${String(timeoutMs)} ms`);
}

function start(
  ledger: Ledger,
  home: GateHome,
  command: string,
  args: readonly string[],
  extraEnv: Record<string, string>,
): Running {
  const child = spawn(command, [...args], {
    env: { PATH: process.env["PATH"] ?? "", ...home.env, ...extraEnv },
    stdio: ["pipe", "pipe", "pipe"],
  });
  ledger.recordProcess({ command, args, pid: child.pid });
  let stderr = "";
  child.stderr.setEncoding("utf8");
  child.stderr.on("data", (chunk: string) => {
    stderr += chunk;
  });
  child.stdout.resume();
  const exited = (): boolean => child.exitCode !== null || child.signalCode !== null;
  const exit = new Promise<void>((done) => {
    child.once("exit", () => {
      done();
    });
  });
  return {
    child,
    stderr: () => stderr,
    async waitFor(pattern, timeoutMs = DEADLINE_MS) {
      const end = Date.now() + timeoutMs;
      while (Date.now() < end) {
        const match = pattern.exec(stderr);
        if (match) return match;
        if (exited()) break;
        await sleep(25);
      }
      throw new Error(`${command}: no ${String(pattern)} on stderr; saw:\n${stderr}`);
    },
    async stop() {
      if (exited()) return;
      child.kill("SIGTERM");
      await Promise.race([exit, sleep(5000)]);
      if (!exited()) {
        child.kill("SIGKILL");
        await exit;
      }
    },
  };
}

export const test = base.extend<{
  ledger: Ledger;
  gateHome: GateHome;
  opener: Opener;
  launch: Launcher;
}>({
  ledger: [
    async ({ page }, use) => {
      await patchInputs(page);
      const ledger = new Ledger();
      active = ledger;
      await use(ledger);
      active = undefined;
    },
    { auto: true },
  ],

  gateHome: async ({}, use) => {
    const root = await mkdtemp(join(tmpdir(), "hex-gate-e2e-"));
    const state = join(root, "state");
    const config = join(root, "config");
    const runtime = join(root, "runtime");
    for (const dir of [state, config, runtime]) await mkdir(dir, { mode: 0o700 });
    await use({
      root,
      env: {
        HOME: root,
        XDG_STATE_HOME: state,
        XDG_CONFIG_HOME: config,
        XDG_RUNTIME_DIR: runtime,
      },
    });
    await rm(root, { recursive: true, force: true });
  },

  opener: async ({ gateHome }, use) => {
    const log = join(gateHome.root, "opened.log");
    const script = join(gateHome.root, "opener.sh");
    await writeFile(log, "", { mode: 0o600 });
    await writeFile(script, `#!/bin/sh\nprintf '%s\\n' "$1" >> '${log}'\n`, { mode: 0o700 });
    let taken = 0;
    const next = async (timeoutMs = DEADLINE_MS): Promise<string> => {
      const end = Date.now() + timeoutMs;
      while (Date.now() < end) {
        const paths = (await readFile(log, "utf8")).split("\n").filter((line) => line !== "");
        const path = paths[taken];
        if (path !== undefined) {
          taken += 1;
          return path;
        }
        await sleep(50);
      }
      throw new Error(`the opener stub received no path within ${String(timeoutMs)} ms`);
    };
    await use({
      env: { HEX_GATE_OPENER: script },
      next,
      open: async (page) => {
        await page.goto(pathToFileURL(await next()).href);
      },
    });
  },

  launch: async ({ ledger, gateHome, opener, baseURL }, use) => {
    const running: Running[] = [];
    const run = (command: string, args: readonly string[], extraEnv: Record<string, string>): Running => {
      const process = start(ledger, gateHome, command, args, { ...opener.env, ...extraEnv });
      running.push(process);
      return process;
    };
    await use({
      async pages() {
        const port = new URL(baseURL ?? "http://hex-gate.localhost:7741").port;
        const process = run(binary("HEX_GATE_PAGES_BIN", "examples/gate_pages"), [port], {});
        await process.waitFor(/pages: listening on /);
        return process;
      },
      gate: (args = ["serve"], extraEnv = {}) =>
        Promise.resolve(run(binary("HEX_BIN", "hex"), ["gate", ...args], extraEnv)),
      mcp: (args, extraEnv = {}) => Promise.resolve(run(binary("HEX_BIN", "hex"), ["mcp", ...args], extraEnv)),
    });
    for (const process of running.reverse()) await process.stop();
  },
});
