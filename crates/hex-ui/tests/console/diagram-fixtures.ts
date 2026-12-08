// Diagram records for the console specs: sources from the corpus, written into the throwaway
// repository of a `Console` and committed, so the page under test is the server's own markup.

import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import type { Console } from "./harness.ts";

const DIAGRAMS = join(import.meta.dirname, "..", "..", "..", "hex", "tests", "fixtures", "diagrams");

export interface Source {
  name: string;
  src: string;
}

/** The seven release 1 examples: the research note's section 4 blocks, as `note/*.mmd`. */
export function examples(): Source[] {
  const dir = join(DIAGRAMS, "note");
  return readdirSync(dir)
    .filter((file) => file.endsWith(".mmd"))
    .sort()
    .map((file) => ({ name: file, src: readFileSync(join(dir, file), "utf8") }));
}

/** A record of one heading and one `mermaid` fence per source. */
export function recordOf(sources: readonly Source[]): string {
  const blocks = sources.map(({ name, src }) => `## ${name}\n\n\`\`\`mermaid\n${src.trimEnd()}\n\`\`\`\n`);
  return `# Diagrams\n\n${blocks.join("\n")}`;
}

/** Writes and commits `sources` as the record at `path`; resolves to the URL path that opens it. */
export function addDiagramRecord(hex: Console, path: string, sources: readonly Source[]): string {
  hex.editRecord(path, recordOf(sources));
  hex.commit(`diagram record ${path}`);
  return `/r/${path}`;
}
