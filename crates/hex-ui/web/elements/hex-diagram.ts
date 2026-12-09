import { lightDismiss } from "../core/dismiss.ts";
import type { announce as Announce } from "../core/announce.ts";
import type { HexElement } from "../core/element.ts";
import type { bindKeys as BindKeys } from "../core/keymap.ts";
import { VERSION, isDrawn, isFrameError, isModel, isReady } from "../frame/messages.ts";
import type { Drawn, ErrorKind, Model } from "../frame/messages.ts";

/** What `hex.js` hands the module: its element base, its one key registry and its live region. A second copy here would split the last two. */
export interface Core {
  HexElement: typeof HexElement;
  announce: typeof Announce;
  bindKeys: typeof BindKeys;
}

let announce: Core["announce"];
let bindKeys: Core["bindKeys"];

/** `<h>` of `/d/<h>/`: the shell writes it into the head; anything else is no engine. */
export function frameHash(content: string | null | undefined): string | undefined {
  return content !== null && content !== undefined && /^[0-9a-f]{16}$/.test(content) ? content : undefined;
}

/** The engine frame, hidden but laid out, in the page. `sandbox` is set before `src` and before insertion, or the frame would load unsandboxed. */
export function createFrame(doc: Document, hash: string): HTMLIFrameElement {
  const frame = doc.createElement("iframe");
  frame.setAttribute("sandbox", "allow-scripts");
  frame.setAttribute("src", `/d/${hash}/frame.html`);
  frame.setAttribute("referrerpolicy", "no-referrer");
  frame.setAttribute("tabindex", "-1");
  frame.setAttribute("aria-hidden", "true");
  frame.setAttribute("inert", "");
  frame.setAttribute("title", "diagram engine");
  // CSSOM properties, not a style attribute: the page's style-src blocks the attribute.
  frame.style.position = "fixed";
  frame.style.left = "-10000px";
  frame.style.top = "0";
  frame.style.width = "1600px";
  frame.style.height = "1200px";
  frame.style.border = "0";
  doc.body.append(frame);
  return frame;
}

/** The string stays out of the page's DOM: the browser parses it as an image of its own. */
export const svgUrl = (svg: string): string => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;

export const schemeOf = (theme: string | undefined, prefersDark: boolean): "light" | "dark" =>
  theme === "light" || theme === "dark" ? theme : prefersDark ? "dark" : "light";

/** What the frame said when it refused or failed a source, or `slow` and `failed` when the engine was removed. */
export class FrameFailure extends Error {
  readonly kind: ErrorKind | "slow" | "failed";
  readonly line: number | null;
  constructor(kind: ErrorKind | "slow" | "failed", line: number | null, message: string) {
    super(message);
    this.kind = kind;
    this.line = line;
  }
}

interface Job {
  src: string;
  id: number;
  model: ((model: Model) => void) | undefined;
  resolve(drawn: Drawn): void;
  reject(error: unknown): void;
}

export interface MessageLike {
  source: unknown;
  origin: string;
  data: unknown;
}

const WATCH_MS = 10_000;

/** The pill of a failed draw: the page's own words, the frame's message only after a fixed prefix. */
export function pillText(error: unknown): string {
  if (!(error instanceof FrameFailure)) return "diagram failed to draw";
  const { kind, line, message } = error;
  if (kind === "slow") return "diagram too slow to draw";
  if (kind === "parse") return `diagram error${line === null ? "" : `, diagram line ${String(line)}`}: ${message}`;
  if (kind === "refused") return `diagram refused: ${message}`;
  return kind === "unsupported" ? `diagram not rendered: ${message}` : "diagram failed to draw";
}

