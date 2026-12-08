import { announce } from "../core/announce.ts";
import { registerAction } from "../core/actions.ts";
import type { ActionContext } from "../core/actions.ts";
import { HexElement } from "../core/element.ts";
import { onAck, send } from "../core/socket.ts";
import type { Ack } from "../core/socket.ts";

// The wrapper adds nothing: server HTML is the button, the delegated `press`
// action below does the work for it and for the chrome variants alike.
export class HexButton extends HexElement {}

type Outcome = "applied" | "not_applied" | "error";

const GLYPH: Record<Outcome, string> = { applied: "done", not_applied: "blocked", error: "failed" };

function classify(ack: Ack): Outcome {
  if (ack.outcome === "applied" && ack.ok) return "applied";
  if (ack.outcome === "not_applied") return "not_applied";
  return "error";
}

function describe(kind: Outcome, ack: Ack): string {
  const message = ack.error?.message;
  switch (kind) {
    case "applied":
      return "Applied";
    case "not_applied":
      // A message that already says "again" (the offline one) carries its own next step.
      if (message !== undefined && /\bagain\b/i.test(message)) return message;
      return `${message ?? "Not applied."} Press again to resend.`;
    case "error":
      return message ?? "Outcome unknown. Check the record before pressing again.";
    default: {
      const exhaustive: never = kind;
      return exhaustive;
    }
  }
}

function outcomeFor(button: HTMLElement, id: string): HTMLElement {
  const next = button.nextElementSibling;
  if (next instanceof HTMLElement && next.classList.contains("outcome")) return next;
  const span = document.createElement("span");
  span.className = "outcome glyph";
  span.dataset["proj"] = "skip";
  span.id = `${id}-outcome`;
  button.after(span);
  return span;
}

function clearOutcome(button: HTMLElement): void {
  const next = button.nextElementSibling;
  if (next instanceof HTMLElement && next.classList.contains("outcome")) next.remove();
  button.removeAttribute("aria-describedby");
}

function showOutcome(button: HTMLElement, id: string, ack: Ack): void {
  const kind = classify(ack);
  const text = describe(kind, ack);
  const span = outcomeFor(button, id);
  span.dataset["outcome"] = kind;
  span.dataset["s"] = GLYPH[kind];
  span.textContent = text;
  button.setAttribute("aria-describedby", span.id);
  announce(text);
}

function press({ type, control, path }: ActionContext): void {
  if (type !== "click") return;
  if (control.getAttribute("aria-busy") === "true") return;
  if (control instanceof HTMLButtonElement && control.disabled) return;
  const id = control.closest("hex-button")?.id || control.id;
  if (path === undefined || id === "") {
    console.warn("hex-button has no data-path or id", control);
    announce("This action is not available on this page.");
    return;
  }
  clearOutcome(control);
  const ackId = send("press", { path, control: id }, control);
  onAck(ackId, (ack) => {
    showOutcome(control, id, ack);
  });
}

registerAction("press", press);
