import { build } from "esbuild";
import type { Page } from "@playwright/test";
import { expect, mockSocket, test } from "./fixtures.ts";

// hex.js exports nothing, so the shared runtime is exercised through a probe:
// the real core modules bundled for this test and injected before the page
// runs, with the shipped bundle replaced by an empty module.
const CORE = `${import.meta.dirname}/../web/core`;

const PROBE = `
import { HexElement, socketUrl } from "./element.ts";
import { installDelegation, registerAction } from "./actions.ts";
import { announce, showToast } from "./announce.ts";
import { startConnection } from "./connection.ts";
import { onAck, send } from "./socket.ts";

let socketOpen = false;
const NativeWebSocket = WebSocket;
globalThis.WebSocket = class extends NativeWebSocket {
  constructor(url, protocols) {
    super(url, protocols);
    this.addEventListener("open", () => {
      socketOpen = true;
    });
  }
};

const calls = [];
const acks = [];
let upgrades = 0;

class ProbeBox extends HexElement {
  upgrade() {
    upgrades += 1;
    const mark = document.createElement("span");
    mark.textContent = "upgraded";
    this.append(mark);
  }
}

function boot() {
  customElements.define("probe-box", ProbeBox);
  registerAction("probe.note", (context) => {
    calls.push({ type: context.type, path: context.path, control: context.control.id });
  });
  registerAction("probe.press", (context) => {
    if (context.type !== "click") return;
    const id = send("press", { path: context.path, control: context.control.id }, context.control);
    onAck(id, (ack) => {
      acks.push(ack);
    });
  });
  installDelegation(document);
  startConnection(socketUrl());
  globalThis.hexProbe = {
    socketOpen: () => socketOpen,
    calls: () => calls,
    acks: () => acks,
    upgrades: () => upgrades,
    announce,
    showToast,
  };
}

if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
else boot();
`;

interface ActionCall {
  type: string;
  path: string | undefined;
  control: string;
}

interface SeenAck {
  re: string;
  ok: boolean;
  outcome: string;
  error?: { class: string; retryable: boolean; message: string };
}

interface Probe {
  socketOpen(): boolean;
  calls(): ActionCall[];
  acks(): SeenAck[];
  upgrades(): number;
  announce(message: string): void;
  showToast(message: string, tone?: "ok" | "ask" | "live" | "fail"): void;
}

declare global {
  interface Window {
    hexProbe: Probe;
  }
}

const ULID = /^[0-9A-HJKMNP-TV-Z]{26}$/;

let bundled: Promise<string> | undefined;

async function bundleProbe(): Promise<string> {
  const result = await build({
    stdin: { contents: PROBE, resolveDir: CORE, loader: "ts" },
    bundle: true,
    format: "iife",
    platform: "browser",
    target: "es2022",
    write: false,
    logLevel: "silent",
  });
  const file = result.outputFiles[0];
  if (file === undefined) throw new Error("esbuild produced no output for the probe");
  return file.text;
}

async function useProbe(page: Page): Promise<void> {
  bundled ??= bundleProbe();
  await page.route(/\/assets\/[^/]+\/hex\.js$/, (route) =>
    route.fulfill({ status: 200, contentType: "text/javascript", body: "" }),
  );
  await page.addInitScript({ content: await bundled });
}

function isAction(frame: unknown, type: string): boolean {
  return typeof frame === "object" && frame !== null && Reflect.get(frame, "type") === type;
}

function actionId(frame: unknown): string {
  const id: unknown = typeof frame === "object" && frame !== null ? Reflect.get(frame, "id") : undefined;
  if (typeof id !== "string") throw new Error("the client frame has no id");
  return id;
}

