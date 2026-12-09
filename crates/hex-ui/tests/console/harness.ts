// The console e2e harness: the real `hex mcp` binary, started per test on an
// OS-assigned port in a throwaway git copy of the console fixture tree, driven
// over MCP stdio, and stopped through its own child handle.

import { execFileSync, spawn } from "node:child_process";
import type { ChildProcessWithoutNullStreams } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { expect } from "@playwright/test";
import type { Page, Response } from "@playwright/test";

const REPO = join(import.meta.dirname, "..", "..", "..", "..");

/** `crates/hex/tests/fixtures/console/`, the tree every server starts from. */
export const FIXTURE_DIR = join(REPO, "crates", "hex", "tests", "fixtures", "console");

/** `crates/hex/tests/fixtures/console-t10/`: the example ADR, plans, a program, a review template and the files it names. */
export const FIXTURE_T10_DIR = join(REPO, "crates", "hex", "tests", "fixtures", "console-t10");

/** The port a developer's own console takes; a test server must never hold it. */
const DEFAULT_PORT = 7741;

const WAIT_MS = 30_000;
const STOP_MS = 5_000;

// The stable stderr line `hex mcp` prints once it listens.
const LISTENING = /^hex console: listening on http:\/\/127\.0\.0\.1:(\d+)\/$/;

export type HookEvent =
  | "SessionStart"
  | "UserPromptSubmit"
  | "PreToolUse"
  | "PostToolUse"
  | "PostToolUseFailure"
  | "PostToolBatch"
  | "Stop"
  | "SubagentStart"
  | "SubagentStop"
  | "Notification";

export interface ToolResult {
  readonly isError: boolean;
  /** The tool's `structuredContent`, else the text of its first content block. */
  readonly body: unknown;
}

export interface Console {
  readonly port: number;
  /** `http://127.0.0.1:<port>`. */
  readonly origin: string;
  /** The throwaway repository root. */
  readonly root: string;
  /** The `instructions` text of the server's `initialize` answer. */
  readonly instructions: string;
  /** Every stderr line seen so far. */
  stderrLines(): readonly string[];
  /** Signs the page in through a first-hop link, then opens `path`; resolves to that last response. */
  open(page: Page, path?: string): Promise<Response | null>;
  /** One hook call through the unlisted `hex_hook_ingest` tool. */
  ingest(event: HookEvent, fields?: Record<string, string>): Promise<ToolResult>;
  callTool(name: string, args?: Record<string, unknown>): Promise<ToolResult>;
  /** Writes `text` to the repo-relative `path`, creating parents; no commit. */
  editRecord(path: string, text: string): void;
  /** Stages everything, commits and returns the commit id. */
  commit(message: string): string;
  /** The session's inbox items through `hex_inbox`, each with its `context` envelope. */
  inbox(state?: "pending" | "handed_off" | "acknowledged" | "all"): Promise<InboxRow[]>;
  /** One inbox item through `hex_inbox`, the row and the frame text the hook hands over. */
  inboxItem(id: string): Promise<{ readonly row: InboxRow; readonly frame: string }>;
  /** The context text one hook call hands the agent (`additionalContext`), `""` when it hands none. */
  hookText(event: HookEvent): Promise<string>;
  /** Ends the server by closing its stdin, then by signal after a deadline, and removes the tree. */
  stop(): Promise<void>;
}

/** One `hex_inbox` row; `context` is the envelope stored with the item, null for an item without one. */
export interface InboxRow {
  readonly id: string;
  readonly kind: string;
  readonly record: string | null;
  readonly anchor_id: string | null;
  readonly credential: string;
  readonly state: string;
  readonly context: Record<string, unknown> | null;
  readonly [field: string]: unknown;
}

