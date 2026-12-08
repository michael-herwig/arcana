// Oracle tests: run with `node --test <abs path>/oracle.test.mjs`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const corpus = resolve(here, '../../hex/tests/fixtures/diagrams');
const parse = join(here, 'parse.mjs');

const run = (...paths) =>
  JSON.parse(execFileSync('node', [parse, ...paths], { encoding: 'utf8', timeout: 120_000 }));

const byName = (rows) => Object.fromEntries(rows.map((r) => [r.path.split('/').pop(), r]));

test('plain flowchart: accepted, only human and agent classes, no flags', () => {
  const [r] = run(join(corpus, 'note/flowchart-01.mmd'));
  assert.equal(r.accepted, true);
  assert.equal(r.error, null);
  assert.match(r.diagramType, /^flowchart/);
  assert.equal(r.has_config, false);
  for (const k of ['has_link', 'has_click', 'has_style', 'has_classdef', 'has_class_assignment']) {
    assert.equal(r[k], false, k);
  }
});

test('state diagram with classDef and a foreign class assignment is flagged', () => {
  const [r] = run(join(corpus, 'hostile/ghsa-ghcm-xqfw-q4vr.mmd'));
  assert.equal(r.accepted, true);
  assert.match(r.diagramType, /^stateDiagram|^state/);
  assert.equal(r.has_classdef, true);
  assert.equal(r.has_class_assignment, true);
  assert.equal(r.has_click, false);
});

test('inline sources: click, link, style, directive config, per-family', () => {
  const dir = mkdtempSync(join(tmpdir(), 'oracle-'));
  const w = (name, src) => {
    const p = join(dir, name);
    writeFileSync(p, src);
    return p;
  };
  const rows = byName(
    run(
      w('click.mmd', 'flowchart LR\n  A --> B\n  click A "https://example.org" "tip"\n'),
      w('style.mmd', 'flowchart LR\n  A --> B\n  style A fill:#f00\n'),
      w('linkstyle.mmd', 'flowchart LR\n  A --> B\n  linkStyle 0 stroke:#f00\n'),
      w('assign.mmd', 'flowchart LR\n  classDef x fill:#f00\n  A:::x --> B:::human\n'),
      w('config.mmd', '%%{init: {"theme": "dark"}}%%\nflowchart LR\n  A --> B\n'),
      w('seq.mmd', 'sequenceDiagram\n  A->>B: hi\n'),
    ),
  );
  assert.equal(rows['click.mmd'].has_click || rows['click.mmd'].has_link, true);
  assert.equal(rows['style.mmd'].has_style, true);
  assert.equal(rows['linkstyle.mmd'].has_style, true);
  assert.equal(rows['assign.mmd'].has_classdef, true);
  assert.equal(rows['assign.mmd'].has_class_assignment, true);
  assert.equal(rows['config.mmd'].has_config, true);
  assert.equal(rows['seq.mmd'].diagramType, 'sequence');
  assert.equal(rows['seq.mmd'].has_class_assignment, false);
});

test('negative control: two broken sources are rejected', () => {
  const dir = mkdtempSync(join(tmpdir(), 'oracle-'));
  const a = join(dir, 'broken-a.mmd');
  const b = join(dir, 'broken-b.mmd');
  writeFileSync(a, 'flowchart LR\n  A --> \n  B -->> ((\n');
  writeFileSync(b, 'notADiagram\n  foo bar\n');
  const rows = run(a, b);
  assert.equal(rows.length, 2);
  for (const r of rows) {
    assert.equal(r.accepted, false);
    assert.equal(typeof r.error, 'string');
    assert.ok(r.error.length > 0);
  }
});

test('a child that exceeds the timeout yields a timeout row, not a hang', () => {
  const [r] = run('--timeout', '1', join(corpus, 'note/flowchart-01.mmd'));
  assert.equal(r.accepted, false);
  assert.match(r.error, /timeout/);
});

test('a list file is read, one path per line', () => {
  const dir = mkdtempSync(join(tmpdir(), 'oracle-'));
  const list = join(dir, 'list.txt');
  writeFileSync(list, `${join(corpus, 'note/flowchart-01.mmd')}\n${join(corpus, 'note/sequence-01.mmd')}\n`);
  const rows = run('--list', list);
  assert.deepEqual(rows.map((r) => r.accepted), [true, true]);
});
