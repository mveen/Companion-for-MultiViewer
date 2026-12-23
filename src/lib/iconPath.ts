/** Tabler starts each icon with an empty square that only keeps its size. */
const SIZE_SQUARE = "M0 0h24v24H0z";

/** The path data of an icon (24 × 24, drawn with lines); "" when it has none. */
export function iconPath(svg: string): string {
  return [...svg.matchAll(/<path\b[^>]*?\sd="([^"]+)"/g)]
    .map((m) => m[1])
    .filter((d) => d !== SIZE_SQUARE)
    .join(" ");
}
