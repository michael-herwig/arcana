// Production dependency tree of mermaid with each package's licence field.
// Usage: node deps.mjs. Prints sorted JSON {count, packages: {"name@version": {license, requires}}}.
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { stable } from './stable.mjs';

const root = dirname(fileURLToPath(import.meta.url));

// npm ls exits non-zero for tree problems but still prints the tree; read stdout either way.
const ls = spawnSync('npm', ['ls', '--omit=dev', '--all', '--json'], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 26 });
const top = JSON.parse(ls.stdout).dependencies?.mermaid;
if (!top) throw new Error('mermaid is missing from `npm ls --omit=dev --all --json`');

// Installed package.json of `name`, found the way Node resolves it: nearest node_modules up from `from`.
function manifest(name, from) {
  for (let dir = from; ; dir = dirname(dir)) {
    const p = join(dir, 'node_modules', name, 'package.json');
    if (existsSync(p)) return { path: dirname(p), json: JSON.parse(readFileSync(p, 'utf8')) };
    if (dirname(dir) === dir) throw new Error(`${name} not installed under ${from}`);
  }
}

// License as written: an SPDX string, a legacy {type} object, or a legacy `licenses` array; null when absent.
const licence = (j) =>
  typeof j.license === 'string' ? j.license
    : j.license?.type ?? (Array.isArray(j.licenses) ? j.licenses.map((l) => l.type ?? l).join(' OR ') : null);

const packages = {};
function walk(name, node, from) {
  const m = manifest(name, from);
  const key = `${name}@${node.version ?? m.json.version}`;
  const deps = Object.entries(node.dependencies ?? {});
  packages[key] ??= { license: licence(m.json) ?? null, requires: [] };
  for (const [child, sub] of deps) {
    const childKey = walk(child, sub, m.path);
    if (!packages[key].requires.includes(childKey)) packages[key].requires.push(childKey);
  }
  packages[key].requires.sort();
  return key;
}
walk('mermaid', top, root);

const sorted = Object.fromEntries(Object.keys(packages).sort().map((k) => [k, packages[k]]));
process.stdout.write(stable({ count: Object.keys(sorted).length, packages: sorted }));
