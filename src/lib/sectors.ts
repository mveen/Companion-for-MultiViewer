// Rows of the sector overview. Pure functions, covered by sectors.test.ts.
import type { Tone } from "./tone";

/** How the window shows the sectors. */
export const SECTOR_VIEWS = ["blocks", "circuit"] as const;
export type SectorView = (typeof SECTOR_VIEWS)[number];
/** Which cars the circuit shows; "mine" also shows the cars in a sector with a flag. */
export const MAP_DRIVERS = ["none", "mine", "all"] as const;
export type MapDrivers = (typeof MAP_DRIVERS)[number];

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

export const PAD = 6;
export const GAP = 3;
/** A cell is 1.2 times as high as it is wide. */
export const CELL_RATIO = 1.2;

/** Height of the header bar: follows the window, between 24 and 40 px, and never more than a third of the height. */
export function headerHeight(width: number, height: number): number {
  return Math.min(40, Math.max(24, Math.min(width * 0.08, height * 0.3)));
}

export type SectorLayout = { rows: 1 | 2; cols: number; cell: number; head: number };

/**
 * Circuits have 12 to 25 sectors. Shown on one or two rows, whichever gives the larger cells
 * for the shape of the window: a long, low window gets one row, a squarer one gets two.
 */
export function layoutFor(count: number, width: number, height: number): SectorLayout {
  const head = headerHeight(width, height);
  const n = Math.max(1, count);
  const fit = (rows: 1 | 2) => {
    const cols = Math.ceil(n / rows);
    const byWidth = (width - 2 * PAD - (cols - 1) * GAP) / cols;
    const byHeight = (height - head - 2 * PAD - (rows - 1) * GAP) / (rows * CELL_RATIO);
    return { rows, cols, cell: Math.max(8, Math.min(byWidth, byHeight)), head };
  };
  const one = fit(1);
  const two = fit(2);
  return one.cell > two.cell ? one : two;
}

/**
 * Fixed text size: the numbers stay at `textSize` px whatever the window size. The cells
 * fill the width of the window row by row; what does not fit in the height is cut off.
 */
export function fixedLayoutFor(count: number, width: number, textSize: number): SectorLayout {
  const cell = Math.round(textSize / 0.42);
  const head = Math.round(textSize / 0.4);
  const n = Math.max(1, count);
  const room = Math.max(1, Math.floor((width - 2 * PAD + GAP) / (cell + GAP)));
  const cols = Math.min(n, room);
  return { rows: Math.ceil(n / cols) === 1 ? 1 : 2, cols, cell, head };
}
