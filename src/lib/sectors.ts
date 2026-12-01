// Rows of the sector overview. Pure functions, covered by sectors.test.ts.
import type { Tone } from "./tone";

export type SectorFlag = "yellow" | "doubleYellow";
export type SectorOverview = {
  highest: number;
  flagged: Array<{ sector: number; flag: SectorFlag }>;
};
export type SectorRow = { sector: number; flag: SectorFlag | "clear" };

/**
 * One row per sector: 1..max(minimumRows, highest reported sector).
 * Sectors that are not flagged are "clear".
 */
export function buildRows(overview: SectorOverview | null, minimumRows: number): SectorRow[] {
  const flags = new Map<number, SectorFlag>();
  for (const item of overview?.flagged ?? []) flags.set(item.sector, item.flag);
  const highestFlagged = Math.max(0, ...flags.keys());
  const count = Math.max(
    1,
    Math.floor(minimumRows) || 0,
    overview?.highest ?? 0,
    highestFlagged,
  );
  return Array.from({ length: count }, (_, i) => ({
    sector: i + 1,
    flag: flags.get(i + 1) ?? "clear",
  }));
}

export function sectorTone(flag: SectorFlag | "clear"): Tone {
  return flag === "clear" ? "green" : "yellow";
}
