#!/usr/bin/env node
// Colour literals outside a token declaration. Empty output is the pass.
import { readFileSync } from "node:fs";

const stripped = readFileSync(process.argv[2], "utf8")
  .replace(/var\(\s*--[\w-]+\s*,[^;)]*\)/g, "var(X)")   // fallback slots
  .replace(/--[\w-]+\s*:[^;}]*/g, "--tok:X");           // token DECLARATIONS

const hits = stripped.match(/#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\(|oklch\(/g);
if (hits) { console.log(hits.join("\n")); process.exit(1); }
