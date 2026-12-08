// Pairing in the browser, in each engine, against the page server: the file
// page the opener shows, the device key and the cookie, the lost-key repair
// with one click, a private window refused with its message, and pairing that
// completes whatever `navigator.storage.persist()` does.
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures.ts";
import type { GateHome, Opener } from "./fixtures.ts";

const PRIVATE_WINDOW = "Private windows cannot pair. Open hex-gate in a normal window.";
const DAY_S = 86_400;

interface Pairing {
  id: string;
  cookie_sha256: string;
  device_jwk: { x: string; y: string };
}

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

/** The pairings the daemon has stored; none before the first one. */
async function stored(home: GateHome): Promise<Pairing[]> {
  const path = join(home.env["XDG_STATE_HOME"] ?? "", "hex-gate", "pairings.json");
  let text: string;
  try {
    text = await readFile(path, "utf8");
  } catch (error) {
    if (isObject(error) && error["code"] === "ENOENT") return [];
    throw error;
  }
  const file: unknown = JSON.parse(text);
  if (!isObject(file) || !Array.isArray(file["pairings"])) throw new Error("pairings.json has no pairings array");
  return file["pairings"] as Pairing[];
}

/** A page on the gate origin asks for a pairing page, as the 401 page's button does. */
async function askForPairing(page: Page): Promise<void> {
  await page.goto("/pair");
  const status = await page.evaluate(async () => {
    const response = await fetch("/pair/request", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: "{}",
      signal: AbortSignal.timeout(10_000),
    });
    return response.status;
  });
  expect(status).toBe(202);
}

/** The opened file page submits its code, the pairing page makes the key, and the browser lands on `/`. */
async function pairFromFilePage(page: Page, opener: Opener): Promise<void> {
  await askForPairing(page);
  await opener.open(page);
  await page.waitForURL((url) => url.pathname === "/" && url.hostname === "hex-gate.localhost");
}

async function gateCookie(page: Page): Promise<{ value: string; expires: number; httpOnly: boolean; secure: boolean; sameSite: string; path: string; domain: string }> {
  const cookies = await page.context().cookies();
  const found = cookies.filter((cookie) => cookie.name === "hex_gate");
  expect(found).toHaveLength(1);
  const [cookie] = found;
  if (cookie === undefined) throw new Error("no hex_gate cookie");
  return cookie;
}

interface KeyView {
  extractable: boolean;
  x: string | undefined;
  y: string | undefined;
}

/** The device key IndexedDB `hex-gate` holds, or `null`. */
async function deviceKey(page: Page): Promise<KeyView | null> {
  return page.evaluate(async () => {
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      const opening = indexedDB.open("hex-gate", 1);
      opening.onupgradeneeded = (): void => {
        opening.result.createObjectStore("keys");
      };
      opening.onsuccess = (): void => {
        resolve(opening.result);
      };
      opening.onerror = (): void => {
        reject(opening.error ?? new Error("indexedDB"));
      };
    });
    const pair = await new Promise<unknown>((resolve, reject) => {
      const request = db.transaction("keys").objectStore("keys").get("device");
      request.onsuccess = (): void => {
        resolve(request.result as unknown);
      };
      request.onerror = (): void => {
        reject(request.error ?? new Error("indexedDB"));
      };
    });
    db.close();
    if (pair === undefined) return null;
    const keys = pair as CryptoKeyPair;
    const jwk = await crypto.subtle.exportKey("jwk", keys.publicKey);
    return { extractable: keys.privateKey.extractable, x: jwk.x, y: jwk.y };
  });
}

const sha256 = (text: string): string => createHash("sha256").update(text).digest("hex");

test("automatic pairing from the file page makes a key, a cookie and one pairing, with no input", async ({ page, launch, opener, gateHome, ledger }) => {
  await launch.pages();
  await pairFromFilePage(page, opener);

  const cookie = await gateCookie(page);
  expect(cookie).toMatchObject({ httpOnly: true, secure: false, sameSite: "Strict", path: "/", domain: "hex-gate.localhost" });
  const days = (cookie.expires - Date.now() / 1000) / DAY_S;
  expect(days).toBeGreaterThan(29);
  expect(days).toBeLessThanOrEqual(30.01);

  const key = await deviceKey(page);
  expect(key).not.toBeNull();
  expect(key?.extractable).toBe(false);
  const pairings = await stored(gateHome);
  expect(pairings).toHaveLength(1);
  expect(pairings[0]?.cookie_sha256).toBe(sha256(cookie.value));
  expect(pairings[0]?.device_jwk).toEqual({ ...pairings[0]?.device_jwk, x: key?.x, y: key?.y });

  // The cookie alone opens a gate page, and a paired browser is told what to do when its key goes.
  const lost = await page.goto("/pair/lost");
  expect(lost?.status()).toBe(200);
  await expect(page.getByRole("heading", { name: "This browser lost its key" })).toBeVisible();

  expect(ledger.inputs).toEqual([]);
});