/** What a server starts from. */
export interface StartOptions {
  /** The fixture tree copied into the throwaway repository; default `FIXTURE_DIR` (the T5 tree). */
  readonly fixtureDir?: string;
  /**
   * Builds a commit graph: the tree (minus `*.tpl`) is the base, `src/lib.rs` changes in a head commit, and
   * each `<name>.tpl` is written as `<name>` with the base and head short ids swapped in, in a third commit.
   */
  readonly graph?: boolean;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function hexBinary(): string {
  const configured = process.env["HEX_BIN"];
  const binary = configured !== undefined && configured !== "" ? configured : join(REPO, "target", "debug", "hex");
  if (!existsSync(binary)) {
    throw new Error(`no hex binary at ${binary}: build it (\`task console:e2e\` does) or set HEX_BIN`);
  }
  return binary;
}

/** A clean environment: no user git config, and the console's user state inside `home`. */
function isolatedEnv(home: string): NodeJS.ProcessEnv {
  return {
    PATH: process.env["PATH"],
    HOME: home,
    XDG_STATE_HOME: join(home, "state"),
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_AUTHOR_NAME: "hex-e2e",
    GIT_AUTHOR_EMAIL: "hex@e2e.invalid",
    GIT_COMMITTER_NAME: "hex-e2e",
    GIT_COMMITTER_EMAIL: "hex@e2e.invalid",
  };
}

function git(root: string, env: NodeJS.ProcessEnv, args: readonly string[]): string {
  return execFileSync("git", [...args], {
    cwd: root,
    env,
    encoding: "utf8",
    timeout: WAIT_MS,
    maxBuffer: 1 << 20,
  }).trim();
}

/** The head commit and the rendered templates of a `graph` start; the base commit is "fixtures". */
function buildGraph(root: string, env: NodeJS.ProcessEnv, fixtureDir: string): void {
  const base = git(root, env, ["rev-parse", "--short=7", "HEAD"]);
  writeFileSync(join(root, "src", "lib.rs"), "pub fn two() {}\n");
  git(root, env, ["add", "-A"]);
  git(root, env, ["commit", "-q", "-m", "head"]);
  const head = git(root, env, ["rev-parse", "--short=7", "HEAD"]);
  for (const path of readdirSync(fixtureDir, { recursive: true, encoding: "utf8" })) {
    if (!path.endsWith(".tpl")) continue;
    // The ids the worked-example review names stand for the base, the head and the head again.
    const text = readFileSync(join(fixtureDir, path), "utf8")
      .replaceAll("0641ad8", base)
      .replaceAll("981bc91", head)
      .replaceAll("549a7c0", head);
    writeFileSync(join(root, path.slice(0, -".tpl".length)), text);
  }
  git(root, env, ["add", "-A"]);
  git(root, env, ["commit", "-q", "-m", "review"]);
}

interface Pending {
  resolve(frame: Record<string, unknown>): void;
  reject(error: Error): void;
}

/**
 * Starts `hex mcp --print-link <file> <flags>` and completes the MCP `initialize` handshake;
 * `extraEnv` joins the isolated environment (a `test-seams` knob such as `HEX_TEST_TOKEN_TTL_MS`).
 */
export async function startConsole(
  flags: readonly string[] = [],
  extraEnv: Readonly<Record<string, string>> = {},
  options: StartOptions = {},
): Promise<Console> {
  const dir = mkdtempSync(join(tmpdir(), "hex-console-e2e-"));
  const root = join(dir, "repo");
  const home = join(dir, "home");
  const linkFile = join(dir, "first-hop-link");
  const env = isolatedEnv(home);
  const graph = options.graph === true;
  // A start that fails before the server runs still owns the temp tree: without the removal it leaks one per failure.
  let binary: string;
  try {
    binary = hexBinary();
    mkdirSync(home);
    // verbatimSymlinks: the path-safety fixtures are links, and following them would hide every escape case.
    cpSync(options.fixtureDir ?? FIXTURE_DIR, root, {
      recursive: true,
      verbatimSymlinks: true,
      filter: (source) => !(graph && source.endsWith(".tpl")),
    });
    git(root, env, ["init", "-q", "-b", "main"]);
    git(root, env, ["add", "-A"]);
    git(root, env, ["commit", "-q", "-m", "fixtures"]);
    if (graph) buildGraph(root, env, options.fixtureDir ?? FIXTURE_DIR);
  } catch (error) {
    rmSync(dir, { recursive: true, force: true });
    throw error;
  }

  const child: ChildProcessWithoutNullStreams = spawn(
    binary,
    ["--root", root, "mcp", "--print-link", linkFile, ...flags],
    { cwd: root, env: { ...env, ...extraEnv }, stdio: ["pipe", "pipe", "pipe"] },
  );

  const stderr: string[] = [];
  const pending = new Map<number, Pending>();
  let nextId = 0;
  let ended: Error | undefined;

  const fail = (error: Error): void => {
    ended = error;
    for (const waiting of pending.values()) waiting.reject(error);
    pending.clear();
  };
  child.once("exit", (code, signal) => {
    fail(new Error(`hex mcp ended (code ${String(code)}, signal ${String(signal)}); stderr: ${stderr.join(" | ")}`));
  });

  // A write to a server that already ended is an EPIPE event; unhandled it would end the test runner.
  child.stdin.on("error", fail);

  createInterface({ input: child.stdout }).on("line", (line) => {
    let frame: unknown;
    try {
      frame = JSON.parse(line);
    } catch {
      fail(new Error(`stdout holds a non-JSON line: ${line}`));
      return;
    }
    const id = isRecord(frame) ? frame["id"] : undefined;
    if (isRecord(frame) && typeof id === "number") {
      pending.get(id)?.resolve(frame);
      pending.delete(id);
    }
  });

  const port = await new Promise<number>((resolve, reject) => {
    const timer = setTimeout(() => {
      reject(new Error(`no listening line within ${String(WAIT_MS)} ms; stderr: ${stderr.join(" | ")}`));
    }, WAIT_MS);
    child.once("exit", () => {
      clearTimeout(timer);
      reject(new Error(`hex mcp ended before it listened; stderr: ${stderr.join(" | ")}`));
    });
    createInterface({ input: child.stderr }).on("line", (line) => {
      stderr.push(line);
      const digits = LISTENING.exec(line)?.[1];
      if (digits !== undefined) {
        clearTimeout(timer);
        resolve(Number(digits));
      }
    });
  }).catch((error: unknown) => {
    child.kill("SIGKILL");
    rmSync(dir, { recursive: true, force: true });
    throw error;
  });

  const request = (method: string, params: Record<string, unknown>): Promise<Record<string, unknown>> => {
    if (ended !== undefined) return Promise.reject(ended);
    nextId += 1;
    const id = nextId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error(`no answer to ${method} within ${String(WAIT_MS)} ms`));
      }, WAIT_MS);
      pending.set(id, {
        resolve: (frame) => {
          clearTimeout(timer);
          resolve(frame);
        },
        reject: (error) => {
          clearTimeout(timer);
          reject(error);
        },
      });
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
  };

  const stop = async (): Promise<void> => {
    if (child.exitCode === null && child.signalCode === null) {
      const exited = new Promise<void>((resolve) => {
        child.once("exit", () => {
          resolve();
        });
      });
      // EOF on stdin is the server's shutdown signal; the kill is only for a server that ignores it.
      child.stdin.end();
      const timer = setTimeout(() => child.kill("SIGKILL"), STOP_MS);
      await exited;
      clearTimeout(timer);
    }
    rmSync(dir, { recursive: true, force: true });
  };

  if (port === DEFAULT_PORT) {
    await stop();
    throw new Error(`the test server bound ${String(DEFAULT_PORT)}, the port of a developer's console`);
  }

  const callTool = async (name: string, args: Record<string, unknown> = {}): Promise<ToolResult> => {
    const answer = await request("tools/call", { name, arguments: args });
    const result = answer["result"];
    if (!isRecord(result)) throw new Error(`tools/call ${name} failed: ${JSON.stringify(answer["error"])}`);
    const content = result["content"];
    const first: unknown = Array.isArray(content) ? (content[0] as unknown) : undefined;
    const text = isRecord(first) ? first["text"] : undefined;
    return {
      isError: result["isError"] === true,
      body: result["structuredContent"] ?? text,
    };
  };

  let instructions = "";
  try {
    const answer = await request("initialize", {
      protocolVersion: "2025-06-18",
      capabilities: {},
      clientInfo: { name: "hex-e2e", version: "0" },
    });
    const init = answer["result"];
    const text = isRecord(init) ? init["instructions"] : undefined;
    if (typeof text === "string") instructions = text;
    child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized", params: {} })}\n`);
  } catch (error) {
    await stop();
    throw error;
  }

  const origin = `http://127.0.0.1:${String(port)}`;
  let firstHopSpent = false;

  const mintFirstHop = async (): Promise<string> => {
    // `--print-link` wrote one link at start; every later sign-in asks the tool for a fresh one.
    if (!firstHopSpent) {
      firstHopSpent = true;
      return readFileSync(linkFile, "utf8").trim();
    }
    const { body } = await callTool("hex_console_link", { first_hop: true });
    const url = isRecord(body) ? body["first_hop_url"] : undefined;
    if (typeof url !== "string") throw new Error(`hex_console_link gave no first_hop_url: ${JSON.stringify(body)}`);
    return url;
  };

  return {
    port,
    origin,
    root,
    instructions,
    stderrLines: () => stderr,
    async open(page, path = "/") {
      const landed = await page.goto(await mintFirstHop());
      if (path === "/") return landed;
      // The landing page is left at once; Firefox logs a console error for a socket still connecting
      // when the page goes, so the hop waits for its link (a page without one proceeds after the bound).
      await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open", { timeout: 5_000 }).catch(() => undefined);
      return page.goto(`${origin}${path}`);
    },
    ingest(event, fields = {}) {
      return callTool("hex_hook_ingest", { v: 1, event, session_id: "e2e-session", ...fields });
    },
    callTool,
    editRecord(path, text) {
      const target = join(root, path);
      mkdirSync(dirname(target), { recursive: true });
      writeFileSync(target, text);
    },
    commit(message) {
      git(root, env, ["add", "-A"]);
      git(root, env, ["commit", "-q", "--allow-empty", "-m", message]);
      return git(root, env, ["rev-parse", "HEAD"]);
    },
    async inbox(state = "all") {
      const { body } = await callTool("hex_inbox", { state, limit: 50 });
      const items = isRecord(body) ? body["items"] : undefined;
      if (!Array.isArray(items)) throw new Error(`hex_inbox gave no items: ${JSON.stringify(body)}`);
      return items as InboxRow[];
    },
    async inboxItem(id) {
      const { body } = await callTool("hex_inbox", { id });
      const items = isRecord(body) ? body["items"] : undefined;
      const frame = isRecord(body) ? body["frame"] : undefined;
      const row: unknown = Array.isArray(items) ? (items[0] as unknown) : undefined;
      if (!isRecord(row) || typeof frame !== "string") {
        throw new Error(`hex_inbox ${id} gave no item and frame: ${JSON.stringify(body)}`);
      }
      return { row: row as unknown as InboxRow, frame };
    },
    async hookText(event) {
      const { body } = await callTool("hex_hook_ingest", { v: 1, event, session_id: "e2e-session" });
      const hook = isRecord(body) ? body["hookSpecificOutput"] : undefined;
      const text = isRecord(hook) ? hook["additionalContext"] : undefined;
      return typeof text === "string" ? text : "";
    },
    stop,
  };
}