/** The block's one pill, in its caption: a caption the client makes for a pill alone is skipped by the text projection, as the server's is. */
export function placePill(block: Element, text: string): void {
  let pill = block.querySelector("hex-pill.dg-pill");
  if (pill === null) {
    const doc = block.ownerDocument;
    pill = doc.createElement("hex-pill");
    pill.className = "dg-pill";
    pill.setAttribute("state", "info");
    // The block's own caption, never the source view's `figcaption` inside the details.
    let cap = block.querySelector("figcaption[id$=-cap]");
    if (cap === null) {
      block.querySelector("figure")?.prepend((cap = doc.createElement("figcaption")));
      cap?.setAttribute("data-proj", "skip");
    }
    cap?.append(" ", pill);
  }
  pill.textContent = text;
}

/** The page's end of one engine frame: renders go out one at a time, only after `ready`, each under a new id. `gone` is called once, when the engine must be removed. */
export class Engine {
  readonly #frame: Pick<HTMLIFrameElement, "contentWindow">;
  readonly #waiting: Job[] = [];
  #current: Job | undefined;
  // The draw answered last by `drawn`: the only one a `model` may still reach, once.
  #answered: Job | undefined;
  #ready = false;
  #dead = false;
  #loads = 0;
  #ids = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;
  readonly #gone: () => void;

  constructor(frame: Pick<HTMLIFrameElement, "contentWindow">, gone: () => void = () => undefined) {
    this.#frame = frame;
    this.#gone = gone;
    this.#watch();
  }

