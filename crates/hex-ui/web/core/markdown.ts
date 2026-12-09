// A small markdown subset for message text from an agent or another browser. Text is parsed into a tree of an
// allowlisted shape and built with createElement and text nodes: no markup string ever reaches the DOM.
// Supported: `code`, **bold**, *italic*, _italic_, [text](http(s) or /relative url), line breaks, "- " and "1. "
// lists, fenced code. Headings, images, raw HTML and tables stay literal text.

export type Node =
  | { t: "text"; s: string }
  | { t: "code" | "strong" | "em"; c: Node[] }
  | { t: "a"; href: string; c: Node[] }
  | { t: "br" }
  | { t: "ul" | "ol"; items: Node[][] }
  | { t: "pre"; s: string };

// shortcut: past this many characters the text stays plain; the scan for a closing marker is quadratic.
const MAX_LENGTH = 20_000;
const MAX_DEPTH = 4;
const PUNCT = /[\\`*_[\]()#+\-.!<>{}|~]/;

export function safeHref(url: string): boolean {
  return /^(https?:\/\/[^\s<>"']+|\/(?![/\\])[^\s<>"']*)$/i.test(url);
}

const isWord = (ch: string | undefined): boolean => ch !== undefined && /[\p{L}\p{N}]/u.test(ch);

function find(s: string, mark: string, from: number): number {
  for (let i = s.indexOf(mark, from); i !== -1; i = s.indexOf(mark, i + 1)) {
    if (mark.length > 1 || (s[i + 1] !== mark && s[i - 1] !== mark)) return i;
  }
  return -1;
}

export function parseInline(s: string, depth = 0, inLink = false): Node[] {
  const out: Node[] = [];
  let buf = "";
  const flush = (): void => {
    if (buf !== "") out.push({ t: "text", s: buf });
    buf = "";
  };
  const wrap = (t: "strong" | "em", inner: string, end: number): number => {
    flush();
    out.push({ t, c: parseInline(inner, depth + 1, inLink) });
    return end;
  };
  let i = 0;
  while (i < s.length) {
    const ch = s.charAt(i);
    const rest = s.slice(i);
    if (ch === "\\" && i + 1 < s.length && PUNCT.test(s.charAt(i + 1))) {
      buf += s.charAt(i + 1);
      i += 2;
    } else if (ch === "`") {
      const run = /^`+/.exec(rest)?.[0] ?? "`";
      let end = s.indexOf(run, i + run.length);
      while (end !== -1 && s[end + run.length] === "`") end = s.indexOf(run, end + run.length + 1);
      if (end === -1) {
        buf += run;
        i += run.length;
      } else {
        flush();
        out.push({ t: "code", c: [{ t: "text", s: s.slice(i + run.length, end).trim() }] });
        i = end + run.length;
      }
    } else if (depth < MAX_DEPTH && (rest.startsWith("**") || rest.startsWith("__"))) {
      const end = find(s, rest.slice(0, 2), i + 3);
      if (end === -1 || (ch === "_" && (isWord(s[i - 1]) || isWord(s[end + 2])))) {
        buf += rest.slice(0, 2);
        i += 2;
      } else i = wrap("strong", s.slice(i + 2, end), end + 2);
    } else if (depth < MAX_DEPTH && (ch === "*" || ch === "_")) {
      const end = find(s, ch, i + 2);
      if (end === -1 || s[i + 1] === " " || (ch === "_" && (isWord(s[i - 1]) || isWord(s[end + 1])))) {
        buf += ch;
        i += 1;
      } else i = wrap("em", s.slice(i + 1, end), end + 1);
    } else if (ch === "[" && !inLink && depth < MAX_DEPTH) {
      const mid = /^\[([^\]]+)\]\(([^()\s]+)\)/.exec(rest);
      if (mid?.[1] !== undefined && mid[2] !== undefined && safeHref(mid[2])) {
        flush();
        out.push({ t: "a", href: mid[2], c: parseInline(mid[1], depth + 1, true) });
        i += mid[0].length;
      } else {
        buf += ch;
        i += 1;
      }
    } else {
      buf += ch;
      i += 1;
    }
  }
  flush();
  return out;
}

