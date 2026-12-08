// The overview page's script. One bundle serves two modes, named by the page's
// `hex-mode` meta: `list` (the sessions the gate lists, kept current by the
// overview stream) and `open` (the device proof that turns "Open" into the
// session origin's ticket URL). The daemon renders and escapes every word a
// session wrote; this script never builds markup from stream data, it asks
// the daemon for the page again and swaps the list in.

import { parseHtml } from "../core/trusted.ts";

const REQUEST_MS = 10_000;
const RETRY_MIN_MS = 1000;
const RETRY_MAX_MS = 30_000;
const CLOSE_UNPAIRED = 4103;
const DB_NAME = "hex-gate";
const STORE = "keys";
const KEY_NAME = "device";

/** A failure with the words the human reads. */
class GateError extends Error {}

function meta(name: string): string | undefined {
  const content = document.querySelector<HTMLMetaElement>(`meta[name="${name}"]`)?.content;
  return content === undefined || content === "" ? undefined : content;
}

function show(text: string, tone: "info" | "error" = "info"): void {
  const status = document.getElementById("status");
  if (status === null) return;
  status.textContent = text;
  status.dataset["tone"] = tone;
}

// ---- the list --------------------------------------------------------------

/** Fetches the page again and swaps its session list in. */
async function refreshList(): Promise<void> {
  const response = await fetch("/", {
    credentials: "same-origin",
    headers: { Accept: "text/html" },
    signal: AbortSignal.timeout(REQUEST_MS),
  });
  if (!response.ok) throw new GateError("The list could not be read.");
  const next = parseHtml(await response.text()).querySelector("[data-sessions]");
  const current = document.querySelector("[data-sessions]");
  if (next === null || current === null) throw new GateError("The list could not be read.");
  current.replaceWith(next);
}

function runList(): void {
  let refreshing = false;
  let again = false;
  const refresh = (): void => {
    if (refreshing) {
      again = true;
      return;
    }
    refreshing = true;
    refreshList()
      .catch((error: unknown) => {
        show(error instanceof GateError ? error.message : "The list could not be read.", "error");
      })
      .finally(() => {
        refreshing = false;
        if (again) {
          again = false;
          refresh();
        }
      });
  };

  let delay = RETRY_MIN_MS;
  const connect = (): void => {
    const socket = new WebSocket(`ws://${location.host}/ws/v1`);
    socket.addEventListener("message", () => {
      delay = RETRY_MIN_MS;
      show("");
      refresh();
    });
    socket.addEventListener("close", (event) => {
      if (event.code === CLOSE_UNPAIRED) {
        show("This browser was unpaired. Pair it again to see the sessions.", "error");
        return;
      }
      show("Reconnecting to the gate.");
      setTimeout(connect, delay);
      delay = Math.min(delay * 2, RETRY_MAX_MS);
    });
  };
  connect();
}

// ---- opening a session -----------------------------------------------------

async function loadKey(): Promise<CryptoKeyPair | undefined> {
  const db = await new Promise<IDBDatabase>((resolve, reject) => {
    const opening = indexedDB.open(DB_NAME, 1);
    opening.onupgradeneeded = (): void => {
      opening.result.createObjectStore(STORE);
    };
    opening.onsuccess = (): void => {
      resolve(opening.result);
    };
    opening.onerror = (): void => {
      reject(new GateError("This browser cannot read its key. Open a normal window."));
    };
  });
  try {
    const found = await new Promise<unknown>((resolve, reject) => {
      const request = db.transaction(STORE).objectStore(STORE).get(KEY_NAME);
      request.onsuccess = (): void => {
        resolve(request.result as unknown);
      };
      request.onerror = (): void => {
        reject(new GateError("This browser cannot read its key."));
      };
    });
    if (typeof found !== "object" || found === null) return undefined;
    const privateKey: unknown = Reflect.get(found, "privateKey");
    const publicKey: unknown = Reflect.get(found, "publicKey");
    return privateKey instanceof CryptoKey && publicKey instanceof CryptoKey ? { privateKey, publicKey } : undefined;
  } finally {
    db.close();
  }
}

function base64Url(bytes: ArrayBuffer): string {
  let text = "";
  for (const byte of new Uint8Array(bytes)) text += String.fromCharCode(byte);
  return btoa(text).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

interface Reply {
  status: number;
  body: Record<string, unknown>;
}

async function post(path: string, body: unknown): Promise<Reply> {
  const response = await fetch(path, {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(REQUEST_MS),
  });
  const parsed: unknown = await response.json().catch(() => ({}));
  const object = typeof parsed === "object" && parsed !== null ? (parsed as Record<string, unknown>) : {};
  return { status: response.status, body: object };
}

/** The daemon's own words for a refusal, when it sent any. */
function refusal(reply: Reply, fallback: string): string {
  const error = reply.body["error"];
  if (typeof error !== "object" || error === null) return fallback;
  const { message, hint } = error as Record<string, unknown>;
  const words = [message, hint].filter((part): part is string => typeof part === "string" && part !== "");
  return words.length === 0 ? fallback : words.join(" ");
}

async function open(serverId: string, path: string): Promise<void> {
  show("Proving this browser to the gate.");
  const keys = await loadKey();
  if (keys === undefined) {
    location.replace("/pair/lost");
    return;
  }
  const challenge = await post("/api/v1/challenge", {});
  const nonce = challenge.body["nonce"];
  if (challenge.status !== 200 || typeof nonce !== "string") {
    throw new GateError(challenge.status === 401 ? "This browser is not paired." : refusal(challenge, "The gate gave no challenge."));
  }
  const message = new TextEncoder().encode(`hex-gate.device.v1\nenter\n${nonce}\n${serverId}`);
  const signature = base64Url(await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, keys.privateKey, message));
  const reply = await post("/api/v1/enter", { server_id: serverId, path, nonce, signature });
  const url = reply.body["url"];
  if (reply.status === 200 && typeof url === "string") {
    show("Opening the session.");
    location.replace(url);
    return;
  }
  if (reply.status === 404) throw new GateError("That session has ended.");
  throw new GateError(refusal(reply, "The gate refused to open the session."));
}

function runOpen(): void {
  const serverId = meta("hex-server");
  const path = meta("hex-path") ?? "/";
  if (serverId === undefined) return;
  open(serverId, path).catch((error: unknown) => {
    show(error instanceof GateError ? error.message : "The session could not be opened.", "error");
  });
}

function start(): void {
  switch (meta("hex-mode")) {
    case "list":
      runList();
      break;
    case "open":
      runOpen();
      break;
    default:
      break;
  }
}

start();
