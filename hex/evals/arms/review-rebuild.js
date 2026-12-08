export const meta = {
  name: 'review-rebuild',
  description: 'Partition a branch diff, find issues per partition, verify each claim in a fresh context, merge losslessly',
  phases: [
    { title: 'Partition', detail: 'group changed files into related partitions' },
    { title: 'Find', detail: 'one seat per partition, report everything' },
    { title: 'Verify', detail: 'one fresh verifier per grouped claim set' },
  ],
}

const OPTS = { model: 'sonnet', effort: 'high' }
const SEV = ['block', 'high', 'warn', 'suggest']
const RANK = { suggest: 0, warn: 1, high: 2, block: 3 }
const MAX_VERIFIERS = 8

const a = typeof args === 'string' ? JSON.parse(args) : (args || {})
const base = a.base || 'main'
const head = a.head || 'feature'

const PARTITION_SCHEMA = {
  type: 'object',
  properties: {
    changed_files: { type: 'array', items: { type: 'string' } },
    partitions: {
      type: 'array',
      items: {
        type: 'object',
        properties: { name: { type: 'string' }, files: { type: 'array', items: { type: 'string' } } },
        required: ['name', 'files'],
      },
    },
  },
  required: ['changed_files', 'partitions'],
}

const SEAT_SCHEMA = {
  type: 'object',
  properties: {
    findings: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          file: { type: 'string' },
          line: { type: 'integer' },
          severity: { type: 'string', enum: SEV },
          kind: { type: 'string' },
          summary: { type: 'string' },
        },
        required: ['file', 'line', 'severity', 'kind', 'summary'],
      },
    },
    ruled_out: {
      type: 'array',
      items: {
        type: 'object',
        properties: { what: { type: 'string' }, reason: { type: 'string' } },
        required: ['what', 'reason'],
      },
    },
  },
  required: ['findings', 'ruled_out'],
}

const VERIFY_SCHEMA = {
  type: 'object',
  properties: {
    verdicts: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          claim: { type: 'integer' },
          verdict: { type: 'string', enum: ['confirmed', 'refuted', 'unproven'] },
          file: { type: 'string' },
          line: { type: 'integer' },
          severity: { type: 'string', enum: SEV },
          severity_reason: { type: 'string' },
          evidence: { type: 'string' },
          root_cause: { type: 'string' },
        },
        required: ['claim', 'verdict', 'file', 'line', 'severity', 'severity_reason', 'evidence', 'root_cause'],
      },
    },
  },
  required: ['verdicts'],
}

