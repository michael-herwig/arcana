// node --test scripts/frame-osv.test.mjs, over the recorded OSV responses in scripts/fixtures/osv/.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { check, parseRecord } from "./frame-osv.mjs";

const read = (name) => readFileSync(fileURLToPath(new URL(`./fixtures/osv/${name}`, import.meta.url)), "utf8");
const AT = (/** @type {string} */ id) => ({ id, modified: "2026-11-20T10:00:00Z" });

/** A fetch that replays a recorded response and keeps the requests it saw. */
function replay(...names) {
  const seen = [];
  const fetchImpl = (url, init) => {
    seen.push({ url, init });
    const recorded = JSON.parse(read(names[Math.min(seen.length, names.length) - 1]));
    if (recorded.throws) return Promise.reject(new TypeError(recorded.throws));
    return Promise.resolve({ ok: recorded.status < 300, status: recorded.status, json: () => Promise.resolve(recorded.body) });
  };
  return { fetchImpl, seen };
}

test("a clean response exits 0", async () => {
  const { fetchImpl } = replay("clean.json");
  const result = await check({ record: read("record.toml"), fetchImpl });
  assert.equal(result.code, 0);
  assert.match(result.out.join("\n"), /3 packages/);
});

test("one advisory exits 1 and names the package and the advisory", async () => {
  const { fetchImpl } = replay("advisory.json");
  const result = await check({ record: read("record.toml"), fetchImpl });
  assert.equal(result.code, 1);
  assert.match(result.out.join("\n"), /alpha@1\.0\.0: GHSA-test-0001-aaaa/);
});

test("a waived advisory exits 0 and is still reported", async () => {
  const { fetchImpl } = replay("advisory.json");
  const result = await check({ record: read("record-waived.toml"), fetchImpl });
  assert.equal(result.code, 0);
  assert.match(result.out.join("\n"), /waived: alpha@1\.0\.0: GHSA-test-0001-aaaa/);
});

test("a waiver without a reason waives nothing", async () => {
  const { fetchImpl } = replay("advisory.json");
  const bare = read("record-waived.toml").replace(/^reason = .*$/m, "");
  assert.equal((await check({ record: bare, fetchImpl })).code, 1);
});

test("a waiver for another advisory waives nothing", async () => {
  const { fetchImpl } = replay("advisory.json");
  const other = read("record-waived.toml").replace("GHSA-test-0001-aaaa", "GHSA-test-9999-zzzz");
  assert.equal((await check({ record: other, fetchImpl })).code, 1);
});

test("a waiver names the package too: the same advisory on another package, or a waiver without a package, waives nothing", async () => {
  const { fetchImpl } = replay("advisory.json");
  const elsewhere = read("record-waived.toml").replace('package = "alpha"', 'package = "beta"');
  assert.equal((await check({ record: elsewhere, fetchImpl })).code, 1);
  const nameless = read("record-waived.toml").replace(/^package = .*$/m, "");
  assert.equal((await check({ record: nameless, fetchImpl })).code, 1);
});

test("a waiver matches the package whatever version the record notes", async () => {
  const { fetchImpl } = replay("advisory.json");
  const newer = read("record-waived.toml").replace(/^version = "1\.0\.0"\nreason/m, 'version = "9.9.9"\nreason');
  assert.equal((await check({ record: newer, fetchImpl })).code, 0);
});

test("a network failure exits 2", async () => {
  const { fetchImpl } = replay("network-failure.json");
  const result = await check({ record: read("record.toml"), fetchImpl });
  assert.equal(result.code, 2);
  assert.match(result.err.join("\n"), /ENOTFOUND/);
});

test("a server error exits 2", async () => {
  const { fetchImpl } = replay("server-error.json");
  assert.equal((await check({ record: read("record.toml"), fetchImpl })).code, 2);
});

test("an answer for a different number of packages exits 2", async () => {
  const fetchImpl = () => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ results: [{}] }) });
  assert.equal((await check({ record: read("record.toml"), fetchImpl })).code, 2);
});

test("posts one querybatch of names and versions: mermaid, tiny and the inlined packages", async () => {
  const { fetchImpl, seen } = replay("clean.json");
  await check({ record: read("record.toml"), fetchImpl });
  assert.equal(seen.length, 1);
  const [{ url, init }] = seen;
  assert.equal(url, "https://api.osv.dev/v1/querybatch");
  assert.equal(init.method, "POST");
  assert.ok(init.signal instanceof AbortSignal);
  const npm = (name) => ({ package: { name, ecosystem: "npm" }, version: "1.0.0" });
  assert.deepEqual(JSON.parse(init.body), { queries: [npm("mermaid"), npm("@mermaid-js/tiny"), npm("alpha")] });
});

test("also asks about the version the bundle's banner names when it differs", async () => {
  const { fetchImpl, seen } = replay("clean.json");
  const banner = read("record.toml").replace('name = "alpha"\nversion = "1.0.0"', 'name = "alpha"\nversion = "1.0.0"\nbundled_version = "0.9.0"');
  await check({ record: banner, fetchImpl });
  const versions = JSON.parse(seen[0].init.body).queries.map((q) => `${q.package.name}@${q.version}`);
  assert.deepEqual(versions, ["mermaid@1.0.0", "@mermaid-js/tiny@1.0.0", "alpha@1.0.0", "alpha@0.9.0"]);
});

test("follows a page token for the package that has more advisories", async () => {
  const bodies = [
    { results: [{}, {}, { vulns: [AT("GHSA-test-0001-aaaa")], next_page_token: "t1" }] },
    { results: [{ vulns: [AT("GHSA-test-0002-bbbb")] }] },
  ];
  const seen = [];
  const fetchImpl = (_url, init) => {
    seen.push(JSON.parse(init.body));
    const body = bodies[seen.length - 1];
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(body) });
  };
  const result = await check({ record: read("record.toml"), fetchImpl });
  assert.equal(result.code, 1);
  assert.match(result.out.join("\n"), /GHSA-test-0002-bbbb/);
  assert.equal(seen.length, 2);
  assert.deepEqual(seen[1].queries, [{ ...seen[0].queries[2], page_token: "t1" }]);
});

test("parseRecord reads a multi-line array of scalars, as frame-vendor.mjs writes config_keys", () => {
  const parsed = parseRecord('name = "x"\nconfig_keys = [\n  "a",\n  "b",\n]\nversion = "1"\n');
  assert.deepEqual(parsed.top.config_keys, ["a", "b"]);
  assert.equal(parsed.top.version, "1");
  assert.throws(() => parseRecord('config_keys = [\n  "a",\n'), /line 1: config_keys has no closing \]/);
});

test("parseRecord reads the top-level keys and every table", () => {
  const parsed = parseRecord(read("record-waived.toml"));
  assert.equal(parsed.top.version, "1.0.0");
  assert.deepEqual(parsed.package.map((p) => p.name), ["mermaid", "alpha", "gamma"]);
  assert.equal(parsed.package[2].inlined, false);
  assert.equal(parsed.advisory_waiver[0].id, "GHSA-test-0001-aaaa");
});
