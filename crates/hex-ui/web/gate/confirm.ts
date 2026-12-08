// The confirm page's script. The daemon rendered the question and escaped
// every word the agent wrote; this script only arms the Approve buttons, signs
// the click with the device key and posts it. It never builds markup from
// data: every word it shows is its own or the daemon's slug mapped to words.

const REQUEST_MS = 10_000;
// The daemon refuses a click under 1,000 ms after the render; the page waits a
// little longer, counting only time the page is visible and in focus.
const ARM_MS = 1100;
const DB_NAME = "hex-gate";
const STORE = "keys";
const KEY_NAME = "device";

/** A failure with the words the human reads. */
class ConfirmError extends Error {}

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

// ---- the device key --------------------------------------------------------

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
      reject(new ConfirmError("This browser cannot read its key. Open a normal window."));
    };
  });
  try {
    const found = await new Promise<unknown>((resolve, reject) => {
      const request = db.transaction(STORE).objectStore(STORE).get(KEY_NAME);
      request.onsuccess = (): void => {
        resolve(request.result as unknown);
      };
      request.onerror = (): void => {
        reject(new ConfirmError("This browser cannot read its key."));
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

async function sha256Hex(text: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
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

const REFUSALS: Readonly<Record<string, string>> = {
  device_proof: "This browser could not prove it is the paired one. Reload the page and try again.",
  display_nonce: "This page is no longer valid. Reload it and look at the question again.",
  too_early: "That was too fast. Wait a moment and click again.",
  stale: "The question changed after this page was shown. Reload it and read it again.",
  not_open: "This question is no longer open.",
  unknown_option: "That option is not offered by the question.",
  unshowable: "This question cannot be shown here. Answer it in the session.",
};

function refusedWords(reason: unknown): string {
  if (typeof reason === "string") {
    const known = REFUSALS[reason];
    if (known !== undefined) return known;
  }
  return "The session did not accept the answer. Look at the session.";
}

/** Signs the click and posts it; returns the sentence to show and its tone. */
async function confirm(option: string, note: string): Promise<[string, "info" | "error"]> {
  const display = meta("hex-display-nonce");
  if (display === undefined) throw new ConfirmError("This page cannot confirm. Reload it.");
  const keys = await loadKey();
  if (keys === undefined) {
    location.replace("/pair/lost");
    return ["Pairing this browser again.", "info"];
  }
  const challenge = await post("/api/v1/challenge", {});
  const nonce = challenge.body["nonce"];
  if (challenge.status !== 200 || typeof nonce !== "string") {
    throw new ConfirmError(challenge.status === 401 ? "This browser is not paired." : "The gate gave no challenge.");
  }
  const noteHash = note === "" ? "" : await sha256Hex(note);
  const binding = `${display}\n${option}\n${noteHash}`;
  const message = new TextEncoder().encode(`hex-gate.device.v1\nconsent\n${nonce}\n${binding}`);
  const sig = base64Url(await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, keys.privateKey, message));
  const body: Record<string, unknown> = { display_nonce: display, option, device: { nonce, sig } };
  if (note !== "") body["note"] = note;
  const reply = await post("/api/v1/consent", body);
  const outcome = reply.body["outcome"];
  if (reply.status === 200 && outcome === "applied") return ["Done. The session has your answer.", "info"];
  if (outcome === "unavailable") {
    return ["The session did not answer. Your approval was signed; look at the session.", "error"];
  }
  if (reply.status === 401) throw new ConfirmError("This browser is not paired.");
  return [refusedWords(reply.body["reason"]), "error"];
}

// ---- the page --------------------------------------------------------------

// What a click must show to count (the consent's controls rule): the buttons
// arm after the page has been visible and focused for ARM_MS since the last
// layout change; a pointerdown and a pointerup after arming, and a pointermove
// or keydown after arming, all trusted. A DOM change the script did not make
// disarms the page for good.
function start(): void {
  if (meta("hex-display-nonce") === undefined) return;
  const approves = [...document.querySelectorAll<HTMLButtonElement>("button.approve")];
  const deny = document.getElementById("deny");
  const noteField = document.getElementById("note");
  if (approves.length === 0 || !(noteField instanceof HTMLTextAreaElement)) return;

  let armed = false;
  let tampered = false;
  let finished = false;
  let busy = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let down = false;
  let up = false;
  let moved = false;
  let key = false;

  // The observer watches everything this script does not do: the script's own
  // changes go through `own`, which drops the records they made.
  const observer = new MutationObserver(() => {
    tampered = true;
    disarm();
    own(() => {
      show("This page changed after it was shown. Reload it before you answer.", "error");
    });
  });
  const own = (change: () => void): void => {
    change();
    observer.takeRecords();
  };
  const enable = (on: boolean): void => {
    own(() => {
      for (const button of approves) button.disabled = !on;
    });
  };

  function disarm(): void {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
    armed = false;
    down = false;
    up = false;
    moved = false;
    key = false;
    enable(false);
  }

  const rearm = (): void => {
    disarm();
    if (finished || tampered || busy) return;
    if (document.visibilityState !== "visible" || !document.hasFocus()) return;
    timer = setTimeout(() => {
      timer = undefined;
      if (finished || tampered || busy) return;
      if (document.visibilityState !== "visible" || !document.hasFocus()) return;
      armed = true;
      enable(true);
      own(() => {
        show("Read the question, then choose.");
      });
    }, ARM_MS);
  };

  const trusted = (event: Event): boolean => event.isTrusted && armed;
  document.addEventListener("pointerdown", (event) => {
    if (trusted(event)) down = true;
  }, true);
  document.addEventListener("pointerup", (event) => {
    if (trusted(event) && down) up = true;
  }, true);
  document.addEventListener("pointermove", (event) => {
    if (trusted(event)) moved = true;
  }, true);
  document.addEventListener("keydown", (event) => {
    if (!trusted(event)) return;
    moved = true;
    if (event.key === "Enter" || event.key === " ") key = true;
  }, true);

  for (const name of ["visibilitychange", "fullscreenchange"]) document.addEventListener(name, rearm);
  for (const name of ["focus", "blur", "resize"]) window.addEventListener(name, rearm);
  window.addEventListener("pageshow", (event) => {
    if (event.persisted) rearm();
  });
  // A layout change that is not a window resize: the box the buttons sit in.
  new ResizeObserver(rearm).observe(document.body);

  const finish = (text: string, tone: "info" | "error"): void => {
    busy = false;
    own(() => {
      show(text, tone);
      if (tone === "info") {
        finished = true;
        if (deny instanceof HTMLButtonElement) deny.disabled = true;
      }
    });
    rearm();
  };

  for (const button of approves) {
    button.addEventListener("click", (event) => {
      const option = button.dataset["option"];
      const byPointer = event.detail > 0 && down && up && moved;
      const byKey = event.detail === 0 && key && moved;
      if (!event.isTrusted || !armed || busy || option === undefined || !(byPointer || byKey)) return;
      busy = true;
      disarm();
      own(() => {
        show("Confirming.");
      });
      confirm(option, noteField.value)
        .then(([text, tone]) => {
          finish(text, tone);
        })
        .catch((error: unknown) => {
          finish(error instanceof ConfirmError ? error.message : "The answer could not be sent. Try again.", "error");
        });
    });
  }
  deny?.addEventListener("click", () => {
    disarm();
    finished = true;
    own(() => {
      show("Nothing was sent. Answer the question in the session.");
      if (deny instanceof HTMLButtonElement) deny.disabled = true;
    });
  });

  rearm();
  observer.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
}

start();

export {};
