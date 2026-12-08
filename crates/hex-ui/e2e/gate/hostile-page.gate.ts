// A hostile page cannot pair, enter or consent, in each engine, against the
// real daemon. The page is a document a small local server of the test serves
// on another origin and under a sibling session host's name, so the requests it
// sends are real cross-origin requests that reach the daemon (a document a
// route fulfils counts as non-local for the browser, which then never sends
// them). Every state-changing request and every upgrade must be answered 403,
// and nothing may be paired.
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { expect, test, waitForPort } from "./fixtures.ts";
import type { GateHome } from "./fixtures.ts";

const port = process.env["GATE_E2E_PORT"] ?? "7741";
const gate = `http://hex-gate.localhost:${port}`;

/**
 * The hosts a hostile document is served under: another site, and a name a
 * session host has (same site as the gate) on a port that is not the gate's.
 * `read` is what the daemon answers a read from there: 403 for another site,
 * 401 for the same site, which the fetch metadata allows and the cookie does not.
 */
const HOSTILE_HOSTS: { name: string; host: string; read: number }[] = [
  { name: "another origin", host: "attacker.localhost", read: 403 },
  { name: "a sibling session host", host: "s-01m9sibling0000000000000000.hex-gate.localhost", read: 401 },
];

/** What a gate origin takes as a POST: pairing, entering and consent. */
const POSTS = ["/pair", "/pair/request", "/pair/finish", "/pair/renew", "/api/v1/enter", "/api/v1/challenge", "/api/v1/consent", "/api/v1/repair"];

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

async function configurePort(home: GateHome): Promise<void> {
  const dir = join(home.env["XDG_CONFIG_HOME"] ?? "", "hex");
  await mkdir(dir, { mode: 0o700, recursive: true });
  await writeFile(join(dir, "gate.toml"), `port = ${port}\n`, { mode: 0o600 });
}

async function pairedCount(home: GateHome): Promise<number> {
  try {
    const file: unknown = JSON.parse(await readFile(join(home.env["XDG_STATE_HOME"] ?? "", "hex-gate", "pairings.json"), "utf8"));
    return isObject(file) && Array.isArray(file["pairings"]) ? file["pairings"].length : 0;
  } catch {
    return 0;
  }
}

/** Serves an empty document on a free local port; the page's origin is `host` on that port. */
async function serveEmpty(host: string): Promise<{ origin: string; close: () => Promise<void> }> {
  const server = createServer((_request, response) => {
    response.writeHead(200, { "Content-Type": "text/html" }).end("<!doctype html><title>hostile</title>");
  });
  await new Promise<void>((done) => {
    server.listen(0, "127.0.0.1", done);
  });
  const { port: served } = server.address() as AddressInfo;
  return {
    origin: `http://${host}:${String(served)}`,
    close: () =>
      new Promise<void>((done) => {
        server.close(() => {
          done();
        });
        server.closeAllConnections();
      }),
  };
}

/** The status the daemon gives a form this page submits to `target`: a real cross-site request. */
async function submitTo(page: Page, target: string): Promise<number> {
  const answered = page.waitForResponse((reply) => reply.url() === target && reply.request().method() === "POST", { timeout: 15_000 });
  await page.evaluate((action) => {
    const form = document.createElement("form");
    form.method = "post";
    form.action = action;
    form.enctype = "text/plain";
    document.body.append(form);
    form.submit();
  }, target);
  const status = (await answered).status();
  await page.waitForURL(target);
  return status;
}

/** The status the daemon gives a page that navigates to `target`. */
async function navigateTo(page: Page, target: string): Promise<number> {
  const answered = page.waitForResponse((reply) => reply.url() === target, { timeout: 15_000 });
  await page.evaluate((href) => {
    location.href = href;
  }, target);
  const status = (await answered).status();
  await page.waitForURL(target);
  return status;
}

for (const { name, host, read } of HOSTILE_HOSTS) {
  test(`a page on ${name} cannot pair, enter or consent`, async ({ page, launch, gateHome }) => {
    await configurePort(gateHome);
    await launch.gate();
    await waitForPort(Number(port));
    const hostile = await serveEmpty(host);
    try {
      await page.goto(`${hostile.origin}/`);

      // A fetch with a plain-text body needs no preflight: it reaches the daemon and the
      // page cannot read the reply. It pairs nothing.
      await page.evaluate(
        async ([base, targets]) => {
          for (const path of targets) {
            await fetch(new URL(path, base), { method: "POST", mode: "no-cors", credentials: "include", body: "{}" }).catch(() => undefined);
          }
        },
        [gate, POSTS] as const,
      );

      // A form the page submits is a request the browser lets the test observe: the daemon refuses each.
      for (const path of POSTS) {
        await page.goto(`${hostile.origin}/`);
        expect(await submitTo(page, `${gate}${path}`), `POST ${path}`).toBe(403);
      }
      // A read is refused too, by the fetch metadata for another site and by the missing cookie for the same site.
      await page.goto(`${hostile.origin}/`);
      expect(await navigateTo(page, `${gate}/api/v1/sessions`), "GET /api/v1/sessions").toBe(read);

      await page.goto(`${hostile.origin}/`);
      // The upgrade of the gate's socket never opens.
      const opened = await page.evaluate(
        (url) =>
          new Promise<boolean>((resolve) => {
            const socket = new WebSocket(url, "hex.console.v1");
            socket.onopen = (): void => {
              resolve(true);
            };
            socket.onclose = (): void => {
              resolve(false);
            };
            socket.onerror = (): void => {
              resolve(false);
            };
          }),
        `ws://hex-gate.localhost:${port}/ws/v1`,
      );
      expect(opened).toBe(false);

      expect(await pairedCount(gateHome)).toBe(0);
      expect((await page.context().cookies()).filter((cookie) => cookie.name.startsWith("hex_"))).toEqual([]);
    } finally {
      await hostile.close();
    }
  });
}
