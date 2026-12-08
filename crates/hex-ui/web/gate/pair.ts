// The pairing page's script. One bundle serves four modes. Three are named by
// the page's `hex-mode` meta: `auto` (the file page's code was accepted and the
// meta `hex-finish` holds the single-use finish token), `manual` (the human
// types the code the terminal printed) and `lost` (the cookie is good but the
// device key is gone). The fourth is the 401 page, which has the `request`
// button and no meta: it renews the cookie with a proof of the kept key, or
// asks for a pairing page. Pairing makes a non-extractable P-256 key, keeps it
// and the pairing id in IndexedDB `hex-gate`, and sends the daemon only the
// public JWK.

const PRIVATE_WINDOW = "Private windows cannot pair. Open hex-gate in a normal window.";
const POLL_MS = 1000;
const REQUEST_MS = 10_000;
const MANUAL_TTL_MS = 300_000;
const DB_NAME = "hex-gate";
const STORE = "keys";
const KEY_NAME = "device";
const PAIRING_NAME = "pairing";
const PENDING_NAME = "pending";
// A cookie made in the last seconds, by pairing or renewing, is not renewed again:
// a page that still refuses it would otherwise reload for ever.
const COOKIE_MADE_AT = "hex-cookie-made-at";
const RENEW_PAUSE_MS = 15_000;

/** Notes a fresh cookie; false when the store refused the note. */
function noteFreshCookie(): boolean {
  try {
    sessionStorage.setItem(COOKIE_MADE_AT, String(Date.now()));
    return true;
  } catch {
    // The note only damps a reload loop; a full or blocked store must not fail a pairing that succeeded.
    return false;
  }
}

/** A failure with the words the human reads. */
class PairError extends Error {}

type Tone = "info" | "error";

function meta(name: string): string | undefined {
  const element = document.querySelector<HTMLMetaElement>(`meta[name="${name}"]`);
  const content = element?.content;
  return content === undefined || content === "" ? undefined : content;
}

function show(text: string, tone: Tone = "info"): void {
  const status = document.getElementById("status");
  if (status === null) return;
  status.textContent = text;
  status.dataset["tone"] = tone;
}

const sleep = (ms: number): Promise<void> =>
  new Promise((resolve) => {
    setTimeout(resolve, ms);
  });

// ---- the device key --------------------------------------------------------

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    try {
      const opening = indexedDB.open(DB_NAME, 1);
      opening.onupgradeneeded = (): void => {
        opening.result.createObjectStore(STORE);
      };
      opening.onsuccess = (): void => {
        resolve(opening.result);
      };
      opening.onerror = (): void => {
        reject(new PairError(PRIVATE_WINDOW));
      };
      opening.onblocked = (): void => {
        reject(new PairError(PRIVATE_WINDOW));
      };
    } catch {
      reject(new PairError(PRIVATE_WINDOW));
    }
  });
}

/**
 * Writes in one transaction: `put` stores each value under its slot, `remove`
 * deletes a slot. The transaction either commits whole or not at all.
 */
async function writeKeys(put: Record<string, unknown>, remove: readonly string[]): Promise<void> {
  const db = await openDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const transaction = db.transaction(STORE, "readwrite");
      const store = transaction.objectStore(STORE);
      for (const [slot, value] of Object.entries(put)) store.put(value, slot);
      for (const slot of remove) store.delete(slot);
      transaction.oncomplete = (): void => {
        resolve();
      };
      transaction.onerror = (): void => {
        reject(new PairError(PRIVATE_WINDOW));
      };
      transaction.onabort = (): void => {
        reject(new PairError(PRIVATE_WINDOW));
      };
    });
  } catch (error) {
    throw error instanceof PairError ? error : new PairError(PRIVATE_WINDOW);
  } finally {
    db.close();
  }
}

async function readSlot(slot: string): Promise<unknown> {
  const db = await openDb();
  try {
    return await new Promise<unknown>((resolve, reject) => {
      const request = db.transaction(STORE).objectStore(STORE).get(slot);
      request.onsuccess = (): void => {
        resolve(request.result as unknown);
      };
      request.onerror = (): void => {
        reject(new PairError(PRIVATE_WINDOW));
      };
    });
  } finally {
    db.close();
  }
}

function base64Url(bytes: ArrayBuffer): string {
  let text = "";
  for (const byte of new Uint8Array(bytes)) text += String.fromCharCode(byte);
  return btoa(text).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

async function makeKey(): Promise<CryptoKeyPair> {
  try {
    return await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, false, ["sign", "verify"]);
  } catch {
    throw new PairError("This browser cannot make a device key.");
  }
}

interface PublicJwk {
  kty: string;
  crv: string;
  x: string;
  y: string;
}

async function publicJwk(pair: CryptoKeyPair): Promise<PublicJwk> {
  const { kty, crv, x, y } = await crypto.subtle.exportKey("jwk", pair.publicKey);
  if (kty === undefined || crv === undefined || x === undefined || y === undefined) {
    throw new PairError("This browser cannot export its device key.");
  }
  return { kty, crv, x, y };
}

// Only Chromium grants without a prompt, and it is the only engine with
// `userAgentData`. The result is never awaited and never gates pairing: a
// `false`, a throw and a promise that never settles are all fine. The repair
// flow is the guarantee, not this call.
function askPersist(): void {
  if (!("userAgentData" in navigator)) return;
  try {
    void Promise.resolve(navigator.storage.persist()).catch(() => undefined);
  } catch {
    // no persistence is not an error
  }
}

// ---- the daemon ------------------------------------------------------------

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

