// Pure logic for the Crossover window: in a wet (or drying) race, how lap times
// on slicks compare with intermediates (or intermediates with wets), whether a
// switch pays off for each driver, and who gambled first. Covered by crossover.test.ts.
import type { PitStop } from "./pits";
import type { Car, Field } from "./race";

/** Tyre types from dry to wet. */
export type Kind = "slick" | "inter" | "wet";
const ORDER: Kind[] = ["slick", "inter", "wet"];

export function kindOf(compound: string): Kind | null {
  switch (compound.toUpperCase()) {
    case "SOFT":
    case "MEDIUM":
    case "HARD":
    case "HYPERSOFT":
    case "ULTRASOFT":
    case "SUPERSOFT":
      return "slick";
    case "INTERMEDIATE":
      return "inter";
    case "WET":
      return "wet";
    default:
      return null;
  }
}

/** Only laps this recent count: in changing weather an older lap says little. */
export const RECENT_LAPS = 3;
/** A switch is only suggested when the other tyre is at least this much faster per lap. */
export const MIN_GAIN = 0.3;

/** One sector column of a row. */
export type SectorCell = {
  /** The newest clean time in this sector on the tyre he has now. */
  time: number | null;
  /** The newest attempt at this sector had the pit entry or exit in it. */
  pit: boolean;
  /** `time` minus the best recent time in this sector on the other tyre type. */
  vs: number | null;
};

export type CrossRow = {
  car: Car;
  kind: Kind | null;
  sectors: [SectorCell, SectorCell, SectorCell];
  /** How many of the three sectors he has done on this tyre (recently and clean). */
  done: number;
  /** S1 + S2 + S3; with sectors missing, those are filled in from the other tyre (`estimate`). */
  lap: number | null;
  estimate: boolean;
  /** Per lap against the other tyre: the sum of `vs`, scaled to a lap when not all three sectors can be compared yet. Positive = the other tyre is faster. */
  difference: number | null;
  /** `difference` is scaled up from fewer than three sectors. */
  differenceEstimate: boolean;
  /** Switching to the other tyre would win back the pit loss before the finish. */
  box: boolean;
  /** Laps until a switch has paid back the pit loss. */
  payback: number | null;
  gambledFirst: boolean;
};

export type Best = { kind: Kind; time: number; car: Car };

export type Gamble = {
  stop: PitStop;
  from: Kind;
  to: Kind;
  /** Places gained since the stop (negative = lost), when both positions are known. */
  gained: number | null;
};

export type Crossover = {
  /** The two tyre types compared, dry side first; null when all cars are on the same type. */
  pair: [Kind, Kind] | null;
  /** Best recent full lap (S1 + S2 + S3) on each side of `pair`. */
  best: [Best | null, Best | null];
  /** Best wet side minus best dry side, per lap. Negative = the wetter tyre is faster. */
  gap: number | null;
  /** `gap` is worked out from the sectors both sides have done so far, not from full laps. */
  gapEstimate: boolean;
  /** Best recent time in each sector on each side of `pair` (from any driver), dry side first. */
  sectorBest: [Three<SectorBest | null>, Three<SectorBest | null>] | null;
  /** Per sector: wet side minus dry side, when both have one. Negative = the wetter tyre is faster there. */
  sectorGap: Three<number | null>;
  /** Laps for a switch to the faster type to win back the pit loss. */
  payback: number | null;
  lapsLeft: number | null;
  rows: CrossRow[];
  gamble: Gamble | null;
  /** How many running cars are on each type. */
  counts: Record<Kind, number>;
};

type Three<T> = [T, T, T];

export type SectorBest = { time: number; car: Car };

/**
 * The newest clean time in each sector on the tyre type he has now, within the
 * recent laps, and whether his newest try at that sector had a pit visit in it.
 * The out lap's S2 and S3 and the in lap's S1 and S2 count: so the first signal
 * comes half a lap after the stop instead of two laps later.
 */
export function recentSectors(car: Car, currentLap: number | null): Three<{ time: number | null; pit: boolean }> {
  const out: Three<{ time: number | null; pit: boolean }> = [
    { time: null, pit: false },
    { time: null, pit: false },
    { time: null, pit: false },
  ];
  const kind = kindOf(car.compound);
  if (!kind || car.inPit) return out;
  const from = (currentLap ?? car.laps + 1) - RECENT_LAPS;
  const seen = [false, false, false];
  const runs = car.sectors ?? [];
  for (let k = runs.length - 1; k >= 0; k--) {
    const r = runs[k];
    if (r.lap <= from || r.sector < 0 || r.sector > 2) continue;
    if (kindOf(r.compound) !== kind) continue;
    const cell = out[r.sector];
    if (!seen[r.sector]) {
      seen[r.sector] = true;
      cell.pit = r.pit;
    }
    if (cell.time === null && !r.pit && !r.neutral && r.time > 0) cell.time = r.time;
  }
  return out;
}

/** Which two tyre types to compare: slicks against inters when both are in use, else inters against wets. */
function pairOf(counts: Record<Kind, number>): [Kind, Kind] | null {
  if (counts.slick > 0 && counts.inter > 0) return ["slick", "inter"];
  if (counts.inter > 0 && counts.wet > 0) return ["inter", "wet"];
  if (counts.slick > 0 && counts.wet > 0) return ["slick", "wet"];
  return null;
}

/**
 * The first driver who switched in the direction the race is going now (to
 * wetter or to drier tyres), counted from the last switch the other way.
 */
