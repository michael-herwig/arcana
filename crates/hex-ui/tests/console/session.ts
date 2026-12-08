// What the security, weight and a11y specs share: a signed-in browser context
// made without a landing page (so the page under test is a true first load),
// raw HTTP requests with headers a browser would never send, and a page that is
// not watched by the console guard (a refused request there is the result, not a failure).

import { request as httpRequest } from "node:http";
import type { IncomingHttpHeaders } from "node:http";
import type { Browser, BrowserContext, Page } from "@playwright/test";
import type { Console } from "./harness.ts";
import { isJson } from "./wire.ts";

const TIMEOUT_MS = 10_000;

/** A fresh single-use first-hop link from the running server. */
export async function firstHop(hex: Console): Promise<string> {
  const { body } = await hex.callTool("hex_console_link", { first_hop: true });
  const url = isJson(body) ? body["first_hop_url"] : undefined;
  if (typeof url !== "string") throw new Error(`hex_console_link gave no first_hop_url: ${JSON.stringify(body)}`);
  return url;
}

/** The `Name=value` pair of the session cookie the server sets for a first-hop link. */
export async function sessionCookie(hex: Console): Promise<{ name: string; value: string }> {
  const answer = await fetch(await firstHop(hex), { redirect: "manual", signal: AbortSignal.timeout(TIMEOUT_MS) });
  const pair = answer.headers.getSetCookie()[0]?.split(";")[0];
  const at = pair?.indexOf("=") ?? -1;
  if (pair === undefined || at < 1) {
    throw new Error(`the first-hop link set no session cookie (status ${String(answer.status)})`);
  }
  return { name: pair.slice(0, at), value: pair.slice(at + 1) };
}

/** Signs `context` in without loading any page, so the first page it opens is a first load. */
export async function signIn(hex: Console, context: BrowserContext): Promise<{ name: string; value: string }> {
  const cookie = await sessionCookie(hex);
  await context.addCookies([{ ...cookie, url: hex.origin }]);
  return cookie;
}

/** A page in its own signed-in context, outside the console guard of the `page` fixture. */
export async function unguardedPage(browser: Browser, hex: Console): Promise<Page> {
  const context = await browser.newContext();
  await signIn(hex, context);
  return context.newPage();
}

export interface Raw {
  readonly status: number;
  readonly headers: IncomingHttpHeaders;
  readonly body: string;
}

export interface RawOptions {
  readonly method?: string;
  readonly headers?: Readonly<Record<string, string>>;
  readonly body?: string;
}

/** One HTTP request to the console's port with exactly the headers given (a `Host` of any value included). */
export function raw(hex: Console, path: string, options: RawOptions = {}): Promise<Raw> {
  const { method = "GET", headers = {}, body } = options;
  return new Promise((resolve, reject) => {
    const request = httpRequest(
      {
        host: "127.0.0.1",
        port: hex.port,
        path,
        method,
        headers: body === undefined ? headers : { "content-length": String(Buffer.byteLength(body)), ...headers },
        timeout: TIMEOUT_MS,
      },
      (response) => {
        const chunks: Buffer[] = [];
        response.on("data", (chunk: Buffer) => chunks.push(chunk));
        response.on("end", () => {
          resolve({
            status: response.statusCode ?? 0,
            headers: response.headers,
            body: Buffer.concat(chunks).toString("utf8"),
          });
        });
      },
    );
    request.on("timeout", () => {
      request.destroy(new Error(`${method} ${path} got no answer within ${String(TIMEOUT_MS)} ms`));
    });
    request.on("error", reject);
    request.end(body);
  });
}

/**
 * A WebSocket upgrade request with exactly the headers given; resolves to the
 * HTTP status that answered it (101 when the server switched protocols).
 */
export function upgrade(hex: Console, headers: Readonly<Record<string, string>>): Promise<number> {
  return new Promise((resolve, reject) => {
    const request = httpRequest({
      host: "127.0.0.1",
      port: hex.port,
      path: "/ws/v1",
      headers: {
        connection: "Upgrade",
        upgrade: "websocket",
        "sec-websocket-version": "13",
        "sec-websocket-key": "dGhlIHNhbXBsZSBub25jZQ==",
        "sec-websocket-protocol": "hex.console.v1",
        ...headers,
      },
      timeout: TIMEOUT_MS,
    });
    request.on("upgrade", (_response, socket) => {
      socket.destroy();
      resolve(101);
    });
    request.on("response", (response) => {
      response.resume();
      resolve(response.statusCode ?? 0);
    });
    request.on("timeout", () => {
      request.destroy(new Error("the upgrade got no answer within 10 s"));
    });
    request.on("error", reject);
    request.end();
  });
}
