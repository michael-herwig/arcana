#!/usr/bin/env node
// Colour tokens must exist in both schemes. Empty output is the pass.
// A token written as light-dark() carries both branches, so it is skipped.
// Both directions are checked: a token only in the dark scope and a literal
// token only in the default scope each leave one scheme without a value.
import { readFileSync } from "node:fs";

// Justified exceptions: tokens that are identical in both schemes by design.
// Each entry needs a reason here; geometry and timing are not colour tokens.
const ALLOW = new Set([]);

const DARK = /data-theme\s*=\s*["']?dark|prefers-color-scheme\s*:\s*dark/;
const ROOT = /:root|:host|\bhtml\b|\[data-theme/;
const EXEMPT = /forced-colors|prefers-contrast|prefers-reduced-motion/;
const LITERAL = /#[0-9a-fA-F]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab|lab|lch|hwb|color-mix|color)\(/;

const src = readFileSync(process.argv[2], "utf8").replace(/\/\*[\s\S]*?\*\//g, "");

const allDefault = new Set();
const allDark = new Set();
const literalDefault = new Set();
const literalDark = new Set();
let seen = 0;

function declaration(text, stack) {
  const m = /^\s*(--[\w-]+)\s*:\s*([\s\S]*)$/.exec(text);
  if (!m) return;
  const [, name, value] = m;
  const scope = stack.join(" ").toLowerCase();
  if (EXEMPT.test(scope) || !ROOT.test(scope)) return;
  const pair = /light-dark\(/.test(value);
  if (!pair && !LITERAL.test(value)) return;
  // A value built from other tokens (color-mix over var()) follows their scheme.
  if (!pair && /var\(/.test(value) && !/#[0-9a-fA-F]{3,8}\b/.test(value)) return;
  seen++;
  const dark = DARK.test(scope);
  (dark ? allDark : allDefault).add(name);
  if (!pair) (dark ? literalDark : literalDefault).add(name);
}

const stack = [];
let buf = "";
let paren = 0;
for (let i = 0; i < src.length; i++) {
  const c = src[i];
  if (c === '"' || c === "'") {
    const end = src.indexOf(c, i + 1);
    const stop = end < 0 ? src.length - 1 : end;
    buf += src.slice(i, stop + 1);
    i = stop;
    continue;
  }
  if (c === "(") paren++;
  else if (c === ")") paren--;
  if (paren === 0 && c === "{") {
    stack.push(buf.trim());
    buf = "";
  } else if (paren === 0 && c === "}") {
    declaration(buf, stack);
    stack.pop();
    buf = "";
  } else if (paren === 0 && c === ";") {
    declaration(buf, stack);
    buf = "";
  } else {
    buf += c;
  }
}

const problems = [];
if (seen === 0) problems.push("no colour tokens found: the file was not parsed or holds none");
for (const name of literalDark) {
  if (!allDefault.has(name)) problems.push(`${name}: dark scope only`);
}
for (const name of literalDefault) {
  if (!allDark.has(name) && !ALLOW.has(name)) problems.push(`${name}: default scope only`);
}
if (problems.length > 0) { console.log(problems.join("\n")); process.exit(1); }
