import type { Page } from "@playwright/test";
import type { Console } from "./harness.ts";
import { startConsole } from "./harness.ts";
import { expect, test } from "./fixtures.ts";
import { firstHop, raw, sessionCookie, unguardedPage, upgrade } from "./session.ts";

const RECORD = "docs/generic.md";
const HOSTILE = "hostile/hostile.md";
const READ_PATHS = ["/", "/inbox", "/activity", "/healthz", `/r/${RECORD}`];

/** The `Cookie` header of a signed-in browser. */
async function cookieHeader(hex: Console): Promise<string> {
  const { name, value } = await sessionCookie(hex);
  return `${name}=${value}`;
}

/** Requests of `page` that leave the console's own origin, as they happen. */
function offOrigin(page: Page, hex: Console): string[] {
  const left: string[] = [];
  const host = `127.0.0.1:${String(hex.port)}`;
  const track = (target: string): void => {
    const url = new URL(target);
    if (["http:", "https:", "ws:", "wss:"].includes(url.protocol) && url.host !== host) left.push(target);
  };
  page.on("request", (seen) => {
    track(seen.url());
  });
  page.on("websocket", (socket) => {
    track(socket.url());
  });
  return left;
}

test("a request without the session cookie is refused on every read route, the socket and the hook route", async ({
  hex,
}) => {
  for (const path of READ_PATHS) {
    const answer = await raw(hex, path);
    expect(answer.status, `GET ${path} without a cookie`).toBe(401);
    expect(answer.headers["x-content-type-options"], `the refusal of ${path} carries the floor headers`).toBe("nosniff");
  }

  const { name, value } = await sessionCookie(hex);
  const wrong = [
    `${name}=${value}x`,
    `${name}=${value.slice(1)}`,
    `${name}=`,
    `hex_1=${value}`,
    `x${name}=${value}`,
  ];
  for (const cookie of wrong) {
    expect((await raw(hex, "/", { headers: { cookie } })).status, `cookie ${cookie.replace(value, "<value>")}`).toBe(401);
  }
  expect((await raw(hex, "/", { headers: { cookie: `${name}=${value}` } })).status, "the right cookie").toBe(200);

  const origin = hex.origin;
  expect(await upgrade(hex, { origin }), "socket upgrade without a cookie").toBe(401);
  expect(await upgrade(hex, { origin, cookie: `${name}=${value}` }), "socket upgrade with the cookie").toBe(101);

  // The hook route takes the hook secret, which a browser cookie is not.
  const body = JSON.stringify({ v: 1, event: "SessionStart", session_id: "x" });
  const hook = { "content-type": "application/json" };
  expect((await raw(hex, "/hook/v1/ingest", { method: "POST", headers: hook, body })).status, "hook without a secret").toBe(401);
  expect(
    (await raw(hex, "/hook/v1/ingest", { method: "POST", headers: { ...hook, "x-hex-hook": "nope" }, body })).status,
    "hook with a wrong secret",
  ).toBe(401);
  expect(
    (await raw(hex, "/hook/v1/ingest", { method: "POST", headers: { ...hook, cookie: `${name}=${value}` }, body })).status,
    "hook with the browser cookie",
  ).toBe(401);
});

