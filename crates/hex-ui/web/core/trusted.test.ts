import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";

import { POLICY_NAME, parseHtml } from "./trusted.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

// A template whose content is the markup it was given, so the test sees what reached the sink.
function fakeDocument(): void {
  Reflect.set(globalThis, "document", {
    createElement: () => {
      const template = { content: "", set innerHTML(value: string) { template.content = value; } };
      return template;
    },
  });
}

test("without Trusted Types the markup still goes through the template", () => {
  fakeDocument();
  Reflect.set(globalThis, "window", {});
  assert.equal(parseHtml("<b>x</b>"), "<b>x</b>");
});

test("with Trusted Types the hex-morph policy is created once and its output is used", () => {
  fakeDocument();
  const created: string[] = [];
  Reflect.set(globalThis, "window", {
    trustedTypes: {
      createPolicy(name: string, rules: { createHTML(input: string): string }) {
        created.push(name);
        return { createHTML: (input: string) => `trusted:${rules.createHTML(input)}` };
      },
    },
  });
  assert.equal(parseHtml("<i>a</i>"), "trusted:<i>a</i>");
  assert.equal(parseHtml("<i>b</i>"), "trusted:<i>b</i>");
  assert.deepEqual(created, [POLICY_NAME]);
});
