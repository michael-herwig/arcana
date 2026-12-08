// The diagram engine: one long-lived Mermaid per frame document. The page sends `render`
// messages, the engine answers `drawn` (two serialised SVG copies) and `model`, or `error`.
// Everything the engine touches (Mermaid, the document, the message port) enters through
// `Env`, so the unit tests run it without a browser or the build's defines.

import {
  MAX_SRC_BYTES,
  MAX_COUNT,
  MAX_LINE,
  MAX_SVG_UNITS,
  VERSION,
  clampDimension,
  cutMessage,
  isRender,
  type ErrorKind,
  type FrameMessage,
} from "./messages.ts";

// Injected by scripts/build-frame.mjs: the text of css/diagram-frame.css and the sorted
// custom properties it reads through var().
declare const __THEME_CSS__: string;
declare const __THEME_TOKENS__: readonly string[];
declare const mermaid: MermaidLike;

export type Scheme = "light" | "dark";

export interface MermaidLike {
  initialize(config: Record<string, unknown>): void;
  detectType(text: string): string;
  parse(text: string): Promise<{ diagramType: string; config?: Record<string, unknown> } | false>;
  render(id: string, text: string): Promise<{ svg: string }>;
  mermaidAPI: {
    getConfig(): Record<string, unknown>;
    getDiagramFromText(text: string): Promise<{ type: string; db: unknown }>;
  };
}

export interface MessageLike {
  source: unknown;
  origin: string;
  data: unknown;
}

export interface Surface {
  /** Puts Mermaid's SVG into the engine's own container; null when it has no usable viewBox. */
  insert(markup: string): { w: number; h: number } | null;
  /** The value of each token under `scheme`, resolved through the document's own styles. */
  resolve(tokens: readonly string[], scheme: Scheme): Record<string, string>;
  /** The drawing as markup, starting with a `style` element that sets `vars` on the root `svg`. */
  serialise(vars: Record<string, string>): string;
  clear(): void;
}

export interface Env {
  self: unknown;
  parent: { postMessage(message: unknown, targetOrigin: string): void };
  href: string;
  mermaid: MermaidLike;
  themeCss: string;
  tokens: readonly string[];
  surface: Surface;
  listen(handler: (event: MessageLike) => Promise<void>): void;
}

/** Mermaid's `detectType` names for the five release 1 headers (probe note, P-2). */
const TYPES: ReadonlySet<string> = new Set(["flowchart-v2", "sequence", "stateDiagram", "classDiagram", "er"]);

/** Keys `getConfig()` need not report but a directive can still set. */
const NAMED_EXTRAS = ["dompurifyConfig", "htmlLabels", "fontFamily", "look", "layout"];

const FONT_MONO =
  'ui-monospace, "SF Mono", "Cascadia Mono", "JetBrains Mono", Menlo, Consolas, "Liberation Mono", monospace';

/**
 * Theme variables set to `var(--token)` because a css rule cannot reach what Mermaid writes with them: the class
 * notes' and the stick figure's inline `style` (a colour literal in the markup) and the root `fill`, which every
 * element without a paint of its own inherits (themeCSS rules are prefixed with the SVG's id, so none matches the root).
 * Their tokens are also resolved when the css omits them.
 */
const NOTE_TOKENS = {
  noteBkgColor: "--panel-2",
  noteBorderColor: "--edge",
  noteTextColor: "--ink",
  actorBorder: "--edge",
  textColor: "--ink",
} as const;

const FAMILIES = [
  ["flowchart", "getVertices", "getEdges"],
  ["sequence", "getActors", "getMessages"],
  ["state", "getStates", "getRelations"],
  ["class", "getClasses", "getRelations"],
  ["er", "getEntities", "getRelationships"],
] as const;

class Failure extends Error {
  readonly kind: ErrorKind;
  readonly line: number | null;

  constructor(kind: ErrorKind, message: string, line: number | null = null, options?: ErrorOptions) {
    super(message, options);
    this.kind = kind;
    this.line = line;
  }
}

const isRecord = (x: unknown): x is Record<string, unknown> => typeof x === "object" && x !== null;

const textOf = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** Width and height of a `viewBox` string, clamped as `drawn` carries them; null unless four numbers and a positive size. */
export function sizeFromViewBox(viewBox: string | null): { w: number; h: number } | null {
  const parts = (viewBox ?? "").trim().split(/[\s,]+/).map(Number);
  const [, , w, h] = parts;
  if (parts.length !== 4 || !parts.every(Number.isFinite) || !w || !h || w <= 0 || h <= 0) return null;
  return { w: clampDimension(w), h: clampDimension(h) };
}

function sizeOf(value: unknown): number {
  if (value instanceof Map) return value.size;
  if (Array.isArray(value)) return value.length;
  return isRecord(value) ? Object.keys(value).length : 0;
}

