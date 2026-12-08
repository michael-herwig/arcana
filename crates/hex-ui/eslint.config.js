import { defineConfig } from "eslint/config";
import tseslint from "typescript-eslint";

// The only file allowed to touch an HTML sink: server HTML enters the DOM
// through its Trusted Types policy.
const TRUSTED = "web/core/trusted.ts";

const sink = (property) => ({
  property,
  message: `Use the hex-morph Trusted Types policy in ${TRUSTED}; no other file writes HTML.`,
});

const SINKS = [
  "innerHTML",
  "outerHTML",
  "insertAdjacentHTML",
  "setHTMLUnsafe",
  "createContextualFragment",
  "parseFromString",
  "srcdoc",
];
const DOCUMENT_WRITES = ["write", "writeln"].map((property) => ({
  object: "document",
  property,
  message: "Use the hex-morph Trusted Types policy; no other file writes HTML.",
}));
const restricted = (names) => ["error", ...names.map(sink), ...DOCUMENT_WRITES];

export default defineConfig(
  // Build output and tool output only (a shipped file never goes here).
  {
    ignores: [
      "node_modules/",
      "assets/hex.js",
      "assets/hex-diagram.js",
      "assets/hex.css",
      "assets/gate-*.js",
      "oracle/",
      "frame/dist/",
      "frame/vendor/",
      "test-results/",
      "playwright-report/",
    ],
  },
  {
    files: ["**/*.ts"],
    extends: [tseslint.configs.strictTypeChecked],
    languageOptions: {
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
      },
    },
    rules: {
      "@typescript-eslint/no-floating-promises": "error",
      "@typescript-eslint/consistent-type-imports": "error",
      "@typescript-eslint/no-import-type-side-effects": "error",
      "@typescript-eslint/no-unused-vars": [
        "error",
        { argsIgnorePattern: "^_", varsIgnorePattern: "^_" },
      ],
    },
  },
  // The .mjs gate scripts and this file are plain JavaScript.
  {
    files: ["**/*.{js,mjs}"],
    extends: [tseslint.configs.strict],
  },
  {
    files: ["**/*.{ts,js,mjs}"],
    rules: { "no-restricted-properties": restricted(SINKS) },
  },
  {
    files: [TRUSTED],
    rules: { "no-restricted-properties": "off" },
  },
  // The sandboxed frame has no Trusted Types policy; boot.ts inserts Mermaid's own sanitised SVG with innerHTML.
  {
    files: ["web/frame/boot.ts"],
    rules: { "no-restricted-properties": restricted(SINKS.filter((s) => s !== "innerHTML")) },
  },
);
