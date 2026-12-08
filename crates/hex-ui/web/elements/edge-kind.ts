export type EdgeKind = "done" | "feed" | "wait" | "block";

function isMerged(state: string | undefined): boolean {
  return state === "merged" || state === "done";
}

// The edge look follows its two ends; the server and this rule must agree.
export function edgeKind(from: string | undefined, to: string | undefined): EdgeKind {
  if (from === "failed") return "block";
  if (!isMerged(from)) return "wait";
  if (to === "active") return "feed";
  if (to === "pending" || to === "parked") return "wait";
  return "done";
}
