import { humanTime, nextDelay } from "../core/reltime.ts";

// <hex-time datetime="RFC 3339">fallback text</hex-time>: shows "5 seconds ago", a local clock time or a date by age, the full local time in `title`; one shared timer.
const live = new Set<HexTime>();
let timer: ReturnType<typeof setTimeout> | undefined;

function schedule(): void {
  clearTimeout(timer);
  timer = undefined;
  if (live.size === 0) return;
  const now = Date.now();
  let delay = Infinity;
  for (const element of live) {
    element.render(now);
    delay = Math.min(delay, nextDelay(now - element.stamp()));
  }
  timer = setTimeout(schedule, delay);
}

export class HexTime extends HTMLElement {
  static observedAttributes = ["datetime"];

  connectedCallback(): void {
    live.add(this);
    schedule();
  }

  disconnectedCallback(): void {
    live.delete(this);
  }

  attributeChangedCallback(): void {
    if (this.isConnected) schedule();
  }

  stamp(): number {
    return Date.parse(this.getAttribute("datetime") ?? "");
  }

  render(now: number): void {
    const stamp = this.stamp();
    // An absent or unparsable stamp keeps the server's text.
    if (Number.isNaN(stamp)) return;
    const text = humanTime(stamp, now);
    if (this.textContent !== text) this.textContent = text;
    this.title = new Date(stamp).toLocaleString(undefined, { dateStyle: "full", timeStyle: "medium" });
  }
}
