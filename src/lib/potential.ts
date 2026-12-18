// Pure logic for the Potential window: each driver's ideal lap (their best three
// sectors of the session added up) against their best lap, how far each sector is
// from the fastest in the session, and the theoretical best of everyone together.
// Works in qualifying (cars still in, with those knocked out dimmed below them) and in free practice.

import { nowFor, type Now, type Quali, type QualiCar } from "./quali";

/** Two times closer than this count as equal (the feed gives thousandths). */
const EPSILON = 0.0005;

const ms = (seconds: number) => Math.round(seconds * 1000) / 1000;

export type PotentialRow = {
  car: QualiCar;
  /** Knocked out in an earlier part: shown dimmed below the others, never ranked or fastest. */
  out: boolean;
  /** Position by ideal lap; null without all three best sectors (and for cars that are out). */
  rank: number | null;
  /** Best S1 + S2 + S3 of this session; null until all three are known. */
  ideal: number | null;
  /** Best lap of the session. */
  best: number | null;
  /** How much faster the ideal lap is than the best lap (0 or more); null without both. */
  inHand: number | null;
  /** Per sector: how much slower than the fastest of the cars still in; 0 = the fastest. A car that is out can be below 0. */
  toFastest: [number | null, number | null, number | null];
  now: Now;
};

export type Holder = { number: string; tla: string; name: string };

export type Potential = {
  rows: PotentialRow[];
  /** The fastest sectors of all listed cars added up; null until each sector has a time. */
  theoretical: number | null;
  /** Who holds each fastest sector. */
  holders: [Holder | null, Holder | null, Holder | null];
  /** The fastest best lap of the listed cars (pole now, or top of the practice times). */
  fastestLap: number | null;
};

function sessionBest(car: QualiCar): number | null {
  const times = [car.sessionBest ?? null, car.best].filter((t): t is number => t !== null);
  return times.length > 0 ? Math.min(...times) : null;
}

function idealLap(car: QualiCar): number | null {
  const [a, b, c] = car.bestSectors;
  return a !== null && b !== null && c !== null ? ms(a + b + c) : null;
}

export function buildPotential(quali: Quali): Potential {
  const cars = quali.cars.filter((car) => !car.knockedOut);
  const fastest: (number | null)[] = [0, 1, 2].map((i) => {
    const times = cars.map((c) => c.bestSectors[i]).filter((t): t is number => t !== null);
    return times.length > 0 ? Math.min(...times) : null;
  });
  // The first car (in timing order) with the fastest time holds the sector.
  const holders = fastest.map((f, i) => {
    if (f === null) return null;
    const car = cars.find((c) => c.bestSectors[i] !== null && Math.abs((c.bestSectors[i] as number) - f) < EPSILON) as QualiCar;
    return { number: car.number, tla: car.tla, name: car.name };
  }) as Potential["holders"];

  const row = (car: QualiCar, out: boolean): PotentialRow => {
    const ideal = idealLap(car);
    const best = sessionBest(car);
    return {
      car,
      out,
      rank: null,
      ideal,
      best,
      // Best sectors and the best lap come from different sources: never below 0.
      inHand: ideal !== null && best !== null ? Math.max(0, ms(best - ideal)) : null,
      toFastest: car.bestSectors.map((t, i) => {
        if (t === null || fastest[i] === null) return null;
        const gap = ms(t - (fastest[i] as number));
        return out ? gap : Math.max(0, gap);
      }) as PotentialRow["toFastest"],
      now: out ? { kind: "none" } : nowFor(car),
    };
  };
  const rows = cars.map((car) => row(car, false));
  // By ideal lap; then by best lap; then in timing order.
  const order = (r: PotentialRow) => [r.ideal ?? Infinity, r.best ?? Infinity, r.car.position] as const;
  rows.sort((a, b) => {
    const [x, y] = [order(a), order(b)];
    return x[0] - y[0] || x[1] - y[1] || x[2] - y[2] || 0;
  });
  rows.forEach((r, i) => (r.rank = r.ideal === null ? null : i + 1));

  const bests = rows.map((r) => r.best).filter((t): t is number => t !== null);
  const out = (quali.out ?? []).map((car) => row(car, true));
  return {
    rows: [...rows, ...out],
    theoretical: fastest.every((f) => f !== null) ? ms((fastest as number[]).reduce((s, t) => s + t, 0)) : null,
    holders,
    fastestLap: bests.length > 0 ? Math.min(...bests) : null,
  };
}