// Blocks, flattened: a paragraph is an inline run, a line break is a <br>, so the result sits in a span or a <p>.
export function parseMarkdown(text: string, inline = false): Node[] {
  if (text.length > MAX_LENGTH) return [{ t: "text", s: text }];
  if (inline) return parseInline(text.replace(/\s*\n\s*/g, " ").trim());
  const out: Node[] = [];
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  let list: { t: "ul" | "ol"; items: Node[][] } | undefined;
  let gap = false;
  const para = (): boolean => out.length > 0 && out[out.length - 1]?.t !== "ul" && out[out.length - 1]?.t !== "ol";
  for (let n = 0; n < lines.length; n += 1) {
    const line = lines[n] ?? "";
    const fence = /^\s*(`{3,})/.exec(line);
    const item = /^\s*(?:([-*+])|\d+[.)])\s+(.*)$/.exec(line);
    if (fence?.[1] !== undefined) {
      const body: string[] = [];
      n += 1;
      while (n < lines.length && !(lines[n] ?? "").trim().startsWith(fence[1])) {
        body.push(lines[n] ?? "");
        n += 1;
      }
      out.push({ t: "pre", s: body.join("\n") });
      list = undefined;
      gap = false;
    } else if (item?.[2] !== undefined) {
      const kind = item[1] === undefined ? "ol" : "ul";
      if (list?.t !== kind) {
        list = { t: kind, items: [] };
        out.push(list);
      }
      list.items.push(parseInline(item[2]));
      gap = false;
    } else if (line.trim() === "") {
      gap = true;
      list = undefined;
    } else {
      list = undefined;
      if (para()) out.push({ t: "br" });
      if (gap && para()) out.push({ t: "br" });
      out.push(...parseInline(line.trim()));
      gap = false;
    }
  }
  return out;
}

function build(nodes: Node[]): globalThis.Node[] {
  return nodes.map((node) => {
    if (node.t === "text") return document.createTextNode(node.s);
    if (node.t === "br") return document.createElement("br");
    if (node.t === "pre") {
      const pre = document.createElement("pre");
      const code = document.createElement("code");
      code.textContent = node.s;
      pre.append(code);
      return pre;
    }
    if ("items" in node) {
      const list = document.createElement(node.t);
      for (const item of node.items) {
        const li = document.createElement("li");
        li.append(...build(item));
        list.append(li);
      }
      return list;
    }
    const el = document.createElement(node.t);
    if (node.t === "a") {
      el.setAttribute("href", node.href);
      el.setAttribute("rel", "noopener noreferrer");
    }
    el.append(...build(node.c));
    return el;
  });
}

// Renders `text` into `host`, replacing its children. A text without markup stays one text node.
export function renderMarkdown(host: HTMLElement, text: string, inline = false): void {
  const nodes = parseMarkdown(text, inline);
  const only = nodes[0];
  if (nodes.length === 1 && only?.t === "text") host.textContent = only.s;
  else host.replaceChildren(...build(nodes));
  host.dataset["md"] = host.textContent;
}

// Message text the server and the live events put into these elements as plain text.
const TARGETS =
  "hex-thread [data-field=text], hex-inbox [data-field=excerpt], hex-inbox [data-field=body], hex-decision [data-field=answer]";

// A host holding one text node that is not what the last render left there is new plain text.
function check(host: Element): void {
  const only = host.firstChild;
  if (!(host instanceof HTMLElement) || only?.nodeType !== 3 || host.childNodes.length !== 1) return;
  if (only.textContent === host.dataset["md"]) return;
  renderMarkdown(host, only.textContent ?? "", host.matches("[data-field=excerpt], [data-field=answer]"));
}

function sweep(root: Element | Document): void {
  if (root instanceof Element && root.matches(TARGETS)) check(root);
  for (const host of root.querySelectorAll(TARGETS)) check(host);
}

// Server-rendered, cloned and live-updated message text all enter as plain text, so one observer covers them.
export function installMarkdown(): void {
  sweep(document);
  new MutationObserver((records) => {
    for (const record of records) {
      if (record.type === "characterData") sweep(record.target.parentElement ?? document);
      else if (record.target instanceof Element && record.target.matches(TARGETS)) check(record.target);
      for (const added of record.addedNodes) if (added instanceof Element) sweep(added);
    }
  }).observe(document.documentElement, { childList: true, subtree: true, characterData: true });
}
