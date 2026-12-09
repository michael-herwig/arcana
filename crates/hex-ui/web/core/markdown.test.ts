import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { type Node, parseInline, parseMarkdown, safeHref } from "./markdown.ts";

const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

const TAGS = new Set(["text", "code", "strong", "em", "a", "br", "ul", "ol", "pre"]);

function walk(nodes: Node[], visit: (node: Node) => void): void {
  for (const node of nodes) {
    visit(node);
    if ("c" in node) walk(node.c, visit);
    if ("items" in node) for (const item of node.items) walk(item, visit);
  }
}

function audit(nodes: Node[]): void {
  walk(nodes, (node) => {
    assert.ok(TAGS.has(node.t), node.t);
    if (node.t === "a") assert.match(node.href, /^(https?:\/\/|\/(?![/\\]))/);
  });
}

test("inline code, bold and italic", () => {
  assert.deepEqual(parseInline("see `main` now"), [
    { t: "text", s: "see " },
    { t: "code", c: [{ t: "text", s: "main" }] },
    { t: "text", s: " now" },
  ]);
  assert.deepEqual(parseInline("**b** and *i* and _j_"), [
    { t: "strong", c: [{ t: "text", s: "b" }] },
    { t: "text", s: " and " },
    { t: "em", c: [{ t: "text", s: "i" }] },
    { t: "text", s: " and " },
    { t: "em", c: [{ t: "text", s: "j" }] },
  ]);
});

test("code keeps markers literal; nested backticks use a longer run", () => {
  assert.deepEqual(parseInline("`**x**`"), [{ t: "code", c: [{ t: "text", s: "**x**" }] }]);
  assert.deepEqual(parseInline("``a`b``"), [{ t: "code", c: [{ t: "text", s: "a`b" }] }]);
});

test("unclosed markers stay text", () => {
  for (const s of ["`a", "**a", "*a", "_a", "[a](", "[a](http://x", "snake_case_name", "2 * 3 * 4"]) {
    const nodes = parseInline(s);
    assert.deepEqual(nodes, [{ t: "text", s }]);
  }
});

test("links: http, https and root-relative only", () => {
  assert.equal(parseInline("[x](https://a.b/c)")[0]?.t, "a");
  assert.equal(parseInline("[x](/r/a.md#c-1)")[0]?.t, "a");
  for (const bad of ["javascript:alert(1)", "JaVaScRiPt:alert(1)", "data:text/html,x", "//evil.example", "/\\evil", "vbscript:x", "ftp://x"]) {
    const nodes = parseInline(`[x](${bad})`);
    assert.ok(nodes.every((n) => n.t === "text"), bad);
    assert.equal(safeHref(bad), false);
  }
});

test("hostile input yields only allowed nodes", () => {
  for (const s of [
    "<img src=x onerror=alert(1)>",
    "<script>alert(1)</script> **<b>x</b>**",
    "[<img onerror=alert(1)>](https://x.y)",
    "[a](https://x.y \"onclick=1\")",
    "![img](https://x.y/a.png)",
    "# heading\n| a | b |\n|---|---|",
    "[[x](https://a.b)](https://c.d)",
    "*".repeat(5000),
    "`".repeat(5001),
  ]) {
    const nodes = parseMarkdown(s);
    audit(nodes);
  }
  assert.deepEqual(parseInline("<img onerror=x>"), [{ t: "text", s: "<img onerror=x>" }]);
});

test("links do not nest", () => {
  const a = parseInline("[[x](https://a.b)](https://c.d)");
  let anchors = 0;
  walk(a, (n) => {
    if (n.t === "a") anchors += 1;
  });
  assert.ok(anchors <= 1);
});

test("blocks: breaks, lists and fences", () => {
  assert.deepEqual(parseMarkdown("a\nb"), [{ t: "text", s: "a" }, { t: "br" }, { t: "text", s: "b" }]);
  assert.deepEqual(parseMarkdown("a\n\nb"), [{ t: "text", s: "a" }, { t: "br" }, { t: "br" }, { t: "text", s: "b" }]);
  const list = parseMarkdown("- one\n- `two`\n1. n");
  assert.deepEqual(list.map((n) => n.t), ["ul", "ol"]);
  assert.deepEqual(parseMarkdown("```sh\n<b>x</b>\n```"), [{ t: "pre", s: "<b>x</b>" }]);
  assert.deepEqual(parseMarkdown("```\nopen"), [{ t: "pre", s: "open" }]);
});

test("inline mode is one line", () => {
  assert.deepEqual(parseMarkdown("a\n- `b`", true).map((n) => n.t), ["text", "code"]);
});

test("escapes and oversize text", () => {
  assert.deepEqual(parseInline("\\*a\\*"), [{ t: "text", s: "*a*" }]);
  assert.deepEqual(parseMarkdown("`x`".repeat(8000)).map((n) => n.t), ["text"]);
});