for (const outcome of ["resolves false", "never settles"] as const) {
  test(`pairing completes when persist() ${outcome}`, async ({ page, launch, opener, gateHome, browserName }) => {
    await page.addInitScript((never) => {
      Object.defineProperty(StorageManager.prototype, "persist", {
        configurable: true,
        value: (): Promise<boolean> => {
          sessionStorage.setItem("persist-calls", String(Number(sessionStorage.getItem("persist-calls") ?? "0") + 1));
          return never ? new Promise<boolean>(() => undefined) : Promise.resolve(false);
        },
      });
    }, outcome === "never settles");
    await launch.pages();
    await pairFromFilePage(page, opener);

    expect(await stored(gateHome)).toHaveLength(1);
    const calls = await page.evaluate(() => Number(sessionStorage.getItem("persist-calls") ?? "0"));
    // Only Chromium asks; the others have no silent grant to ask for.
    expect(calls).toBe(browserName === "chromium" ? 1 : 0);
  });
}

test("pairing completes when sessionStorage refuses a write", async ({ page, launch, opener, gateHome }) => {
  await page.addInitScript(() => {
    Object.defineProperty(Storage.prototype, "setItem", {
      configurable: true,
      value: (): never => {
        throw new DOMException("the quota is exceeded", "QuotaExceededError");
      },
    });
  });
  await launch.pages();
  await pairFromFilePage(page, opener);

  expect(await stored(gateHome)).toHaveLength(1);
  expect(await gateCookie(page)).toBeDefined();
});

const PRIVATE_STUBS = {
  "throws": (): void => {
    Object.defineProperty(IDBFactory.prototype, "open", {
      configurable: true,
      value: (): never => {
        throw new DOMException("the database cannot be opened", "InvalidStateError");
      },
    });
  },
  "fails the request": (): void => {
    Object.defineProperty(IDBFactory.prototype, "open", {
      configurable: true,
      value: (): object => {
        const request: { onerror?: (event: Event) => void } = {};
        setTimeout(() => request.onerror?.(new Event("error")), 0);
        return request;
      },
    });
  },
} as const;

for (const [how, stub] of Object.entries(PRIVATE_STUBS)) {
  test(`a private window whose IndexedDB ${how} is refused with its message and nothing is paired`, async ({ page, launch, opener, gateHome }) => {
    await page.addInitScript(stub);
    await launch.pages();
    await askForPairing(page);
    await opener.open(page);

    await expect(page.locator("#status")).toHaveText(PRIVATE_WINDOW);
    expect(new URL(page.url()).pathname).toBe("/pair");
    expect(await stored(gateHome)).toEqual([]);
    expect((await page.context().cookies()).filter((cookie) => cookie.name === "hex_gate")).toEqual([]);
  });
}

test("a pairing the daemon refuses at the finish leaves the paired browser's key and cookie as they were", async ({ page, launch, opener, gateHome }) => {
  await launch.pages();
  await pairFromFilePage(page, opener);
  const [first] = await stored(gateHome);
  const cookie = (await gateCookie(page)).value;
  const key = await deviceKey(page);
  expect(first).toBeDefined();
  expect(key).not.toBeNull();

  await page.route("**/pair/finish", (route) =>
    route.fulfill({ status: 500, contentType: "application/json", body: "{}" }),
  );
  // The repair button is the one way to a second pairing page right after the first.
  await page.goto("/pair/lost");
  await page.getByRole("button", { name: "Pair this browser again" }).click();
  await expect(page.locator("#status")).toContainText("A pairing page opened");
  await opener.open(page);

  await expect(page.locator("#status")).toHaveAttribute("data-tone", "error");
  expect(new URL(page.url()).pathname).toBe("/pair");
  expect(await deviceKey(page)).toEqual(key);
  expect((await gateCookie(page)).value).toBe(cookie);
  expect((await stored(gateHome)).map((pairing) => pairing.id)).toEqual([first?.id]);
});

test("a lost key is repaired with one click and the old pairing is replaced", async ({ page, launch, opener, gateHome, ledger }) => {
  await launch.pages();
  await pairFromFilePage(page, opener);
  const [first] = await stored(gateHome);
  const oldCookie = (await gateCookie(page)).value;
  expect(first).toBeDefined();

  // The browser keeps its cookie and loses its key.
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const deleting = indexedDB.deleteDatabase("hex-gate");
        deleting.onsuccess = (): void => {
          resolve();
        };
        deleting.onerror = (): void => {
          reject(deleting.error ?? new Error("indexedDB"));
        };
      }),
  );
  expect(await deviceKey(page)).toBeNull();

  const lost = await page.goto("/pair/lost");
  expect(lost?.status()).toBe(200);
  const inputsBefore = ledger.inputs.length;
  await page.getByRole("button", { name: "Pair this browser again" }).click();
  await expect(page.locator("#status")).toContainText("A pairing page opened");

  await opener.open(page);
  await page.waitForURL((url) => url.pathname === "/" && url.hostname === "hex-gate.localhost");

  // One click in all: the repair button.
  expect(ledger.inputs.length - inputsBefore).toBe(1);
  const pairings = await stored(gateHome);
  expect(pairings).toHaveLength(1);
  expect(pairings[0]?.id).not.toBe(first?.id);
  const cookie = await gateCookie(page);
  expect(cookie.value).not.toBe(oldCookie);
  expect(pairings[0]?.cookie_sha256).toBe(sha256(cookie.value));
  const key = await deviceKey(page);
  expect(key?.extractable).toBe(false);
  expect(pairings[0]?.device_jwk).toEqual({ ...pairings[0]?.device_jwk, x: key?.x, y: key?.y });
});

