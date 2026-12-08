// Builds the diagram frame's documents into frame/dist/ (C-3582, C-3578, C-3591):
//   frame.html  frame.template.html with the token block of css/tokens.css
//   boot.js     web/frame/boot.ts bundled, css/diagram-frame.css embedded as themeCSS
//   <file>.zst  zstd -19 beside frame.html, boot.js and the vendored mermaid.js
//   test/<name>/{frame.html,boot.js}  the test boots of web/frame/test-boots/, plain, served only to the test build
//
// `node scripts/build-frame.mjs` writes frame/dist/; `--check` rebuilds into a temporary
// directory and fails when a plain file differs byte for byte or a .zst decodes to other
// bytes (compressed bytes may differ between zstd library versions).
// No integrity attribute is written: the frame's scripts load by relative name (C-3578).

import { build } from "esbuild";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { constants, zstdCompressSync, zstdDecompressSync } from "node:zlib";

import { VARIANTS, variantSource } from "../web/frame/test-boots/variants.ts";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const DIST = join(root, "frame/dist");
const TEMPLATE = join(root, "frame/frame.template.html");
const TOKENS = join(root, "css/tokens.css");
const THEME = join(root, "css/diagram-frame.css");
const ENTRY = join(root, "web/frame/boot.ts");
const MERMAID = join(DIST, "mermaid.js");
const TEST_BOOTS = Object.keys(VARIANTS).sort();

const BUNDLE = { bundle: true, format: "iife", target: "es2022", minify: true, legalComments: "none", write: false };

/** The rules inside tokens.css's single `@layer hex { ... }`, dedented; the frame has no layers. */
export function tokenBlock(css) {
  const open = css.indexOf("@layer hex {");
  const close = css.lastIndexOf("}");
  if (open < 0 || close < open) throw new Error("css/tokens.css is not one @layer hex block");
  const inner = css.slice(open + "@layer hex {".length, close);
  return inner
    .split("\n")
    .map((line) => line.replace(/^ {2}/, ""))
    .join("\n")
    .trim();
}

/** Every custom property the theme rules read through var(), sorted. */
export function namedTokens(css) {
  return [...new Set([...css.matchAll(/var\(\s*(--[\w-]+)/g)].map((m) => m[1]))].sort();
}

export const zst = (bytes) =>
  zstdCompressSync(bytes, { params: { [constants.ZSTD_c_compressionLevel]: 19 } });

/** Writes every output into `out`; returns the error to raise after the files that could be built are written. */
async function buildInto(out) {
  mkdirSync(out, { recursive: true });
  const write = (name, bytes) => writeFileSync(join(out, name), bytes);

  const html = readFileSync(TEMPLATE, "utf8").replace("/*TOKENS*/", () => tokenBlock(readFileSync(TOKENS, "utf8")));
  write("frame.html", html);
  write("frame.html.zst", zst(Buffer.from(html)));
  write("mermaid.js.zst", zst(readFileSync(MERMAID)));

  // A test boot reads no theme: none of its named behaviours does, so it builds before diagram-frame.css exists.
  if (existsSync(ENTRY)) {
    const bootSource = readFileSync(ENTRY, "utf8");
    for (const name of TEST_BOOTS) {
      const test = await build({
        ...BUNDLE,
        stdin: { contents: variantSource(bootSource, name), resolveDir: dirname(ENTRY), loader: "ts", sourcefile: ENTRY },
        define: { __THEME_CSS__: '""', __THEME_TOKENS__: "[]" },
      });
      mkdirSync(join(out, "test", name), { recursive: true });
      write(`test/${name}/frame.html`, html);
      write(`test/${name}/boot.js`, test.outputFiles[0].contents);
    }
  }

  const missing = [ENTRY, THEME].filter((path) => !existsSync(path));
  if (missing.length > 0) return new Error(`boot.js not built, missing: ${missing.join(", ")}`);
  const theme = readFileSync(THEME, "utf8");
  const result = await build({
    ...BUNDLE,
    entryPoints: [ENTRY],
    define: { __THEME_CSS__: JSON.stringify(theme), __THEME_TOKENS__: JSON.stringify(namedTokens(theme)) },
  });
  const boot = Buffer.from(result.outputFiles[0].contents);
  write("boot.js", boot);
  write("boot.js.zst", zst(boot));
  return undefined;
}

function drift(fresh) {
  const problems = [];
  const plain = ["frame.html", "boot.js", ...TEST_BOOTS.flatMap((name) => [`test/${name}/frame.html`, `test/${name}/boot.js`])];
  for (const name of plain) {
    const [a, b] = [join(DIST, name), join(fresh, name)];
    if (!existsSync(a) || !existsSync(b) || !readFileSync(a).equals(readFileSync(b))) problems.push(name);
  }
  for (const name of ["frame.html.zst", "boot.js.zst", "mermaid.js.zst"]) {
    const [a, b] = [join(DIST, name), join(fresh, name)];
    if (!existsSync(a) || !existsSync(b) || !zstdDecompressSync(readFileSync(a)).equals(zstdDecompressSync(readFileSync(b)))) {
      problems.push(name);
    }
  }
  return problems;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const check = process.argv.includes("--check");
  const out = check ? mkdtempSync(join(tmpdir(), "build-frame-")) : DIST;
  try {
    const failure = await buildInto(out);
    const problems = check ? drift(out) : [];
    if (problems.length > 0) throw new Error(`frame/dist is out of date: ${problems.join(", ")}; run \`task web:frame\``);
    if (failure) throw failure;
  } catch (error) {
    console.error(`build-frame: ${error.message}`);
    process.exitCode = 1;
  } finally {
    if (check) rmSync(out, { recursive: true, force: true });
  }
}
