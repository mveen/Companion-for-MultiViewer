// Pure logic for the qualifying knockout board. The core sends who is in this
// part, their best time and what each car is doing; every rule lives here.
import type { Quali, QualiCar } from "./coreTypes";

export type { Quali, QualiCar } from "./coreTypes";

/**
 * A lap counts as a push lap while each finished sector is at most this much
 * slower than the driver's best for that sector. Cool-down laps are far slower.
 */
export const PUSH_SLACK = 1.02;

/** Is every sector so far that of a push lap, against the best ones? */
export function pushed(sectors: readonly (number | null)[], best: readonly (number | null)[]): boolean {
  return sectors.every((s, i) => {
    const b = best[i] ?? null;
    return s === null || b === null || s <= b * PUSH_SLACK;
  });
}

export type Now =
  | { kind: "pit"; noTime: boolean }
  | { kind: "outLap" }
  | { kind: "stopped" }
  /** `done`: sectors finished; `estimate`: expected lap time (sectors so far plus what the core expects of the rest). */
  | { kind: "flying"; done: number; estimate: number | null }
  | { kind: "slow" }
  | { kind: "none" };

export type Row = {
  car: QualiCar;
  /** Reference minus best: positive = that much inside, negative = that much short. Q3: best minus pole. */
  margin: number | null;
  now: Now;
  /** On a flying lap with an estimate: the position that lap would give. */
  place: number | null;
  /** Below the cut-off now, but the estimate gets through (Q3: provisional pole). */
  threat: boolean;
  /** Above the cut-off now, but below it if the flying laps go as estimated. */
  atRisk: boolean;
};

export type Board = {
  part: number | null;
  through: number | null;
  /** Cars drop out after this part; false in Q3 (everyone against pole). */
  knockout: boolean;
  /** The time to beat: the car on the line, or pole in Q3. */
  reference: number | null;
  rows: Row[];
  /** The cut-off line goes after this many rows; null = no line on screen. */
  lineAfter: number | null;
  /** Asked for with `above`: cars on a flying lap that are higher up than the first row. */
  above: Row[];
  /** The board starts at this position: it stays empty until that many cars have a time (or stopped). */
  firstShown: number;
};

/**
 * This many green or purple mini sectors in the first sector mean a push lap, also when the lap before was
 * not an out lap. In four qualifying sessions of 2026 that found 91% of them, and 5 of 467 slow laps.
 */
const PUSH_MINIS = 2;

const improving = (car: QualiCar) => car.minis[0].filter((m) => m === "own" || m === "best").length >= PUSH_MINIS;

/** What the car is doing, with an expected lap time on a push lap. */
export function nowFor(car: QualiCar): Now {
  switch (car.phase) {
    case "pit":
      return { kind: "pit", noTime: car.best === null };
    case "outLap":
      return { kind: "outLap" };
    case "stopped":
      return { kind: "stopped" };
    case "unknown":
      return { kind: "none" };
    case "lap":
      break;
  }
  const done: number[] = [];
  for (const s of car.sectors) {
    if (s === null) break;
    done.push(s);
  }
  if (done.length === 0) return car.afterOutLap || improving(car) ? { kind: "flying", done: 0, estimate: null } : { kind: "none" };
  if (!pushed(done, car.bestSectors)) return { kind: "slow" };
  const estimate = car.rest === null ? null : done.reduce((sum, s) => sum + s, car.rest);
  return { kind: "flying", done: done.length, estimate };
}

/** What a car's time will be if its flying lap goes as estimated; `done`: the sectors finished on that lap. */
type Projection = { car: QualiCar; time: number; fromEstimate: boolean; done: number };

function project(car: QualiCar, now: Now): Projection {
  const estimate = now.kind === "flying" && now.estimate !== null ? now.estimate : Infinity;
  const best = car.best ?? Infinity;
  return { car, time: Math.min(best, estimate), fromEstimate: estimate < best, done: now.kind === "flying" ? now.done : 0 };
}

/** Is a car on a flying lap at the finish line before `car`, who has finished `done` sectors? */
function finishesFirst(other: Projection, car: QualiCar, done: number): boolean {
  if (other.car.lapMs !== null && car.lapMs !== null) return other.car.lapMs > car.lapMs;
  return other.done > done;
}

/**
 * The position `car`'s flying lap would give at the finish line: against the other cars' times, and
 * against the flying laps, as estimated, of those who finish first. Null without an estimate. An
 * existing time beats an equal estimate.
 */
function placeFor(now: Now, car: QualiCar, others: readonly Projection[]): number | null {
  if (now.kind !== "flying" || now.estimate === null) return null;
  const mine = Math.min(now.estimate, car.best ?? Infinity);
  return (
    1 +
    others.filter((o) => {
      if (o.car === car) return false;
      const set = o.car.best !== null && o.car.best <= mine;
      return set || (o.fromEstimate && o.time < mine && finishesFirst(o, car, now.done));
    }).length
  );
}

/** Per car what it is doing, and the position its flying lap would give. */
export function outlook(cars: readonly QualiCar[]): (car: QualiCar) => { now: Now; place: number | null } {
  const nows = new Map(cars.map((car) => [car, nowFor(car)]));
  const projections = cars.map((car) => project(car, nows.get(car) as Now));
  return (car) => {
    const now = nows.get(car) as Now;
    return { now, place: placeFor(now, car, projections) };
  };
}

