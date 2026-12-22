// The Long runs window and the two weekend lines in "My driver": types of the board the
// core sends (weekend.rs) and the small pure helpers around it. Covered by weekend.test.ts.

export type RunLap = { lap: number; time: number; corrected: number; counted: boolean };

export type LongRun = {
  session: string;
  compound: string;
  new: boolean | null;
  startAge: number | null;
  laps: RunLap[];
  count: number;
  /** Average of the counted laps, corrected for fuel. */
  average: number;
  /** Seconds per lap slower through wear (corrected for fuel). */
  wear: number | null;
};

export type TyreSet = { compound: string; laps: number; seenNew: boolean };

export type DriverWeekend = {
  number: string;
  tla: string;
  name: string;
  team: string;
  /** Without "#", as F1 sends it. */
  colour: string;
  runs: LongRun[];
  sets: TyreSet[];
};

export type SessionKind = "practice" | "qualifying" | "sprint" | "race";
export type SessionState = "waiting" | "live" | "archive" | "missing";

export type SessionSummary = {
  key: number;
  name: string;
  kind: SessionKind;
  state: SessionState;
  /** With "waiting": from when the archive should have it (ms, UTC). */
  readyMs: number | null;
  runs: number;
};

export type Running = { number: string; compound: string; laps: number; average: number };

export type WeekendBoard = {
  current: number | null;
  currentKind: SessionKind | null;
  sprint: boolean;
  fuelPerLap: number;
  sessions: SessionSummary[];
  drivers: DriverWeekend[];
  running: Running[];
};

export const DRY = ["SOFT", "MEDIUM", "HARD"] as const;
export type Dry = (typeof DRY)[number];
export type Allocation = Record<Dry, number>;
export type TyreFilter = "all" | Dry;
export const TYRE_FILTERS: readonly TyreFilter[] = ["all", ...DRY];

/** One row of the table: a driver's best long run (on the chosen tyre). */
export type RunRow = { driver: DriverWeekend; run: LongRun; gap: number | null };

const isDry = (c: string): c is Dry => (DRY as readonly string[]).includes(c);

/** The driver's best run (lowest average), optionally on one tyre only. */
export function bestRun(driver: DriverWeekend, filter: TyreFilter): LongRun | null {
  let best: LongRun | null = null;
  for (const run of driver.runs) {
    if (filter !== "all" && run.compound !== filter) continue;
    if (!best || run.average < best.average) best = run;
  }
  return best;
}

/** Best run per driver, fastest first, with the gap to the fastest. */
export function runRows(board: WeekendBoard | null, filter: TyreFilter): RunRow[] {
  const rows = (board?.drivers ?? []).flatMap((driver) => {
    const run = bestRun(driver, filter);
    return run ? [{ driver, run, gap: null as number | null }] : [];
  });
  rows.sort((a, b) => a.run.average - b.run.average);
  const first = rows[0]?.run.average;
  return rows.map((r, i) => ({ ...r, gap: i === 0 || first === undefined ? null : r.run.average - first }));
}

/**
 * The tyre most drivers did a long run on: comparing runs on that tyre is the fairest
 * "race pace" order. On a tie the harder tyre, as race stints are mostly on those.
 */
export function referenceCompound(board: WeekendBoard | null): Dry | null {
  const counts: Record<Dry, number> = { SOFT: 0, MEDIUM: 0, HARD: 0 };
  for (const d of board?.drivers ?? []) {
    for (const c of DRY) if (d.runs.some((r) => r.compound === c)) counts[c]++;
  }
  let pick: Dry | null = null;
  for (const c of ["HARD", "MEDIUM", "SOFT"] as const) {
    if (counts[c] > 0 && (pick === null || counts[c] > counts[pick])) pick = c;
  }
  return pick;
}

export type PracticePace = {
  /** Place in the order of long runs on the reference tyre; null without a run on it. */
  rank: number | null;
  /** Drivers with a run on the reference tyre. */
  of: number;
  compound: Dry | null;
  /** The run the rank is based on, or else the driver's best run on any tyre. */
  run: LongRun | null;
};

export function practicePace(board: WeekendBoard | null, number: string): PracticePace | null {
  const driver = board?.drivers.find((d) => d.number === number);
  if (!board || !driver || driver.runs.length === 0) return null;
  const compound = referenceCompound(board);
  const rows = compound ? runRows(board, compound) : [];
  const index = rows.findIndex((r) => r.driver.number === number);
  return {
    rank: index >= 0 ? index + 1 : null,
    of: rows.length,
    compound,
    run: index >= 0 ? rows[index].run : bestRun(driver, "all"),
  };
}

/** Places gained against practice pace: positive = ahead of where the long runs put him. */
export function againstPace(rank: number | null, position: number | null | undefined): number | null {
  if (rank === null || position == null || position <= 0) return null;
  return rank - position;
}

export type TyresLeft = { fresh: Allocation; used: TyreSet[] };

/**
 * New sets left = this weekend's allocation minus the new sets fitted so far. F1 does not
 * say which sets are handed back to Pirelli, so `used` can include sets already returned.
 */
