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

export type CrossRow = {
  car: Car;
  kind: Kind | null;
  /** The driver's last clean lap on the tyre he has now, within the recent laps. */
  lastLap: number | null;
  /** `lastLap` minus the best recent lap on the other tyre type. Positive = the other tyre is faster. */
  difference: number | null;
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
  /** Best recent lap on each side of `pair`. */
  best: [Best | null, Best | null];
  /** Best wet side minus best dry side, per lap. Negative = the wetter tyre is faster. */
  gap: number | null;
  /** Laps for a switch to the faster type to win back the pit loss. */
  payback: number | null;
  lapsLeft: number | null;
  rows: CrossRow[];
  gamble: Gamble | null;
  /** How many running cars are on each type. */
  counts: Record<Kind, number>;
};

/** The newest clean lap of this car on its current tyre type, within the recent laps. */
export function recentLap(car: Car, currentLap: number | null): number | null {
  const kind = kindOf(car.compound);
  if (!kind || car.inPit) return null;
  const from = (currentLap ?? car.laps) - RECENT_LAPS;
  // Only the last clean lap: in changing conditions the newest lap says the most.
  for (let i = car.history.length - 1; i >= 0; i--) {
    const h = car.history[i];
    if (h.lap <= from) break;
    if (h.disturbed || typeof h.time !== "number" || h.time <= 0) continue;
    if (kindOf(h.compound ?? "") !== kind) break;
    return h.time;
  }
  return null;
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
  const times = new Map(running.map((c) => [c.number, recentLap(c, field.lap)]));

  const bestOf = (kind: Kind): Best | null => {
    let best: Best | null = null;
    for (const c of running) {
      const t = times.get(c.number);
      if (t != null && kindOf(c.compound) === kind && (!best || t < best.time)) best = { kind, time: t, car: c };
    }
    return best;
  };
  const best: [Best | null, Best | null] = pair ? [bestOf(pair[0]), bestOf(pair[1])] : [null, null];
  const gap = best[0] && best[1] ? best[1].time - best[0].time : null;
  const payback = gap !== null && Math.abs(gap) >= MIN_GAIN ? Math.ceil(pitLoss / Math.abs(gap)) : null;
  // The slower side: those are the ones who might want to switch.
  const slower = gap === null ? null : gap < 0 ? pair![0] : pair![1];

  const gamble = firstGamble(stops, field.cars);
  const rows: CrossRow[] = running.map((car) => {
    const kind = kindOf(car.compound);
    const lastLap = times.get(car.number) ?? null;
    const other = pair && kind ? (kind === pair[0] ? best[1] : kind === pair[1] ? best[0] : null) : null;
    const difference = lastLap !== null && other ? lastLap - other.time : null;
    const carPayback = difference !== null && difference >= MIN_GAIN ? Math.ceil(pitLoss / difference) : null;
    const box = kind === slower && carPayback !== null && lapsLeft !== null && carPayback <= lapsLeft;
    return {
      car,
      kind,
      lastLap,
      difference,
      box,
      payback: carPayback,
      gambledFirst: gamble?.stop.number === car.number,
    };
  });
  return { pair, best, gap, payback, lapsLeft, rows, gamble, counts };
}
