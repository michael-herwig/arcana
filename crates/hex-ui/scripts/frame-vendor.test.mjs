// node --test scripts/frame-vendor.test.mjs, over the fake packages in scripts/fixtures/frame-vendor/.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { admissible, judge, loadBundle, scanSafeForTemplates, vendor, waiverProblems } from "./frame-vendor.mjs";

const FIX = fileURLToPath(new URL("./fixtures/frame-vendor/", import.meta.url));
const RECORD = fileURLToPath(new URL("../frame/vendor/VENDOR.toml", import.meta.url));
const fixtureKeys = (name = "config-keys.json") => JSON.parse(readFileSync(join(FIX, name), "utf8"));
const NOW = new Date("2026-12-06T00:00:00Z");
const OLD = "2026-11-01T00:00:00.000Z";
const NAMES = ["mermaid", "alpha", "beta", "gamma", "delta", "epsilon", "@types/eta"];

const candidate = (name) => ({ name, version: { alpha: "1.0.0", beta: "2.0.0", gamma: "3.0.0", delta: "4.0.0", epsilon: "5.0.0", zeta: "6.0.0" }[name] ?? "1.0.0" });
const options = (out, extra = {}) => ({
  project: join(FIX, "project"),
  modules: join(FIX, "modules"),
  deny: join(FIX, "deny.toml"),
  out,
  now: NOW,
  timeOf: () => Promise.resolve({ "1.0.0": OLD }),
  candidates: NAMES.map(candidate),
  configKeys: fixtureKeys(),
  ...extra,
});
// An output directory that already holds the reviewed absence evidence of the one fixture package
// (gamma, Unlicense) that deny.toml does not admit; `seed = false` for a directory that is no output.
const scratch = (seed = true) => {
  const dir = mkdtempSync(join(tmpdir(), "frame-vendor-"));
  if (seed) recorded(dir, readFileSync(join(FIX, "absence.toml"), "utf8"));
  return dir;
};
const entry = (toml, name) => toml.split("[[package]]").find((block) => block.includes(`name = "${name}"`)) ?? "";

test("refuses a version published less than 3 days ago and writes nothing", async () => {
  const out = scratch();
  const young = new Date(NOW.getTime() - 2 * 86_400_000).toISOString();
  await assert.rejects(vendor(options(out, { timeOf: () => Promise.resolve({ "1.0.0": young }) })), /less than 3 days/);
  assert.equal(existsSync(join(out, "dist")), false);
  assert.equal(existsSync(join(out, "vendor", "LICENSES.md")), false);
});

test("accepts a version published exactly 3 days ago", async () => {
  const out = scratch();
  const edge = new Date(NOW.getTime() - 3 * 86_400_000).toISOString();
  await vendor(options(out, { timeOf: () => Promise.resolve({ "1.0.0": edge }) }));
  assert.ok(existsSync(join(out, "dist", "mermaid.js")));
});

