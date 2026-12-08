// At-cap fixtures: run with `node --test <abs path>/at-cap.test.mjs`.
// Each fixture is the largest source preflight accepts for its family: the caps of adr_0035 C-3513 (as
// amended by C-3585) and C-3514 (as replaced by C-3588 and C-3589), with nodes x edges at most 20,000.
// Slack allowed: none. The cap a fixture names must be hit exactly; every other cap must not be exceeded.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const dir = resolve(here, '../../hex/tests/fixtures/t11/at-cap');

const CAPS = { bytes: 16 * 1024, lines: 300, lineBytes: 2048, tokens: 4096, nesting: 8, labelLineBytes: 200, nodes: 100, edges: 200, cost: 20_000, participants: 20, messages: 150, members: 50 };

// `bound` strings must appear in the file's `%% at-cap` line; `reach` are counts that must equal their cap.
const FILES = {
  flowchart: { type: 'flowchart', reach: { nodes: 100, edges: 200 }, bound: ['nodes 100', 'edges 200', '20000'] },
  sequence: { type: 'sequence', reach: { participants: 20, messages: 150 }, bound: ['participants 20', 'messages 150'] },
  state: { type: 'stateDiagram', reach: { nodes: 100, edges: 200 }, bound: ['nodes 100', 'edges 200', '20000'] },
  class: { type: 'classDiagram', reach: { nodes: 100, edges: 200, members: 50 }, bound: ['nodes 100', 'edges 200', 'members 50', '20000'] },
  er: { type: 'erDiagram', reach: { nodes: 100, edges: 200, members: 50 }, bound: ['nodes 100', 'edges 200', 'members 50', '20000'] },
};
const path = (family) => join(dir, `${family}.mmd`);
const run = (script, ...args) => JSON.parse(execFileSync('node', [join(here, script), ...args], { encoding: 'utf8', timeout: 300_000 }));

const tokens = (src) => src.split(/[\s\p{P}\p{S}]+/u).filter(Boolean).length;
// Upper bound on any reading of "runs split at whitespace and punctuation": each punctuation mark its own token.
const tokensUpper = (src) => (src.match(/[\p{L}\p{N}_]+|[^\s\p{L}\p{N}_]/gu) ?? []).length;

function nesting(src) {
  let depth = 0;
  let max = 0;
  for (const ch of src) {
    if ('[({'.includes(ch)) max = Math.max(max, ++depth);
    else if (']})'.includes(ch)) depth = Math.max(0, depth - 1);
  }
  return max;
}

// Largest `{ ... }` body, in lines, among class and entity blocks.
function members(src) {
  let best = 0;
  let open = -1;
  src.split('\n').forEach((line, i) => {
    if (/\{\s*$/.test(line)) open = i;
    else if (/^\s*\}/.test(line) && open >= 0) {
      best = Math.max(best, i - open - 1);
      open = -1;
    }
  });
  return best;
}

const families = Object.keys(FILES);
const parsed = run('parse.mjs', ...families.map(path));
const modelled = run('model.mjs', ...families.map(path));

families.forEach((family, i) => {
  const spec = FILES[family];
  test(`${family}: accepted, within every cap, bound cap reached`, () => {
    const src = readFileSync(path(family), 'utf8');
    const p = parsed[i];
    const m = modelled[i];
    assert.equal(p.accepted, true, p.error ?? '');
    assert.equal(m.accepted, true, m.error ?? '');
    assert.ok(p.diagramType.startsWith(spec.type.replace('Diagram', '')) || p.diagramType === spec.type, `type ${p.diagramType}`);
    for (const flag of ['has_config', 'has_link', 'has_click', 'has_style', 'has_classdef', 'has_class_assignment']) assert.equal(p[flag], false, flag);

    const lines = src.replace(/\n$/, '').split('\n');
    assert.ok(Buffer.byteLength(src) <= CAPS.bytes, 'bytes');
    assert.ok(lines.length <= CAPS.lines, 'lines');
    assert.ok(Math.max(...lines.map((l) => Buffer.byteLength(l))) <= CAPS.lineBytes, 'line bytes');
    assert.ok(tokens(src) <= CAPS.tokens && tokensUpper(src) <= CAPS.tokens, 'tokens');
    assert.ok(nesting(src) <= CAPS.nesting, 'nesting');
    const labels = [...m.nodes, ...m.edges].map((x) => x.label);
    assert.ok(Math.max(0, ...labels.flatMap((l) => l.split(/\n|<br\s*\/?>/i)).map((l) => Buffer.byteLength(l))) <= CAPS.labelLineBytes, 'label line bytes');
    assert.ok(m.node_count <= CAPS.nodes && m.edge_count <= CAPS.edges, 'nodes, edges');
    assert.ok(m.node_count * m.edge_count <= CAPS.cost, 'nodes x edges');
    assert.ok(members(src) <= CAPS.members, 'members');
    // Refusal statements of C-3513 step 2 and C-3585 stay out of the source.
    assert.doesNotMatch(src, /%%\{|\$\$|javascript:|@\{|^\s*---/im);
    assert.doesNotMatch(src, /^\s*(click|href|call|callback|link|links|style|classdef|linkstyle|cssclass)\b/im);

    const have = { nodes: m.node_count, edges: m.edge_count, participants: m.node_count, messages: m.edge_count, members: members(src) };
    for (const [cap, n] of Object.entries(spec.reach)) {
      assert.equal(n, CAPS[cap], `${cap} is the record's cap`);
      assert.equal(have[cap], n, `${cap} reaches its cap`);
    }
    const bound = lines.find((l) => l.startsWith('%% at-cap'));
    assert.ok(bound, 'a `%% at-cap` line names the bound cap');
    for (const s of spec.bound) assert.ok(bound.includes(s), `bound line names "${s}"`);
  });
});