test.describe("core runtime", () => {
  test("upgrades an element once, however often it moves", async ({ page }) => {
    await useProbe(page);
    await page.goto("/gallery");
    const result = await page.evaluate(() => {
      const host = document.querySelector("#ex-runtime-action");
      if (host === null) throw new Error("the runtime fixture is missing");
      const box = document.createElement("probe-box");
      host.append(box);
      host.append(box);
      box.remove();
      document.body.append(box);
      return { children: box.childElementCount, upgrades: window.hexProbe.upgrades() };
    });
    expect(result).toEqual({ children: 1, upgrades: 1 });
  });

  test("delegates clicks and input to one registered action, nearest data-path first", async ({ page }) => {
    await useProbe(page);
    await page.goto("/gallery");
    await page.evaluate(() => {
      const host = document.querySelector("#ex-runtime-action");
      if (host === null) throw new Error("the runtime fixture is missing");
      const wrap = document.createElement("div");
      wrap.dataset["path"] = "records/late.md";
      const button = document.createElement("button");
      button.type = "button";
      button.id = "late-note";
      button.dataset["act"] = "probe.note";
      const label = document.createElement("span");
      label.textContent = "Late note";
      button.append(label);
      const field = document.createElement("input");
      field.type = "text";
      field.id = "late-input";
      field.setAttribute("aria-label", "Late field");
      field.dataset["act"] = "probe.note";
      wrap.append(button, field);
      host.append(wrap);
    });

    await page.locator("#late-note span").click();
    expect(await page.evaluate(() => window.hexProbe.calls())).toEqual([
      { type: "click", path: "records/late.md", control: "late-note" },
    ]);

    await page.locator("#late-input").fill("x");
    expect(await page.evaluate(() => window.hexProbe.calls())).toEqual([
      { type: "click", path: "records/late.md", control: "late-note" },
      { type: "input", path: "records/late.md", control: "late-input" },
    ]);
  });

  test("send marks the control busy until the applied ack arrives", async ({ page }) => {
    const socket = await mockSocket(page);
    await useProbe(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await expect.poll(() => page.evaluate(() => window.hexProbe.socketOpen())).toBe(true);

    const button = page.locator("#probe-press");
    await expect(button).not.toHaveAttribute("aria-busy");
    await button.click();
    await expect(button).toHaveAttribute("aria-busy", "true");

    const frame = await socket.waitForFrame((candidate) => isAction(candidate, "press"));
    expect(frame).toMatchObject({
      schema_version: 1,
      type: "press",
      data: { path: "records/example.md", control: "probe-press" },
    });
    const id = actionId(frame);
    expect(id).toMatch(ULID);
    await expect(button).toHaveAttribute("aria-busy", "true");

    socket.send({ type: "ack", re: id, ok: true, outcome: "applied" });
    await expect(button).not.toHaveAttribute("aria-busy");
    expect(await page.evaluate(() => window.hexProbe.acks())).toMatchObject([
      { re: id, ok: true, outcome: "applied" },
    ]);
  });

  test("send releases the control on a not_applied ack and passes the error on", async ({ page }) => {
    const socket = await mockSocket(page);
    await useProbe(page);
    await page.goto("/gallery?ws=1");
    await socket.waitForConnection();
    await expect.poll(() => page.evaluate(() => window.hexProbe.socketOpen())).toBe(true);

    const button = page.locator("#probe-press");
    await button.click();
    const id = actionId(await socket.waitForFrame((candidate) => isAction(candidate, "press")));
    await expect(button).toHaveAttribute("aria-busy", "true");

    socket.send({
      type: "ack",
      re: id,
      ok: false,
      outcome: "not_applied",
      error: { class: "conflict", retryable: false, message: "The text changed." },
    });
    await expect(button).not.toHaveAttribute("aria-busy");
    expect(await page.evaluate(() => window.hexProbe.acks())).toMatchObject([
      { re: id, ok: false, outcome: "not_applied", error: { class: "conflict" } },
    ]);
  });

  test("announce writes the latest message into the one polite live region", async ({ page }) => {
    await useProbe(page);
    await page.goto("/gallery");
    const region = page.locator("hex-status");
    await expect(region).toHaveCount(1);
    await expect(region).toBeEmpty();
    await expect(region).toHaveAttribute("role", "status");
    await expect(region).toHaveAttribute("aria-live", "polite");
    await expect(region).toHaveAttribute("aria-atomic", "true");
    await expect(page.locator("[data-block] hex-status")).toHaveCount(0);

    await page.evaluate(() => {
      window.hexProbe.announce("first");
      window.hexProbe.announce("second");
    });
    await expect(region).toHaveText("second");
  });

  test("announce says an identical message again in a second burst", async ({ page }) => {
    await useProbe(page);
    await page.goto("/gallery");
    const region = page.locator("hex-status");
    // The region must be seen empty between the two writes, or a screen reader hears one.
    await page.evaluate(() => {
      const seen: string[] = [];
      new MutationObserver(() => seen.push(document.querySelector("hex-status")?.textContent ?? "")).observe(
        document.querySelector("hex-status") as Node,
        { childList: true, characterData: true, subtree: true },
      );
      Reflect.set(window, "regionSeen", seen);
      window.hexProbe.announce("Copied");
    });
    await expect(region).toHaveText("Copied");
    await page.evaluate(() => {
      window.hexProbe.announce("Copied");
    });
    await expect.poll(() => page.evaluate(() => (Reflect.get(window, "regionSeen") as string[]).join("|"))).toBe(
      "Copied||Copied",
    );
  });

  test("showToast keeps the newest few toasts and sends every message to the live region", async ({ page }) => {
    await useProbe(page);
    await page.goto("/gallery");
    await page.evaluate(() => {
      for (let n = 1; n <= 7; n++) window.hexProbe.showToast(`Failure ${n.toString()}`, "fail");
    });
    const toasts = page.locator("[data-toasts] .toast");
    await expect(toasts).toHaveCount(4);
    await expect(toasts.first()).toContainText("Failure 4");
    await expect(toasts.last()).toContainText("Failure 7");
    await expect(page.locator("hex-status")).toHaveText("Failure 7");
    // A second burst after the first was announced still reaches the region.
    await page.evaluate(() => {
      window.hexProbe.showToast("Failure 8", "fail");
    });
    await expect(page.locator("hex-status")).toHaveText("Failure 8");
    await expect(toasts).toHaveCount(4);
  });

  test("showToast announces even when the page has no toast container", async ({ page }) => {
    await useProbe(page);
    await page.goto("/gallery");
    await page.evaluate(() => {
      document.querySelector("[data-toasts]")?.remove();
      window.hexProbe.showToast("No host here", "fail");
    });
    await expect(page.locator("hex-status")).toHaveText("No host here");
  });
});

test.describe("without script", () => {
  test.use({ javaScriptEnabled: false });

  test("every section reads and every in-page link has a target", async ({ page }) => {
    await page.goto("/gallery");
    // One round trip: a locator loop per section and per link took 14 to 20 s with the diagram sections.
    const { count, unread, missing } = await page.evaluate(() => {
      const sections = [...document.querySelectorAll<HTMLElement>("main section[id^='g-']")];
      const unread = sections.flatMap((section) => {
        const heading = section.querySelector("h2");
        const reads =
          section.checkVisibility({ checkVisibilityCSS: true }) &&
          heading !== null &&
          heading.checkVisibility({ checkVisibilityCSS: true }) &&
          section.innerText.trim() !== "";
        return reads ? [] : [section.id];
      });
      const missing = [...document.querySelectorAll("a[href^='#']")].flatMap((link) => {
        const href = link.getAttribute("href") ?? "";
        return href !== "#" && document.querySelector(href) !== null ? [] : [href];
      });
      return { count: sections.length, unread, missing };
    });
    expect(count, "gallery sections").toBeGreaterThan(0);
    expect(unread, "sections that do not read").toEqual([]);
    expect(missing, "in-page links without a target").toEqual([]);
  });
});
