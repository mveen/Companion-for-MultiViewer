// The laps in progress for the Flying laps window, and the bar of mini sectors that the knockout
// board can show too. Who is on a flying lap and what it would give comes from quali.ts.
import type { Mini, Quali, QualiCar } from "./coreTypes";
import { buildBoard, outlook, pushed, signed } from "./quali";

/** Colour of a sector or mini sector: fastest of everyone, the driver's own best, or slower. */
export type Tone = "best" | "own" | "slower";
/** One block of the bar; `here` is where the car is now, `unknown` was driven but its colour was missed. */
export type Block = Tone | "here" | "unknown" | "none";

export type FlyingSector = {
  time: number | null;
  /** Against the driver's best from before this lap; negative = faster. */
  diff: number | null;
  tone: Tone | null;
  blocks: Block[];
  /** While he is in it: the same difference so far, estimated. */
  running: number | null;
};

export type FlyingRow = {
  car: QualiCar;
  /** The lap is over: `time` is official and `place` is the real position. */
  finished: boolean;
  /** Official lap time once finished, otherwise the expected one. */
  time: number | null;
  place: number | null;
  /** Does that place get the driver through (Q3: pole)? */
  good: boolean;
  /** Sectors completed. */
  done: number;
  sectors: FlyingSector[];
};

export type Flying = {
  part: number | null;
  /** This many go through; null in Q3, where everything is against pole. */
  through: number | null;
  /** Fastest time in Q3. */
  pole: number | null;
  /** Just finished first, then whoever is closest to the finish line. */
  rows: FlyingRow[];
  /** On the way to the start of a lap. */
  outLap: QualiCar[];
};

/** Times come in thousandths; this only absorbs rounding. */
const EPSILON = 0.0005;

function toneOf(time: number, toBeat: number | null, fastest: number | null): Tone {
  if (fastest === null || time <= fastest + EPSILON) return "best";
  return toBeat === null || time < toBeat - EPSILON ? "own" : "slower";
}

/** Without mini sectors from F1, a sector is one block. */
function blocksOf(minis: readonly Mini[], tone: Tone | null): Block[] {
  return minis.length > 0 ? [...minis] : [tone ?? "none"];
}

/** Marks where the car is: the block after the last one that was driven, in the sector it is in. */
function markHere(sectors: FlyingSector[], done: number) {
  const now = sectors[done];
  if (!now) return;
  const driven = now.blocks.findLastIndex((b) => b !== "none");
  now.blocks[Math.min(driven + 1, now.blocks.length - 1)] = "here";
}

/** The colour of the last mini sector often disappears at the finish line, before we have seen it. */
function allDriven(sectors: FlyingSector[]): FlyingSector[] {
  return sectors.map((s) => ({ ...s, blocks: s.blocks.map((b) => (b === "none" ? "unknown" : b)) }));
}

function sectorsOf(
  times: readonly (number | null)[],
  toBeat: QualiCar["toBeat"],
  minis: QualiCar["minis"],
  fastest: readonly (number | null)[],
): FlyingSector[] {
  return minis.map((m, i) => {
    const time = times[i] ?? null;
    const best = toBeat[i];
    const tone = time === null ? null : toneOf(time, best, fastest[i]);
    return { time, diff: time === null || best === null ? null : time - best, tone, blocks: blocksOf(m, tone), running: null };
  });
}

/** The fastest time per sector of the whole session, also by who is out. */
function fastestSectors(quali: Quali): (number | null)[] {
  return [0, 1, 2].map((i) => {
    const times = [...quali.cars, ...quali.out].map((c) => c.bestSectors[i]).filter((t) => t !== null);
    return times.length > 0 ? Math.min(...times) : null;
  });
}

/** The bar of a car on a flying lap: its three sectors with their mini sectors. */
export function lapSectors(car: QualiCar, quali: Quali, done: number): FlyingSector[] {
  const sectors = sectorsOf(car.sectors, car.toBeat, car.minis, fastestSectors(quali));
  markHere(sectors, done);
  // A sector that has not begun can still show the lap before.
  for (const sector of sectors.slice(done + 1)) sector.blocks = sector.blocks.map(() => "none");
  return sectors;
}

/** "~ −0.1": an estimate, so no more than one decimal. */
export function estimated(seconds: number): { text: string; tone: Tone | null } {
  const tenths = Math.round(seconds * 10);
  if (tenths === 0) return { text: "~ 0.0", tone: null };
  return { text: `~ ${signed(tenths / 10, 1)}`, tone: tenths < 0 ? "own" : "slower" };
}

export function buildFlying(quali: Quali): Flying {
  const through = quali.through ?? 1;
  const of = outlook(quali.cars);
  const fastest = fastestSectors(quali);
  const rows: FlyingRow[] = [];
  for (const car of quali.cars) {
    const lap = car.finished;
    if (lap && pushed(lap.sectors, lap.toBeat)) {
      rows.push({
        car,
        finished: true,
        time: lap.time,
        place: car.position,
        good: car.position <= through,
        done: 3,
        sectors: allDriven(sectorsOf(lap.sectors, lap.toBeat, lap.minis, fastest)),
      });
      continue;
    }
    const { now, place } = of(car);
    if (now.kind !== "flying") continue;
    const sectors = lapSectors(car, quali, now.done);
    if (sectors[now.done]) sectors[now.done].running = car.running;
    rows.push({ car, finished: false, time: now.estimate, place, good: place !== null && place <= through, done: now.done, sectors });
  }
  const driven = (row: FlyingRow) => row.sectors.flatMap((s) => s.blocks).filter((b) => b !== "none").length;
  rows.sort((a, b) => b.done - a.done || driven(b) - driven(a) || (b.car.lapMs ?? 0) - (a.car.lapMs ?? 0));
  return { part: quali.part, through: quali.through, pole: quali.through === null ? buildBoard(quali, quali.cars.length).reference : null, rows, outLap: quali.cars.filter((c) => c.phase === "outLap") };
}
