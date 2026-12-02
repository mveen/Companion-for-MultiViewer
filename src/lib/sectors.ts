// Rows of the sector overview. Pure functions, covered by sectors.test.ts.
import type { Tone } from "./tone";

export type SectorFlag = "yellow" | "doubleYellow";
export type SectorOverview = {
  highest: number;
  /** Number of marshal sectors of the circuit (from MultiViewer's circuit data); null until known. */
  total: number | null;
  flagged: Array<{ sector: number; flag: SectorFlag }>;
};
export type SectorRow = { sector: number; flag: SectorFlag | "clear" };

/**
 * One row per sector of the circuit: 1..total. While the total is not known yet, only the
 * sectors that race control has mentioned are shown (1..highest). Never guesses a number.
 * Sectors that are not flagged are "clear".
 */
export function buildRows(overview: SectorOverview | null): SectorRow[] {
  const flags = new Map<number, SectorFlag>();
  for (const item of overview?.flagged ?? []) flags.set(item.sector, item.flag);
  const highestFlagged = Math.max(0, ...flags.keys());
  const count = Math.max(overview?.total ?? 0, overview?.highest ?? 0, highestFlagged);
  return Array.from({ length: count }, (_, i) => ({
    sector: i + 1,
    flag: flags.get(i + 1) ?? "clear",
  }));
}

export function sectorTone(flag: SectorFlag | "clear"): Tone {
  return flag === "clear" ? "green" : "yellow";
}
