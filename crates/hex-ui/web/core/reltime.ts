// Relative time for `<hex-time>`: pure, so node tests it without a DOM.
const UNITS: readonly (readonly [Intl.RelativeTimeFormatUnit, number])[] = [
  ["year", 365 * 86_400],
  ["month", 30 * 86_400],
  ["day", 86_400],
  ["hour", 3600],
  ["minute", 60],
  ["second", 1],
];

const formatter = new Intl.RelativeTimeFormat("en", { numeric: "auto" });

// "5 seconds ago", "1 minute ago", "3 hours ago"; a clock skew into the future reads as now.
export function relativeTime(then: number, now: number): string {
  const seconds = Math.max(0, Math.floor((now - then) / 1000));
  for (const [unit, size] of UNITS) {
    if (seconds >= size || unit === "second") return formatter.format(-Math.floor(seconds / size), unit);
  }
  return "";
}

// Milliseconds until the text of a stamp this old can change: the cadence grows with age.
export function nextDelay(ageMs: number): number {
  const seconds = Math.max(0, ageMs) / 1000;
  if (seconds < 60) return 5000;
  if (seconds < 3600) return 30_000;
  if (seconds < 86_400) return 300_000;
  return 3_600_000;
}
