// Where the inbox goes once the row at `at` of `count` is worked through: the next row, else the previous one.
export function successor(count: number, at: number): number | undefined {
  if (at < 0 || at >= count) return undefined;
  if (at + 1 < count) return at + 1;
  return at > 0 ? at - 1 : undefined;
}