/** Counts of Mermaid's parsed model, by the accessors C-3588's count rule names; null when unreachable. */
function countModel(diagram: { type: string; db: unknown }): { nodes: number; edges: number } | null {
  const family = FAMILIES.find(([prefix]) => diagram.type.startsWith(prefix));
  if (!family || !isRecord(diagram.db)) return null;
  const [prefix, nodeAccessor, edgeAccessor] = family;
  const db = diagram.db;
  // The accessors are Mermaid's @internal API: one that moved means no model, never a count of zero.
  const read = (name: string): unknown => {
    const fn = db[name];
    if (typeof fn !== "function") throw new Error(`no accessor ${name}`);
    return (fn as () => unknown).call(db);
  };
  let nodeList: unknown;
  let edges: unknown;
  try {
    nodeList = read(nodeAccessor);
    edges = read(edgeAccessor);
  } catch {
    return null;
  }
  // Control blocks (alt, loop, autonumber) are sequence messages without both endpoints.
  const edgeCount =
    prefix === "sequence" && Array.isArray(edges)
      ? edges.filter((m) => isRecord(m) && m.from && m.to).length
      : sizeOf(edges);
  return { nodes: Math.min(MAX_COUNT, sizeOf(nodeList)), edges: Math.min(MAX_COUNT, edgeCount) };
}

// Mermaid's front-matter matcher ends a line at a lone CR too; splitting on LF alone lets `---\rconfig:` through.
const firstNonBlankLine = (src: string): string => src.split(/\r\n?|\n/).find((l) => l.trim() !== "")?.trim() ?? "";

interface DrawingNode {
  attributes: Iterable<{ name: string; value: string }>;
  childNodes: Iterable<Node>;
  removeAttribute(name: string): void;
  replaceWith(...nodes: Node[]): void;
  remove(): void;
}

/**
 * Link cleaning on the inserted drawing, after Mermaid's own sanitising: no `template` (`querySelectorAll` does not
 * enter its content, so a link inside would escape the pass), no `form` (its children stay) and no `href` or
 * `xlink:href` that is not a `#fragment` and no `src` that does not start with `data:`, on any element. A label's
 * `<a href>`, `<form action>` or `<img src>` survives Mermaid's strict level, and the page shows the drawing as an
 * inert image that can never load such a URL, so it must carry no non-fragment link and no external source.
 */
export function cleanDrawing(root: { querySelectorAll(selector: string): Iterable<DrawingNode> }): void {
  for (const template of root.querySelectorAll("template")) template.remove();
  for (const form of root.querySelectorAll("form")) form.replaceWith(...form.childNodes);
  for (const el of root.querySelectorAll("*")) {
    for (const { name, value } of Array.from(el.attributes)) {
      if ((name === "href" || name.endsWith(":href")) && !value.startsWith("#")) el.removeAttribute(name);
      else if (name === "src" && !value.startsWith("data:")) el.removeAttribute(name);
    }
  }
}

