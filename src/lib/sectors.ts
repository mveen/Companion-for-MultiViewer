// Rows of the sector overview. Pure functions, covered by sectors.test.ts.
import type { Tone } from "./tone";

export type SectorFlag = "yellow" | "doubleYellow" | "slippery";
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

/** Remaining session time as "1:50:50" or "12:05". Unknown or invalid gives "". */
export function formatRemaining(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds) || seconds < 0) return "";
  const total = Math.floor(seconds);
  const two = (n: number) => String(n).padStart(2, "0");
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor(total / 60) % 60;
  return hours > 0 ? `${hours}:${two(minutes)}:${two(total % 60)}` : `${minutes}:${two(total % 60)}`;
}

/** The overview is always two rows tall; circuits have 12 to 25 sectors, so the columns follow. */
export function columnsFor(count: number): number {
  return Math.max(1, Math.ceil(count / 2));
}
