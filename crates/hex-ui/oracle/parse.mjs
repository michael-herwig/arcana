// Mermaid parse oracle. Usage: node parse.mjs [--list FILE] [--timeout MS] [--jobs N] [PATH.mmd ...]
// Prints a JSON array, one row per source, in argument order. Each source parses in its own child
// process, so a hang or crash in one source costs that row only.
import { execFile } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const self = fileURLToPath(import.meta.url);
const CLEAN = new Set(['', 'default', 'human', 'agent', 'clickable', 'statediagram-state']);

const toList = (v) => (Array.isArray(v) ? v : typeof v === 'string' ? v.split(/\s+/) : []);
const values = (v) => (v instanceof Map ? [...v.values()] : Object.values(v ?? {}));

// Model-derived flags. Per-family accessors are Mermaid's @internal db API (frame spike note).
function flags(diagram) {
  const { type, db } = diagram;
  let nodes = [];
  let edges = [];
  let classDefs = 0;
  if (/^flowchart/.test(type)) {
    nodes = values(db.getVertices());
    edges = db.getEdges();
    classDefs = values(db.getClasses()).length;
  } else if (/^state/.test(type)) {
    nodes = values(db.getStates());
    classDefs = values(db.getClasses()).length;
  } else if (/^class/.test(type)) {
    nodes = values(db.getClasses());
    classDefs = values(db.styleClasses).length;
  } else if (/^er/.test(type)) {
    nodes = values(db.getEntities());
    classDefs = values(db.getClasses()).length;
  } else if (/^sequence/.test(type)) {
    nodes = values(db.getActors());
  }
  const classesOf = (n) => [...toList(n.classes), ...toList(n.cssClasses)];
  const hasStyle = (n) => (n.styles?.length ?? 0) + (n.cssStyles?.length ?? 0) > 0;
  return {
    has_link: nodes.some((n) => Boolean(n.link) || Object.keys(n.links ?? {}).length > 0),
    has_click: nodes.some((n) => n.haveCallback || n.callback || classesOf(n).includes('clickable')),
    has_style: nodes.some(hasStyle) || edges.some((e) => (e.style?.length ?? 0) > 0),
    has_classdef: classDefs > 0,
    has_class_assignment: nodes.some((n) => classesOf(n).some((c) => !CLEAN.has(c))),
  };
}

async function child(path) {
  const { mermaid } = await import('./env.mjs');
  const src = readFileSync(path, 'utf8');
  const row = { path, accepted: false, error: null, diagramType: null, has_config: false };
  try {
    const parsed = await mermaid.parse(src);
    const diagram = await mermaid.mermaidAPI.getDiagramFromText(src);
    Object.assign(row, {
      accepted: true,
      diagramType: parsed.diagramType,
      has_config: Object.keys(parsed.config ?? {}).length > 0,
      ...flags(diagram),
    });
  } catch (e) {
    row.error = String(e?.message ?? e).split('\n')[0] || String(e);
  }
  return row;
}

function spawnChild(path, timeout) {
  return new Promise((done) => {
    execFile('node', [self, '--child', path], { timeout, maxBuffer: 1 << 24 }, (err, stdout) => {
      try {
        done(JSON.parse(stdout));
      } catch {
        const why = err?.killed ? `timeout after ${timeout} ms` : `child failed: ${err?.message ?? 'no output'}`;
        done({ path, accepted: false, error: why, diagramType: null, has_config: false });
      }
    });
  });
}

const args = process.argv.slice(2);
if (args[0] === '--child') {
  // Mermaid keeps timers alive after parsing; exit once the row is written.
  process.stdout.write(JSON.stringify(await child(args[1])), () => process.exit(0));
} else {
  const paths = [];
  let timeout = 30_000;
  let jobs = 4;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--list') paths.push(...readFileSync(args[++i], 'utf8').split('\n').map((l) => l.trim()).filter(Boolean));
    else if (args[i] === '--timeout') timeout = Number(args[++i]);
    else if (args[i] === '--jobs') jobs = Number(args[++i]);
    else paths.push(args[i]);
  }
  const rows = new Array(paths.length);
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(jobs, paths.length) }, async () => {
      while (next < paths.length) {
        const i = next++;
        rows[i] = await spawnChild(paths[i], timeout);
      }
    }),
  );
  process.stdout.write(`${JSON.stringify(rows, null, 2)}\n`);
}
