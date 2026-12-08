// Element base and page context. Server HTML is the source of truth: an
// element upgrades what is already in the DOM and attaches no listeners; the
// delegated ones in actions.ts do that for every element at once. The listeners
// that cannot be delegated are named in contracts/runtime.md (Listeners).

export class HexElement extends HTMLElement {
  #upgraded = false;

  // A morph move disconnects and reconnects the node; upgrading again would
  // double whatever the first run added.
  connectedCallback(): void {
    if (this.#upgraded) return;
    this.#upgraded = true;
    this.upgrade();
  }

  protected upgrade(): void {}
}

export interface Prefs {
  theme: "light" | "dark" | "system" | undefined;
  shortcuts: boolean;
}

export interface Subscription {
  topic: string;
  key: string | undefined;
  rev: string | undefined;
}

function shell(doc: ParentNode): Element | null {
  return doc.querySelector("hex-shell");
}

// The socket URL from `hex-shell[data-ws]`, made absolute; absent means no socket.
export function socketUrl(doc: Document = document): string | undefined {
  const value = shell(doc)?.getAttribute("data-ws");
  if (value === null || value === undefined || value === "") return undefined;
  const url = new URL(value, doc.location.href);
  url.protocol = url.protocol === "https:" || url.protocol === "wss:" ? "wss:" : "ws:";
  // The console is the page's own origin; a page must not open a socket elsewhere.
  if (url.host !== doc.location.host) {
    console.warn("hex-shell data-ws names another host; no socket is opened");
    return undefined;
  }
  return url.href;
}

// The embedded preferences; anything malformed falls back to the defaults.
export function readPrefs(doc: Document = document): Prefs {
  const prefs: Prefs = { theme: undefined, shortcuts: true };
  const raw = shell(doc)?.getAttribute("data-prefs");
  if (raw === null || raw === undefined || raw === "") return prefs;
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch (error) {
    console.warn("hex-shell data-prefs is not JSON", error);
    return prefs;
  }
  if (typeof parsed !== "object" || parsed === null) return prefs;
  const theme: unknown = Reflect.get(parsed, "theme");
  const shortcuts: unknown = Reflect.get(parsed, "shortcuts");
  if (theme === "light" || theme === "dark" || theme === "system") prefs.theme = theme;
  if (shortcuts === false) prefs.shortcuts = false;
  return prefs;
}

// The `path` of an action: the nearest ancestor `[data-path]`.
export function actionPath(from: Element): string | undefined {
  return from.closest("[data-path]")?.getAttribute("data-path") ?? undefined;
}

// Subscriptions the page declares; the inbox and session topics carry no key.
export function subscriptions(root: ParentNode = document): Subscription[] {
  return [...root.querySelectorAll("[data-topic]")].flatMap((element) => {
    const topic = element.getAttribute("data-topic");
    if (topic === null || topic === "") return [];
    return [
      {
        topic,
        key: element.getAttribute("data-key") ?? undefined,
        rev: element.getAttribute("data-rev") ?? undefined,
      },
    ];
  });
}
