// The socket link to the console: handshake, sequence bookkeeping, reconnect.
// Frames are parsed by the bus's own narrowing; this module adds only what a
// connection owns. Actions are never resent; an unacknowledged id rides in
// `hello` and the server answers with its outcome.
import { announce as defaultAnnounce } from "./announce.ts";
import { bus as defaultBus, parseFrame, type Bus } from "./socket.ts";
import { ulid } from "./ulid.ts";

export const SUBPROTOCOL = "hex.console.v1";

// A socket that has not sent `welcome` by now is half open; waiting longer
// would leave the page silently disconnected.
export const WELCOME_DEADLINE_MS = 10_000;
export const BACKOFF_BASE_MS = 250;
export const BACKOFF_CAP_MS = 10_000;
// The backoff restarts only once a welcomed link has stayed open this long; a
// server that welcomes and then drops the socket must not be retried at full rate.
export const SETTLE_MS = 10_000;

const SCHEMA_VERSION = 1;

export interface LinkHandlers {
  open(): void;
  message(data: unknown): void;
  close(code: number): void;
}

export interface Link {
  // False when the socket is not open, so nothing was written.
  send(frame: string): boolean;
  close(): void;
}

export type Connect = (url: string, protocol: string, handlers: LinkHandlers) => Link;

export interface Clock {
  setTimeout(run: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

export type ConnectionState = "connecting" | "open" | "reconnecting" | "stopped";

export interface DeclaredSubscription {
  topic: string;
  key: string | undefined;
  rev: string | undefined;
}

export interface ConnectionOptions {
  connect?: Connect;
  bus?: Bus;
  clock?: Clock;
  // In [0, 1); the full-jitter draw.
  random?: () => number;
  announce?: (message: string) => void;
  // Read at every hello, so a reconnect sees the page as it is then.
  subscriptions?: () => DeclaredSubscription[];
  // A terminal stop carries the reason and the user's next step.
  onState?: (state: ConnectionState, reason?: string) => void;
}

export interface Connection {
  stop(): void;
}

const TERMINAL: ReadonlyMap<number, string> = new Map([
  [4001, "Console access was revoked. Open the console again from your terminal."],
  [4009, "This page does not match the console version. Reload the page."],
  [4010, "Console stopped."],
  // The daemon's own codes: a reconnect would meet the same refusal.
  [4101, "This session has ended. Return to the overview."],
  [4103, "This browser is no longer paired. Pair it again from the overview."],
  [4104, "Your access to this session expired. Return to the overview."],
]);

const connectWebSocket: Connect = (url, protocol, handlers) => {
  const socket = new WebSocket(url, protocol);
  socket.onopen = () => {
    // A server that did not pick our subprotocol is not the console.
    if (socket.protocol === protocol) handlers.open();
    else socket.close();
  };
  socket.onmessage = (event) => {
    handlers.message(event.data);
  };
  socket.onclose = (event) => {
    handlers.close(event.code);
  };
  return {
    send(frame) {
      if (socket.readyState !== WebSocket.OPEN) return false;
      socket.send(frame);
      return true;
    },
    close() {
      socket.close();
    },
  };
};

const browserClock: Clock = {
  setTimeout: (run, ms) => setTimeout(run, ms),
  clearTimeout: (handle) => {
    clearTimeout(handle as ReturnType<typeof setTimeout>);
  },
};

// Every `[data-topic]` element declares one subscription; the inbox and
// session topics carry no key or rev.
function pageSubscriptions(): DeclaredSubscription[] {
  if (typeof document === "undefined") return [];
  return [...document.querySelectorAll("[data-topic]")].flatMap((element) => {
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

function defaultOnState(state: ConnectionState, reason?: string): void {
  if (typeof document === "undefined") return;
  const shell = document.querySelector("hex-shell");
  // The reason is set first, so the shell sees it when data-conn changes.
  if (reason === undefined) shell?.removeAttribute("data-conn-reason");
  else shell?.setAttribute("data-conn-reason", reason);
  shell?.setAttribute("data-conn", state);
}

function field(data: unknown, name: string): unknown {
  return typeof data === "object" && data !== null ? Reflect.get(data, name) : undefined;
}

function text(data: unknown, name: string): string | undefined {
  const value = field(data, name);
  return typeof value === "string" ? value : undefined;
}

const topicKey = (topic: string, key: string | undefined): string => `${topic}\n${key ?? ""}`;

// The topics an event can belong to; `agent` and `activity` serve both a plan
// and the session lane.
function eventTopics(type: string): readonly string[] {
  switch (type) {
    case "record.changed":
    case "record.removed":
      return ["record"];
    case "comment":
    case "thread.state":
      return ["comments"];
    case "plan.state":
      return ["plan"];
    case "agent":
    case "activity":
      return ["plan", "activity"];
    case "inbox.item":
    case "decision":
    case "thread.reply":
      return ["inbox"];
    case "records.changed":
      return ["records"];
    case "session":
    case "notice":
      return ["session"];
    default:
      return [];
  }
}

export function startConnection(
  url: string | undefined,
  options: ConnectionOptions = {},
): Connection | undefined {
  if (url === undefined) return undefined;
  const target = url;
  const {
    connect = connectWebSocket,
    bus = defaultBus,
    clock = browserClock,
    random = Math.random,
    announce = defaultAnnounce,
    subscriptions = pageSubscriptions,
    onState = defaultOnState,
  } = options;

  let link: Link | undefined;
  // Callbacks of an abandoned socket carry an older generation and are ignored.
  let generation = 0;
  let attempt = 0;
  let stopped = false;
  let lost = false;
  let state: ConnectionState | undefined;
  let retryTimer: unknown;
  let welcomeTimer: unknown;
  let settleTimer: unknown;
  let lastSeq = 0;
  let welcomed = false;
  // Last rev seen per topic and key; it outlives a socket so a reconnect resumes.
  const revs = new Map<string, string>();
  // Per connection: the seq each snapshot already covers.
  let heads = new Map<string, { topic: string; key: string | undefined; head: number }>();

  function setState(next: ConnectionState, reason?: string): void {
    if (state === next) return;
    state = next;
    onState(next, reason);
  }

  function clearTimers(): void {
    if (retryTimer !== undefined) clock.clearTimeout(retryTimer);
    if (welcomeTimer !== undefined) clock.clearTimeout(welcomeTimer);
    retryTimer = undefined;
    welcomeTimer = undefined;
  }

  function dropLink(): void {
    generation++;
    bus.attach(undefined);
    if (welcomeTimer !== undefined) clock.clearTimeout(welcomeTimer);
    welcomeTimer = undefined;
    if (settleTimer !== undefined) clock.clearTimeout(settleTimer);
    settleTimer = undefined;
    const old = link;
    link = undefined;
    old?.close();
  }

  function scheduleReconnect(): void {
    if (stopped) return;
    setState("reconnecting");
    if (!lost) {
      lost = true;
      announce("Connection lost. Reconnecting.");
    }
    const ceiling = Math.min(BACKOFF_CAP_MS, BACKOFF_BASE_MS * 2 ** Math.min(attempt, 30));
    attempt++;
    retryTimer = clock.setTimeout(() => {
      retryTimer = undefined;
      open();
    }, random() * ceiling);
  }

  function failAndRetry(): void {
    dropLink();
    scheduleReconnect();
  }

  function hello(): boolean {
    const declared = subscriptions().map(({ topic, key, rev }) => ({
      topic,
      key,
      rev: revs.get(topicKey(topic, key)) ?? rev,
    }));
    const frame = JSON.stringify({
      schema_version: SCHEMA_VERSION,
      id: ulid(),
      type: "hello",
      data: { subscriptions: declared, pending_actions: bus.pendingIds() },
    });
    return link?.send(frame) === true;
  }

  function noteRev(type: string, data: unknown): void {
    if (type === "snapshot") {
      const topic = text(data, "topic");
      const rev = text(data, "rev");
      // A record snapshot that carries state is applied by the morph, which sets data-rev only when it did.
      const carries = topic === "record" && field(data, "unchanged") !== true;
      if (topic !== undefined && rev !== undefined && !carries) revs.set(topicKey(topic, text(data, "key")), rev);
      const head = field(data, "seq_head");
      if (topic !== undefined && typeof head === "number") {
        const key = text(data, "key");
        heads.set(topicKey(topic, key), { topic, key, head });
      }
      return;
    }
    const path = text(data, "path");
    const rev = text(data, "rev");
    if (path === undefined || rev === undefined) return;
    // record.changed is not noted: a held or unreadable block keeps its old
    // data-rev, and hello must send the rev the page applied, not the one received.
    if (type === "plan.state") revs.set(topicKey("plan", path), rev);
  }

  // A snapshot already carries the state up to its seq_head; an event covered
  // by every snapshot that could match it adds nothing.
  function covered(seq: number, type: string, data: unknown): boolean {
    const topics = eventTopics(type);
    const path = text(data, "path");
    const matching = [...heads.values()].filter(
      (entry) =>
        topics.includes(entry.topic) &&
        (path === undefined || entry.key === undefined || entry.key === path),
    );
    return matching.length > 0 && matching.every((entry) => seq <= entry.head);
  }

  function onMessage(mine: number, data: unknown): void {
    if (mine !== generation) return;
    // The protocol is text frames only; a binary frame is not ours.
    if (typeof data !== "string") return;
    const frame = parseFrame(data);
    if (frame.kind === "ack") {
      bus.receive(data);
      return;
    }
    if (frame.kind === "ignored") return;
    const { seq, type, data: payload } = frame.event;
    if (seq <= lastSeq) return;
    if (seq !== lastSeq + 1) {
      failAndRetry();
      return;
    }
    lastSeq = seq;

    if (type === "welcome" && !welcomed) {
      welcomed = true;
      if (welcomeTimer !== undefined) clock.clearTimeout(welcomeTimer);
      welcomeTimer = undefined;
      if (!hello()) {
        failAndRetry();
        return;
      }
      settleTimer = clock.setTimeout(() => {
        settleTimer = undefined;
        attempt = 0;
      }, SETTLE_MS);
      bus.attach((out) => link?.send(out) ?? false);
      setState("open");
      if (lost) {
        lost = false;
        announce("Reconnected.");
      }
    }
    // A covered event is older than the snapshot's rev, so it must not replace it.
    if (covered(seq, type, payload)) return;
    noteRev(type, payload);
    bus.receive(data);
    // The plan elements listen for plan.state; a state that missed their page arrives only in the snapshot.
    const state = type === "snapshot" && text(payload, "topic") === "plan" ? field(payload, "state") : undefined;
    if (state !== undefined) bus.receive(JSON.stringify({ schema_version: SCHEMA_VERSION, seq, type: "plan.state", data: state }));
  }

  function onClose(mine: number, code: number): void {
    if (mine !== generation) return;
    const why = TERMINAL.get(code);
    dropLink();
    if (why !== undefined) {
      clearTimers();
      setState("stopped", why);
      announce(why);
      return;
    }
    scheduleReconnect();
  }

  function open(): void {
    if (stopped) return;
    lastSeq = 0;
    welcomed = false;
    heads = new Map();
    if (state === undefined) setState("connecting");
    const mine = ++generation;
    link = connect(target, SUBPROTOCOL, {
      open() {
        // Nothing to do: the client speaks only after welcome.
      },
      message: (data) => {
        onMessage(mine, data);
      },
      close: (code) => {
        onClose(mine, code);
      },
    });
    welcomeTimer = clock.setTimeout(() => {
      welcomeTimer = undefined;
      if (mine === generation) failAndRetry();
    }, WELCOME_DEADLINE_MS);
  }

  open();
  return {
    stop() {
      stopped = true;
      clearTimers();
      dropLink();
      setState("stopped");
    },
  };
}
