// Seeds decisions into the goal session a console serves, for specs that answer them.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { hexBinary } from "./harness.ts";
import type { Console } from "./harness.ts";
import { isJson } from "./wire.ts";

/** Seeds a decision with `hex queue add` into the goal session the console serves; its id. An act such as `cargo publish` makes it `one_way`. */
export function raise(hex: Console, question: string, path: string, acts: readonly string[] = []): string {
  const env = { PATH: process.env["PATH"], HOME: join(hex.root, "..", "home"), GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1" };
  const run = (...args: string[]): string => execFileSync(hexBinary(),["--root", hex.root, ...args], { cwd: hex.root, env, encoding: "utf8" });
  const dir = join(hex.root, ".git", "hex");
  mkdirSync(join(dir, "queue"), { recursive: true, mode: 0o700 });
  const goal = join(dir, "goal-session.json");
  if (!existsSync(goal)) {
    const base = execFileSync("git", ["rev-parse", "HEAD"], { cwd: hex.root, env, encoding: "utf8" }).trim();
    writeFileSync(
      goal,
      JSON.stringify({ v: 1, session_id: "console-e2e", goal_file: ".agents/goals/g.md", state: "running", protected: [], base, dod_sha: "0".repeat(64), queue: 1 }),
      { mode: 0o600 },
    );
  }
  const file = join(hex.root, "..", `decision-${path.replace(/\W/g, "_")}.json`);
  writeFileSync(
    file,
    JSON.stringify({
      raised_by: "meta",
      question,
      options: [
        { key: "a", label: "Go", consequence: "It happens." },
        { key: "b", label: "Wait", consequence: "It waits." },
      ],
      recommended: "b",
      rationale: "Fixture.",
      blocks: { paths: [path] },
      acts,
    }),
  );
  const added: unknown = JSON.parse(run("queue", "add", "--file", file, "--json"));
  const id = isJson(added) ? added["id"] : undefined;
  if (typeof id !== "string") throw new Error(`queue add named no id: ${JSON.stringify(added)}`);
  return id;
}