export function firstGamble(stops: PitStop[], cars: Car[]): Gamble | null {
  const switches = stops
    .filter((s) => !s.pitLaneStart && s.stage !== "inLane")
    .map((s) => ({ stop: s, from: kindOf(s.compoundBefore), to: kindOf(s.compoundAfter) }))
    .filter((s): s is { stop: PitStop; from: Kind; to: Kind } => s.from !== null && s.to !== null && s.from !== s.to)
    .sort((a, b) => a.stop.lap - b.stop.lap || (a.stop.at ?? 0) - (b.stop.at ?? 0));
  const last = switches.at(-1);
  if (!last) return null;
  const wetter = (s: { from: Kind; to: Kind }) => ORDER.indexOf(s.to) > ORDER.indexOf(s.from);
  const direction = wetter(last);
  let first = last;
  for (let i = switches.length - 1; i >= 0 && wetter(switches[i]) === direction; i--) first = switches[i];
  const now = cars.find((c) => c.number === first.stop.number);
  const before = first.stop.positionBefore;
  const gained = before !== null && now && !now.out ? before - now.position : null;
  return { ...first, gained };
}

export function buildCrossover(field: Field, stops: PitStop[], pitLoss: number): Crossover {
  const running = field.cars.filter((c) => !c.out);
  const counts: Record<Kind, number> = { slick: 0, inter: 0, wet: 0 };
  for (const c of running) {
    const k = kindOf(c.compound);
    if (k) counts[k]++;
  }
  const pair = pairOf(counts);
  const lapsLeft = field.totalLaps !== null && field.lap !== null ? Math.max(0, field.totalLaps - field.lap) : null;
  const secs = new Map(running.map((c) => [c.number, recentSectors(c, field.lap)]));
  const fullLap = (c: Car) => {
    const s = secs.get(c.number)!;
    return s.every((x) => x.time !== null) ? s.reduce((a, x) => a + x.time!, 0) : null;
  };

  // Per tyre type: the best recent full lap, and the best recent time in each sector.
  const bestOf = (kind: Kind): Best | null => {
    let best: Best | null = null;
    for (const c of running) {
      const t = fullLap(c);
      if (t !== null && kindOf(c.compound) === kind && (!best || t < best.time)) best = { kind, time: t, car: c };
    }
    return best;
  };
  const sectorBestOf = (kind: Kind): Three<SectorBest | null> =>
    [0, 1, 2].map((i) => {
      let best: SectorBest | null = null;
      for (const c of running) {
        const t = secs.get(c.number)![i].time;
        if (t !== null && kindOf(c.compound) === kind && (best === null || t < best.time)) best = { time: t, car: c };
      }
      return best;
    }) as Three<SectorBest | null>;

  const best: [Best | null, Best | null] = pair ? [bestOf(pair[0]), bestOf(pair[1])] : [null, null];
  const sectorBest: [Three<SectorBest | null>, Three<SectorBest | null>] | null = pair
    ? [sectorBestOf(pair[0]), sectorBestOf(pair[1])]
    : null;
  const refs = sectorBest ? (sectorBest.map((side) => side.map((b) => b?.time ?? null)) as [Three<number | null>, Three<number | null>]) : null;
  const sectorGap = [0, 1, 2].map((i) =>
    refs && refs[0][i] !== null && refs[1][i] !== null ? refs[1][i]! - refs[0][i]! : null,
  ) as Three<number | null>;
  let gap: number | null = null;
  let gapEstimate = false;
  if (best[0] && best[1]) gap = best[1].time - best[0].time;
  else if (refs) {
    // Not yet a full lap on both sides: the sectors both have done, scaled to a lap.
    const shared = [0, 1, 2].filter((i) => refs[0][i] !== null && refs[1][i] !== null);
    if (shared.length > 0) {
      gap = (shared.reduce((a, i) => a + refs[1][i]! - refs[0][i]!, 0) * 3) / shared.length;
      gapEstimate = true;
    }
  }
  const payback = gap !== null && Math.abs(gap) >= MIN_GAIN ? Math.ceil(pitLoss / Math.abs(gap)) : null;
  // The slower side: those are the ones who might want to switch.
  const slower = gap === null ? null : gap < 0 ? pair![0] : pair![1];

  const gamble = firstGamble(stops, field.cars);
  const rows: CrossRow[] = running.map((car) => {
    const kind = kindOf(car.compound);
    const own = secs.get(car.number)!;
    const other = pair && refs && kind ? (kind === pair[0] ? refs[1] : kind === pair[1] ? refs[0] : null) : null;
    const sectors = own.map((x, i) => ({
      time: x.time,
      pit: x.pit,
      vs: x.time !== null && other?.[i] != null ? x.time - other[i]! : null,
    })) as Three<SectorCell>;
    const done = own.filter((x) => x.time !== null).length;
    const compared = sectors.filter((x) => x.vs !== null);
    const difference = compared.length ? (compared.reduce((a, x) => a + x.vs!, 0) * 3) / compared.length : null;
    let lap: number | null = null;
    if (done === 3) lap = own.reduce((a, x) => a + x.time!, 0);
    else if (done > 0 && other && own.every((x, i) => x.time !== null || other[i] !== null))
      lap = own.reduce((a, x, i) => a + (x.time ?? other[i]!), 0);
    // Only his own full lap is firm enough to tell him to stop.
    const carPayback = done === 3 && difference !== null && difference >= MIN_GAIN ? Math.ceil(pitLoss / difference) : null;
    const box = kind === slower && carPayback !== null && lapsLeft !== null && carPayback <= lapsLeft;
    return {
      car,
      kind,
      sectors,
      done,
      lap,
      estimate: lap !== null && done < 3,
      difference,
      differenceEstimate: compared.length > 0 && compared.length < 3,
      box,
      payback: carPayback,
      gambledFirst: gamble?.stop.number === car.number,
    };
  });
  return { pair, best, gap, gapEstimate, sectorBest, sectorGap, payback, lapsLeft, rows, gamble, counts };
}
