// What the console specs share beyond the server harness: the frames a page's
// socket carries, a way to drop that socket, a second client that speaks the
// protocol by hand, and the records the specs edit.

import type { Page } from "@playwright/test";
import { ulid } from "../../web/core/ulid.ts";

export type Json = Record<string, unknown>;

export function isJson(value: unknown): value is Json {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The `data` object of an envelope, `{}` when it has none. */
export function dataOf(frame: Json): Json {
  const data = frame["data"];
  return isJson(data) ? data : {};
}

/** A frame and the zero-based number of the socket (in opening order) that carried it. */
export interface Seen {
  readonly socket: number;
  readonly frame: Json;
}

export interface Wire {
  /** Frames the page sent, in order. */
  readonly sent: Seen[];
  /** Frames the page received, in order. */
  readonly received: Seen[];
  /** How many sockets the page has opened. */
  sockets(): number;
  /** The close code of every socket of the page that has closed, oldest first. */
  closes(): Promise<number[]>;
  /** Closes the page's live socket from its side, as a network drop would. */
  drop(): Promise<void>;
}

const DROP_CODE = 3000;

/** Starts recording the page's console socket; call it before the page navigates. */
export async function watch(page: Page): Promise<Wire> {
  await page.addInitScript(() => {
    const Native = window.WebSocket;
    const record: { sockets: WebSocket[]; closes: number[] } = { sockets: [], closes: [] };
    Reflect.set(window, "__hexWire", record);
    // The untouched constructor, for a second client that must not count as the page's socket.
    Reflect.set(window, "__hexNativeWebSocket", Native);
    class Watched extends Native {
      constructor(url: string | URL, protocols?: string | string[]) {
        super(url, protocols);
        record.sockets.push(this);
        this.addEventListener("close", (event) => {
          record.closes.push(event.code);
        });
      }
    }
    window.WebSocket = Watched;
  });

  const sent: Seen[] = [];
  const received: Seen[] = [];
  let opened = 0;
  const parse = (payload: string | Buffer): Json | undefined => {
    try {
      const frame: unknown = JSON.parse(typeof payload === "string" ? payload : payload.toString("utf8"));
      return isJson(frame) ? frame : undefined;
    } catch {
      return undefined;
    }
  };
  page.on("websocket", (socket) => {
    const number = opened;
    opened += 1;
    socket.on("framesent", ({ payload }) => {
      const frame = parse(payload);
      if (frame !== undefined) sent.push({ socket: number, frame });
    });
    socket.on("framereceived", ({ payload }) => {
      const frame = parse(payload);
      if (frame !== undefined) received.push({ socket: number, frame });
    });
  });

  return {
    sent,
    received,
    sockets: () => opened,
    closes: () =>
      page.evaluate(() => {
        const record: unknown = Reflect.get(window, "__hexWire");
        const closes: unknown = typeof record === "object" && record !== null ? Reflect.get(record, "closes") : [];
        return Array.isArray(closes) ? closes.filter((code): code is number => typeof code === "number") : [];
      }),
    drop: () =>
      page.evaluate((code) => {
        const record: unknown = Reflect.get(window, "__hexWire");
        const sockets: unknown = typeof record === "object" && record !== null ? Reflect.get(record, "sockets") : [];
        const live: unknown = Array.isArray(sockets) ? sockets.at(-1) : undefined;
        if (!(live instanceof WebSocket)) throw new Error("the page has opened no socket");
        live.close(code);
      }, DROP_CODE),
  };
}

/** The first frame of `type` among `seen`, optionally narrowed to one socket. */
export function find(seen: readonly Seen[], type: string, where: (frame: Json) => boolean = () => true): Json | undefined {
  return seen.find(({ frame }) => frame["type"] === type && where(frame))?.frame;
}

/** The ack the page received for the action it sent as `id`. */
export function ackOf(wire: Wire, id: string): Json | undefined {
  return find(wire.received, "ack", (frame) => frame["re"] === id);
}

/** The most recent action of `type` the page sent. */
export function lastSent(wire: Wire, type: string): Json | undefined {
  return wire.sent.findLast(({ frame }) => frame["type"] === type)?.frame;
}

export function idOf(frame: Json | undefined): string {
  const id = frame?.["id"];
  if (typeof id !== "string") throw new Error("the frame has no id");
  return id;
}

export interface Action {
  readonly type: string;
  readonly data: Json;
  /** A fixed action id, to send the same action twice; default a fresh ULID. */
  readonly id?: string;
}

const hello = (version = 1): Json => ({
  schema_version: version,
  id: ulid(),
  type: "hello",
  data: { subscriptions: [], pending_actions: [] },
});

/**
 * A second client on its own socket from inside `page` (so it carries the page's
 * credential): hello, then every action at once, resolving to the acks in order.
 */
export async function peerSend(page: Page, actions: readonly Action[]): Promise<Json[]> {
  const frames = actions.map(({ type, data, id }) => ({ schema_version: 1, id: id ?? ulid(), type, data }));
  const acks = await page.evaluate(
    ({ first, send }) =>
      new Promise<unknown[]>((resolve, reject) => {
        const stored: unknown = Reflect.get(window, "__hexNativeWebSocket");
        const Native = typeof stored === "function" ? (stored as typeof WebSocket) : WebSocket;
        const socket = new Native(`ws://${location.host}/ws/v1`, "hex.console.v1");
        const got = new Map<string, unknown>();
        const timer = setTimeout(() => {
          socket.close();
          reject(new Error(`no ack for every action within 10 s; got ${String(got.size)} of ${String(send.length)}`));
        }, 10_000);
        socket.onmessage = (event) => {
          const frame: unknown = JSON.parse(String(event.data));
          const type: unknown = typeof frame === "object" && frame !== null ? Reflect.get(frame, "type") : undefined;
          if (type === "welcome") {
            socket.send(JSON.stringify(first));
            for (const action of send) socket.send(JSON.stringify(action));
          } else if (type === "ack" && typeof frame === "object" && frame !== null) {
            got.set(String(Reflect.get(frame, "re")), frame);
            if (send.every((action) => got.has(action.id))) {
              clearTimeout(timer);
              socket.close();
              resolve(send.map((action) => got.get(action.id)));
            }
          }
        };
      }),
    { first: hello(), send: frames },
  );
  return acks.map((ack) => {
    if (!isJson(ack)) throw new Error("an ack is not an object");
    return ack;
  });
}

/** Opens a second client that sends `first` as its opening frame and resolves to the code the server closes with. */
export function peerClose(page: Page, first: Json): Promise<number> {
  return page.evaluate(
    (opening) =>
      new Promise<number>((resolve, reject) => {
        const stored: unknown = Reflect.get(window, "__hexNativeWebSocket");
        const Native = typeof stored === "function" ? (stored as typeof WebSocket) : WebSocket;
        const socket = new Native(`ws://${location.host}/ws/v1`, "hex.console.v1");
        const timer = setTimeout(() => {
          socket.close();
          reject(new Error("the server did not close the socket within 10 s"));
        }, 10_000);
        socket.onmessage = (event) => {
          const frame: unknown = JSON.parse(String(event.data));
          if (typeof frame === "object" && frame !== null && Reflect.get(frame, "type") === "welcome") {
            socket.send(JSON.stringify(opening));
          }
        };
        socket.onclose = (event) => {
          clearTimeout(timer);
          resolve(event.code);
        };
      }),
    first,
  );
}

/** A `hello` with a schema version the server does not speak. */
export const unsupportedHello = (): Json => hello(99);

/** The `hex console input` frames inside one hook output's context text. */
export interface Frame {
  readonly id: string;
  readonly kind: string;
  readonly state: string;
  readonly credential: string;
  readonly text: string;
}

const FRAME_HEAD = /^hex console input id=(\S+) kind=(\S+) state=(\S+) credential=(\S+) at=/;

export function framesIn(output: unknown): Frame[] {
  const hook = isJson(output) ? output["hookSpecificOutput"] : undefined;
  const context = isJson(hook) ? hook["additionalContext"] : undefined;
  if (typeof context !== "string") return [];
  return context.split(/\n\n(?=hex console input )/).flatMap((text) => {
    const head = FRAME_HEAD.exec(text);
    const [, id, kind, state, credential] = head ?? [];
    return id !== undefined && kind !== undefined && state !== undefined && credential !== undefined
      ? [{ id, kind, state, credential, text }]
      : [];
  });
}

/** Where the specs' records live and what they hold. */
export const RECORD_PATH = "docs/interactive.md";

export const PARAGRAPH = "Select any words in this paragraph and comment.";

export function recordText(paragraph: string = PARAGRAPH, alpha = "Alpha", approve = "Approve"): string {
  return [
    "# Interactive record",
    "",
    paragraph,
    "",
    `\`\`\`hex-button {#approve label="${approve}" tone=primary}`,
    "```",
    "",
    ':::choice{#pick submit="Send"}',
    `\`\`\`hex-option {value=a label="${alpha}" recommended=true}`,
    "```",
    '```hex-option {value=b label="Beta"}',
    "```",
    ":::",
    "",
  ].join("\n");
}

/** Selects the first occurrence of `needle` inside one text node of the element `selector`. */
export async function select(page: Page, selector: string, needle: string): Promise<void> {
  await page.evaluate(
    ({ css, text }) => {
      const root = document.querySelector(css);
      if (root === null) throw new Error(`no ${css}`);
      root.scrollIntoView({ block: "center" });
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
        const at = node instanceof Text ? node.data.indexOf(text) : -1;
        if (at >= 0) {
          document.getSelection()?.setBaseAndExtent(node, at, node, at + text.length);
          return;
        }
      }
      throw new Error(`no text "${text}" in ${css}`);
    },
    { css: selector, text: needle },
  );
}
