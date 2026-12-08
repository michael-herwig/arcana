import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

// element.ts extends HTMLElement at import time; node has none.
Reflect.set(globalThis, "HTMLElement", class { readonly stub = true; });
const { socketUrl } = await import("./element.ts");

function page(href: string, wsAttribute: string | null): Document {
  const location = new URL(href);
  const shell = {
    getAttribute: (name: string) => (name === "data-ws" ? wsAttribute : null),
  };
  return { location, querySelector: () => shell } as unknown as Document;
}

for (const [name, href, ws, want] of [
  ["a relative path becomes a ws URL on the page host", "http://127.0.0.1:8080/gallery", "/ws/v1", "ws://127.0.0.1:8080/ws/v1"],
  ["an https page gets wss", "https://console.example/x", "/ws/v1", "wss://console.example/ws/v1"],
  ["an absolute same-host URL is kept", "http://127.0.0.1:8080/", "http://127.0.0.1:8080/ws/v1", "ws://127.0.0.1:8080/ws/v1"],
  ["a wss data-ws on an https page stays wss", "https://console.example/", "wss://console.example/ws/v1", "wss://console.example/ws/v1"],
  ["a missing data-ws means no socket", "http://127.0.0.1:8080/", null, undefined],
  ["an empty data-ws means no socket", "http://127.0.0.1:8080/", "", undefined],
  ["another host is refused", "http://127.0.0.1:8080/", "https://other.example/ws", undefined],
  ["another port is refused", "http://127.0.0.1:8080/", "ws://127.0.0.1:9/ws", undefined],
] as const) {
  test(`socketUrl: ${name}`, () => {
    const warn = console.warn;
    console.warn = () => undefined;
    try {
      assert.equal(socketUrl(page(href, ws)), want);
    } finally {
      console.warn = warn;
    }
  });
}
