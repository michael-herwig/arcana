// The pure filter, sort and count rules of the home records table; no DOM, so node tests load it.
export interface Row {
  type: string;
  title: string;
  path: string;
  state: string;
  open: string;
  updated: string;
}

export type SortKey = keyof Row;
export type SortDir = "ascending" | "descending";

// True when the row matches the search words (title or path) and, if any type is on, one of them.
export function matches(row: Row, query: string, types: ReadonlySet<string>): boolean {
  const needle = query.trim().toLowerCase();
  if (types.size > 0 && !types.has(row.type)) return false;
  return needle === "" || `${row.title} ${row.path}`.toLowerCase().includes(needle);
}

// A new array in the order of `key`; empty values go last in either direction, ties by path.
export function sortRows(rows: readonly Row[], key: SortKey, dir: SortDir): Row[] {
  const sign = dir === "ascending" ? 1 : -1;
  return [...rows].sort((a, b) => {
    const x = a[key];
    const y = b[key];
    if (x !== y && (x === "" || y === "")) return x === "" ? 1 : -1;
    const order = key === "open" ? Number(x) - Number(y) : x.localeCompare(y, undefined, { numeric: true });
    return order === 0 ? a.path.localeCompare(b.path) : order * sign;
  });
}

export function countText(shown: number, total: number): string {
  const word = total === 1 ? "record" : "records";
  return shown === total ? `${String(total)} ${word}` : `${String(shown)} of ${String(total)} ${word}`;
}

// Numbers read newest or largest first.
export function firstDir(key: SortKey): SortDir {
  return key === "updated" || key === "open" ? "descending" : "ascending";
}