/** Starts the engine; a top-level document (no embedding page) does nothing at all. */
export function start(env: Env): void {
  if (env.parent === env.self) return;

  const { mermaid: engine, surface } = env;
  const origin = new URL(env.href).origin;
  const tokens = [...new Set([...env.tokens, ...Object.values(NOTE_TOKENS)])];

  const settings: Record<string, unknown> = {
    startOnLoad: false,
    securityLevel: "strict",
    theme: "base",
    themeVariables: {
      fontFamily: FONT_MONO,
      fontSize: "13px",
      ...Object.fromEntries(Object.entries(NOTE_TOKENS).map(([variable, token]) => [variable, `var(${token})`])),
    },
    themeCSS: env.themeCss,
    maxTextSize: MAX_SRC_BYTES,
    maxEdges: 200,
    suppressErrorRendering: true,
  };
  // A directive can change any key not in `secure`; a key a new Mermaid adds is locked here without an edit.
  const locked = new Set([
    ...Object.keys(engine.mermaidAPI.getConfig()),
    ...Object.keys(settings),
    ...NAMED_EXTRAS,
    "secure",
  ]);
  settings.secure = [...locked];
  engine.initialize(settings);

  const post = (message: FrameMessage): void => {
    env.parent.postMessage(message, "*");
  };

  const checkType = (type: () => string): void => {
    let found: string;
    try {
      found = type();
    } catch (e) {
      throw new Failure("unsupported", textOf(e));
    }
    if (!TYPES.has(found)) throw new Failure("unsupported", "this Mermaid type is not supported");
  };

  const parse = async (src: string): Promise<void> => {
    let result: Awaited<ReturnType<MermaidLike["parse"]>>;
    try {
      result = await engine.parse(src);
    } catch (e) {
      const message = textOf(e);
      const line = Number(/line (\d+)/i.exec(message)?.[1]);
      throw new Failure("parse", message, line >= 1 && line <= MAX_LINE ? line : null);
    }
    if (!result) throw new Failure("parse", "syntax error");
    if (Object.keys(result.config ?? {}).some((key) => !locked.has(key))) {
      throw new Failure("refused", "Mermaid found configuration in the source");
    }
    const { diagramType } = result;
    checkType(() => diagramType);
  };

  /** Draws, serialises both variants and empties the container, whatever happens in between. */
  const draw = async (id: number, src: string): Promise<{ w: number; h: number; light: string; dark: string }> => {
    try {
      const { svg } = await engine.render(`d${String(id)}`, src);
      const size = surface.insert(svg);
      if (!size) throw new Failure("render", "the drawing has no usable viewBox");
      const light = surface.serialise(surface.resolve(tokens, "light"));
      const dark = surface.serialise(surface.resolve(tokens, "dark"));
      if (light.length > MAX_SVG_UNITS || dark.length > MAX_SVG_UNITS) {
        throw new Failure("render", "the drawing is over 2 MiB");
      }
      return { w: clampDimension(size.w), h: clampDimension(size.h), light, dark };
    } finally {
      surface.clear();
    }
  };

  const answer = async (id: number, src: string): Promise<void> => {
    if (src.includes("%%{") || firstNonBlankLine(src) === "---") {
      throw new Failure("refused", "Mermaid found configuration in the source");
    }
    // maxTextSize substitutes a diagram instead of refusing, and counts characters.
    if (new TextEncoder().encode(src).length > MAX_SRC_BYTES) throw new Failure("refused", "the source is over 16,384 bytes");
    checkType(() => engine.detectType(src));
    await parse(src);
    const drawn = await draw(id, src).catch((e: unknown) => {
      throw e instanceof Failure ? e : new Failure("render", textOf(e), null, { cause: e });
    });
    post({ v: VERSION, type: "drawn", id, ...drawn });
    // `drawn` is out: a failing count must only omit `model`, never reach the listener's `error`.
    counting = engine.mermaidAPI
      .getDiagramFromText(src)
      .then(countModel)
      .catch(() => null)
      .then((model) => {
        if (model) post({ v: VERSION, type: "model", id, ...model });
      });
  };

  // The count of the last drawing; the next render starts after it, so `model` keeps its own id and no draw overlaps it.
  let counting: Promise<void> = Promise.resolve();
  let busy = false;
  env.listen(async (event) => {
    if (event.source !== env.parent || event.origin !== origin || !isRender(event.data) || busy) return;
    const { id, src } = event.data;
    busy = true;
    try {
      await counting;
      await answer(id, src);
    } catch (e) {
      const failure = e instanceof Failure ? e : new Failure("render", textOf(e));
      post({ v: VERSION, type: "error", id, kind: failure.kind, line: failure.line, message: cutMessage(failure.message) });
    } finally {
      busy = false;
    }
  });

  post({ v: VERSION, type: "ready" });
}

const SVG_NS = "http://www.w3.org/2000/svg";

/** The engine's own container in this document; the one place Mermaid's sanitised SVG becomes DOM. */
function documentSurface(doc: Document): Surface {
  const container = doc.createElement("div");
  doc.body.append(container);
  return {
    insert(markup) {
      container.innerHTML = markup;
      cleanDrawing(container);
      const svg = container.querySelector("svg");
      const size = sizeFromViewBox(svg?.getAttribute("viewBox") ?? null);
      if (!svg || !size) return null;
      svg.setAttribute("width", String(size.w));
      svg.setAttribute("height", String(size.h));
      return size;
    },
    resolve(names, scheme) {
      const root = doc.documentElement;
      const probe = doc.createElement("span");
      root.setAttribute("data-theme", scheme);
      doc.body.append(probe);
      try {
        return Object.fromEntries(
          names.map((name) => {
            probe.style.color = `var(${name})`;
            return [name, getComputedStyle(probe).color];
          }),
        );
      } finally {
        probe.remove();
        root.removeAttribute("data-theme");
      }
    },
    serialise(vars) {
      const svg = container.querySelector("svg");
      if (!svg) throw new Error("no drawing to serialise");
      const style = doc.createElementNS(SVG_NS, "style");
      style.textContent = `:root{${Object.entries(vars)
        .map(([name, value]) => `${name}:${value}`)
        .join(";")}}`;
      svg.prepend(style);
      try {
        return new XMLSerializer().serializeToString(svg);
      } finally {
        style.remove();
      }
    },
    clear() {
      container.replaceChildren();
    },
  };
}

// Only the bundled frame has a window; the unit tests import `start` and never reach this.
if (typeof window !== "undefined") {
  start({
    self: window,
    parent: window.parent,
    href: location.href,
    mermaid,
    themeCss: __THEME_CSS__,
    tokens: __THEME_TOKENS__,
    surface: documentSurface(document),
    listen: (handler) => {
      window.addEventListener("message", (event) => {
        void handler(event);
      });
    },
  });
}
