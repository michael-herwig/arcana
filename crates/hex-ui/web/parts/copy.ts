// Registers the copy-button and heading copy-link actions.
import { registerAction } from "../core/actions.ts";
import { announce } from "../core/announce.ts";

// C0 and C1 controls except tab and newline, and the bidi controls.
const HIDDEN = /(?![\t\n])[\p{Cc}\u061C\u200E\u200F\u202A-\u202E\u2066-\u2069]/gu;

async function write(text: string, done: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    announce(done);
  } catch (error) {
    console.warn("clipboard write failed", error);
    announce("Copy failed. Select the text and copy it by hand.");
  }
}

// The text of a block without the words the server added for readers (data-proj="skip"); a console
// block gives its commands only: the prompt and the output stay behind.
function copyText(source: Element): string {
  const copy = source.cloneNode(true);
  if (!(copy instanceof Element)) return "";
  for (const extra of copy.querySelectorAll('[data-proj="skip"], .ps')) extra.remove();
  const commands = copy.querySelectorAll(".cmd");
  return (commands.length === 0 ? [copy] : [...commands]).map((el) => el.textContent).join("");
}

export function registerCopy(): void {
  registerAction("copy", ({ type, control }) => {
    if (type !== "click") return;
    const id = control.dataset["copy"];
    const source = id === undefined ? null : document.getElementById(id);
    if (source === null) {
      announce("Copy failed. There is nothing to copy here.");
      return;
    }
    const raw = copyText(source);
    const text = raw.replace(HIDDEN, "");
    const hidden = raw.length - text.length;
    void write(text, hidden === 0 ? "Copied" : `Copied; ${String(hidden)} hidden character${hidden === 1 ? "" : "s"} removed`);
  });

  registerAction("copy-link", ({ type, event, control }) => {
    if (type !== "click") return;
    event.preventDefault();
    const url = new URL(control.getAttribute("href") ?? "", document.location.href);
    void write(url.href, "Link copied");
  });
}