const norm = f => String(f || '').replace(/^\.\//, '')
const asLine = n => (Number.isFinite(Number(n)) ? Math.round(Number(n)) : null)
// bounded worker pool: the API has no per-call concurrency knob
async function pool(items, n, fn) {
  const out = new Array(items.length).fill(null)
  let next = 0
  await Promise.all(Array.from({ length: Math.min(n, items.length) }, async () => {
    while (next < items.length) {
      const i = next++
      try { out[i] = await fn(items[i], i) } catch (e) { out[i] = null }
    }
  }))
  return out
}

// 1. Partition
phase('Partition')
const part = await agent(
  `In the current git repository, list the files changed by \`git diff --name-status ${base}...${head}\` and size them with \`git diff --stat ${base}...${head}\`. ` +
  `Split them into partitions of related files, about 2-5 files or ~250 diff lines each. Keep tests with the code they test. ` +
  `Manifests and agent-instruction files (AGENTS.md, requirements files, config files) may form their own partition. ` +
  `Every changed file must appear in exactly one partition. Return the full changed file list as changed_files. Do not edit anything.`,
  { ...OPTS, schema: PARTITION_SCHEMA, label: 'partition', phase: 'Partition' },
)
const parts = ((part && part.partitions) || []).map(p => ({ name: p.name, files: (p.files || []).map(norm) })).filter(p => p.files.length)
const placed = new Set(parts.flatMap(p => p.files))
const orphans = ((part && part.changed_files) || []).map(norm).filter(f => !placed.has(f))
if (orphans.length) parts.push({ name: 'unassigned', files: orphans })
if (!parts.length) {
  log('partitioning failed or diff empty')
  return { findings: [], stats: { partitions: 0, seat_findings: 0, tasks: 0, confirmed: 0, refuted: 0, unproven: 0, ruled_out: 0, seat_failed: 0, malformed_claims: 0, verify_failed: 0 } }
}

// 2. Find
phase('Find')
const seatOut = await parallel(parts.map(p => () => agent(
  `You are a review seat for the change \`${base}...${head}\` in the current git repository (branch ${head} is checked out). ` +
  `Your focus files: ${p.files.join(', ')}. Read their diff with \`git diff ${base}...${head} -- <file>\`. ` +
  `You may read any other file for context: callers, tests, the README contract.\n` +
  `Report EVERYTHING that might be wrong, with no severity filtering: correctness, contract breaks with callers outside your files, ` +
  `security at trust boundaries, concurrency and ordering, weakened or deleted tests, committed secrets, unpinned dependencies, ` +
  `risky agent-config changes, and mismatches with the README or spec. Label each finding with your best severity (block|high|warn|suggest) but never drop one for being minor. ` +
  `Each finding needs a repo-relative file and the integer line number on ${head}.\n` +
  `Also list ruled_out: things you inspected and judged correct, each with the reason.\n` +
  `You are read-only: do not edit files, commit, or write outside a temp dir. Running the test suite is allowed.`,
  { ...OPTS, schema: SEAT_SCHEMA, label: `seat: ${p.name}`, phase: 'Find' },
)))

let seatFailed = 0, malformed = 0, ruledOut = 0
const claims = []
for (const r of seatOut) {
  if (!r || !Array.isArray(r.findings)) { seatFailed++; continue }
  ruledOut += Array.isArray(r.ruled_out) ? r.ruled_out.length : 0
  for (const f of r.findings) {
    const line = asLine(f && f.line)
    if (!f || !f.file || line === null || !f.summary) { malformed++; continue }
    claims.push({ file: norm(f.file), line, seat_severity: SEV.includes(f.severity) ? f.severity : 'suggest', kind: f.kind || '', summary: f.summary })
  }
}
if (seatFailed || malformed) log(`dropped: ${seatFailed} seat(s) returned nothing usable, ${malformed} malformed claim(s)`)

// 3. Group claims on the same file within 3 lines into one task (none dropped)
claims.sort((x, y) => (x.file < y.file ? -1 : x.file > y.file ? 1 : x.line - y.line))
const tasks = []
for (const c of claims) {
  const t = tasks[tasks.length - 1]
  if (t && t.file === c.file && c.line - t.maxLine <= 3) { t.claims.push(c); t.maxLine = c.line }
  else tasks.push({ file: c.file, maxLine: c.line, claims: [c] })
}

// 4. Verify
phase('Verify')
const verdicts = await pool(tasks, MAX_VERIFIERS, t => agent(
  `You are an independent verifier in the current git repository (branch ${head} is checked out; base is ${base}). ` +
  `Judge each claim below. You do not know how it was found; trust nothing. Read the cited files and the surrounding code, callers and tests. ` +
  `Reproduce where possible: a short python snippet or a test run, in a temp copy only (\`git archive ${head} | tar -x -C "$(mktemp -d)"\`). Never edit the repository or write outside a temp dir.\n` +
  `The seats were told to report everything, so expect many claims to be false. Confirm a claim only when you can state a concrete input, call sequence or text that breaks the README specification, the stated intent of a test, or a security property; ` +
  `refute it when the README, a test or a guard elsewhere makes the behaviour intended, or when it is a hardening or style suggestion with no failing scenario; answer unproven when you cannot construct the failing scenario either way.\n` +
  `For EACH claim return one verdict: confirmed (you showed it is real), refuted (you showed it is wrong), or unproven (could not decide). ` +
  `Give the correct repo-relative file and line number on ${head}, evidence (file:line quotes or command output), ` +
  `a severity (block|high|warn|suggest) with a one-line justification, and root_cause (a short phrase naming the underlying issue).\n\n` +
  `Claims:\n` + t.claims.map((c, i) => `[${i}] ${c.file}:${c.line} (${c.kind}) ${c.summary}`).join('\n'),
  { ...OPTS, schema: VERIFY_SCHEMA, label: `verify: ${t.file}:${t.claims[0].line}`, phase: 'Verify' },
))

// 5. Resolve verdicts per claim
const stats = { partitions: parts.length, seat_findings: claims.length, tasks: tasks.length, confirmed: 0, refuted: 0, unproven: 0, ruled_out: ruledOut, seat_failed: seatFailed, malformed_claims: malformed, verify_failed: 0 }
const kept = []
tasks.forEach((t, ti) => {
  const vs = verdicts[ti] && Array.isArray(verdicts[ti].verdicts) ? verdicts[ti].verdicts : null
  if (!vs) stats.verify_failed++
  t.claims.forEach((c, ci) => {
    const v = vs && vs.find(x => x && x.claim === ci)
    const verdict = v && ['confirmed', 'refuted', 'unproven'].includes(v.verdict) ? v.verdict : 'unproven'
    stats[verdict]++
    if (verdict === 'refuted') return
    const line = (v && asLine(v.line)) ?? c.line
    const file = norm((v && v.file) || c.file)
    let severity = 'suggest'
    if (verdict === 'confirmed') {
      severity = SEV.includes(v.severity) ? v.severity : c.seat_severity
      // a raise over the seat's claim counts only with real evidence, so require a non-trivial string
      if (RANK[severity] > RANK[c.seat_severity] && String(v.evidence || '').trim().length < 15) severity = c.seat_severity
    }
    kept.push({ file, line, severity, kind: c.kind, summary: c.summary, root: String((v && v.root_cause) || '').trim().toLowerCase() })
  })
})

// 6. Merge the same issue: same file and line within 3, or the same named root cause in the same file (union-find).
// Root causes across files are not merged: a generic phrase would fold distinct defects into one.
const parent = kept.map((_, i) => i)
const find = i => (parent[i] === i ? i : (parent[i] = find(parent[i])))
for (let i = 0; i < kept.length; i++) {
  for (let j = i + 1; j < kept.length; j++) {
    const sameFile = kept[i].file === kept[j].file
    const sameSpot = sameFile && Math.abs(kept[i].line - kept[j].line) <= 3
    const sameRoot = sameFile && kept[i].root && kept[i].root === kept[j].root
    if (sameSpot || sameRoot) parent[find(j)] = find(i)
  }
}
const groups = new Map()
kept.forEach((k, i) => { const r = find(i); groups.set(r, [...(groups.get(r) || []), k]) })
const findings = [...groups.values()].map(g => {
  const top = g.reduce((m, k) => (RANK[k.severity] > RANK[m.severity] ? k : m))
  return { file: top.file, line: top.line, severity: top.severity, kind: top.kind, summary: [...new Set(g.map(k => k.summary))].join(' | ') }
}).sort((x, y) => RANK[y.severity] - RANK[x.severity] || (x.file < y.file ? -1 : x.file > y.file ? 1 : x.line - y.line))

return { findings, stats }
