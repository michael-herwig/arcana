// Model and dependency-tree tests: run with `node --test <abs path>/model.test.mjs`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const note = resolve(here, '../../hex/tests/fixtures/diagrams/note');
const node = (script, ...args) => execFileSync('node', [join(here, script), ...args], { encoding: 'utf8', timeout: 120_000 });
const model = (...paths) => JSON.parse(node('model.mjs', ...paths));

// Flowchart accessors: getVertices, getEdges.
test('flowchart model: ids, labels, endpoints, counts', () => {
  const [m] = model(join(note, 'flowchart-01.mmd'));
  assert.equal(m.accepted, true);
  assert.deepEqual(m.nodes, [
    { id: 'A', label: 'Agent resumes' },
    { id: 'G', label: 'Signed?' },
    { id: 'Q', label: 'Decision card' },
  ]);
  assert.deepEqual(m.edges, [
    { from: 'G', to: 'A', label: 'yes' },
    { from: 'G', to: 'Q', label: 'no' },
    { from: 'Q', to: 'G', label: 'answer' },
  ]);
  assert.equal(m.node_count, 3);
  assert.equal(m.edge_count, 3);
});

// Sequence accessors: getActors, getMessages (alt/else/end are not edges).
test('sequence model: actors and messages, control blocks excluded', () => {
  const [m] = model(join(note, 'sequence-01.mmd'));
  assert.deepEqual(m.nodes, [
    { id: 'B', label: 'Browser' },
    { id: 'G', label: 'Gate' },
  ]);
  assert.equal(m.node_count, 2);
  assert.equal(m.edge_count, 5);
  assert.deepEqual(m.edges.map((e) => `${e.from}>${e.to}:${e.label}`), [
    'B>G:GET /pair?code',
    'B>G:POST /answer',
    'G>B:204',
    'G>B:403',
    'G>B:Set-Cookie',
  ]);
});

// ER accessors: getEntities, getRelationships (endpoints map back from generated ids to names).
test('er model: entities and relationships by entity name', () => {
  const [m] = model(join(note, 'er-01.mmd'));
  assert.deepEqual(m.nodes.map((n) => n.id), ['COMMENT', 'RECORD', 'THREAD']);
  assert.deepEqual(m.edges, [
    { from: 'RECORD', to: 'THREAD', label: 'has' },
    { from: 'THREAD', to: 'COMMENT', label: 'holds' },
  ]);
  assert.equal(m.node_count, 3);
  assert.equal(m.edge_count, 2);
});

test('state and class models: states and relations, classes and relations', () => {
  const [s, c] = model(join(note, 'state-01.mmd'), join(note, 'class-01.mmd'));
  assert.deepEqual(s.nodes.map((n) => n.id), ['active', 'done', 'failed', 'pending', 'root_end', 'root_start']);
  assert.equal(s.edge_count, 6);
  assert.deepEqual(c.nodes.map((n) => n.id), ['Block', 'Decision', 'Record']);
  assert.deepEqual(c.edges.map((e) => `${e.from}>${e.to}`), ['Block>Decision', 'Record>Block']);
});

test('a rejected source yields accepted:false and no model; output is sorted-key JSON', () => {
  const dir = mkdtempSync(join(tmpdir(), 'model-'));
  const bad = join(dir, 'bad.mmd');
  writeFileSync(bad, 'flowchart LR\n  A --> \n  B -->> ((\n');
  const out = node('model.mjs', bad);
  const [m] = JSON.parse(out);
  assert.equal(m.accepted, false);
  assert.equal(typeof m.error, 'string');
  assert.equal('nodes' in m, false);
  assert.deepEqual(Object.keys(m), [...Object.keys(m)].sort());
});

test('deps: production tree of mermaid, sorted, licence field or null', () => {
  const d = JSON.parse(node('deps.mjs'));
  const names = Object.keys(d.packages);
  assert.deepEqual(names, [...names].sort());
  assert.equal(d.count, names.length);
  assert.ok(d.packages['mermaid@12.4.1']);
  assert.ok(names.some((n) => n.startsWith('dompurify@')));
  assert.ok(!names.some((n) => n.startsWith('jsdom@')), 'jsdom is not part of mermaid\'s tree');
  assert.match(d.packages[names.find((n) => n.startsWith('dayjs@'))].license, /MIT/);
  for (const p of Object.values(d.packages)) {
    assert.ok(p.license === null || typeof p.license === 'string');
    assert.deepEqual(p.requires, [...p.requires].sort());
  }
});