export function tyresLeft(driver: DriverWeekend | null | undefined, allocation: Allocation): TyresLeft | null {
  if (!driver || driver.sets.length === 0) return null;
  const fresh = { ...allocation };
  for (const s of driver.sets) {
    if (s.seenNew && isDry(s.compound)) fresh[s.compound] = Math.max(0, fresh[s.compound] - 1);
  }
  const order = (c: string) => (isDry(c) ? DRY.indexOf(c) : DRY.length);
  const used = driver.sets
    .filter((s) => isDry(s.compound) && s.laps > 0)
    .sort((a, b) => order(a.compound) - order(b.compound) || a.laps - b.laps);
  return { fresh, used };
}

/** Teams with their drivers, in the order of the table (for "both drivers of a team"). */
export function teams(board: WeekendBoard | null): { team: string; colour: string; numbers: string[] }[] {
  const out: { team: string; colour: string; numbers: string[] }[] = [];
  for (const d of board?.drivers ?? []) {
    if (!d.team || d.runs.length === 0) continue;
    const t = out.find((x) => x.team === d.team);
    if (t) t.numbers.push(d.number);
    else out.push({ team: d.team, colour: d.colour, numbers: [d.number] });
  }
  return out.filter((t) => t.numbers.length >= 2);
}

export const MAX_SELECTED = 4;

/** Who is in the chart at first: "my drivers" with a run, else the fastest three. */
export function defaultSelection(rows: readonly RunRow[], mine: readonly string[]): string[] {
  const withRun = new Set(rows.map((r) => r.driver.number));
  // Your own drivers first, then the fastest, so there is always something to compare with.
  const picked = mine.filter((n) => n && withRun.has(n)).slice(0, MAX_SELECTED);
  for (const row of rows) {
    if (picked.length >= 3) break;
    if (!picked.includes(row.driver.number)) picked.push(row.driver.number);
  }
  return picked;
}

/** Adds or removes a driver (at most four; the oldest choice drops out). */
export function toggle(selected: readonly string[], number: string): string[] {
  if (selected.includes(number)) return selected.filter((n) => n !== number);
  return [...selected, number].slice(-MAX_SELECTED);
}

export type Series = {
  number: string;
  tla: string;
  colour: string;
  run: LongRun;
  /** x = lap of the run (1 = first), y = fuel-corrected time. */
  points: { x: number; y: number; counted: boolean; lap: number; time: number }[];
};

/** One line per chosen driver: their best run on the chosen tyre. */
export function chartSeries(board: WeekendBoard | null, selected: readonly string[], filter: TyreFilter): Series[] {
  return selected.flatMap((number) => {
    const d = board?.drivers.find((x) => x.number === number);
    const run = d ? bestRun(d, filter) : null;
    if (!d || !run || run.laps.length === 0) return [];
    const first = run.laps[0].lap;
    return [
      {
        number,
        tla: d.tla || number,
        colour: d.colour ? `#${d.colour}` : "",
        run,
        points: run.laps.map((l) => ({ x: l.lap - first + 1, y: l.corrected, counted: l.counted, lap: l.lap, time: l.time })),
      },
    ];
  });
}

export type Scale = { minY: number; maxY: number; maxX: number; ticksY: number[] };

/**
 * Axes for the chart: y over the counted laps only (a slow lap would flatten every line),
 * rounded out to 0.2 s, at least 1 s high.
 */
export function chartScale(series: readonly Series[]): Scale | null {
  const ys = series.flatMap((s) => s.points.filter((p) => p.counted).map((p) => p.y));
  if (ys.length === 0) return null;
  const step = 0.2;
  let minY = Math.floor(Math.min(...ys) / step) * step;
  let maxY = Math.ceil(Math.max(...ys) / step) * step;
  if (maxY - minY < 1) {
    const mid = (minY + maxY) / 2;
    minY = Math.floor((mid - 0.5) / step) * step;
    maxY = minY + 1;
  }
  const maxX = Math.max(2, ...series.flatMap((s) => s.points.map((p) => p.x)));
  const span = maxY - minY;
  const tickStep = span > 2.5 ? 1 : span > 1.2 ? 0.5 : 0.2;
  const ticksY: number[] = [];
  for (let v = Math.ceil(minY / tickStep - 1e-9) * tickStep; v <= maxY + 1e-9; v += tickStep) ticksY.push(Math.round(v * 1000) / 1000);
  return { minY, maxY, maxX, ticksY };
}

/**
 * "+0.05" for wear in seconds per lap. Laps that get faster (the track gaining grip,
 * or a driver building up pace) are not negative wear: shown as "≈0".
 */
export function wearText(wear: number | null): string {
  if (wear === null) return "–";
  if (wear < -0.005) return "≈0";
  return `+${Math.max(0, wear).toFixed(2)}`;
}

/** "+0.34" for a gap in seconds. */
export function gapText(gap: number | null): string {
  return gap === null ? "" : `+${gap.toFixed(2)}`;
}

/** 75.2 → "1:15.2" for the axis. */
export function axisTime(seconds: number): string {
  const m = Math.floor(seconds / 60);
  const s = (seconds - m * 60).toFixed(1).padStart(4, "0");
  return m > 0 ? `${m}:${s}` : s;
}
