// The test boots: boot.ts with one named behaviour changed, never a copy of the engine.
// scripts/build-frame.mjs applies each variant's patches to the text of boot.ts and bundles the result into
// frame/dist/test/<name>/boot.js, which only the test build serves (test-seams). A patch that no longer
// matches boot.ts exactly once throws, so a boot.ts edit cannot leave a test boot silently unchanged.

export interface Patch {
  from: string;
  to: string;
}

export interface Variant {
  /** The one behaviour this boot changes. */
  named: string;
  patches: readonly Patch[];
}

const READY = 'post({ v: VERSION, type: "ready" });';
const ANSWER = "await answer(id, src);";
const SCAN = 'if (src.includes("%%{") || firstNonBlankLine(src) === "---") {';
const CONFIG_REFUSAL = "if (Object.keys(result.config ?? {}).some((key) => !locked.has(key))) {";
const MODEL = 'if (model) post({ v: VERSION, type: "model", id, ...model });';

/** Well-formed sizes and prefix, but not well-formed XML: the page's image element must fire `error`. */
const NOT_AN_IMAGE = '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><g></svg>';

/** Every hostile construct of the record's scenario; the page must show it only as an inert image. */
const HOSTILE = [
  '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 100 50"',
  ` onload="parent.postMessage('onload','*')">`,
  "<script>parent.postMessage('script','*')</script>",
  "<style>@import url(http://example.invalid/import.css);</style>",
  '<image href="http://example.invalid/image.png" width="10" height="10"/>',
  '<a href="http://example.invalid/link"><rect width="100" height="50"/></a>',
  '<defs><g id="g1"><use href="#g2"/></g><g id="g2"><use href="#g3"/></g>',
  '<g id="g3"><use href="http://example.invalid/use.svg#x"/></g></defs>',
  '<use href="#g1"/>',
  "</svg>",
].join("");

const drawnWith = (svg: string): string =>
  `post({ v: VERSION, type: "drawn", id, w: 100, h: 50, light: ${JSON.stringify(svg)}, dark: ${JSON.stringify(svg)} });`;

export const VARIANTS: Readonly<Record<string, Variant>> = {
  silent: {
    named: "posts nothing, not even ready",
    patches: [{ from: 'env.parent.postMessage(message, "*");', to: "void message;" }],
  },
  twice: {
    named: "posts ready twice",
    patches: [{ from: READY, to: `${READY}\n  ${READY}` }],
  },
  "wrong-counts": {
    named: "posts model counts that differ from the parsed model's",
    patches: [
      {
        from: MODEL,
        to: 'post({ v: VERSION, type: "model", id, nodes: ((model?.nodes ?? 0) + 1) % 10_001, edges: ((model?.edges ?? 0) + 1) % 10_001 });',
      },
    ],
  },
  navigates: {
    named: "navigates its own window to the render's src instead of drawing",
    patches: [{ from: ANSWER, to: "window.location.assign(src);" }],
  },
  "no-guard": {
    named: "has neither its own scan of the source nor the config refusal",
    patches: [
      { from: SCAN, to: "if (/* no own scan */ false as boolean) {" },
      { from: CONFIG_REFUSAL, to: "if (/* no config refusal */ false as boolean) {" },
    ],
  },
  "fails-render": {
    named: "answers every render with error kind render",
    patches: [{ from: ANSWER, to: 'throw new Failure("render", "test boot: the render failed");' }],
  },
  "bad-image": {
    named: "posts drawn strings that pass the schema and do not decode as an image",
    patches: [{ from: ANSWER, to: drawnWith(NOT_AN_IMAGE) }],
  },
  "focus-steal": {
    named: "focuses its own document element during a render",
    patches: [
      {
        from: ANSWER,
        to: `document.documentElement.setAttribute("tabindex", "-1");\n      document.documentElement.focus();\n      ${ANSWER}`,
      },
    ],
  },
  "hostile-drawn": {
    named: "posts drawn strings carrying script, onload, image, link, @import and a use chain",
    patches: [{ from: ANSWER, to: drawnWith(HOSTILE) }],
  },
};

const occurrences = (text: string, part: string): number => text.split(part).length - 1;

/** `boot` with the named variant's patches applied; throws unless each `from` occurs exactly once. */
export function variantSource(boot: string, name: string): string {
  const variant = VARIANTS[name];
  if (!variant) throw new Error(`no test boot named ${name}`);
  return variant.patches.reduce((text, { from, to }) => {
    if (occurrences(text, from) !== 1) throw new Error(`test boot ${name}: patch target not found exactly once: ${from}`);
    return text.replace(from, () => to);
  }, boot);
}
