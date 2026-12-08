/** An sRGB colour as 0–255 channels. */
export type Rgb = readonly [number, number, number];

function luminance([r, g, b]: Rgb): number {
  const lin = (c: number): number => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** The WCAG 2 contrast ratio of two opaque colours, 1 to 21. */
export function contrastRatio(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

export type Scheme = "light" | "dark";

/** A token pair of the diagram frame; `wash` puts `fg` at 12% over `bg` and measures against that blend. */
export interface FramePair {
  fg: string;
  bg: string;
  min: number;
  wash?: boolean;
}

const FRAME_SURFACES = ["--bg", "--panel", "--panel-2", "--sunk"] as const;

/** C-3531 and C-3506 item 2: strokes 3:1, accents 6:1 on `--panel`, text 4.5:1, in both schemes. */
export const FRAME_PAIRS: readonly FramePair[] = [
  ...FRAME_SURFACES.map((bg) => ({ fg: "--edge", bg, min: 3 })),
  ...(["--brass", "--cyan"] as const).flatMap((fg) => [
    { fg, bg: "--panel", min: 6 },
    // The chip text sits on the node's 12% wash, over whatever lies behind the node.
    ...(["--bg", "--panel", "--sunk"] as const).map((bg) => ({ fg, bg, min: 4.5, wash: true })),
  ]),
  { fg: "--ink", bg: "--panel", min: 4.5 },
  { fg: "--ink", bg: "--panel-2", min: 4.5 },
  { fg: "--ink-2", bg: "--panel", min: 4.5 },
  { fg: "--ink-2", bg: "--sunk", min: 4.5 },
  { fg: "--ink-3", bg: "--panel", min: 4.5 },
  { fg: "--ink-2", bg: "--panel-2", min: 4.5 },
  { fg: "--ink-3", bg: "--panel-2", min: 4.5 },
];

const hex = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as unknown as Rgb;

/** The opaque `light-dark(#rrggbb, #rrggbb)` custom properties of tokens.css, for one scheme. */
export function tokenColours(css: string, scheme: Scheme): Map<string, Rgb> {
  const out = new Map<string, Rgb>();
  for (const m of css.matchAll(/(--[\w-]+):\s*light-dark\(\s*(#[0-9a-fA-F]{6})\s*,\s*(#[0-9a-fA-F]{6})\s*\)/g)) {
    out.set(m[1] as string, hex((scheme === "light" ? m[2] : m[3]) as string));
  }
  return out;
}

/** One line per pair and scheme below its minimum, or naming a token tokens.css does not hold; empty is the pass. */
export function frameContrastFailures(tokensCss: string, pairs: readonly FramePair[] = FRAME_PAIRS): string[] {
  const failures: string[] = [];
  for (const scheme of ["light", "dark"] as const) {
    const colours = tokenColours(tokensCss, scheme);
    for (const { fg, bg, min, wash } of pairs) {
      const [f, b] = [colours.get(fg), colours.get(bg)];
      if (!f || !b) {
        failures.push(`${scheme}: ${f ? bg : fg} is not an opaque light-dark() token`);
        continue;
      }
      const under = wash ? (f.map((c, i) => Math.round(c * 0.12 + (b[i] as number) * 0.88)) as unknown as Rgb) : b;
      const ratio = contrastRatio(f, under);
      if (ratio < min) failures.push(`${scheme}: ${fg} on ${wash ? "wash over " : ""}${bg} is ${ratio.toFixed(2)}:1, needs ${String(min)}:1`);
    }
  }
  return failures;
}

/** WCAG 1.4.3: 3:1 for large text (18 pt, or 14 pt bold), else 4.5:1; points as axe counts them. */
export function requiredRatio(fontPx: number, weight: number): number {
  const pt = Math.ceil(fontPx * 72) / 96;
  const large = weight >= 700 ? pt >= 14 : pt >= 18;
  return large ? 3 : 4.5;
}
