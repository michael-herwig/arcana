import { HexElement } from "../core/element.ts";

const SVG = "http://www.w3.org/2000/svg";

// 12 by 12 glyphs, drawn from currentColor so forced colours can recolour them.
const ICONS: Readonly<Record<string, string>> = {
  note: "M6 .7a5.3 5.3 0 1 0 0 10.6 5.3 5.3 0 1 0 0-10.6zM6 2.1a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 1 1 0-7.8zM5.3 5.2h1.4v3.4H5.3zM6 2.9a.85.85 0 1 0 0 1.7.85.85 0 1 0 0-1.7z",
  tip: "M1.15 7.09 4.88 10.57 10.92 3.41 9.48 2.19 4.72 8.83 2.45 5.71z",
  important: "M6 .2 11.8 6 6 11.8.2 6zM6 1.9 10.1 6 6 10.1 1.9 6zM6 4.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 1 0 0-3.4z",
  warning: "M6 .8 11.4 10.6H.6zM5.3 4h1.4v3.2H5.3zM6 8a.8.8 0 1 0 0 1.6A.8.8 0 1 0 6 8z",
  caution: "M2.5 1.2 6 4.7 9.5 1.2 10.8 2.5 7.3 6 10.8 9.5 9.5 10.8 6 7.3 2.5 10.8 1.2 9.5 4.7 6 1.2 2.5z",
};

export class HexCallout extends HexElement {
  protected override upgrade(): void {
    const kind = this.getAttribute("kind") ?? "note";
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("class", "icon");
    svg.setAttribute("viewBox", "0 0 12 12");
    svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("fill-rule", "evenodd");
    path.setAttribute("d", ICONS[kind] ?? ICONS["note"] ?? "");
    svg.append(path);
    this.prepend(svg);

    const title = this.getAttribute("title");
    if (title !== null && title !== "") {
      const heading = document.createElement("strong");
      heading.className = "hex-callout-title";
      heading.textContent = title;
      svg.after(heading);
    }
  }
}
