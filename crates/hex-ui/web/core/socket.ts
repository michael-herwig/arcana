// The in-page bus: one place where actions leave and frames arrive. Every
// frame is parsed as unknown and narrowed by hand; unknown fields and event
// types are ignored.
import { ulid } from "./ulid.ts";

export type AckOutcome = "applied" | "not_applied" | "unknown";

export interface AckError {
  class: string;
  retryable: boolean;
  message: string;
  hint?: string;
}

export interface Ack {
  re: string;
  ok: boolean;
  outcome: AckOutcome;
  error?: AckError;
}

export interface ServerEvent {
  seq: number;
  type: string;
  data: unknown;
}

// What `send` needs of the triggering control, so tests pass plain objects.
export interface Busy {
  setAttribute(name: string, value: string): void;
  removeAttribute(name: string): void;
}

export type Frame =
  | { kind: "ack"; ack: Ack }
  | { kind: "event"; event: ServerEvent }
  | { kind: "ignored" };

const SCHEMA_VERSION = 1;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function narrowOutcome(value: unknown): AckOutcome | undefined {
  return value === "applied" || value === "not_applied" || value === "unknown" ? value : undefined;
}

function narrowError(value: unknown): AckError | undefined {
  if (!isRecord(value)) return undefined;
  const { class: errorClass, retryable, message } = value;
  if (typeof errorClass !== "string" || typeof retryable !== "boolean" || typeof message !== "string") {
    return undefined;
  }
  const hint = value["hint"];
  return { class: errorClass, retryable, message, ...(typeof hint === "string" && { hint }) };
}

export function parseFrame(raw: string): Frame {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return { kind: "ignored" };
  }
  if (!isRecord(parsed)) return { kind: "ignored" };
  const { type } = parsed;
  if (typeof type !== "string") return { kind: "ignored" };

  if (type === "ack") {
    const { re, ok, outcome } = parsed;
    const narrowed = narrowOutcome(outcome);
    if (typeof re !== "string" || typeof ok !== "boolean" || narrowed === undefined) {
      return { kind: "ignored" };
    }
    const error = narrowError(parsed["error"]);
    return { kind: "ack", ack: { re, ok, outcome: narrowed, ...(error && { error }) } };
  }

  const { seq, data } = parsed;
  if (typeof seq !== "number" || !Number.isFinite(seq)) return { kind: "ignored" };
  return { kind: "event", event: { seq, type, data } };
}

export type Sink = (frame: string) => boolean;

interface Pending {
  control: Busy | undefined;
}

function report(error: unknown): void {
  console.error(error);
}

export function createBus(newId: () => string = ulid) {
  let sink: Sink | undefined;
  const pending = new Map<string, Pending>();
  const eventListeners = new Map<string, Set<(event: ServerEvent) => void>>();
  const ackListeners = new Map<string, Set<(ack: Ack) => void>>();

  function settle(ack: Ack): void {
    const entry = pending.get(ack.re);
    pending.delete(ack.re);
    entry?.control?.removeAttribute("aria-busy");
    const listeners = ackListeners.get(ack.re);
    ackListeners.delete(ack.re);
    for (const listener of listeners ?? []) {
      try {
        listener(ack);
      } catch (error) {
        report(error);
      }
    }
  }

  return {
    // Returns the action id. With no open link the action is not applied: the
    // ack is made here, so the control is released and shows why.
    send(type: string, data: unknown, control?: Busy): string {
      const id = newId();
      pending.set(id, { control });
      control?.setAttribute("aria-busy", "true");
      const frame = JSON.stringify({ schema_version: SCHEMA_VERSION, id, type, data });
      if (sink?.(frame) !== true) {
        queueMicrotask(() => {
          settle({
            re: id,
            ok: false,
            outcome: "not_applied",
            error: { class: "offline", retryable: true, message: "Not connected. Try again." },
          });
        });
      }
      return id;
    },

    onEvent(type: string, listener: (event: ServerEvent) => void): () => void {
      const set = eventListeners.get(type) ?? new Set();
      set.add(listener);
      eventListeners.set(type, set);
      return () => set.delete(listener);
    },

    onAck(id: string, listener: (ack: Ack) => void): () => void {
      const set = ackListeners.get(id) ?? new Set();
      set.add(listener);
      ackListeners.set(id, set);
      return () => set.delete(listener);
    },

    receive(raw: string): void {
      const frame = parseFrame(raw);
      if (frame.kind === "ack") {
        settle(frame.ack);
      } else if (frame.kind === "event") {
        for (const listener of eventListeners.get(frame.event.type) ?? []) {
          try {
            listener(frame.event);
          } catch (error) {
            report(error);
          }
        }
      }
    },

    // The connection attaches its writer; undefined detaches it.
    attach(next: Sink | undefined): void {
      sink = next;
    },

    pendingIds(): string[] {
      return [...pending.keys()];
    },
  };
}

export type Bus = ReturnType<typeof createBus>;

export const bus: Bus = createBus();

export const send = bus.send.bind(bus);
export const onEvent = bus.onEvent.bind(bus);
export const onAck = bus.onAck.bind(bus);
