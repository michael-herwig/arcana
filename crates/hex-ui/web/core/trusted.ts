// The only module eslint lets touch an HTML sink: server HTML enters the DOM
// through the hex-morph Trusted Types policy defined here. The page's CSP
// (`require-trusted-types-for 'script'; trusted-types hex-morph`) rejects any
// other write, so a second sink fails loudly instead of silently.

interface HtmlPolicy {
  createHTML(input: string): unknown;
}

interface PolicyFactory {
  createPolicy(name: string, rules: { createHTML(input: string): string }): HtmlPolicy;
}

export const POLICY_NAME = "hex-morph";

let policy: HtmlPolicy | undefined;

function isFactory(value: unknown): value is PolicyFactory {
  return typeof value === "object" && value !== null && typeof Reflect.get(value, "createPolicy") === "function";
}

// Creating the policy twice throws under this CSP, so it is made once, on
// first use. The server's allowlist already filtered the markup; the policy
// names the one place it may enter.
function htmlPolicy(): HtmlPolicy | undefined {
  if (policy !== undefined) return policy;
  const factory: unknown = Reflect.get(window, "trustedTypes");
  if (!isFactory(factory)) return undefined;
  policy = factory.createPolicy(POLICY_NAME, { createHTML: (input) => input });
  return policy;
}

// Parses server HTML into an inert fragment: a template's content runs no
// script and loads nothing until its nodes join the document.
export function parseHtml(html: string): DocumentFragment {
  const template = document.createElement("template");
  const wrapped: unknown = htmlPolicy()?.createHTML(html) ?? html;
  template.innerHTML = wrapped as string;
  return template.content;
}
