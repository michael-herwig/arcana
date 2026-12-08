import { announce } from "../core/announce.ts";
import { HexElement } from "../core/element.ts";
import { bindKeys } from "../core/keymap.ts";

interface DiagramModule {
  define(core: { HexElement: typeof HexElement; announce: typeof announce; bindKeys: typeof bindKeys }): void;
}

const hrefOf = (id: string): string | undefined => document.querySelector<HTMLTemplateElement>(`template#${id}`)?.dataset["href"];

let loading = false;

// The shell links the stylesheet on a page served with a block; a morph that brings the first one appends it here.
// True once the module is requested: nothing is left to watch for.
function sync(): boolean {
  if (document.querySelector("hex-diagram, .dg-off") === null) return false;
  const css = hrefOf("hex-diagram-css");
  if (css !== undefined && document.querySelector(`link[href="${CSS.escape(css)}"]`) === null) {
    const link = document.createElement("link");
    link.rel = "stylesheet";
    link.href = css;
    document.head.append(link);
  }
  const js = hrefOf("hex-diagram-js");
  if (loading || js === undefined || document.querySelector("hex-diagram") === null) return loading;
  loading = true;
  // The module gets the page's own element base, key registry and live region: a second registry or region would split them.
  (import(js) as Promise<DiagramModule>).then(
    (module) => { module.define({ HexElement, announce, bindKeys }); },
    (error: unknown) => { console.error("hex-diagram.js did not load; diagrams stay as text", error); },
  );
  return true;
}

/** Loads `hex-diagram.js` once, when the page holds a `<hex-diagram>` block at start or a morph brings the first. */
export function loadDiagram(): void {
  if (sync()) return;
  const watch = new MutationObserver(() => {
    if (sync()) watch.disconnect();
  });
  watch.observe(document.body, { childList: true, subtree: true });
}
