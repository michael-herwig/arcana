// Lands a link's `#fragment`: focus on its target, and for an id the page no
// longer has, a notice and focus on the nearest heading, else the page's h1.

export const MISSING = "This item changed since the link was made.";

// The heading whose id shares the most leading dash-separated words with `id`.
export function nearestHeading(id: string, headings: readonly string[]): string | undefined {
  const words = id.split("-");
  let best: string | undefined;
  let bestLength = 0;
  for (const heading of headings) {
    const other = heading.split("-");
    let shared = 0;
    while (shared < words.length && shared < other.length && words[shared] === other[shared]) shared += 1;
    if (shared > bestLength) {
      best = heading;
      bestLength = shared;
    }
  }
  return best;
}

function fragmentId(hash: string): string {
  const raw = hash.slice(1);
  try {
    return decodeURIComponent(raw);
  } catch {
    return raw;
  }
}

function focusHeading(target: HTMLElement): void {
  if (!target.hasAttribute("tabindex") && !target.matches("a[href], button, input, textarea, select")) {
    target.setAttribute("tabindex", "-1");
  }
  target.focus();
}

function showNotice(): void {
  const main = document.querySelector("main");
  if (main === null || main.querySelector("[data-notice=anchor]") !== null) return;
  const note = document.createElement("p");
  note.setAttribute("role", "status");
  note.setAttribute("data-notice", "anchor");
  const glyph = document.createElement("span");
  glyph.className = "glyph";
  glyph.setAttribute("data-s", "open");
  glyph.textContent = "Moved";
  note.append(glyph, ` ${MISSING}`);
  main.prepend(note);
}

export function landOnFragment(): void {
  const { hash } = window.location;
  const id = fragmentId(hash);
  if (id === "" || id === "top") return;
  const target = document.getElementById(id);
  if (target !== null) {
    focusHeading(target);
    return;
  }
  const headings = [...document.querySelectorAll<HTMLElement>("main :is(h1, h2, h3, h4, h5, h6)[id]")];
  const near = nearestHeading(
    id,
    headings.map((heading) => heading.id),
  );
  const heading = headings.find((candidate) => candidate.id === near) ?? document.querySelector<HTMLElement>("main h1");
  showNotice();
  if (heading !== null) {
    focusHeading(heading);
    heading.scrollIntoView();
  }
}

export function installAnchors(): void {
  landOnFragment();
  window.addEventListener("hashchange", landOnFragment);
}
