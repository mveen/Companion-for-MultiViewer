// Pure logic for the qualifying knockout board. The core sends who is in this
// part, their best time and what each car is doing; every rule lives here.

export type QualiPhase = "pit" | "outLap" | "lap" | "stopped" | "unknown";
export type QualiCar = {
  number: string;
  tla: string;
  name: string;
  colour: string;
  position: number;
  /** Best lap in this part, in seconds. */
  best: number | null;
  knockedOut: boolean;
  phase: QualiPhase;
  /** This lap follows an out lap: most likely a push lap. */
  afterOutLap: boolean;
  /** Sector 1 and 2 of the lap in progress, once done. */
  sectors: [number | null, number | null];
  /** Best time per sector in this session. */
  bestSectors: [number | null, number | null, number | null];
  /** Milliseconds into the lap in progress (from when the car was seen crossing the line), when known. */
  lapMs?: number | null;
};
export type Quali = {
  part: number | null;
  through: number | null;
  cars: QualiCar[];
  /** The player is paused: lap times do not run on. */
  paused?: boolean;
};

/**
 * A lap counts as a push lap while each finished sector is at most this much
 * slower than the driver's best for that sector. Cool-down laps are far slower.
 */
export const PUSH_SLACK = 1.02;

export type Now =
  | { kind: "pit"; noTime: boolean }
  | { kind: "outLap" }
  | { kind: "stopped" }
  /** `done`: sectors finished; `estimate`: expected lap time (sectors so far plus the driver's best remaining ones). */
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
  /** This many cars were left out just above this one. */
  skipped: number;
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
  /** The board starts at this position: it stays empty until that many cars have a time (or stopped). */
  firstShown: number;
};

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
  }
  const done: number[] = [];
  for (const s of car.sectors) {
    if (s === null) break;
    done.push(s);
  }
  if (done.length === 0) return car.afterOutLap ? { kind: "flying", done: 0, estimate: null } : { kind: "none" };
  const pushing = done.every((s, i) => {
    const best = car.bestSectors[i];
    return best === null || s <= best * PUSH_SLACK;
  });
  if (!pushing) return { kind: "slow" };
  const rest = car.bestSectors.slice(done.length);
  if (rest.some((s) => s === null)) return { kind: "flying", done: done.length, estimate: null };
  const estimate = [...done, ...(rest as number[])].reduce((sum, s) => sum + s, 0);
  return { kind: "flying", done: done.length, estimate };
}

/** The position `estimate` would give `car` among the other times; null without an estimate. */
function placeFor(now: Now, car: QualiCar, timed: readonly QualiCar[]): number | null {
  if (now.kind !== "flying" || now.estimate === null) return null;
  const estimate = car.best === null ? now.estimate : Math.min(now.estimate, car.best);
  return 1 + timed.filter((c) => c !== car && (c.best as number) <= estimate).length;
}

/**
 * The rows around the cut-off: `around` above and below the line, plus a car
 * further down whose flying lap would get it through.
 * Listed: cars with a time in this part, then cars that stopped without one (they
 * are out). At the start of a part the board fills up as times come in, and the
 * line appears once a car sits on it. In Q3 (no knockout) everyone against pole.
 */
export function buildBoard(quali: Quali, around: number): Board {
  const timed = quali.cars.filter((car) => car.best !== null);
  const cars = [...timed, ...quali.cars.filter((car) => car.best === null && car.phase === "stopped")];
  const knockout = quali.through !== null && quali.through < quali.cars.length;
  if (!knockout) {
    const pole = timed[0]?.best ?? null;
    const rows = cars.map((car, i) => {
      const now = nowFor(car);
      const place = placeFor(now, car, timed);
      return {
        car,
        margin: pole !== null && car.best !== null ? car.best - pole : null,
        now,
        place,
        threat: i > 0 && place === 1,
        skipped: 0,
      };
    });
    return { part: quali.part, through: quali.through, knockout: false, reference: pole, rows, lineAfter: null, firstShown: 1 };
  }
  const through = quali.through as number;
  const reference = timed[through - 1]?.best ?? null;
  const from = Math.max(0, through - around);
  const to = Math.min(cars.length, through + around);
  const rows: Row[] = [];
  let lineAfter: number | null = null;
  cars.forEach((car, i) => {
    const now = nowFor(car);
    const place = placeFor(now, car, timed);
    const threat = i >= through && place !== null && place <= through;
    if (!(i >= from && i < to) && !(i >= to && threat)) return;
    if (i === through) lineAfter = rows.length;
    const previous = rows.at(-1);
    rows.push({
      car,
      margin: reference !== null && car.best !== null ? reference - car.best : null,
      now,
      place,
      threat,
      skipped: previous === undefined ? 0 : i - cars.indexOf(previous.car) - 1,
    });
  });
  // Nobody below the line has a time yet: the line goes at the bottom.
  if (lineAfter === null && rows.length > 0) lineAfter = rows.length;
  return { part: quali.part, through: quali.through, knockout: true, reference, rows, lineAfter, firstShown: from + 1 };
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