/**
 * The rows around the cut-off: `around` above the line and everyone below it (all
 * possible knock-outs). Above the line a car is at risk when the flying laps, as
 * estimated, would push it below the line.
 * Order: cars with a time in this part, then cars without one in the order of the
 * timing feed, then cars that stopped without one. Without a time a car is out
 * (unclassified, behind everyone with a time), so while not everyone has a time the
 * line sits right under the last timed car and every car without a time is listed.
 * At the start of a part the board stays empty until a car at the first shown
 * position has a time. In Q3 (no knockout) everyone against pole.
 * `above`: also give the cars on a flying lap that are higher up than the first row.
 */
export function buildBoard(quali: Quali, around: number, above = false): Board {
  const timed = quali.cars.filter((car) => car.best !== null);
  const of = outlook(quali.cars);
  const stopped = quali.cars.filter((car) => car.best === null && car.phase === "stopped");
  const knockout = quali.through !== null && quali.through < quali.cars.length;
  if (!knockout) {
    const best = timed[0]?.best ?? null;
    // Q3: all cars right away, without a time in the order of the timing feed.
    const waiting = quali.cars.filter((car) => car.best === null && car.phase !== "stopped");
    const rows = [...timed, ...waiting, ...stopped].map((car, i) => {
      const { now, place } = of(car);
      return {
        car,
        margin: best !== null && car.best !== null ? car.best - best : null,
        now,
        place,
        threat: timed.length > 0 && i > 0 && place === 1,
        atRisk: false,
      };
    });
    return { part: quali.part, through: quali.through, knockout: false, reference: best, rows, lineAfter: null, above: [], firstShown: 1 };
  }
  const through = quali.through as number;
  const waiting = quali.cars.filter((car) => car.best === null && car.phase !== "stopped");
  const cars = [...timed, ...waiting, ...stopped];
  // The board starts once the car `around` places above the cut-off has a time.
  const start = Math.max(0, through - around);
  if (timed.length <= start) {
    return { part: quali.part, through: quali.through, knockout: true, reference: null, rows: [], lineAfter: null, above: [], firstShown: start + 1 };
  }
  const reference = timed[through - 1]?.best ?? null;
  // Everyone below the line is out if the session ended now.
  const line = Math.min(through, timed.length);
  // Always `around` rows above the line, also while the line sits higher up.
  const from = Math.max(0, line - around);
  const all = cars.map((car, i) => {
    const { now, place } = of(car);
    return { car, now, place, threat: i >= line && place !== null && place <= through };
  });
  // The order if every flying lap goes as estimated (a tie stays with the earlier time).
  const projected = all
    .map((c, i) => ({ i, time: Math.min(c.car.best ?? Infinity, c.place !== null && c.now.kind === "flying" && c.now.estimate !== null ? c.now.estimate : Infinity) }))
    .sort((a, b) => a.time - b.time || a.i - b.i)
    .map((p) => p.i);
  const atRisk = (i: number) => i < line && all.some((c) => c.threat) && projected.indexOf(i) >= through;
  const rows: Row[] = all.map(({ car, now, place, threat }, i) => ({
    car,
    margin: reference !== null && car.best !== null ? reference - car.best : null,
    now,
    place,
    threat,
    atRisk: atRisk(i),
  }));
  return {
    part: quali.part,
    through: quali.through,
    knockout: true,
    reference,
    rows: rows.slice(from),
    lineAfter: line - from,
    above: above ? rows.slice(0, from).filter((row) => row.now.kind === "flying") : [],
    firstShown: start + 1,
  };
}

/** 87.702 → "1:27.702". */
export function lapTime(seconds: number): string {
  const total = Math.round(seconds * 1000);
  const minutes = Math.floor(total / 60000);
  const rest = ((total % 60000) / 1000).toFixed(3).padStart(6, "0");
  return minutes > 0 ? `${minutes}:${rest}` : ((total % 60000) / 1000).toFixed(3);
}

/** A running lap time with tenths: 49.23 → "49.2", 62.31 → "1:02.3". */
export function runningTime(seconds: number): string {
  const tenths = Math.floor(Math.max(0, seconds) * 10);
  const minutes = Math.floor(tenths / 600);
  const rest = ((tenths % 600) / 10).toFixed(1);
  return minutes > 0 ? `${minutes}:${rest.padStart(4, "0")}` : rest;
}

/**
 * Milliseconds into the lap now: what the core sent, plus the time since it was
 * received while the player runs.
 */
export function lapNow(lapMs: number | null | undefined, receivedAt: number, now: number, paused: boolean): number | null {
  if (lapMs === null || lapMs === undefined) return null;
  return lapMs + (paused ? 0 : Math.max(0, now - receivedAt));
}

/** 0.212 → "+0.212", −0.038 → "−0.038" (a real minus sign). */
export function signed(seconds: number, decimals = 3): string {
  const rounded = Number(seconds.toFixed(decimals));
  const text = Math.abs(rounded).toFixed(decimals);
  return rounded < 0 ? `−${text}` : `+${text}`;
}

/** How safe a margin is: comfortable, close (on the line or just inside) or out. */
export function marginTone(margin: number | null, close = 0.15): "safe" | "close" | "out" | "none" {
  if (margin === null) return "none";
  if (margin < -0.0005) return "out";
  return margin <= close ? "close" : "safe";
}
