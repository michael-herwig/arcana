// Mermaid model export. Usage: node model.mjs [--list FILE] [PATH.mmd ...]
// Prints sorted JSON, one row per source: node ids and labels, edge endpoints and labels, both counts;
// class and ER nodes also carry `rows`, their member and attribute count.
// Runs in-process (parse.mjs owns the per-source timeout); db accessors are Mermaid's @internal API.
import { readFileSync } from 'node:fs';
import { mermaid } from './env.mjs';
import { stable } from './stable.mjs';

const values = (v) => (v instanceof Map ? [...v.values()] : Object.values(v ?? {}));
const text = (v) => (v == null ? '' : String(v));
const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

function extract({ type, db }) {
  let nodes;
  let edges;
  if (/^flowchart/.test(type)) {
    nodes = values(db.getVertices()).map((v) => ({ id: v.id, label: text(v.text ?? v.id) }));
    edges = db.getEdges().map((e) => ({ from: e.start, to: e.end, label: text(e.text) }));
  } else if (/^sequence/.test(type)) {
    nodes = values(db.getActors()).map((a) => ({ id: a.name, label: text(a.description ?? a.name) }));
    // Control blocks (alt, loop, autonumber) are messages without both endpoints.
    edges = db.getMessages().filter((m) => m.from && m.to).map((m) => ({ from: m.from, to: m.to, label: text(m.message) }));
  } else if (/^state/.test(type)) {
    nodes = values(db.getStates()).map((s) => ({ id: s.id, label: text(s.descriptions?.[0] ?? s.id) }));
    edges = db.getRelations().map((r) => ({ from: r.id1, to: r.id2, label: text(r.relationTitle) }));
  } else if (/^class/.test(type)) {
    nodes = values(db.getClasses()).map((c) => ({ id: c.id, label: text(c.label ?? c.id), rows: c.members.length + c.methods.length }));
    edges = db.getRelations().map((r) => ({ from: r.id1, to: r.id2, label: text(r.title) }));
  } else if (/^er/.test(type)) {
    const entities = values(db.getEntities());
    const name = new Map(entities.map((e) => [e.id, e.placementId ?? e.label]));
    nodes = entities.map((e) => ({ id: name.get(e.id), label: text(e.alias || e.label), rows: e.attributes.length }));
    // An end naming a subgraph is no entity and keeps its name.
    const end = (id) => name.get(id) ?? id;
    edges = db.getRelationships().map((r) => ({ from: end(r.entityA), to: end(r.entityB), label: text(r.roleA) }));
  } else {
    throw new Error(`no model accessors for diagram type ${type}`);
  }
  nodes.sort((a, b) => cmp(a.id, b.id) || cmp(a.label, b.label));
  edges.sort((a, b) => cmp(a.from, b.from) || cmp(a.to, b.to) || cmp(a.label, b.label));
  return { nodes, edges, node_count: nodes.length, edge_count: edges.length };
}

async function row(path) {
  try {
    const diagram = await mermaid.mermaidAPI.getDiagramFromText(readFileSync(path, 'utf8'));
    return { path, accepted: true, diagramType: diagram.type, ...extract(diagram) };
  } catch (e) {
    return { path, accepted: false, error: String(e?.message ?? e).split('\n')[0] };
  }
}

const args = process.argv.slice(2);
const paths = [];
for (let i = 0; i < args.length; i++) {
  if (args[i] === '--list') paths.push(...readFileSync(args[++i], 'utf8').split('\n').map((l) => l.trim()).filter(Boolean));
  else paths.push(args[i]);
}
const rows = [];
for (const p of paths) rows.push(await row(p));
process.stdout.write(stable(rows), () => process.exit(0));
