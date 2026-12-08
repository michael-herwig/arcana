#!/usr/bin/env node
// Prints every rule outside a cascade layer. Empty output is the pass.
import { readFileSync } from "node:fs";

const src = readFileSync(process.argv[2], "utf8");
// Not layerable rules: they are legal outside a layer and always are.
const IGNORE = /^\s*(@(property|font-face|charset|import|namespace)\b[^{]*\{[^}]*\}|@(property|font-face|charset|import|namespace)\b[^;]*;|@layer\s+[^{;]*;|\/\*[\s\S]*?\*\/)/;

let out = "";
for (let i = 0; i < src.length; ) {
  const rest = src.slice(i);
  const skip = rest.match(IGNORE);
  if (skip) { i += skip[0].length; continue; }
  const layer = rest.match(/^\s*@layer\s+[\w.\-]+\s*\{/);
  if (layer) {
    let depth = 1, j = i + layer[0].length;
    while (j < src.length && depth > 0) {          // brace-match, not regex
      if (src[j] === "{") depth++;
      else if (src[j] === "}") depth--;
      j++;
    }
    i = j;
    continue;
  }
  out += src[i++];
}
const leaked = out.trim();
if (leaked) { console.log(leaked); process.exit(1); }
