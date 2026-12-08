#!/usr/bin/env node
// Vendors the unmodified dist/mermaid.tiny.js of @mermaid-js/tiny as frame/dist/mermaid.js and writes its
// record (frame/vendor/VENDOR.toml) and licence texts (LICENSES.md). Usage:
//   node scripts/frame-vendor.mjs [--project DIR] [--modules DIR] [--out DIR] [--deny FILE] [--regenerate-keys]
// Exit 0 done, 1 refused (version younger than 3 days, no publish date, a configuration key list that
// differs from the recorded one), 2 error, 3 blocked (an inlined package has no licence deny.toml allows,
// a package it does not admit has no absence evidence, or the bundle names SAFE_FOR_TEMPLATES outside
// DOMPurify's own read; nothing is written).
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const TINY = "@mermaid-js/tiny";
const MIN_AGE_DAYS = 3;
// Keys the boot locks that Mermaid's own report need not hold (C-3577 item 1): the report lacks
// `dompurifyConfig` and `htmlLabels`; the rest are named so a version that drops one from it still locks it.
const NAMED_KEYS = ["dompurifyConfig", "htmlLabels", "fontFamily", "look", "layout", "secure"];
const SAFE = "SAFE_FOR_TEMPLATES";
// Names a bundle holds for reasons unrelated to the package that exports them.
const COMMON = new Set(["__esModule", "version", "default", "undefined", "boolean", "double", "object", "string", "number", "buffer"]);

export class Refused extends Error {}
export class Blocked extends Error {
  /** @param {string[]} blockers */
  constructor(blockers) {
    super(`pin blocked:\n${blockers.join("\n")}`);
    this.blockers = blockers;
  }
}

const readJson = (path) => JSON.parse(readFileSync(path, "utf8"));
const byName = (a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
const q = JSON.stringify;
const unix = (text) => text.replaceAll("\r\n", "\n").trimEnd();

/** The bundle as bytes, as latin1 text (string offsets are byte offsets), its word set and its licence banners. */
export function loadBundle(bytes) {
  const text = bytes.toString("latin1");
  const banners = new Map();
  let banner = null;
  const start = text.indexOf("Bundled license information:");
  if (start >= 0) {
    const end = text.indexOf("\n*/", start);
    banner = text.slice(start, end < 0 ? text.length : end);
    const headers = [...banner.matchAll(/^([^\s:]+):\n\s*(.*)$/gm)];
    for (const [i, m] of headers.entries()) {
      const path = m[1];
      const parts = path.split("/");
      const name = path.startsWith("@") ? parts.slice(0, 2).join("/") : parts[0];
      // The first version the package's own banner text names (DOMPurify's `@license DOMPurify 3.4.17`).
      const block = banner.slice(m.index + m[1].length, headers[i + 1]?.index ?? banner.length);
      const version = /\b\d+\.\d+\.\d+\b/.exec(block)?.[0];
      if (!banners.has(name)) banners.set(name, { offset: start + m.index, path, note: m[2].trim().slice(0, 200), version });
    }
  }
  return { bytes, text, tokens: new Set(text.match(/[\w$]+/g)), banners, banner };
}

function runtimeEntries(dir, json) {
  const listed = [];
  const walk = (value) => {
    if (typeof value === "string") listed.push(value);
    else if (value && typeof value === "object") Object.values(value).forEach(walk);
  };
  if (typeof json.module === "string") listed.push(json.module);
  if (typeof json.main === "string") listed.push(json.main);
  if (json.exports) walk(typeof json.exports === "object" && json.exports["."] ? json.exports["."] : json.exports);
  listed.push("index.js");
  const files = [...new Set(listed)].map((p) => resolveFile(dir, p)).filter((f) => f !== null && /\.(m?js|cjs)$/.test(f) && !/\.d\.[cm]?ts$/.test(f));
  const plain = files.filter((f) => !/\.min\.|umd/.test(f));
  return [...new Set(plain.length > 0 ? plain : files)];
}

function resolveFile(dir, rel) {
  const base = resolve(dir, rel);
  for (const candidate of [base, `${base}.js`, `${base}.mjs`, join(base, "index.js")]) {
    if (existsSync(candidate) && /\.(m?js|cjs)$/.test(candidate)) return candidate;
  }
  return null;
}

// Names a package's entry exports: ESM export lists and declarations, `export *` followed through relative
// files, and the common CommonJS shapes. A source in none of these shapes yields no names.
function exportNames(file, seen = new Set()) {
  if (seen.has(file) || seen.size > 40) return [];
  seen.add(file);
  const source = readFileSync(file, "utf8");
  const out = [];
  for (const m of source.matchAll(/export\s*\{([^}]*)\}/g)) {
    for (const part of m[1].split(",")) out.push(part.trim().split(/\s+as\s+/).pop() ?? "");
  }
  for (const m of source.matchAll(/export\s+(?:async\s+)?(?:function\*?|class|const|let|var)\s+([\w$]+)/g)) out.push(m[1]);
  for (const m of source.matchAll(/export\s+default\s+(?:async\s+)?(?:function\*?|class)\s+([\w$]+)/g)) out.push(m[1]);
  for (const m of source.matchAll(/export\s*\*\s*as\s+([\w$]+)\s*from/g)) out.push(m[1]);
  for (const m of source.matchAll(/export\s*\*\s*from\s*['"](\.[^'"]+)['"]/g)) {
    const next = resolveFile(dirname(file), m[1]);
    if (next) out.push(...exportNames(next, seen));
  }
  for (const m of source.matchAll(/(?:^|[;\s])exports\.([\w$]+)\s*=/g)) out.push(m[1]);
  for (const m of source.matchAll(/defineProperty\(exports,\s*["']([^"']+)["']/g)) out.push(m[1]);
  for (const m of source.matchAll(/module\.exports\s*=\s*\{([^}]*)\}/g)) {
    for (const part of m[1].split(",")) out.push(part.split(":")[0].trim());
  }
  return out;
}