  /** The frame element's `load`: the first is its own document, a second means the frame navigated. */
  loaded(): void {
    this.#loads += 1;
    if (this.#loads > 1) this.#kill("failed");
  }

  draw(src: string, model?: (model: Model) => void): Promise<Drawn> {
    return new Promise((resolve, reject) => {
      this.#waiting.push({ src, id: 0, model, resolve, reject });
      this.#pump();
    });
  }

  /** Only the engine's own window, from its opaque origin, is heard; a message that fits no rule below is dropped. */
  accept(event: MessageLike): void {
    const win = this.#frame.contentWindow;
    if (this.#dead || win === null || event.source !== win || event.origin !== "null") return;
    const data = event.data;
    if (isReady(data)) {
      if (this.#ready) this.#kill("failed");
      else {
        this.#ready = true;
        this.#unwatch();
        this.#pump();
      }
      return;
    }
    if (isModel(data)) {
      const last = this.#answered;
      if (last?.id === data.id) {
        this.#answered = undefined;
        last.model?.(data);
      }
      return;
    }
    const job = this.#current;
    if (job === undefined) return;
    if (isDrawn(data) && data.id === job.id) {
      this.#current = undefined;
      this.#answered = job;
      this.#unwatch();
      job.resolve(data);
    } else if (isFrameError(data) && data.id === job.id) {
      this.#current = undefined;
      this.#answered = undefined;
      this.#unwatch();
      job.reject(new FrameFailure(data.kind, data.line, data.message));
      // A refused or failed render may have left the engine in a state the page cannot see.
      if (data.kind === "refused" || data.kind === "render") this.#kill("failed");
    } else return;
    this.#pump();
  }

  // 10 s to `ready`, then 10 s per render; the page yields once before it acts, and an answer in that turn wins.
  #watch(): void {
    clearTimeout(this.#timer);
    const timer = setTimeout(() => {
      setTimeout(() => {
        if (this.#timer === timer) this.#kill("slow");
      }, 1);
    }, WATCH_MS);
    this.#timer = timer;
  }

  #unwatch(): void {
    clearTimeout(this.#timer);
    this.#timer = undefined;
  }

  /** Removes the engine; every draw it still owed ends with `why`. */
  #kill(why: "slow" | "failed"): void {
    if (this.#dead) return;
    this.#dead = true;
    this.#unwatch();
    const jobs = [this.#current, ...this.#waiting].filter((job) => job !== undefined);
    this.#current = undefined;
    this.#waiting.length = 0;
    this.#gone();
    for (const job of jobs) job.reject(new FrameFailure(why, null, ""));
  }

  #pump(): void {
    const win = this.#frame.contentWindow;
    if (!this.#ready || this.#current !== undefined || win === null) return;
    const job = this.#waiting.shift();
    if (job === undefined) return;
    this.#ids += 1;
    job.id = this.#ids;
    this.#current = job;
    this.#watch();
    win.postMessage({ v: VERSION, type: "render", id: job.id, src: job.src }, "*");
  }
}

let engine: Engine | undefined;
// Engines removed in this page life; the page replaces at most 4, then only a click draws.
let removed = 0;

/** One engine per page, made on the first draw and made again after it was removed; none without a valid `<h>`. */
function engineOf(doc: Document): Engine | undefined {
  if (engine !== undefined) return engine;
  const hash = frameHash(doc.querySelector<HTMLMetaElement>('meta[name="hex-frame"]')?.content);
  if (hash === undefined) return undefined;
  const frame = createFrame(doc, hash);
  const hear = (event: MessageEvent): void => {
    made.accept(event);
  };
  const made = new Engine(frame, () => {
    removed += 1;
    engine = undefined;
    removeEventListener("message", hear);
    frame.remove();
  });
  frame.addEventListener("load", () => {
    made.loaded();
  });
  addEventListener("message", hear);
  engine = made;
  return made;
}

// The page's draw queue: one draw at a time, a clicked block first, then the block nearest the viewport.
const queue: Block[] = [];
let busy = false;
let quiet = false;
let wait: ReturnType<typeof setTimeout> | undefined;
let seen: IntersectionObserver | undefined;

// A pressed block goes first, then the one nearest the visible area.
const gap = (block: Block): number => {
  const { top, bottom } = block.getBoundingClientRect();
  return block.rush ? -1 : Math.max(top - innerHeight, -bottom, 0);
};

// Every input event restarts the 300 ms that must pass before an automatic draw starts.
const stir = (): void => {
  quiet = false;
  clearTimeout(wait);
  wait = setTimeout(() => {
    quiet = true;
    pump();
  }, 300);
};

function pump(): void {
  queue.sort((a, b) => gap(a) - gap(b));
  const next = queue[0];
  if (busy || next === undefined || !(quiet || next.rush)) return;
  queue.shift();
  busy = true;
  void next.draw().finally(() => {
    busy = false;
    pump();
  });
}

/** Watches input and the viewport from the first block on; the timer starts at the next frame, so no draw comes before first paint. */
function start(): IntersectionObserver {
  for (const type of ["scroll", "wheel", "keydown", "pointerdown", "pointermove"]) {
    addEventListener(type, stir, true);
  }
  requestAnimationFrame(stir);
  return new IntersectionObserver(
    (entries, observer) => {
      for (const { isIntersecting, target } of entries) {
        if (!isIntersecting) continue;
        observer.unobserve(target);
        if (target instanceof Diagram) queue.push(target);
      }
      pump();
    },
    { rootMargin: "100% 0px" },
  );
}

// Sizes the image may reach: a side and width x height, in CSS px.
const MAX_SIDE = 20_000;
const MAX_AREA = 16_000_000;

// The zoom keys, bound once per page: they act while a diagram's stage has focus.
let keyed = false;

function bindZoomKeys(): void {
  if (keyed) return;
  keyed = true;
  const keys: [string, number, string][] = [
    ["+", 1, "Zoom the diagram in"],
    ["=", 1, "Zoom the diagram in"],
    ["-", -1, "Zoom the diagram out"],
    ["0", 0, "Fit the diagram"],
  ];
  bindKeys(
    document.body,
    keys.map(([key, by, label]) => ({
      keys: key,
      label,
      run: (event: KeyboardEvent) => {
        const block = event.target instanceof Element ? event.target.closest(".stage")?.closest("hex-diagram") : null;
        if (!(block instanceof Diagram)) return false;
        block.zoom(by);
        return true;
      },
    })),
  );
}

const scheme = (): "light" | "dark" => schemeOf(document.documentElement.dataset["theme"], matchMedia("(prefers-color-scheme: dark)").matches);

// Re-observing a drawn block reports it again: a block within one viewport height repaints at once, a farther one when it comes within.
let themed: IntersectionObserver | undefined;

/** Starts on the first draw: the shell's `data-theme` and the media query both end in a re-observe of every drawn block. */
function watchTheme(): IntersectionObserver {
  const sync = (): void => {
    for (const block of document.querySelectorAll<Block>("hex-diagram")) block.retheme();
  };
  new MutationObserver(sync).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", sync);
  return new IntersectionObserver(
    (entries) => {
      for (const { isIntersecting, target } of entries) if (isIntersecting && target instanceof Diagram) void target.paint();
    },
    { rootMargin: "100% 0px" },
  );
}

let forced: MediaQueryList | undefined;

/** Forced colours open the text alternative in every engine, now and when they start later; it stays open when they end. */
function openTextAlternatives(scope: ParentNode = document): void {
  if (forced === undefined) {
    forced = matchMedia("(forced-colors: active)");
    forced.addEventListener("change", () => { openTextAlternatives(); });
  }
  if (forced.matches) for (const text of scope.querySelectorAll("details.dg-text")) text.setAttribute("open", "");
}

// A function of the base, so the module needs no element code of its own: `define` has `hex.js` pass it.
const make = (Base: typeof HexElement) => class extends Base {
  /** A pressed "Draw diagram": it goes ahead of the queue and needs no quiet. */
  rush = false;
  /** The server's markup as it came; a morph that brings the same markup keeps this block and its image. */
  sig: Node | undefined;
  // Both serialised copies; only the current theme's becomes a URL until the first swap.
  #variants: { light: string; dark: string } | undefined;
  #shown: "light" | "dark" | undefined;
  // The Full view image while its dialog is open: it follows a theme swap.
  #modal: HTMLImageElement | undefined;
  // The drawing's size in CSS px and the zoom factor of the image now.
  #w = 0;
  #h = 0;
  #f = 1;

  retheme(): void {
    if (this.#variants === undefined) return;
    themed?.unobserve(this);
    themed?.observe(this);
  }

  // A block taken out of the page stops costing: no observer, no queue place, no strings.
  disconnectedCallback(): void {
    // A morph moves a block by a remove and an insert in one task; only a block still out after it is gone.
    queueMicrotask(() => {
      if (this.isConnected) return;
      seen?.unobserve(this);
      themed?.unobserve(this);
      const at = queue.indexOf(this);
      if (at >= 0) queue.splice(at, 1);
      this.#variants = undefined;
    });
  }

  /** Shows the current theme's variant once it decodes; one that does not fails the block like a bad first draw. No message goes to the engine. */
  async paint(): Promise<void> {
    const img = this.querySelector("img");
    const now = scheme();
    if (this.#variants === undefined || img === null || now === this.#shown) return;
    this.#shown = now;
    try {
      const url = svgUrl(this.#variants[now]);
      const next = new Image();
      next.src = url;
      await next.decode();
      // A newer swap or a removal while it decoded wins.
      if (this.#shown !== now || !this.isConnected) return;
      img.src = url;
      if (this.#modal !== undefined) this.#modal.src = url;
    } catch (error) {
      if (this.#shown === now && this.isConnected) this.#fail(error);
    }
  }

  // The image's CSS size at factor `f`: height is width x h / w rounded up; a side and the area stay within their limits.
  #dims(f: number): [number, number] {
    const width = this.#w * Math.min(f, MAX_SIDE / this.#w, MAX_SIDE / this.#h, Math.sqrt(MAX_AREA / (this.#w * this.#h)));
    const height = Math.min(MAX_SIDE, Math.ceil((width * this.#h) / this.#w));
    return [Math.min(width, MAX_AREA / height), height];
  }

  #set(f: number): void {
    const img = this.querySelector("img");
    if (img === null) return;
    const [width, height] = this.#dims(f);
    img.style.width = `${String(width)}px`;
    img.style.height = `${String(height)}px`;
    this.#f = width / this.#w;
    const [, out, more] = this.querySelectorAll(".tools button");
    out?.setAttribute("aria-disabled", String(this.#f <= 0.5));
    more?.setAttribute("aria-disabled", String(width >= this.#dims(2)[0]));
  }

  /** `by` steps of 25% from the nearest step, between 50% and 200%; 0 fits the region's width, never above 100%. */
  zoom(by: number): void {
    const pic = this.querySelector<HTMLElement>(".pic");
    if (this.#w === 0 || pic === null) return;
    const room = pic.clientWidth - 2 * Number.parseFloat(getComputedStyle(pic).paddingLeft);
    const step = Math.min(8, Math.max(2, Math.round(this.#f * 4) + by)) / 4;
    this.#set(by === 0 ? Math.min(1, room / this.#w) : by < 0 ? Math.min(step, this.#f) : step);
    announce(`Zoom ${String(Math.round(this.#f * 100))}%`);
  }

  // "Full view": the same image URL in a modal dialog named by the caption; closing it gives focus back.
  #full(opener: HTMLElement): void {
    const src = this.querySelector("img")?.src;
    const named = this.querySelector(":scope > figure > figcaption")?.id;
    if (src === undefined) return;
    const dialog = document.createElement("dialog");
    dialog.className = "dg-full";
    dialog.setAttribute(named ? "aria-labelledby" : "aria-label", named || "diagram");
    const close = document.createElement("button");
    close.className = "btn btn-g";
    close.textContent = "Close";
    close.onclick = () => {
      dialog.close();
    };
    const img = document.createElement("img");
    img.alt = "";
    img.src = src;
    lightDismiss(dialog);
    dialog.append(close, img);
    this.#modal = img;
    dialog.onclose = () => {
      this.#modal = undefined;
      dialog.remove();
      opener.focus();
    };
    document.body.append(dialog);
    dialog.showModal();
  }

  // The toolbar comes with the drawing: Full view, Zoom out, Zoom in, Fit, Copy source.
  #tools(): void {
    // The source view's own Copy button holds the source as written (`pre.src` has the lines the server lifted out); its press is the copy.
    const copy = (): void => {
      const nested = this.querySelector<HTMLElement>('details.dg-src [data-act="copy"]');
      if (nested === null) announce("Copy failed. Select the text and copy it by hand."); // the sentence parts/copy.ts uses
      else nested.click();
    };
    const acts = [(button: HTMLElement) => { this.#full(button); }, () => { this.zoom(-1); }, () => { this.zoom(1); }, () => { this.zoom(0); }, copy];
    this.querySelectorAll<HTMLElement>(".tools button").forEach((button, i) => {
      button.onclick = () => acts[i]?.(button);
    });
    this.querySelector(".tools")?.removeAttribute("hidden");
  }

  protected override upgrade(): void {
    const pic = this.querySelector<HTMLElement>(".stage > .pic[data-draw]");
    // The copy is the server's markup, taken before the text alternative opens.
    if (pic !== null) this.sig = this.cloneNode(true);
    openTextAlternatives(this);
    if (pic !== null) {
      this.setAttribute("data-drawing", "");
      if (pic.dataset["draw"] === "auto") (seen ??= start()).observe(this);
      else this.#offer(pic);
    }
  }

  // The press that draws now, with a fresh engine if need be.
  #offer(pic: HTMLElement): void {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = "Draw diagram";
    button.onclick = () => {
      if (this.rush) return;
      this.rush = true;
      button.textContent = "Drawing…";
      pic.parentElement?.setAttribute("aria-busy", "true");
      queue.push(this);
      pump();
    };
    pic.after(button);
  }

  // The block's one pill, in its caption; it is also announced into the page's polite live region.
  #say(text: string): void {
    placePill(this, text);
    announce(text);
  }

  // The drawing failed: no stage, the source open, the text alternative as it was.
  #fail(error: unknown): void {
    const summary = this.querySelector<HTMLElement>("details.dg-src > summary");
    const held = this.querySelector(".stage")?.contains(document.activeElement) === true;
    for (const part of this.querySelectorAll(".stage, .tools")) part.remove();
    this.querySelector("details.dg-src")?.setAttribute("open", "");
    if (held) summary?.focus({ preventScroll: true });
    this.#say(pillText(error));
  }

  async draw(): Promise<void> {
    const pic = this.querySelector<HTMLElement>(".stage > .pic");
    const stage = pic?.parentElement;
    const src = this.querySelector("pre.src")?.textContent;
    if (!this.isConnected || pic === null || stage === null || stage === undefined || src === undefined) return;
    stage.setAttribute("aria-busy", "true");
    const watching = new AbortController();
    try {
      // A press waits one frame so "Drawing…" paints before the engine is made and posted to.
      if (this.rush) await new Promise(requestAnimationFrame);
      if (!this.rush && removed > 4) {
        this.#say("Reload to draw more diagrams");
        if (pic.nextElementSibling === null) this.#offer(pic);
        return;
      }
      const made = engineOf(document);
      if (made === undefined) throw new FrameFailure("render", null, "");
      // Focus the engine takes is given back; focus the reader moves, by any input, is not.
      const held = document.activeElement;
      const took = { frame: false, input: false };
      addEventListener("blur", (event) => { took.frame ||= event.target === window; }, { capture: true, signal: watching.signal });
      for (const type of ["keydown", "pointerdown"]) addEventListener(type, () => { took.input = true; }, { capture: true, signal: watching.signal });
      const drawn = await made.draw(src, (model) => {
        // The reader's counts against the frame's: a mismatch is said, nothing is sent anywhere.
        if (pic.isConnected && (String(model.nodes) !== pic.dataset["nodes"] || String(model.edges) !== pic.dataset["edges"])) {
          this.#say("Diagram as text may differ from the drawing");
        }
      });
      if (!pic.isConnected) return;
      this.querySelector("hex-pill.dg-pill")?.remove();
      this.#variants = { light: drawn.light, dark: drawn.dark };
      themed ??= watchTheme();
      this.#shown = scheme();
      const img = document.createElement("img");
      img.alt = "";
      img.src = svgUrl(this.#variants[this.#shown]);
      pic.replaceChildren(img);
      this.#w = drawn.w;
      this.#h = drawn.h;
      this.#set(1);
      await img.decode();
      if (!pic.parentNode?.isConnected) return;
      this.#tools();
      bindZoomKeys();
      const button = pic.nextElementSibling;
      // Focus on the pressed button goes to the stage with it; focus the reader moved elsewhere stays there.
      const pressed = button !== null && document.activeElement === button;
      button?.remove();
      const now = document.activeElement;
      const lost = now === null || now === document.body || now instanceof HTMLIFrameElement;
      if (pressed) stage.focus({ preventScroll: true });
      else if ((took.frame || now instanceof HTMLIFrameElement) && !took.input && lost && held instanceof HTMLElement && held.isConnected && held !== document.body) {
        held.focus({ preventScroll: true });
      }
    } catch (error) {
      this.#fail(error);
    } finally {
      watching.abort();
      stage.removeAttribute("aria-busy");
    }
  }
};

type Block = InstanceType<ReturnType<typeof make>>;
let Diagram: ReturnType<typeof make>;

/** Called once by the loader in `hex.js`: the element is defined only after the core is in hand. */
export function define(core: Core): void {
  ({ announce, bindKeys } = core);
  Diagram = make(core.HexElement);
  customElements.define("hex-diagram", Diagram);
}
