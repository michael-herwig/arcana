// The gallery suite's server is the real `hex mcp --gallery` on an OS-assigned
// port, in a throwaway git repository. The binary guards every page with a
// cookie, so a global setup trades the first-hop link for the session cookie
// and hands it to the browser contexts as storage state.

import { mkdtempSync, rmSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** Whether the server is already running (the container run starts it on the host). */
export function isExternal(): boolean {
  const external = process.env["HEX_UI_BASE_URL"];
  return external !== undefined && external !== "";
}

/**
 * The directory this run keeps its repository, link and cookie in. The runner
 * creates it when the config loads; workers load the same config and read the
 * variable the runner exported.
 */
export function runDir(): string {
  const known = process.env["HEX_UI_RUN_DIR"];
  if (known !== undefined && known !== "") return known;
  const created = mkdtempSync(join(tmpdir(), "hex-ui-gallery-"));
  process.env["HEX_UI_RUN_DIR"] = created;
  return created;
}

export function storageStatePath(): string {
  return join(runDir(), "state.json");
}

/** `HEX_BIN` is the binary (the container run mounts one); without it cargo builds and runs it. */
export function galleryCommand(): string {
  const hex = process.env["HEX_BIN"] !== undefined && process.env["HEX_BIN"] !== ""
    ? '"$HEX_BIN"'
    : "cargo run --quiet --locked -p hex --";
  return [
    'repo="$HEX_UI_RUN_DIR/repo"',
    'mkdir -p "$repo"',
    'git -C "$repo" init -q',
    'git -C "$repo" commit -q --allow-empty -m init',
    `exec ${hex} --root "$repo" mcp --gallery --print-link "$HEX_UI_RUN_DIR/link"`,
  ].join(" && ");
}

/** No user git config and the console's user state inside the run directory. */
export function galleryEnv(): Record<string, string> {
  const dir = runDir();
  return {
    HEX_UI_RUN_DIR: dir,
    XDG_STATE_HOME: join(dir, "state"),
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_AUTHOR_NAME: "hex-ui",
    GIT_AUTHOR_EMAIL: "hex@ui.invalid",
    GIT_COMMITTER_NAME: "hex-ui",
    GIT_COMMITTER_EMAIL: "hex@ui.invalid",
  };
}

/** Playwright global setup: spends the first-hop link once and writes the cookie as storage state. */
export default async function signIn(): Promise<(() => void) | undefined> {
  if (isExternal()) return undefined;
  const dir = runDir();
  const link = readFileSync(join(dir, "link"), "utf8").trim();
  const answer = await fetch(link, { redirect: "manual", signal: AbortSignal.timeout(10_000) });
  const pair = answer.headers.getSetCookie()[0]?.split(";")[0];
  const at = pair?.indexOf("=") ?? -1;
  if (pair === undefined || at < 1) {
    throw new Error(`the first-hop link set no session cookie (status ${String(answer.status)})`);
  }
  writeFileSync(
    storageStatePath(),
    JSON.stringify({
      cookies: [
        {
          name: pair.slice(0, at),
          value: pair.slice(at + 1),
          domain: new URL(link).hostname,
          path: "/",
          expires: -1,
          httpOnly: true,
          secure: false,
          sameSite: "Strict",
        },
      ],
      origins: [],
    }),
  );
  return () => {
    rmSync(dir, { recursive: true, force: true });
  };
}
