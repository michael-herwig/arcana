// JSON with object keys sorted at every depth, so oracle output diffs cleanly.
const sortKeys = (v) =>
  Array.isArray(v)
    ? v.map(sortKeys)
    : v && typeof v === 'object'
      ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, sortKeys(v[k])]))
      : v;

export const stable = (v) => `${JSON.stringify(sortKeys(v), null, 2)}\n`;