/** Finishes the pairing and returns the id the daemon gave it. */
async function finish(token: string, jwk: PublicJwk): Promise<string> {
  const reply = await post("/pair/finish", { token, jwk });
  const id = reply.body["pairing"];
  if (reply.status === 200 && typeof id === "string") return id;
  if (reply.status === 401) {
    throw new PairError("This pairing link has expired. Start pairing again.");
  }
  throw new PairError(refusal(reply, "The gate refused this browser."));
}

/**
 * Makes the key, hands the daemon its public half and only then makes it the
 * device key. The key waits in a pending slot first, so a browser that cannot
 * store it is refused before the daemon pairs it, and a refused finish leaves
 * the key of an already paired browser (and its cookie) as they were.
 */
async function pairWith(token: string): Promise<void> {
  show("Making a key for this browser.");
  const pair = await makeKey();
  await writeKeys({ [PENDING_NAME]: pair }, []);
  askPersist();
  let id: string;
  try {
    id = await finish(token, await publicJwk(pair));
  } catch (error) {
    await writeKeys({}, [PENDING_NAME]).catch(() => undefined);
    throw error;
  }
  await writeKeys({ [KEY_NAME]: pair, [PAIRING_NAME]: id }, [PENDING_NAME]);
  show("Paired. Opening the gate.");
  noteFreshCookie();
  location.replace("/");
}

// ---- the three modes -------------------------------------------------------

async function runAuto(): Promise<void> {
  const token = meta("hex-finish");
  if (token === undefined) throw new PairError("This pairing link has expired. Start pairing again.");
  await pairWith(token);
}

/** Polls the ticket until the terminal answers; the answer is a finish token. */
async function awaitTerminal(ticket: string): Promise<string> {
  const end = Date.now() + MANUAL_TTL_MS;
  while (Date.now() < end) {
    await sleep(POLL_MS);
    const reply = await post("/pair", { ticket });
    const finishToken = reply.body["finish"];
    if (reply.status === 200 && typeof finishToken === "string") return finishToken;
    if (reply.status === 403) throw new PairError("The pairing was refused at the terminal.");
    if (reply.status !== 202) throw new PairError("The code expired. Start pairing again.");
  }
  throw new PairError("The code expired. Start pairing again.");
}

async function submitCode(code: string): Promise<void> {
  const reply = await post("/pair", { code });
  const ticket = reply.body["ticket"];
  if (reply.status === 429) throw new PairError(refusal(reply, "Too many tries. Wait a moment."));
  if (reply.status !== 202 || typeof ticket !== "string") {
    throw new PairError("That code is not valid. Check the terminal and type it again.");
  }
  show("Answer the question in the terminal.");
  await pairWith(await awaitTerminal(ticket));
}

function runManual(): void {
  const form = document.getElementById("manual");
  const field = document.getElementById("code");
  if (!(form instanceof HTMLFormElement) || !(field instanceof HTMLInputElement)) return;
  form.hidden = false;
  show("Type the code the terminal printed.");
  field.focus();
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    form.hidden = true;
    submitCode(field.value.trim()).catch((error: unknown) => {
      form.hidden = false;
      fail(error);
    });
  });
}

/** Asks the daemon to open a pairing page in the local browser. */
async function askForPage(path: string): Promise<void> {
  const reply = await post(path, {});
  if (reply.status === 202) {
    show("A pairing page opened in your browser. Continue there.");
    return;
  }
  if (reply.status === 401) {
    throw new PairError("This browser is not paired. Start pairing again.");
  }
  throw new PairError(refusal(reply, "The gate could not open a pairing page."));
}

function runLost(): void {
  const button = document.getElementById("repair");
  if (!(button instanceof HTMLButtonElement)) return;
  button.addEventListener("click", () => {
    button.disabled = true;
    askForPage("/api/v1/repair").catch((error: unknown) => {
      button.disabled = false;
      fail(error);
    });
  });
}

/**
 * Renews the cookie when this browser still holds its key and pairing id: the
 * daemon's challenge is signed with the key and the page reloads. Any shortfall
 * leaves the page as it is, with its button.
 */
async function renew(): Promise<void> {
  if (Date.now() - Number(sessionStorage.getItem(COOKIE_MADE_AT) ?? "0") < RENEW_PAUSE_MS) return;
  const id = await readSlot(PAIRING_NAME);
  const keys = await readSlot(KEY_NAME);
  const privateKey: unknown = typeof keys === "object" && keys !== null ? Reflect.get(keys, "privateKey") : undefined;
  if (typeof id !== "string" || !(privateKey instanceof CryptoKey)) return;
  const challenge = await post("/pair/renew", { pairing: id });
  const nonce = challenge.body["nonce"];
  if (challenge.status !== 200 || typeof nonce !== "string") return;
  const message = new TextEncoder().encode(`hex-gate.device.v1\nrenew\n${nonce}\n${id}`);
  const signature = base64Url(await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, privateKey, message));
  const done = await post("/pair/renew", { pairing: id, nonce, signature });
  if (done.status !== 200) return;
  // Without the note a page that still refuses the cookie would renew and reload for ever.
  if (noteFreshCookie()) location.reload();
  else show("This browser is renewed. Reload the page to continue.");
}

function runUnpaired(button: HTMLButtonElement): void {
  button.addEventListener("click", () => {
    button.disabled = true;
    askForPage("/pair/request").catch((error: unknown) => {
      button.disabled = false;
      fail(error);
    });
  });
  renew().catch(() => undefined);
}

function fail(error: unknown): void {
  show(error instanceof PairError ? error.message : "Pairing failed. Try again.", "error");
}

function start(): void {
  switch (meta("hex-mode")) {
    case "auto":
      runAuto().catch(fail);
      break;
    case "manual":
      runManual();
      break;
    case "lost":
      runLost();
      break;
    default: {
      const button = document.getElementById("request");
      if (button instanceof HTMLButtonElement) runUnpaired(button);
      break;
    }
  }
}

start();
