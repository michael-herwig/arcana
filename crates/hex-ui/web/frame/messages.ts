// The `v: 2` messages between the page and the diagram engine frame. The frame
// builds and checks its side with these; the page checks what it receives with the
// same validators, so the two cannot drift.

export const VERSION = 2;
export const MAX_SRC_BYTES = 16_384;
/** UTF-16 code units (`String.length`) per serialised copy. */
export const MAX_SVG_UNITS = 2_097_152;
export const MAX_DIMENSION = 20_000;
export const MAX_COUNT = 10_000;
export const MAX_LINE = 300;
export const MAX_MESSAGE = 120;

export type ErrorKind = "parse" | "refused" | "unsupported" | "render";
const KINDS: readonly string[] = ["parse", "refused", "unsupported", "render"] satisfies ErrorKind[];

export interface Ready {
  v: 2;
  type: "ready";
}
export interface Render {
  v: 2;
  type: "render";
  id: number;
  src: string;
}
export interface Drawn {
  v: 2;
  type: "drawn";
  id: number;
  w: number;
  h: number;
  light: string;
  dark: string;
}
export interface FrameError {
  v: 2;
  type: "error";
  id: number;
  kind: ErrorKind;
  line: number | null;
  message: string;
}
export interface Model {
  v: 2;
  type: "model";
  id: number;
  nodes: number;
  edges: number;
}
export type FrameMessage = Ready | Drawn | FrameError | Model;

/** Clamps to 1 to 20,000; a non-finite value becomes 1. */
export const clampDimension = (n: number): number =>
  Number.isFinite(n) ? Math.min(MAX_DIMENSION, Math.max(1, n)) : 1;

export const cutMessage = (text: string): string => text.replace(/\s+/g, " ").trim().slice(0, MAX_MESSAGE);

const isPositiveInt = (x: unknown): x is number => Number.isSafeInteger(x) && (x as number) > 0;
const isCount = (x: unknown): x is number => Number.isInteger(x) && (x as number) >= 0 && (x as number) <= MAX_COUNT;
const isDimension = (x: unknown): x is number =>
  typeof x === "number" && Number.isFinite(x) && x >= 1 && x <= MAX_DIMENSION;
const isSvg = (x: unknown): x is string => typeof x === "string" && x.length <= MAX_SVG_UNITS && x.startsWith("<svg");

/** A plain object with exactly `keys` as own properties, `v` and `type` among them. */
function exact(data: unknown, type: string, keys: readonly string[]): data is Record<string, unknown> {
  if (typeof data !== "object" || data === null) return false;
  const proto: unknown = Object.getPrototypeOf(data);
  if (proto !== Object.prototype && proto !== null) return false;
  const own = Object.keys(data);
  const record = data as Record<string, unknown>;
  return (
    own.length === keys.length &&
    keys.every((k) => Object.hasOwn(record, k)) &&
    record.v === VERSION &&
    record.type === type
  );
}

export const isReady = (d: unknown): d is Ready => exact(d, "ready", ["v", "type"]);

/** The size of `src` is not checked here: the frame answers an oversized source with `refused`. */
export const isRender = (d: unknown): d is Render =>
  exact(d, "render", ["v", "type", "id", "src"]) && isPositiveInt(d.id) && typeof d.src === "string";

export const isDrawn = (d: unknown): d is Drawn =>
  exact(d, "drawn", ["v", "type", "id", "w", "h", "light", "dark"]) &&
  isPositiveInt(d.id) &&
  isDimension(d.w) &&
  isDimension(d.h) &&
  isSvg(d.light) &&
  isSvg(d.dark);

export const isFrameError = (d: unknown): d is FrameError =>
  exact(d, "error", ["v", "type", "id", "kind", "line", "message"]) &&
  isPositiveInt(d.id) &&
  typeof d.kind === "string" &&
  KINDS.includes(d.kind) &&
  (d.line === null || (Number.isInteger(d.line) && (d.line as number) >= 1 && (d.line as number) <= MAX_LINE)) &&
  typeof d.message === "string" &&
  d.message.length <= MAX_MESSAGE;

export const isModel = (d: unknown): d is Model =>
  exact(d, "model", ["v", "type", "id", "nodes", "edges"]) &&
  isPositiveInt(d.id) &&
  isCount(d.nodes) &&
  isCount(d.edges);
