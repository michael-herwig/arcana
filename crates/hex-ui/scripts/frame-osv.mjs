#!/usr/bin/env node
// Asks OSV about the vendored Mermaid bundle: one querybatch over mermaid, @mermaid-js/tiny and every
// inlined package of frame/vendor/VENDOR.toml, at the recorded versions. Only names and versions leave
// the machine. Usage: node scripts/frame-osv.mjs [--record FILE]
// Exit 0 no advisory (or every one waived), 1 an advisory without a waiver, 2 the answer is unusable.
// A waiver is an [[advisory_waiver]] table with an `id`, the `package` it applies to and a non-empty
// `reason` (the advisory does not reach an option Mermaid uses).
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const OSV = "https://api.osv.dev/v1/querybatch";
const DEADLINE_MS = 30_000;
const MAX_PAGES = 10;

/**
 * The tables of VENDOR.toml: top-level keys, then `[[name]]` arrays of tables; values are JSON scalars,
 * or a `key = [` array of one scalar per line, each with a trailing comma, closed by `]` (frame-vendor.mjs's `config_keys`).
 */
export function parseRecord(text) {
  const parsed = { top: {} };
  let table = parsed.top;
  let array = null; // the open multi-line array: { values, at, key }
  for (const [number, raw] of text.split("\n").entries()) {
    const line = raw.trim();
    if (array) {
      if (line === "]") array = null;
      else if (line !== "") array.values.push(scalar(line.replace(/,$/, ""), array.at, array.key));
      continue;
    }
    if (line === "" || line.startsWith("#")) continue;
    const header = /^\[\[([\w-]+)\]\]$/.exec(line);
    if (header) {
      table = {};
      (parsed[header[1]] ??= []).push(table);
      continue;
    }
    const pair = /^([\w-]+)\s*=\s*(.+)$/.exec(line);
    if (!pair) throw new Error(`VENDOR.toml line ${number + 1}: not a key = value line`);
    if (pair[2] === "[") {
      array = { values: [], at: number + 1, key: pair[1] };
      table[pair[1]] = array.values;
      continue;
    }
    table[pair[1]] = scalar(pair[2], number + 1, pair[1]);
  }
  if (array) throw new Error(`VENDOR.toml line ${array.at}: ${array.key} has no closing ]`);
  return parsed;
}

function scalar(text, at, key) {
  try {
    return JSON.parse(text);
  } catch {
    throw new Error(`VENDOR.toml line ${at}: ${key} is not a string, number or boolean`);
  }
}

async function post(fetchImpl, queries) {
  const response = await fetchImpl(OSV, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ queries }),
    signal: AbortSignal.timeout(DEADLINE_MS),
  });
  if (!response.ok) throw new Error(`OSV answered ${response.status}`);
  const { results } = await response.json();
  if (!Array.isArray(results) || results.length !== queries.length) throw new Error(`OSV answered ${results?.length ?? "no"} results for ${queries.length} queries`);
  return results;
}

/** `{ code, out, err }`: the exit code and the lines for stdout and stderr. */
export async function check({ record, fetchImpl = fetch }) {
  const out = [];
  const err = [];
  try {
    const { top, package: packages = [], advisory_waiver: waivers = [] } = parseRecord(record);
    const wanted = [
      { name: "mermaid", version: top.version },
      { name: top.name, version: top.version },
      // `bundled_version`: the version the bundle's own banner names, when it differs from the resolved one.
      ...packages
        .filter((p) => p.inlined === true && p.name !== "mermaid")
        .flatMap(({ name, version, bundled_version: bundled }) => [{ name, version }, ...(bundled && bundled !== version ? [{ name, version: bundled }] : [])]),
    ];
    const queries = wanted.map(({ name, version }) => ({ package: { name, ecosystem: "npm" }, version }));
    const found = wanted.map(() => []);
    let pending = queries.map((query, at) => ({ at, query }));
    for (let page = 0; pending.length > 0; page++) {
      if (page === MAX_PAGES) throw new Error(`OSV still has pages after ${MAX_PAGES} requests`);
      const results = await post(fetchImpl, pending.map((p) => p.query));
      pending = pending.flatMap(({ at }, i) => {
        found[at].push(...(results[i].vulns ?? []).map((v) => v.id));
        return results[i].next_page_token ? [{ at, query: { ...queries[at], page_token: results[i].next_page_token } }] : [];
      });
    }
    // Keyed by advisory id and package name; the recorded `version` is a note, so a bump needs no new waiver.
    const waived = new Map(
      waivers.filter((w) => typeof w.reason === "string" && w.reason.trim() !== "" && typeof w.package === "string" && w.package !== "").map((w) => [`${w.package}\n${w.id}`, w.reason]),
    );
    let open = 0;
    wanted.forEach(({ name, version }, at) => {
      for (const id of found[at]) {
        if (waived.has(`${name}\n${id}`)) out.push(`waived: ${name}@${version}: ${id} (${waived.get(`${name}\n${id}`)})`);
        else {
          out.push(`${name}@${version}: ${id} https://osv.dev/${id}`);
          open++;
        }
      }
    });
    out.push(`${wanted.length} packages queried, ${open} advisories without a waiver`);
    return { code: open > 0 ? 1 : 0, out, err };
  } catch (error) {
    err.push(error instanceof Error ? `${error.message}${error.cause ? ` (${String(error.cause)})` : ""}` : String(error));
    return { code: 2, out, err };
  }
}

async function main(argv) {
  const at = argv.indexOf("--record");
  const path = at >= 0 && argv[at + 1] ? resolve(argv[at + 1]) : join(dirname(fileURLToPath(import.meta.url)), "..", "frame", "vendor", "VENDOR.toml");
  const { code, out, err } = await check({ record: readFileSync(path, "utf8") });
  if (out.length > 0) process.stdout.write(`${out.join("\n")}\n`);
  if (err.length > 0) process.stderr.write(`${err.join("\n")}\n`);
  process.exitCode = code;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) await main(process.argv.slice(2));
