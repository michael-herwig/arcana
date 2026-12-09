const DEBOUNCE_MS = 500;

// A toast stays at least this long (WCAG 2.2.1) and is checked again while
// hovered or focused, so the pause needs no listeners.
const TOAST_MS = 5000;
const HELD_RECHECK_MS = 1000;
// A burst of failures keeps the newest toasts; the live region still gets every message.
const MAX_TOASTS = 4;

let timer: ReturnType<typeof setTimeout> | undefined;

// Writes into the page's one polite live region. The latest message in a burst
// wins, so a screen reader hears one announcement, not a queue. Toasts live in
// a separate container: writing here never touches them.
export function announce(message: string): void {
  clearTimeout(timer);
  timer = setTimeout(() => {
    const region = document.querySelector("hex-status");
    if (region === null) {
      timer = undefined;
      return;
    }
    // A repeated message is re-announced only if the region changed in between.
    region.textContent = "";
    timer = setTimeout(() => {
      timer = undefined;
      region.textContent = message;
    }, 0);
  }, DEBOUNCE_MS);
}

export type Tone = "ok" | "ask" | "live" | "fail";

// Each tone pairs a glyph state with a word, so colour is never the only cue.
const TONES: Record<Tone, { state: string; word: string }> = {
  ok: { state: "done", word: "Done" },
  ask: { state: "open", word: "Needs you" },
  live: { state: "active", word: "Live" },
  fail: { state: "failed", word: "Failed" },
};

function expire(toast: HTMLElement, after: number): void {
  setTimeout(() => {
    if (!toast.isConnected) return;
    if (toast.matches(":hover, :focus-within")) expire(toast, HELD_RECHECK_MS);
    else toast.remove();
  }, after);
}

// A visible, self-dismissing copy of a message. The same text goes to the
// live region, which is what a screen reader hears.
export function showToast(message: string, tone: Tone = "ok", href?: string): void {
  announce(message);
  const host = document.querySelector("[data-toasts]");
  if (host === null) return;
  const toast = document.createElement("div");
  toast.className = "toast";
  toast.setAttribute("data-tone", tone);

  const glyph = document.createElement("span");
  glyph.className = "glyph";
  glyph.setAttribute("data-s", TONES[tone].state);
  glyph.textContent = TONES[tone].word;

  const text = document.createElement("span");
  text.className = "toast-text";
  if (href === undefined) {
    text.textContent = message;
  } else {
    const link = document.createElement("a");
    link.href = href;
    link.textContent = message;
    text.append(link);
  }

  const dismiss = document.createElement("button");
  dismiss.type = "button";
  dismiss.className = "btn btn-g btn-i";
  dismiss.setAttribute("data-act", "toast.dismiss");
  dismiss.setAttribute("aria-label", "Dismiss");
  // An icon, not a "x" character: visible text would have to match the accessible name.
  const mark = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  mark.setAttribute("class", "icon");
  mark.setAttribute("viewBox", "0 0 12 12");
  mark.setAttribute("aria-hidden", "true");
  mark.setAttribute("focusable", "false");
  const cross = document.createElementNS("http://www.w3.org/2000/svg", "path");
  cross.setAttribute("d", "M2.5 2.5l7 7M9.5 2.5l-7 7");
  cross.setAttribute("stroke", "currentColor");
  cross.setAttribute("stroke-width", "1.6");
  mark.append(cross);
  dismiss.append(mark);

  toast.append(glyph, text, dismiss);
  host.append(toast);
  for (const old of [...host.querySelectorAll(".toast")].slice(0, -MAX_TOASTS)) old.remove();
  expire(toast, TOAST_MS);
}

let noteCount = 0;

// A failed action is shown on its own control, never only in a toast: the
// control gets a visible note it is described by, and a fail toast repeats it.
export function reportFailure(control: HTMLElement, message: string): void {
  clearFailure(control);
  noteCount += 1;
  const note = document.createElement("span");
  note.className = "glyph fail-note";
  note.id = `fail-note-${String(noteCount)}`;
  note.setAttribute("data-s", "failed");
  note.textContent = message;
  control.setAttribute("data-failed", "");
  control.setAttribute("aria-describedby", note.id);
  control.after(note);
  showToast(message, "fail");
}

export function clearFailure(control: HTMLElement): void {
  const id = control.getAttribute("aria-describedby");
  control.removeAttribute("data-failed");
  if (id?.startsWith("fail-note-") !== true) return;
  control.removeAttribute("aria-describedby");
  document.getElementById(id)?.remove();
}