test("the 401 page's button asks for a pairing page with one request and the page pairs the browser", async ({ page, launch, opener, gateHome }) => {
  await launch.pages();
  const asks: string[] = [];
  page.on("request", (request) => {
    if (request.method() === "POST" && new URL(request.url()).pathname === "/pair/request") asks.push(request.url());
  });
  const refused = await page.goto("/");
  expect(refused?.status()).toBe(401);

  await page.getByRole("button", { name: "Pair this browser" }).click();
  await expect(page.locator("#status")).toContainText("A pairing page opened");
  expect(asks).toHaveLength(1);
  await expect(page.getByRole("button", { name: "Pair this browser" })).toBeDisabled();

  await opener.open(page);
  await page.waitForURL((url) => url.pathname === "/" && url.hostname === "hex-gate.localhost");
  expect(asks).toHaveLength(1);
  expect(await stored(gateHome)).toHaveLength(1);
});

test("a browser whose cookie expired but whose key is kept is renewed silently by the 401 page", async ({ page, launch, opener, gateHome, ledger }) => {
  await launch.pages();
  await pairFromFilePage(page, opener);
  const [first] = await stored(gateHome);
  const oldCookie = (await gateCookie(page)).value;
  expect(first).toBeDefined();

  // The cookie ran out; the key in IndexedDB did not.
  await page.context().clearCookies();
  await page.evaluate(() => {
    sessionStorage.clear();
  });
  expect(await deviceKey(page)).not.toBeNull();
  const inputsBefore = ledger.inputs.length;
  const renewals: string[] = [];
  page.on("request", (request) => {
    if (request.method() === "POST" && new URL(request.url()).pathname === "/pair/renew") renewals.push(request.url());
  });

  // `/pair/lost` is a gate page the pairing routes serve: no cookie, so the 401 page.
  const refused = await page.goto("/pair/lost");
  expect(refused?.status()).toBe(401);
  // The page renews and reloads: the gate page comes back with no button.
  await expect(page.getByRole("heading", { name: "This browser lost its key" })).toBeVisible();
  await expect(page.locator("#request")).toHaveCount(0);

  expect(renewals).toHaveLength(2);
  const cookie = await gateCookie(page);
  expect(cookie.value).not.toBe(oldCookie);
  const pairings = await stored(gateHome);
  expect(pairings.map((pairing) => pairing.id)).toEqual([first?.id]);
  expect(pairings[0]?.cookie_sha256).toBe(sha256(cookie.value));
  expect(ledger.inputs.length).toBe(inputsBefore);
});

test("a renewal whose note sessionStorage refuses asks for a reload instead of reloading", async ({ page, launch, opener, gateHome }) => {
  await launch.pages();
  await pairFromFilePage(page, opener);
  await page.context().clearCookies();
  await page.evaluate(() => {
    sessionStorage.clear();
  });
  // A full store: reads work, writes throw. A reload here would renew and reload for ever.
  await page.addInitScript(() => {
    Object.defineProperty(Storage.prototype, "setItem", {
      configurable: true,
      value: (): never => {
        throw new DOMException("the quota is exceeded", "QuotaExceededError");
      },
    });
  });
  const renewed = page.waitForResponse(
    (response) => new URL(response.url()).pathname === "/pair/renew" && response.request().postData()?.includes("signature") === true,
  );

  const refused = await page.goto("/pair/lost");
  expect(refused?.status()).toBe(401);
  expect((await renewed).status()).toBe(200);
  await expect(page.locator("#status")).toContainText("Reload");
  await expect(page.locator("#request")).toHaveCount(1);
  const pairings = await stored(gateHome);
  expect(pairings[0]?.cookie_sha256).toBe(sha256((await gateCookie(page)).value));
});

test("a 401 page without a kept key stays put and offers the button", async ({ page, launch, opener }) => {
  await launch.pages();
  await pairFromFilePage(page, opener);
  await page.context().clearCookies();
  await page.evaluate(() => {
    sessionStorage.clear();
  });
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const deleting = indexedDB.deleteDatabase("hex-gate");
        deleting.onsuccess = (): void => {
          resolve();
        };
        deleting.onerror = (): void => {
          reject(deleting.error ?? new Error("indexedDB"));
        };
      }),
  );

  const refused = await page.goto("/pair/lost");
  expect(refused?.status()).toBe(401);
  await expect(page.getByRole("button", { name: "Pair this browser" })).toBeEnabled();
  expect((await page.context().cookies()).filter((cookie) => cookie.name === "hex_gate")).toEqual([]);
});
