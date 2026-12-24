// Pure logic for the strategy tab of the pit stop board: for every car where it
// would rejoin if it pitted now, and what it would take to rejoin between two
// other cars. All gaps are gaps to the leader, as the core sends them.
import { penaltiesOf } from "./penalties";
import { rejoin, type PitBoard, type Rejoin } from "./pits";
import type { Car, Field } from "./race";

/** Rejoining less than this behind a car = in its dirty air. */
export const TRAFFIC_GAP = 1.0;
/** Rejoining less than this behind a car = close, but no direct trouble. */
export const CLOSE_GAP = 2.0;
/** Margin used when it asks "what does it take to rejoin ahead of him". */
export const SAFE_MARGIN = 0.5;

export type Air = "free" | "traffic" | "close" | "clear";
export type StrategyRow = {
  car: Car;
  stops: number;
  /** Seconds of time penalty he would serve in this stop, counted in the rest. */
  penalty: number;
  rejoin: Rejoin | null;
  /** Places lost by stopping now (0 = free stop). */
  lost: number | null;
  air: Air | null;
};

const round = (n: number) => Math.round(n * 10) / 10;

/** How clean the air is where he rejoins. A stop that loses no places is a free stop. */
export function airOf(r: Rejoin, position: number): Air {
  if (r.position <= position) return "free";
  if (r.ahead && r.ahead.margin < TRAFFIC_GAP) return "traffic";
  if (r.ahead && r.ahead.margin < CLOSE_GAP) return "close";
  return "clear";
}

/** One row per running car, in race order: where each would rejoin if he pitted now. */
export function strategyRows(field: Field | null, board: PitBoard | null, loss: number): StrategyRow[] {
  if (!field) return [];
  const penalties = penaltiesOf(board);
  const counts = new Map<string, number>();
  for (const s of board?.stops ?? []) if (!s.pitLaneStart) counts.set(s.number, (counts.get(s.number) ?? 0) + 1);
  return [...field.cars]
    .filter((c) => !c.out)
    .sort((a, b) => a.position - b.position)
    .map((car) => {
      const penalty = penalties.get(car.number) ?? 0;
      const r = rejoin(field, board, car.number, loss + penalty);
      return {
        car,
        stops: counts.get(car.number) ?? 0,
        penalty,
        rejoin: r,
        lost: r ? Math.max(0, r.position - car.position) : null,
        air: r ? airOf(r, car.position) : null,
      };
    });
}

export type StripCar = { car: Car; gap: number | null; lane: number };

/**
 * The cars on the gap strip, by gap to the leader, each in the highest lane
 * where it does not touch the car before it. `minGap` is a chip's width in
 * seconds. Lapped cars (no gap) go at the end.
 */
export function stripCars(field: Field | null, board: PitBoard | null, minGap: number, lanes = 3): StripCar[] {
  if (!field || !board) return [];
  const gaps = new Map(board.leaderGaps.map((g) => [g.number, g.gap]));
  const cars = field.cars
    .filter((c) => !c.out)
    .map((car) => ({ car, gap: gaps.get(car.number) ?? null }))
    .sort((a, b) => (a.gap ?? Infinity) - (b.gap ?? Infinity) || a.car.position - b.car.position);
  const max = Math.max(0, ...cars.map((c) => c.gap ?? 0));
  const last: number[] = Array(lanes).fill(-Infinity);
  return cars.map(({ car, gap }) => {
    const at = gap ?? max + minGap;
    let lane = last.findIndex((v) => at - v >= minGap);
    if (lane < 0) lane = last.indexOf(Math.min(...last));
    last[lane] = at;
    return { car, gap, lane };
  });
}

type Other = { number: string; tla: string; colour: string; gap: number };
export type Slot =
  /** He already rejoins ahead of both: how much he can lose before the car behind passes. */
  | { kind: "ahead"; front: Other; back: Other; spare: number }
  /** He rejoins in this slot now. */
  | { kind: "fits"; front: Other; back: Other; behindFront: number; aheadOfBack: number }
  /** He rejoins behind the slot: what he needs first. */
  | { kind: "short"; front: Other; back: Other; need: number; maxLoss: number; underVsc: boolean | null };
export type SlotAnswer = Slot & { between: number };

/**
 * What it takes for `number` to rejoin between the two cars around `target`
 * (a gap to the leader). `vscLoss` is what a stop would cost under a Virtual
 * Safety Car (null = do not say, for example while one is out already). An open time
 * penalty comes on top; `maxLoss` is without it. Null
 * when there is no car on both sides, or his own gap is unknown.
 */
export function slotFor(
  field: Field | null,
  board: PitBoard | null,
  number: string,
  loss: number,
  target: number,
  vscLoss: number | null = null,
): SlotAnswer | null {
  if (!field || !board) return null;
  const gaps = new Map(board.leaderGaps.map((g) => [g.number, g.gap]));
  const mine = gaps.get(number);
  if (mine === null || mine === undefined) return null;
  const others: Other[] = field.cars
    .filter((c) => c.number !== number && !c.out)
    .flatMap((c) => {
      const gap = gaps.get(c.number);
      return gap === null || gap === undefined ? [] : [{ number: c.number, tla: c.tla || c.number, colour: c.colour, gap }];
    })
    .sort((a, b) => a.gap - b.gap);
  const front = others.filter((o) => o.gap < target).at(-1);
  const back = others.find((o) => o.gap >= target);
  if (!front || !back) return null;
  const projected = mine + loss + (penaltiesOf(board).get(number) ?? 0);
  const between = round(back.gap - front.gap);
  if (projected < front.gap) return { kind: "ahead", front, back, spare: round(back.gap - projected), between };
  if (projected < back.gap)
    return {
      kind: "fits",
      front,
      back,
      behindFront: round(projected - front.gap),
      aheadOfBack: round(back.gap - projected),
      between,
    };
  const need = round(projected - back.gap + SAFE_MARGIN);
  const maxLoss = round(loss - need);
  return { kind: "short", front, back, need, maxLoss, underVsc: vscLoss === null ? null : maxLoss > 0 && maxLoss >= vscLoss, between };
}
