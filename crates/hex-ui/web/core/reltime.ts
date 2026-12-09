// Relative time for `<hex-time>`: pure, so node tests it without a DOM.
const UNITS: readonly (readonly [Intl.RelativeTimeFormatUnit, number])[] = [
  ["year", 365 * 86_400],
  ["month", 30 * 86_400],
  ["day", 86_400],
  ["hour", 3600],
  ["minute", 60],
  ["second", 1],
];

const formatter = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

// "5 seconds ago", "1 minute ago", "3 hours ago"; a clock skew into the future reads as now.
export function relativeTime(then: number, now: number): string {
  const seconds = Math.max(0, Math.floor((now - then) / 1000));
  for (const [unit, size] of UNITS) {
    if (seconds >= size || unit === "second") return formatter.format(-Math.floor(seconds / size), unit);
  }
  return "";
}

const clock = (locale: string | undefined, timeZone: string | undefined): Intl.DateTimeFormat =>
  new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", timeZone });

// The calendar day of a stamp in the zone, as a sortable key.
const dayOf = (ms: number, timeZone: string | undefined): string =>
  new Intl.DateTimeFormat("en-CA", { year: "numeric", month: "2-digit", day: "2-digit", timeZone }).format(ms);

// The age picks the form: "12 seconds ago", "5 minutes ago", "14:32", "yesterday 14:32", "8 Dec, 14:32", "8 Dec 2025".
// `locale` and `timeZone` default to the browser's. shortcut: yesterday is the day 24 h back, so a DST day can
// misfile the first or last hour; upgrade when that matters.
export function humanTime(then: number, now: number, locale?: string, timeZone?: string): string {
  if (now - then < 3_600_000) return relativeTime(then, now);
  const at = clock(locale, timeZone).format(then);
  const day = dayOf(then, timeZone);
  if (day === dayOf(now, timeZone)) return at;
  if (day === dayOf(now - 86_400_000, timeZone)) {
    return `${new Intl.RelativeTimeFormat(locale, { numeric: "auto" }).format(-1, "day")} ${at}`;
  }
  if (day.slice(0, 4) === dayOf(now, timeZone).slice(0, 4)) {
    return new Intl.DateTimeFormat(locale, {
      day: "numeric",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
      timeZone,
    }).format(then);
  }
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", year: "numeric", timeZone }).format(then);
}

// Milliseconds until the text of a stamp this old can change: the cadence grows with age.
export function nextDelay(ageMs: number): number {
  const seconds = Math.max(0, ageMs) / 1000;
  if (seconds < 60) return 5000;
  if (seconds < 3600) return 30_000;
  if (seconds < 86_400) return 300_000;
  return 3_600_000;
}