test("a first-hop link is spent by its first use and a made-up token never signs in", async ({ hex }) => {
  const link = await firstHop(hex);
  const first = await fetch(link, { redirect: "manual", signal: AbortSignal.timeout(10_000) });
  expect(first.status, "first use of the link").toBe(303);
  const cookie = first.headers.getSetCookie()[0] ?? "";
  expect(cookie, "the cookie's attributes").toMatch(/HttpOnly/i);
  expect(cookie, "the cookie's attributes").toMatch(/SameSite=Strict/i);
  expect(cookie, "the cookie's attributes").toMatch(/Path=\//i);
  expect(first.headers.get("location")).toBe("/");

  const again = await fetch(link, { redirect: "manual", signal: AbortSignal.timeout(10_000) });
  expect(again.status, "second use of the same link").toBe(401);
  expect(again.headers.getSetCookie(), "a refused link sets no cookie").toEqual([]);

  const made = await fetch(`${hex.origin}/auth?t=${"0".repeat(64)}`, {
    redirect: "manual",
    signal: AbortSignal.timeout(10_000),
  });
  expect(made.status, "a made-up token").toBe(401);
  const bare = await fetch(`${hex.origin}/auth`, { redirect: "manual", signal: AbortSignal.timeout(10_000) });
  expect(bare.status, "no token").toBe(401);

  // A `next` that leaves the origin is refused before the token is spent.
  // The link may carry its own `next`; the first one in the query wins, so the test supplies the only one.
  const link2 = new URL(await firstHop(hex));
  link2.searchParams.delete("next");
  const fresh = link2.toString();
  for (const next of ["//evil.example/", "https://evil.example/", "/\\evil.example/"]) {
    const refused = await fetch(`${fresh}&next=${encodeURIComponent(next)}`, {
      redirect: "manual",
      signal: AbortSignal.timeout(10_000),
    });
    expect(refused.status, `next=${next}`).toBe(400);
    expect(refused.headers.getSetCookie(), `next=${next} sets no cookie`).toEqual([]);
  }
  const spent = await fetch(`${fresh}&next=/inbox`, { redirect: "manual", signal: AbortSignal.timeout(10_000) });
  expect(spent.status, "the token the refused attempts left unspent").toBe(303);
  expect(spent.headers.get("location")).toBe("/inbox");
});

test("a first-hop link past its lifetime is refused with a pointer to hex_console_link", async () => {
  // HEX_TEST_TOKEN_TTL_MS is read only by a `test-seams` build, which `task console:build` makes.
  const short = await startConsole([], { HEX_TEST_TOKEN_TTL_MS: "300" });
  try {
    const link = await firstHop(short);
    await new Promise<void>((resolve) => {
      setTimeout(resolve, 800);
    });
    const late = await fetch(link, { redirect: "manual", signal: AbortSignal.timeout(10_000) });
    expect(late.status, "an expired link").toBe(401);
    expect(late.headers.getSetCookie(), "an expired link sets no cookie").toEqual([]);
    expect(await late.text(), "the refusal names the tool that mints a new link").toContain("hex_console_link");
  } finally {
    await short.stop();
  }
});

test("a foreign Host is refused before anything else, even with the cookie", async ({ hex }) => {
  const cookie = await cookieHeader(hex);
  const port = String(hex.port);
  for (const host of ["evil.example", `evil.example:${port}`, "127.0.0.1:1", "127.0.0.1", `127.0.0.2:${port}`]) {
    for (const path of ["/", `/r/${RECORD}`, "/healthz", "/hook/v1/ingest"]) {
      const answer = await raw(hex, path, { headers: { cookie, host } });
      expect(answer.status, `Host "${host}" on ${path}`).toBe(403);
    }
    expect(await upgrade(hex, { cookie, host, origin: `http://${host}` }), `socket upgrade with Host "${host}"`).toBe(403);
  }
  // The two loopback names of the bound port are the console's own address.
  for (const host of [`127.0.0.1:${port}`, `localhost:${port}`]) {
    expect((await raw(hex, "/healthz", { headers: { cookie, host } })).status, `Host ${host}`).toBe(200);
  }
});

test("Origin and Sec-Fetch-Site decide whether a browser request is the console's own", async ({ hex }) => {
  const cookie = await cookieHeader(hex);
  const own = hex.origin;
  const cases: ReadonlyArray<readonly [string, Record<string, string>, number]> = [
    ["no browser headers", {}, 200],
    ["Origin of the console", { origin: own }, 200],
    ["foreign Origin", { origin: "http://evil.example" }, 403],
    ["Origin null", { origin: "null" }, 403],
    ["Origin of the console over https", { origin: own.replace("http:", "https:") }, 403],
    ["Sec-Fetch-Site same-origin", { "sec-fetch-site": "same-origin" }, 200],
    ["Sec-Fetch-Site none", { "sec-fetch-site": "none" }, 200],
    ["Sec-Fetch-Site same-site", { "sec-fetch-site": "same-site" }, 403],
    ["Sec-Fetch-Site cross-site", { "sec-fetch-site": "cross-site" }, 403],
    ["Sec-Fetch-Site cross-site with the console's Origin", { origin: own, "sec-fetch-site": "cross-site" }, 403],
  ];
  for (const [label, headers, status] of cases) {
    for (const path of ["/", `/r/${RECORD}`]) {
      expect((await raw(hex, path, { headers: { cookie, ...headers } })).status, `${label} on ${path}`).toBe(status);
    }
  }

  const upgrades: ReadonlyArray<readonly [string, Record<string, string>, number]> = [
    ["the console's Origin", { origin: own }, 101],
    ["no Origin", {}, 403],
    ["foreign Origin", { origin: "http://evil.example" }, 403],
    ["Origin null", { origin: "null" }, 403],
    ["the console's Origin and cross-site", { origin: own, "sec-fetch-site": "cross-site" }, 403],
  ];
  for (const [label, headers, status] of upgrades) {
    expect(await upgrade(hex, { cookie, ...headers }), `socket upgrade with ${label}`).toBe(status);
  }
});

test("a page on another origin cannot read the console or open its socket", async ({ hex, browser }) => {
  // Signed in on the console's origin: the cookie is there, and the browser still must not carry it across.
  const evil = await unguardedPage(browser, hex);
  try {
    await evil.route("http://evil.test/**", (route) =>
      route.fulfill({ contentType: "text/html", body: "<!doctype html><title>elsewhere</title>" }),
    );
    await evil.goto("http://evil.test/");
    const statuses: number[] = [];
    evil.on("response", (response) => {
      if (response.url().startsWith(hex.origin)) statuses.push(response.status());
    });

    const socket = await evil.evaluate(
      (url) =>
        new Promise<string>((resolve) => {
          const attempt = new WebSocket(url, "hex.console.v1");
          attempt.onopen = () => {
            resolve("open");
          };
          attempt.onmessage = () => {
            resolve("message");
          };
          attempt.onclose = (event) => {
            resolve(`closed ${String(event.code)}`);
          };
          setTimeout(() => {
            resolve("no answer");
          }, 10_000);
        }),
      `ws://127.0.0.1:${String(hex.port)}/ws/v1`,
    );
    expect(socket, "the cross-site socket").toBe("closed 1006");

    await evil.evaluate(
      (url) =>
        fetch(url, { mode: "no-cors", credentials: "include" }).then(
          () => "sent",
          () => "failed",
        ),
      `${hex.origin}/r/${RECORD}`,
    );
    // A browser may stop the request itself (private-network rules); an answer that did arrive must be a refusal.
    expect(statuses.every((status) => status === 401 || status === 403), `statuses ${statuses.join(",")}`).toBe(true);
  } finally {
    await evil.context().close();
  }
});

test("the policy headers are sent exactly and the browser enforces CSP and Trusted Types", async ({ hex, browser, page }) => {
  const response = await hex.open(page, `/r/${RECORD}`);
  const headers = response?.headers() ?? {};
  const port = String(hex.port);
  const frameHash = /\/d\/([0-9a-f]{16})\/frame\.html/.exec(headers["content-security-policy"] ?? "")?.[1] ?? "";
  expect(frameHash).not.toBe("");
  // The hash read from the policy must be the one the frame route serves.
  expect((await raw(hex, `/d/${frameHash}/frame.html`)).status, "the frame at the policy's hash").toBe(200);
  expect(headers["content-security-policy"]).toBe(
    "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; " +
      `connect-src 'self' ws://127.0.0.1:${port} ws://localhost:${port}; base-uri 'none'; form-action 'none'; ` +
      `frame-src http://127.0.0.1:${port}/d/${frameHash}/frame.html http://localhost:${port}/d/${frameHash}/frame.html; ` +
      "frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types hex-morph",
  );
  expect(headers["x-content-type-options"]).toBe("nosniff");
  expect(headers["referrer-policy"]).toBe("no-referrer");
  expect(headers["cross-origin-resource-policy"]).toBe("same-origin");
  expect(headers["cross-origin-opener-policy"]).toBe("same-origin");
  expect(headers["cache-control"]).toBe("no-store");

  // A page that is not watched by the console guard: the violations below are the point.
  const probe = await unguardedPage(browser, hex);
  try {
    await probe.goto(`${hex.origin}/r/${RECORD}`);
    await expect(probe.locator("hex-shell")).toHaveAttribute("data-conn", "open");
    const outcome = await probe.evaluate(async () => {
      const errors: string[] = [];
      const violations: string[] = [];
      document.addEventListener("securitypolicyviolation", (event) => {
        violations.push(event.violatedDirective);
      });
      const attempt = (name: string, run: () => void): void => {
        try {
          run();
        } catch (error) {
          errors.push(`${name}: ${error instanceof Error ? error.name : "thrown"}`);
        }
      };
      const types: unknown = Reflect.get(window, "trustedTypes");
      const supported = typeof types === "object" && types !== null;
      attempt("script", () => {
        const script = document.createElement("script");
        script.textContent = "window.__ranScript = true";
        document.head.append(script);
      });
      attempt("handler", () => {
        const image = document.createElement("img");
        image.setAttribute("onerror", "window.__ranHandler = true");
        image.setAttribute("src", "x");
        document.body.append(image);
      });
      // No eval attempt: the driver evaluates this function with the page's eval restriction lifted.
      attempt("policy", () => {
        const create: unknown = supported ? Reflect.get(types, "createPolicy") : undefined;
        if (typeof create === "function") Reflect.apply(create, types, ["evil", { createHTML: (text: string) => text }]);
      });
      await new Promise<void>((resolve) => {
        setTimeout(resolve, 300);
      });
      const ran = ["__ranScript", "__ranHandler"].filter((key) => Reflect.get(window, key) === true);
      return { errors, violations, ran, supported };
    });
    expect(outcome.ran, "injected code that ran in the page").toEqual([]);
    if (outcome.supported) {
      expect(outcome.errors.map((error) => error.split(":")[0])).toEqual(
        expect.arrayContaining(["script", "handler", "policy"]),
      );
    } else {
      // An engine without Trusted Types still stops the inline script and the handler through script-src.
      expect(outcome.violations.length, "violations reported by an engine without Trusted Types").toBeGreaterThan(0);
    }
  } finally {
    await probe.context().close();
  }
});

test("raw HTML and javascript: links in a record stay inert and nothing leaves the origin", async ({ hex, page }) => {
  const left = offOrigin(page, hex);
  const dialogs: string[] = [];
  page.on("dialog", (dialog) => {
    dialogs.push(dialog.message());
    void dialog.dismiss();
  });
  await hex.open(page, `/r/${HOSTILE}`);
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const record = page.locator("#record");
  await expect(record).toBeVisible();

  await expect(record.locator("script, iframe, object, embed"), "active elements in the rendered record").toHaveCount(0);
  const handlers = await record.evaluate((root) =>
    [...root.querySelectorAll("*")].flatMap((element) =>
      element.getAttributeNames().filter((name) => name.startsWith("on")).map((name) => `${element.localName}[${name}]`),
    ),
  );
  expect(handlers, "event-handler attributes in the rendered record").toEqual([]);

  const hrefs = await record.locator("a[href]").evaluateAll((links) => links.map((link) => link.getAttribute("href") ?? ""));
  expect(hrefs.length, "the record keeps its safe links").toBeGreaterThan(0);
  for (const href of hrefs) {
    expect(href, "every link target is http, https, rooted or an anchor").toMatch(/^(https?:\/\/|\/(?!\/)|#)/i);
  }
  const sources = await record.locator("img[src]").evaluateAll((images) => images.map((image) => image.getAttribute("src") ?? ""));
  for (const source of sources) {
    expect(source, "every image of the record is served by the console").toMatch(/^\/(?!\/)/);
  }

  // The page is idle and the injected code had its chance to run.
  await expect(page.locator("hex-shell")).toHaveAttribute("data-conn", "open");
  const ran: unknown = await page.evaluate((): unknown => {
    const value: unknown = Reflect.get(window, "__ran");
    return value;
  });
  expect(ran, "code that ran in the page").toBeUndefined();
  expect(dialogs, "dialogs the record opened").toEqual([]);
  expect(left, "requests that left the console's origin").toEqual([]);
});

test("the session pages make no request to another origin", async ({ hex, page }) => {
  const left = offOrigin(page, hex);
  for (const path of ["/", "/inbox", "/activity", `/r/${RECORD}`, `/r/${HOSTILE}`, "/gallery"]) {
    await hex.open(page, path);
    await page.waitForLoadState("networkidle");
  }
  expect(left, "requests that left the console's origin").toEqual([]);
});