// The sources an entry pulls in through relative imports, exports and requires.
function closure(file, seen) {
  if (seen.has(file) || seen.size > 80) return seen;
  seen.add(file);
  for (const m of readFileSync(file, "utf8").matchAll(/(?:from\s*|import\s*\(?\s*|require\(\s*)['"](\.[^'"]+)['"]/g)) {
    const next = resolveFile(dirname(file), m[1]);
    if (next) closure(next, seen);
  }
  return seen;
}

const NOT_METHODS = new Set(["switch", "return", "catch", "while", "typeof", "function", "constructor"]);
const ident = (min) => (n) => /^[A-Za-z_$][\w$]*$/.test(n) && n.length >= min && !COMMON.has(n);

// What a package's source declares: top-level function and class names, and method names (class bodies,
// `prototype.x =` and `x: function` members). Method names are generic, so they count only in pairs.
function declaredNames(files) {
  const declared = new Set();
  const methods = new Set();
  for (const f of files) {
    const source = readFileSync(f, "utf8");
    for (const m of source.matchAll(/^(?:export\s+)?(?:default\s+)?(?:async\s+)?(?:function\*?|class)\s+([\w$]+)/gm)) declared.add(m[1]);
    for (const m of source.matchAll(/^ {2,4}(?:static\s+)?(?:async\s+)?([\w$]+)\s*\([^)]*\)\s*\{/gm)) if (!NOT_METHODS.has(m[1])) methods.add(m[1]);
    for (const m of source.matchAll(/\.prototype\.([\w$]+)\s*=/g)) methods.add(m[1]);
    for (const m of source.matchAll(/^\s+([\w$]+):\s*function\b/gm)) methods.add(m[1]);
  }
  return { declared, methods };
}

/** Everything the bundle can be searched for: exported names, declared names, method names, string literals. */
export function inspect(dir, json) {
  const files = runtimeEntries(dir, json);
  const names = [...new Set(files.flatMap((f) => exportNames(f)))].filter(ident(6)).sort();
  const sources = new Set();
  for (const f of files) closure(f, sources);
  const found = declaredNames(sources);
  // A plain word (`graticule`, `Selection`), a getter (`getNodes`) or a numbered name (`number1`) also occurs in
  // Mermaid's own code, so only camelCase or snake_case compounds without such a prefix count.
  const compound = (n) => ident(7)(n) && /[a-z][A-Z]|_/.test(n) && !/^(get|set|is|has)[A-Z]/.test(n);
  const declared = [...found.declared].filter(compound).filter((n) => !names.includes(n)).sort();
  const methods = [...found.methods].filter(compound).filter((n) => !names.includes(n) && !found.declared.has(n)).sort();
  const literals = new Set();
  for (const f of files) {
    for (const m of readFileSync(f, "utf8").matchAll(/"([\x20-\x7e]{12,80})"|'([\x20-\x7e]{12,80})'/g)) {
      const value = m[1] ?? m[2];
      if (/[A-Za-z]{4}/.test(value) && !/^\.{0,2}\//.test(value) && !value.includes("://")) literals.add(value);
    }
  }
  return { entries: files.length, names, declared, methods, literals: [...literals].sort().slice(0, 200) };
}

const offsetOf = (bundle, name) => bundle.text.search(new RegExp(`(?<![\\w$])${name.replaceAll("$", "\\$")}(?![\\w$])`));

/**
 * Whether the bundle holds the package: its licence banner, else one exported name, one declared function
 * or class name, two method names, or two string literals of its own. `shared` holds names that more than
 * one package declares; they are no evidence of declared or method names. That a package an inlined
 * package depends on is never inlined by that fact alone: it needs this evidence itself.
 * `unverifiable` marks a package with nothing to search for.
 */
export function judge({ bundle, name, dir, shared = new Set() }) {
  const banner = bundle.banners.get(name);
  if (banner) return { inlined: true, bannerVersion: banner.version, evidence: `licence banner at byte ${banner.offset}: ${banner.path}: ${banner.note}` };
  const { entries, names, declared, methods, literals } = inspect(dir, readJson(join(dir, "package.json")));
  if (entries === 0) return { inlined: false, evidence: "no runtime entry (types or data only)" };
  const own = (list) => list.filter((n) => !shared.has(n));
  const tier = (label, list, minimum) => {
    const hits = list.filter((n) => bundle.tokens.has(n));
    const shown = hits.slice(0, 5).map((n) => `${n}@${offsetOf(bundle, n)}`).join(", ");
    const listed = list.slice(0, 8).join(", ");
    const text =
      hits.length > 0 ? `${hits.length} of ${list.length} ${label} found: ${shown}${hits.length < minimum ? ` (${minimum} needed)` : ""}`
        : `0 of ${list.length} ${label} found${list.length > 0 ? ` (${listed}${list.length > 8 ? ", ..." : ""})` : ""}`;
    return { text, decisive: hits.length >= minimum };
  };
  const tiers = [
    tier("exported identifiers", names, 1),
    tier("declared names", own(declared), 1),
    tier("method names", own(methods), 2),
  ];
  const literalHits = literals.filter((l) => bundle.text.includes(l));
  // One shared message (d3-path and d3-delaunay both throw "negative radius") is no evidence of either.
  if (literalHits.length >= 2) {
    const shown = literalHits.slice(0, 3).map((l) => `${q(l)}@${bundle.text.indexOf(l)}`).join(", ");
    tiers.push({ text: `${literalHits.length} of ${literals.length} string literals found: ${shown}`, decisive: true });
  } else {
    tiers.push({ text: `${literalHits.length} of ${literals.length} string literals found${literalHits.length > 0 ? " (2 needed)" : ""}`, decisive: false });
  }
  const decisive = tiers.filter((t) => t.decisive);
  if (decisive.length > 0) return { inlined: true, evidence: decisive.map((t) => t.text).join("; ") };
  const nothing = names.length + declared.length + methods.length + literals.length === 0;
  return { inlined: false, evidence: `no licence banner; ${tiers.map((t) => t.text).join("; ")}`, unverifiable: nothing };
}

const LICENCE_FILE = /^(licen[sc]e|copying)([.-][\w.-]*)?$/i;

function licenceFiles(dir) {
  return readdirSync(dir).filter((n) => LICENCE_FILE.test(n)).sort().map((name) => ({ name, text: unix(readFileSync(join(dir, name), "utf8")) }));
}

function detect(text) {
  if (/Permission is hereby granted, free of charge/.test(text) && /THE SOFTWARE IS PROVIDED/.test(text)) return "MIT";
  if (/unencumbered software released into the public domain/i.test(text)) return "Unlicense";
  if (/Apache License\s+Version 2\.0/.test(text)) return "Apache-2.0";
  if (/Permission to use, copy, modify, and\/or distribute this software for any\s+purpose with or without fee/.test(text)) return "ISC";
  return null;
}

/** The licence as the package states it, else as its licence file reads; `UNKNOWN` when neither. */
function resolveLicence(dir, json) {
  const field =
    typeof json.license === "string" ? json.license
      : json.license?.type ?? (Array.isArray(json.licenses) ? json.licenses.map((l) => l.type ?? l).join(" OR ") : null);
  if (field) return { licence: field, files: licenceFiles(dir) };
  const files = licenceFiles(dir);
  const detected = detect(files.map((f) => f.text).join("\n"));
  return detected ? { licence: detected, from: files[0].name, files } : { licence: "UNKNOWN", files };
}

/** The licences `deny.toml` allows, read from its `[licenses] allow` array. */
export function denyAllow(text) {
  const section = text.split(/^\[/m).find((s) => s.startsWith("licenses]")) ?? "";
  const list = /\ballow\s*=\s*\[([\s\S]*?)\]/.exec(section.replace(/#.*$/gm, ""));
  return [...(list?.[1] ?? "").matchAll(/"([^"]+)"/g)].map((m) => m[1]);
}

/** `{ok}` when the licence, or one side of an OR, is allowed; `option` names that side. */
export function admissible(licence, allow) {
  if (allow.includes(licence)) return { ok: true };
  const sides = licence.replace(/^\(|\)$/g, "").split(/\s+OR\s+/);
  const option = sides.length > 1 ? sides.find((s) => allow.includes(s)) : undefined;
  return option ? { ok: true, option } : { ok: false };
}

function indexModules(root, map = new Map()) {
  for (const entry of readdirSync(root, { withFileTypes: true }).sort(byName)) {
    if (!entry.isDirectory() || entry.name.startsWith(".")) continue;
    const dir = join(root, entry.name);
    if (entry.name.startsWith("@")) {
      indexModules(dir, map);
      continue;
    }
    if (!existsSync(join(dir, "package.json"))) continue;
    const json = readJson(join(dir, "package.json"));
    const key = `${json.name}@${json.version}`;
    if (!map.has(key)) map.set(key, dir);
    if (existsSync(join(dir, "node_modules"))) indexModules(join(dir, "node_modules"), map);
  }
  return map;
}

function assertOldEnough(published, now) {
  const age = (now.getTime() - Date.parse(published ?? "")) / 86_400_000;
  if (Number.isNaN(age)) throw new Refused(`the registry has no publish date for ${TINY}`);
  if (age < MIN_AGE_DAYS) throw new Refused(`${TINY} was published ${published}, less than ${MIN_AGE_DAYS} days ago`);
}

function npmTime(name) {
  const view = spawnSync("npm", ["view", name, "time", "--json"], { encoding: "utf8", maxBuffer: 1 << 26 });
  if (view.status !== 0) throw new Error(`npm view ${name} time failed: ${view.stderr}`);
  return Promise.resolve(JSON.parse(view.stdout));
}

/** Candidates: the production tree of mermaid, as `oracle/deps.mjs` prints it. */
function depsCandidates(project) {
  const run = spawnSync("node", [join(project, "deps.mjs")], { cwd: project, encoding: "utf8", maxBuffer: 1 << 26 });
  if (run.status !== 0) throw new Error(`deps.mjs failed: ${run.stderr}`);
  return Object.keys(JSON.parse(run.stdout).packages).map((key) => ({ name: key.slice(0, key.lastIndexOf("@")), version: key.slice(key.lastIndexOf("@") + 1) }));
}

const TAIL_TABLES = /^\[\[(?:advisory_waiver|manual_evidence|absence_evidence)\]\]/m;

// The hand-written tables of one kind in an earlier record: `key = "string"` lines, values as JSON strings.
function handTables(old, kind) {
  const tables = [];
  for (const line of old.slice(Math.max(old.search(TAIL_TABLES), 0)).split("\n")) {
    const header = /^\[\[([\w-]+)\]\]\s*$/.exec(line);
    const pair = /^([\w-]+)\s*=\s*(".*")\s*$/.exec(line);
    if (header) tables.push({ table: header[1] });
    else if (pair && tables.length > 0) tables[tables.length - 1][pair[1]] = JSON.parse(pair[2]);
  }
  return tables.filter((t) => t.table === kind);
}

/** Every `[[advisory_waiver]]` reason must name FORBID_TAGS and none may say the sanitise calls pass no options (C-3509 item 4). */
export function waiverProblems(text) {
  return handTables(text, "advisory_waiver").flatMap((w) => [
    ...(/pass no options/.test(w.reason ?? "") ? [`advisory waiver ${w.id}: the reason says the sanitise calls "pass no options"`] : []),
    ...(/FORBID_TAGS/.test(w.reason ?? "") ? [] : [`advisory waiver ${w.id}: the reason does not name FORBID_TAGS`]),
  ]);
}

/**
 * The reads of SAFE_FOR_TEMPLATES in a bundle: `reads` are DOMPurify's own (`cfg.SAFE_FOR_TEMPLATES||false`, minified
 * or not); `others` are the byte offsets of every other occurrence (an option passed in, a bare key, an assignment).
 */
export function scanSafeForTemplates(text) {
  let reads = 0;
  const others = [];
  for (const m of text.matchAll(new RegExp(SAFE, "g"))) {
    const own = /[\w$]\.$/.test(text.slice(Math.max(0, m.index - 2), m.index)) && new RegExp(`^${SAFE}\\s*\\|\\|\\s*(?:!1|false)(?![\\w$])`).test(text.slice(m.index, m.index + 60));
    if (own) reads += 1;
    else others.push(m.index);
  }
  return { reads, others };
}

/** The top-level keys `mermaid.mermaidAPI.getConfig()` reports before `initialize`, read in a fresh node process. */
export function reportedConfigKeys(project) {
  const code = "const m = await import('mermaid'); process.stdout.write(JSON.stringify(Object.keys(m.default.mermaidAPI.getConfig())));";
  const run = spawnSync(process.execPath, ["--input-type=module", "-e", code], { cwd: project, encoding: "utf8", maxBuffer: 1 << 24 });
  if (run.status !== 0) throw new Error(`reading mermaid's configuration keys failed: ${run.stderr}`);
  return JSON.parse(run.stdout);
}

// The .js, .mjs and .cjs files of a package, without its nested node_modules.
function packageSources(dir) {
  return readdirSync(dir, { withFileTypes: true }).sort(byName).flatMap((e) => {
    const path = join(dir, e.name);
    if (e.isDirectory()) return e.name === "node_modules" ? [] : packageSources(path);
    return /\.(m?js|cjs)$/.test(e.name) ? [path] : [];
  });
}

/**
 * Copies the bundle, writes its record and licence texts under `out`. Writes nothing when it refuses
 * (Refused) or when an inlined package has no allowed licence (Blocked).
 */
export async function vendor({ project, modules, out, deny, now = new Date(), timeOf = npmTime, candidates = depsCandidates(project), configKeys = reportedConfigKeys(project), regenerateKeys = false }) {
  const pin = readJson(join(project, "package.json")).dependencies?.[TINY];
  const tinyDir = join(modules, TINY);
  const tiny = readJson(join(tinyDir, "package.json"));
  if (tiny.version !== pin) throw new Error(`${TINY} ${tiny.version} is installed, the oracle pins ${pin}`);
  const published = (await timeOf(TINY))[tiny.version];
  assertOldEnough(published, now);
  const integrity = readJson(join(project, "package-lock.json")).packages?.[`node_modules/${TINY}`]?.integrity;
  if (!integrity) throw new Error(`package-lock.json has no integrity for ${TINY}`);

  const bytes = readFileSync(join(tinyDir, "dist", "mermaid.tiny.js"));
  const bundle = loadBundle(bytes);
  const allow = denyAllow(readFileSync(deny, "utf8"));
  const index = indexModules(modules);
  const blockers = [];
  const packages = [];
  const sorted = [...candidates].sort((a, b) => byName(a, b) || (a.version < b.version ? -1 : 1));
  // Hand-recorded evidence: it counts only while its needle is in the bundle and its package is a candidate.
  const recordPath = join(out, "vendor", "VENDOR.toml");
  const old = existsSync(recordPath) ? readFileSync(recordPath, "utf8") : "";
  const manual = new Map();
  for (const { name, version, needle, reason } of handTables(old, "manual_evidence")) {
    const who = `manual evidence for ${name}@${version}`;
    if (!name || !version || !needle || !reason) throw new Refused(`${who}: name, version, needle and reason are all required`);
    if (!sorted.some((c) => c.name === name && c.version === version)) throw new Refused(`${who}: not a candidate of the production tree`);
    const at = bundle.text.indexOf(needle);
    if (at < 0) throw new Refused(`${who}: the needle ${q(needle)} is not in the bundle`);
    manual.set(`${name}@${version}`, `manual evidence: needle ${q(needle)} at byte ${at}: ${reason}`);
  }
  const absence = new Map();
  for (const { name, version, needle, reason } of handTables(old, "absence_evidence")) {
    const who = `absence evidence for ${name}@${version}`;
    if (!name || !version || !needle || !reason) throw new Refused(`${who}: name, version, needle and reason are all required`);
    if (!sorted.some((c) => c.name === name && c.version === version)) throw new Refused(`${who}: not a candidate of the production tree`);
    (absence.get(`${name}@${version}`) ?? absence.set(`${name}@${version}`, []).get(`${name}@${version}`)).push(needle);
  }
  // The key record: Mermaid's reported keys plus the named extras; a different list needs a reviewed regeneration.
  const keys = [...new Set([...configKeys, ...NAMED_KEYS])].sort();
  const recordedKeys = /^config_keys = \[([\s\S]*?)\n\]/m.exec(old);
  if (recordedKeys && !regenerateKeys) {
    const before = [...recordedKeys[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    const added = keys.filter((k) => !before.includes(k));
    const removed = before.filter((k) => !keys.includes(k));
    if (added.length + removed.length > 0) {
      throw new Refused(`config_keys differ from the record (added: ${added.join(", ") || "none"}; removed: ${removed.join(", ") || "none"}); review the change, then run with --regenerate-keys`);
    }
  }
  const scan = scanSafeForTemplates(bundle.text);
  // Declared and method names that two different packages declare are no evidence of either.
  const owners = new Map();
  for (const { name, version } of sorted) {
    const dir = index.get(`${name}@${version}`);
    if (!dir || name === "mermaid") continue;
    const { declared, methods } = inspect(dir, readJson(join(dir, "package.json")));
    for (const n of [...declared, ...methods]) (owners.get(n) ?? owners.set(n, new Set()).get(n)).add(name);
  }
  const shared = new Set([...owners].filter(([, who]) => who.size > 1).map(([n]) => n));
  for (const { name, version } of sorted) {
    const dir = index.get(`${name}@${version}`);
    if (!dir) throw new Error(`${name}@${version} is not installed under ${modules}`);
    const resolved = resolveLicence(dir, readJson(join(dir, "package.json")));
    let verdict;
    if (name === "mermaid") {
      if (version !== tiny.version) throw new Error(`${TINY} ${tiny.version} is not the build of mermaid ${version}`);
      verdict = { inlined: true, evidence: `the bundle is the tiny build of mermaid ${version}` };
    } else {
      verdict = judge({ bundle, name, dir, shared });
      if (!verdict.inlined && manual.has(`${name}@${version}`)) verdict = { inlined: true, evidence: manual.get(`${name}@${version}`) };
    }
    const verdictOnLicence = resolved.licence === "UNKNOWN" ? { ok: false } : admissible(resolved.licence, allow);
    if (verdict.inlined && resolved.licence === "UNKNOWN") blockers.push(`${name}@${version} is inlined and has no readable licence`);
    else if (verdict.inlined && !verdictOnLicence.ok) blockers.push(`${name}@${version} is inlined under ${resolved.licence}, which deny.toml does not allow`);
    else if (verdict.unverifiable && !verdictOnLicence.ok) blockers.push(`${name}@${version} (${resolved.licence}) has no identifiers or literals to search for, so its absence from the bundle is not shown`);
    // A package deny.toml does not admit must be shown absent by a reviewed needle the package holds and the bundle does not.
    if (!verdict.inlined && !verdictOnLicence.ok) {
      const needles = absence.get(`${name}@${version}`) ?? [];
      // The bundle is built from a package's ESM source, so only an `esm/` file or the `module` entry can show a needle absent from it.
      const moduleField = readJson(join(dir, "package.json")).module;
      const moduleEntry = typeof moduleField === "string" ? resolve(dir, moduleField) : null;
      const files = packageSources(dir).map((f) => ({ text: readFileSync(f, "latin1"), esm: resolve(f) === moduleEntry || resolve(f).startsWith(join(resolve(dir), "esm") + sep) }));
      if (needles.length === 0) blockers.push(`${name}@${version} (${resolved.licence}) is not admitted by deny.toml and has no absence evidence`);
      const shown = [];
      // A package with no ESM source (a CJS-only one) is built from whatever it has, so every file counts for it.
      const hasEsm = files.some((f) => f.esm);
      const kind = hasEsm ? "ESM file" : "file";
      for (const needle of needles) {
        const held = files.filter((f) => f.text.includes(needle));
        const counted = hasEsm ? held.filter((f) => f.esm).length : held.length;
        if (bundle.text.includes(needle)) blockers.push(`${name}@${version}: the absence needle ${q(needle)} is in the bundle`);
        else if (held.length === 0) blockers.push(`${name}@${version}: the absence needle ${q(needle)} is not in the package, so it shows nothing`);
        else if (counted === 0) blockers.push(`${name}@${version}: the absence needle ${q(needle)} is not in an ESM file of the package (only a UMD or CJS build holds it), so it shows nothing`);
        else shown.push(`absence evidence: needle ${q(needle)} is not in the bundle and is in ${counted} ${kind}${counted === 1 ? "" : "s"} of the package`);
      }
      if (shown.length > 0) verdict = { ...verdict, evidence: `${verdict.evidence}; ${shown.join("; ")}` };
    }
    packages.push({ name, version, ...resolved, option: verdictOnLicence.option, ...verdict });
  }
  for (const at of scan.others) blockers.push(`the bundle names ${SAFE} outside DOMPurify's own read at byte ${at}`);
  if (blockers.length > 0) throw new Blocked(blockers);

  const hash = (algorithm) => createHash(algorithm).update(bytes).digest("hex");
  const header = [
    "# Generated by scripts/frame-vendor.mjs from the oracle install. Edit only [[manual_evidence]], [[absence_evidence]] and [[advisory_waiver]] tables.",
    `name = ${q(TINY)}`,
    `version = ${q(tiny.version)}`,
    `published = ${q(published)}`,
    `integrity = ${q(integrity)}`,
    `sha256 = ${q(hash("sha256"))}`,
    `sha384 = ${q(hash("sha384"))}`,
    `size = ${bytes.length}`,
    `file = "dist/mermaid.tiny.js"`,
    `config_keys = [\n${keys.map((k) => `  ${q(k)},`).join("\n")}\n]`,
    `safe_for_templates_reads = ${scan.reads}`,
  ].join("\n");
  const entries = packages.map((p) =>
    [
      "[[package]]",
      `name = ${q(p.name)}`,
      `version = ${q(p.version)}`,
      ...(p.bannerVersion && p.bannerVersion !== p.version ? [`bundled_version = ${q(p.bannerVersion)}`] : []),
      `licence = ${q(p.licence)}`,
      ...(p.from ? [`licence_from = ${q(p.from)}`] : []),
      ...(p.option ? [`option = ${q(p.option)}`] : []),
      `inlined = ${p.inlined}`,
      `evidence = ${q(p.evidence)}`,
    ].join("\n"),
  );
  const tailAt = old.search(TAIL_TABLES);
  const waivers = tailAt >= 0 ? `\n${old.slice(tailAt)}` : "";
  const record = `${header}\n\n${entries.join("\n\n")}\n${waivers}`;

  const section = (title, files) => `## ${title}\n\n${files.length > 0 ? files.map((f) => (files.length > 1 ? `### ${f.name}\n\n` : "") + f.text).join("\n\n") : "No licence file ships with this package."}\n`;
  const inlined = packages.filter((p) => p.inlined && p.name !== "mermaid");
  const mermaid = packages.find((p) => p.name === "mermaid");
  const licences = [
    `# Licences of the vendored Mermaid bundle\n\n\`dist/mermaid.js\` is \`dist/mermaid.tiny.js\` of ${TINY} ${tiny.version}, unmodified. Below are Mermaid's licence, the licence of every package the bundle holds (VENDOR.toml lists the evidence for each) and the licence banners the bundle itself carries.\n`,
    ...(mermaid ? [section(`mermaid ${mermaid.version} (${mermaid.licence})`, mermaid.files)] : []),
    ...inlined.map((p) => section(`${p.name} ${p.version} (${p.licence}${p.option ? `, used under ${p.option}` : ""})`, p.files)),
    ...(bundle.banner ? [`## Licence banners kept in the bundle\n\n\`\`\`text\n${bundle.banner}\n\`\`\`\n`] : []),
  ].join("\n");

  mkdirSync(join(out, "dist"), { recursive: true });
  mkdirSync(join(out, "vendor"), { recursive: true });
  writeFileSync(join(out, "dist", "mermaid.js"), bytes);
  writeFileSync(recordPath, record);
  writeFileSync(join(out, "vendor", "LICENSES.md"), licences);
  return { version: tiny.version, inlined: packages.filter((p) => p.inlined).length, notInlined: packages.filter((p) => !p.inlined).length };
}

async function main(argv) {
  const here = dirname(fileURLToPath(import.meta.url));
  const flag = (name, fallback) => {
    const at = argv.indexOf(name);
    return at >= 0 && argv[at + 1] ? resolve(argv[at + 1]) : fallback;
  };
  const project = flag("--project", join(here, "..", "oracle"));
  try {
    const done = await vendor({
      project,
      modules: flag("--modules", join(project, "node_modules")),
      out: flag("--out", join(here, "..", "frame")),
      deny: flag("--deny", join(here, "..", "..", "..", "deny.toml")),
      regenerateKeys: argv.includes("--regenerate-keys"),
    });
    process.stdout.write(`vendored ${TINY} ${done.version}: ${done.inlined} inlined, ${done.notInlined} not inlined\n`);
  } catch (error) {
    process.stderr.write(`${error instanceof Error ? error.message : String(error)}\n`);
    process.exitCode = error instanceof Blocked ? 3 : error instanceof Refused ? 1 : 2;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) await main(process.argv.slice(2));