test("marks a candidate inlined only on bundle evidence", async () => {
  const out = scratch();
  await vendor(options(out));
  const toml = readFileSync(join(out, "vendor", "VENDOR.toml"), "utf8");

  const alpha = entry(toml, "alpha");
  assert.match(alpha, /inlined = true/);
  assert.match(alpha, /evidence = "licence banner at byte \d+/);

  const beta = entry(toml, "beta");
  assert.match(beta, /inlined = true/);
  assert.match(beta, /betaOrient@\d+/);

  const gamma = entry(toml, "gamma");
  assert.match(gamma, /licence = "Unlicense"/);
  assert.match(gamma, /inlined = false/);
  assert.match(gamma, /0 of 2 exported identifiers/);
  assert.match(gamma, /gammaOrient/);

  assert.match(entry(toml, "@types/eta"), /inlined = false/);
  assert.match(entry(toml, "@types/eta"), /no runtime entry/);
  assert.match(entry(toml, "mermaid"), /inlined = true/);
});

test("records the version a licence banner names only when it differs from the resolved one", async () => {
  const same = scratch();
  await vendor(options(same));
  assert.equal(readFileSync(join(same, "vendor", "VENDOR.toml"), "utf8").includes("bundled_version"), false);

  const modules = scratch(false);
  cpSync(join(FIX, "modules"), modules, { recursive: true });
  const bundle = join(modules, "@mermaid-js", "tiny", "dist", "mermaid.tiny.js");
  writeFileSync(bundle, readFileSync(bundle, "utf8").replace("alpha 1.0.0", "alpha 0.9.0"));
  const out = scratch();
  await vendor(options(out, { modules }));
  const toml = readFileSync(join(out, "vendor", "VENDOR.toml"), "utf8");
  assert.match(entry(toml, "alpha"), /version = "1\.0\.0"\nbundled_version = "0\.9\.0"/);
  assert.equal(toml.match(/bundled_version/g)?.length, 1);
});

test("declared names and method pairs count; a dependency of an inlined package needs its own evidence", async () => {
  const out = scratch();
  const more = ["theta", "iota", "kappa", "mu"];
  await vendor(options(out, { candidates: [...NAMES, ...more].map(candidate) }));
  const toml = readFileSync(join(out, "vendor", "VENDOR.toml"), "utf8");

  // theta exports only an alias the bundle never names; the function behind it is in the bundle.
  assert.match(entry(toml, "theta"), /inlined = true/);
  assert.match(entry(toml, "theta"), /1 of 1 declared names found: thetaCubic@\d+/);
  // iota is a dependency of the inlined beta and has no evidence of its own.
  assert.match(entry(toml, "beta"), /inlined = true/);
  assert.match(entry(toml, "iota"), /inlined = false/);
  assert.match(entry(toml, "iota"), /0 of 1 exported identifiers found \(iotaInternalHelper\)/);
  // Method names are generic, so two hits are needed.
  assert.match(entry(toml, "kappa"), /inlined = true/);
  assert.match(entry(toml, "kappa"), /2 of 2 method names found: kappaCurveTo@\d+, kappaMoveTo@\d+/);
  assert.match(entry(toml, "mu"), /inlined = false/);
  assert.match(entry(toml, "mu"), /1 of 2 method names found: muMoveTo@\d+ \(2 needed\)/);
  assert.match(readFileSync(join(out, "vendor", "LICENSES.md"), "utf8"), /## theta 1\.0\.0 \(MIT\)/);
});

test("a name two packages declare is evidence for neither", () => {
  const dir = join(FIX, "modules", "gamma");
  const bundle = loadBundle(Buffer.from("gammaOrient(); gammaIncircle();"));
  assert.equal(judge({ bundle, name: "gamma", version: "3.0.0", dir }).inlined, true);
  const shared = new Set(["gammaOrient", "gammaIncircle"]);
  assert.equal(judge({ bundle, name: "gamma", version: "3.0.0", dir, shared }).inlined, true, "exported names stay evidence");
  const kappa = join(FIX, "modules", "kappa");
  const methods = loadBundle(Buffer.from("kappaMoveTo(); kappaCurveTo();"));
  assert.equal(judge({ bundle: methods, name: "kappa", version: "1.0.0", dir: kappa }).inlined, true);
  assert.equal(judge({ bundle: methods, name: "kappa", version: "1.0.0", dir: kappa, shared: new Set(["kappaMoveTo"]) }).inlined, false);
});

test("reads a missing licence field from the licence file", async () => {
  const out = scratch();
  await vendor(options(out));
  const delta = entry(readFileSync(join(out, "vendor", "VENDOR.toml"), "utf8"), "delta");
  assert.match(delta, /licence = "MIT"/);
  assert.match(delta, /licence_from = "LICENSE"/);
});

test("takes the allowed side of a dual licence as the option", async () => {
  const out = scratch();
  await vendor(options(out));
  const epsilon = entry(readFileSync(join(out, "vendor", "VENDOR.toml"), "utf8"), "epsilon");
  assert.match(epsilon, /licence = "\(MPL-2\.0 OR Apache-2\.0\)"/);
  assert.match(epsilon, /option = "Apache-2\.0"/);
});

test("records the bundle bytes and their hashes", async () => {
  const out = scratch();
  await vendor(options(out));
  const source = readFileSync(join(FIX, "modules/@mermaid-js/tiny/dist/mermaid.tiny.js"));
  const copied = readFileSync(join(out, "dist", "mermaid.js"));
  assert.deepEqual(copied, source);
  const toml = readFileSync(join(out, "vendor", "VENDOR.toml"), "utf8");
  assert.match(toml, /^name = "@mermaid-js\/tiny"$/m);
  assert.match(toml, /^version = "1\.0\.0"$/m);
  assert.match(toml, new RegExp(`^published = "${OLD}"$`, "m"));
  assert.match(toml, /^integrity = "sha512-Zml4dHVyZS1pbnRlZ3JpdHk="$/m);
  assert.match(toml, new RegExp(`^sha256 = "${createHash("sha256").update(source).digest("hex")}"$`, "m"));
  assert.match(toml, new RegExp(`^sha384 = "${createHash("sha384").update(source).digest("hex")}"$`, "m"));
  assert.match(toml, new RegExp(`^size = ${source.length}$`, "m"));
});

test("LICENSES.md carries mermaid and every inlined package, not the others", async () => {
  const out = scratch();
  await vendor(options(out));
  const text = readFileSync(join(out, "vendor", "LICENSES.md"), "utf8");
  for (const needle of ["Fixture text for mermaid", "Fixture text for alpha", "ISC fixture text for beta", "Permission is hereby granted", "Dual licence fixture text for epsilon", "fixture banner"]) {
    assert.ok(text.includes(needle), needle);
  }
  assert.equal(text.includes("unencumbered"), false, "gamma is not inlined");
});

test("writes identical output twice and keeps hand-written advisory waivers", async () => {
  const a = scratch();
  const b = scratch();
  await vendor(options(a));
  const waiver = '\n[[advisory_waiver]]\nid = "GHSA-0000"\nreason = "not reached"\n';
  const record = join(a, "vendor", "VENDOR.toml");
  writeFileSync(record, readFileSync(record, "utf8") + waiver);
  const before = readFileSync(record);
  await vendor(options(a));
  assert.deepEqual(readFileSync(record), before, "a rerun keeps the waivers and changes nothing else");
  await vendor(options(b));
  const fresh = readFileSync(join(b, "vendor", "VENDOR.toml"), "utf8");
  assert.equal(readFileSync(record, "utf8"), fresh + waiver);
  for (const file of ["dist/mermaid.js", "vendor/LICENSES.md"]) {
    assert.deepEqual(readFileSync(join(a, file)), readFileSync(join(b, file)));
  }
});

const manual = (name, needle) => `\n[[manual_evidence]]\nname = "${name}"\nversion = "1.0.0"\nneedle = ${JSON.stringify(needle)}\nreason = "names alone are ambiguous"\n`;
const MU_NEEDLE = "mu.tag`C${";

function recorded(out, extra) {
  mkdirSync(join(out, "vendor"), { recursive: true });
  writeFileSync(join(out, "vendor", "VENDOR.toml"), extra);
}

test("a [[manual_evidence]] needle found in the bundle inlines the candidate, and the table survives a rerun", async () => {
  const out = scratch();
  const withMu = options(out, { candidates: [...NAMES, "mu"].map(candidate) });
  await vendor(withMu);
  assert.match(entry(readFileSync(join(out, "vendor", "VENDOR.toml"), "utf8"), "mu"), /inlined = false/);
  const record = join(out, "vendor", "VENDOR.toml");
  writeFileSync(record, readFileSync(record, "utf8") + manual("mu", MU_NEEDLE));
  await vendor(withMu);
  const toml = readFileSync(record, "utf8");
  assert.match(entry(toml, "mu"), /inlined = true/);
  assert.match(entry(toml, "mu"), /manual evidence: needle \\"mu\.tag`C\$\{\\" at byte \d+: names alone are ambiguous/);
  assert.ok(toml.endsWith(manual("mu", MU_NEEDLE)), "the table is kept as written");
  assert.match(readFileSync(join(out, "vendor", "LICENSES.md"), "utf8"), /## mu 1\.0\.0 \(MIT\)/);
});

test("a [[manual_evidence]] needle absent from the bundle refuses and writes nothing", async () => {
  const out = scratch();
  recorded(out, manual("mu", "mu.nowhere`X${"));
  await assert.rejects(vendor(options(out, { candidates: [...NAMES, "mu"].map(candidate) })), /manual evidence for mu@1\.0\.0: the needle .* is not in the bundle/);
  assert.equal(existsSync(join(out, "dist")), false);
  assert.equal(existsSync(join(out, "vendor", "LICENSES.md")), false);
});

test("a [[manual_evidence]] entry for a package that is not a candidate refuses", async () => {
  const out = scratch();
  recorded(out, manual("nobody", MU_NEEDLE));
  await assert.rejects(vendor(options(out)), /manual evidence for nobody@1\.0\.0: not a candidate/);
  assert.equal(existsSync(join(out, "dist")), false);
});

test("blocks, writing nothing, when an inlined package carries a licence deny.toml does not allow", async () => {
  const out = scratch();
  await assert.rejects(
    vendor(options(out, { candidates: [...NAMES, "zeta"].map(candidate) })),
    (error) => error.blockers?.length === 1 && /zeta@6\.0\.0.*MPL-2\.0/.test(error.blockers[0]),
  );
  assert.equal(existsSync(join(out, "dist")), false);
  assert.equal(existsSync(join(out, "vendor", "LICENSES.md")), false);
});

test("blocks when an inlined package has no readable licence", async () => {
  const modules = scratch(false);
  cpSync(join(FIX, "modules"), modules, { recursive: true });
  writeFileSync(join(modules, "delta", "LICENSE"), "Terms are available on request.\n");
  const out = scratch();
  await assert.rejects(vendor(options(out, { modules })), (error) => /delta@4\.0\.0/.test(error.blockers?.[0] ?? ""));
});

test("admissible accepts an allowed licence, one allowed side of an OR, and nothing else", () => {
  const allow = ["MIT", "Apache-2.0"];
  assert.deepEqual(admissible("MIT", allow), { ok: true });
  assert.deepEqual(admissible("(MPL-2.0 OR Apache-2.0)", allow), { ok: true, option: "Apache-2.0" });
  assert.equal(admissible("MPL-2.0", allow).ok, false);
  assert.equal(admissible("EPL-2.0 OR GPL-3.0-or-later", allow).ok, false);
  assert.equal(admissible("Unlicense", allow).ok, false);
});

test("judge: a banner wins, identifiers need a whole-word hit, a short name is no evidence", () => {
  const bundle = loadBundle(Buffer.from('x.orient2d(1);/*! Bundled license information:\n\nfoo/index.js:\n  (*! foo *)\n*/'));
  const dir = join(FIX, "modules", "gamma");
  assert.equal(judge({ bundle, name: "foo", version: "1.0.0", dir }).inlined, true);
  assert.equal(judge({ bundle, name: "gamma", version: "3.0.0", dir }).inlined, false);
  const found = loadBundle(Buffer.from("gammaOrient(); notgammaIncircle();"));
  const result = judge({ bundle: found, name: "gamma", version: "3.0.0", dir });
  assert.equal(result.inlined, true);
  assert.match(result.evidence, /1 of 2 exported identifiers found: gammaOrient@0/);
});

const record = (out) => readFileSync(join(out, "vendor", "VENDOR.toml"), "utf8");
const keysOf = (toml) => [...(/^config_keys = \[([\s\S]*?)\n\]/m.exec(toml)?.[1] ?? "").matchAll(/"([^"]+)"/g)].map((m) => m[1]);
// A copy of the fixture modules whose bundle ends with the text of a fixture snippet.
function modulesWith(snippet) {
  const modules = scratch(false);
  cpSync(join(FIX, "modules"), modules, { recursive: true });
  const bundle = join(modules, "@mermaid-js", "tiny", "dist", "mermaid.tiny.js");
  writeFileSync(bundle, readFileSync(bundle, "utf8") + readFileSync(join(FIX, snippet), "utf8"));
  return modules;
}

test("the key record is the reported keys plus the named extras, sorted, and survives a rerun", async () => {
  const out = scratch();
  await vendor(options(out));
  const keys = keysOf(record(out));
  assert.deepEqual(keys, [...new Set([...fixtureKeys(), "dompurifyConfig", "htmlLabels", "fontFamily", "look", "layout", "secure"])].sort());
  const before = record(out);
  await vendor(options(out));
  assert.equal(record(out), before);
});

test("a key list with one added key fails until the record is regenerated", async () => {
  const out = scratch();
  await vendor(options(out));
  const before = record(out);
  await assert.rejects(vendor(options(out, { configKeys: fixtureKeys("config-keys-added.json") })), /config_keys differ.*added: newlyAddedKey/s);
  assert.equal(record(out), before, "a refusal writes nothing");
  await vendor(options(out, { configKeys: fixtureKeys("config-keys-added.json"), regenerateKeys: true }));
  assert.ok(keysOf(record(out)).includes("newlyAddedKey"));
  await vendor(options(out, { configKeys: fixtureKeys("config-keys-added.json") }));
});

test("a key list that lost a key fails too", async () => {
  const out = scratch();
  await vendor(options(out));
  await assert.rejects(vendor(options(out, { configKeys: fixtureKeys().filter((k) => k !== "theme") })), /config_keys differ.*removed: theme/s);
});

test("a candidate deny.toml does not admit needs absence evidence, or it blocks the pin", async () => {
  const out = scratch(false);
  await assert.rejects(vendor(options(out)), (error) => error.blockers?.length === 1 && /gamma@3\.0\.0 \(Unlicense\).*no absence evidence/.test(error.blockers[0]));
  assert.equal(existsSync(join(out, "dist")), false);
});

test("absence evidence is a needle the package holds and the bundle does not, and the record says so", async () => {
  const out = scratch();
  await vendor(options(out));
  assert.match(entry(record(out), "gamma"), /absence evidence: needle \\"gammaOrient\\" is not in the bundle and is in 1 ESM file of the package/);

  const inBundle = scratch(false);
  recorded(inBundle, readFileSync(join(FIX, "absence.toml"), "utf8").replace('"gammaOrient"', '"betaOrient"'));
  await assert.rejects(vendor(options(inBundle)), (error) => /gamma@3\.0\.0.*"betaOrient" is in the bundle/.test(error.blockers?.[0] ?? ""));

  const absentFromPackage = scratch(false);
  recorded(absentFromPackage, readFileSync(join(FIX, "absence.toml"), "utf8").replace('"gammaOrient"', '"gammaNowhere"'));
  await assert.rejects(vendor(options(absentFromPackage)), (error) => /gamma@3\.0\.0.*"gammaNowhere" is not in the package/.test(error.blockers?.[0] ?? ""));
});

test("an absence needle only a UMD build holds shows nothing about a bundle built from ESM and refuses", async () => {
  const umdOnly = scratch(false);
  recorded(umdOnly, readFileSync(join(FIX, "absence.toml"), "utf8").replace('"gammaOrient"', '"gammaUmdOnly"'));
  await assert.rejects(vendor(options(umdOnly)), (error) => /gamma@3\.0\.0.*"gammaUmdOnly" is not in an ESM file of the package/.test(error.blockers?.[0] ?? ""));
});

test("a package with no ESM source counts every file, since its bundle is built from what it has", async () => {
  const modules = mkdtempSync(join(tmpdir(), "frame-vendor-modules-"));
  cpSync(join(FIX, "modules"), modules, { recursive: true });
  writeFileSync(join(modules, "gamma", "package.json"), '{ "name": "gamma", "version": "3.0.0", "license": "Unlicense", "main": "index.js" }\n');
  const umdOnly = scratch(false);
  recorded(umdOnly, readFileSync(join(FIX, "absence.toml"), "utf8").replace('"gammaOrient"', '"gammaUmdOnly"'));
  await vendor(options(umdOnly, { modules }));
  assert.match(entry(record(umdOnly), "gamma"), /needle \\"gammaUmdOnly\\" is not in the bundle and is in 1 file of the package/);
});

test("the absence table of a package that is not a candidate refuses", async () => {
  const out = scratch(false);
  recorded(out, readFileSync(join(FIX, "absence.toml"), "utf8").replace('name = "gamma"', 'name = "nobody"'));
  await assert.rejects(vendor(options(out)), /absence evidence for nobody@3\.0\.0: not a candidate/);
});

test("SAFE_FOR_TEMPLATES passes only as DOMPurify's own read, and the record counts the reads", async () => {
  const plain = scratch();
  await vendor(options(plain));
  assert.match(record(plain), /^safe_for_templates_reads = 0$/m);

  const own = scratch();
  await vendor(options(own, { modules: modulesWith("safe-own-read.js") }));
  assert.match(record(own), /^safe_for_templates_reads = 1$/m);

  const passed = scratch();
  await assert.rejects(vendor(options(passed, { modules: modulesWith("safe-passed.js") })), (error) => /SAFE_FOR_TEMPLATES.*byte \d+/.test(error.blockers?.[0] ?? ""));
  assert.equal(existsSync(join(passed, "dist")), false);
});

test("scanSafeForTemplates tells a read from every other shape", () => {
  const scan = (text) => scanSafeForTemplates(text);
  assert.deepEqual(scan("a.SAFE_FOR_TEMPLATES||!1").others, []);
  assert.equal(scan("a.SAFE_FOR_TEMPLATES || false").reads, 1);
  for (const shape of ["{SAFE_FOR_TEMPLATES:!0}", "{SAFE_FOR_TEMPLATES}", 'o["SAFE_FOR_TEMPLATES"]=!0', "a.SAFE_FOR_TEMPLATES=!0", "SAFE_FOR_TEMPLATES||!1", "a.SAFE_FOR_TEMPLATES&&1"]) {
    assert.equal(scan(shape).others.length, 1, shape);
  }
});

test("no advisory waiver reason says the calls pass no options, and each names FORBID_TAGS", () => {
  const text = readFileSync(RECORD, "utf8");
  assert.equal((text.match(/^\[\[advisory_waiver\]\]/gm) ?? []).length, 2);
  assert.deepEqual(waiverProblems(text), []);
  const bad = '[[advisory_waiver]]\nid = "GHSA-1"\nreason = "its sanitize calls pass no options, ADD_TAGS"\n';
  assert.equal(waiverProblems(bad).length, 2);
  assert.equal(waiverProblems('[[advisory_waiver]]\nid = "GHSA-2"\nreason = "pass option sets of FORBID_TAGS"\n').length, 0);
});

test("the recorded key list holds the probe's keys and deterministicIDSeed", () => {
  const probe = readFileSync(fileURLToPath(new URL("../../hex/tests/fixtures/t11/boot/probe-keys.txt", import.meta.url)), "utf8").split("\n").filter(Boolean);
  const keys = keysOf(readFileSync(RECORD, "utf8"));
  assert.equal(keys.length, 58);
  assert.deepEqual(keys, [...new Set([...probe, "deterministicIDSeed"])].sort());
});
