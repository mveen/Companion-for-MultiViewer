// Pure logic for the pit stop board. The core measures the stops and the
// undercut duels; this decides what each row says and where a car would rejoin.
import { PIT_LOSS_BY_CIRCUIT, type CircuitPitLoss } from "./pitLossHistory";
import type { Field } from "./race";
import type { Duel, PitBoard, PitStop } from "./coreTypes";

export type { Duel, PitBoard, PitStop } from "./coreTypes";

/** Same as `DUEL_MAX_GAP` in the core: an undercut starts within this gap. */
export const DUEL_MAX_GAP = 5.0;

/** A pit lane time this much above the median of the race counts as slow. */
export const SLOW_MARGIN = 2.0;

export type StopNote =
  | { kind: "inLane" }
  | { kind: "pitLaneStart" }
  | { kind: "neutralised" }
  | { kind: "penalty"; seconds: number }
  | { kind: "fastest" }
  | { kind: "slow"; seconds: number }
  | { kind: "undercut"; worked: boolean; other: string }
  | { kind: "none" };

function median(values: number[]): number | null {
  if (values.length === 0) return null;
  const v = [...values].sort((a, b) => a - b);
  const m = Math.floor(v.length / 2);
  return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2;
}

/** What the "result" column of each stop says, by stop id. */
export function stopNotes(stops: PitStop[], duels: Duel[]): Map<string, StopNote> {
  const notes = new Map<string, StopNote>();
  const clean = stops.filter((s) => !s.neutralised && !s.pitLaneStart && s.penalty === null && s.pitLane !== null);
  const mid = median(clean.map((s) => s.pitLane!));
  // "Fastest so far": the quickest clean stop, once there are at least two to compare.
  const fastest = clean.length >= 2 ? clean.reduce((a, b) => (b.pitLane! < a.pitLane! ? b : a)) : null;
  for (const s of stops) {
    const duel = duels.find((d) => d.id === s.id && (d.status === "worked" || d.status === "failed"));
    let note: StopNote = { kind: "none" };
    if (s.pitLaneStart) note = { kind: "pitLaneStart" };
    else if (s.stage === "inLane") note = { kind: "inLane" };
    else if (s.penalty !== null) note = { kind: "penalty", seconds: s.penalty };
    else if (s.neutralised) note = { kind: "neutralised" };
    else if (duel) note = { kind: "undercut", worked: duel.status === "worked", other: duel.defender.tla || duel.defender.number };
    else if (fastest && s.id === fastest.id) note = { kind: "fastest" };
    else if (mid !== null && s.pitLane !== null && clean.length >= 3 && s.pitLane - mid >= SLOW_MARGIN)
      note = { kind: "slow", seconds: Math.round((s.pitLane - mid) * 10) / 10 };
    notes.set(s.id, note);
  }
  return notes;
}

export type LossSource = "own" | "measured" | "circuit" | "setting";
export type Loss = { seconds: number; source: LossSource; circuit?: CircuitPitLoss };

/**
 * The normal pit loss to use: the user's own value for this circuit, else measured
 * in this race when there is enough, else the usual loss at this circuit from past
 * races, else the setting.
 */
export function pitLoss(board: PitBoard | null, setting: number, circuit: number | null = null, own: number | null = null): Loss {
  const known = circuit === null ? undefined : PIT_LOSS_BY_CIRCUIT[circuit];
  if (own !== null && own > 0) return { seconds: own, source: "own", circuit: known };
  const measured = board?.loss.seconds;
  if (typeof measured === "number" && measured > 0) return { seconds: measured, source: "measured", circuit: known };
  if (known) return { seconds: known.seconds, source: "circuit", circuit: known };
  return { seconds: setting, source: "setting" };
}

export type Rejoin = {
  position: number;
  /** The car he would come out behind, and by how much. */
  ahead: { number: string; tla: string; colour: string; margin: number } | null;
  /** The car he would come out in front of, and by how much. */
  behind: { number: string; tla: string; colour: string; margin: number } | null;
};

/**
 * Where `number` would rejoin if he pitted now: his gap to the leader plus the
 * pit loss, against the gaps of the cars on track. Null when that is unknown.
 */
export function rejoin(field: Field | null, board: PitBoard | null, number: string, loss: number): Rejoin | null {
  if (!field || !board || !number) return null;
  const me = field.cars.find((c) => c.number === number);
  const mine = board.leaderGaps.find((g) => g.number === number)?.gap;
  if (!me || me.out || me.inPit || mine === null || mine === undefined) return null;
  return rejoinFrom(field, board, number, mine + loss);
}

/** Where `number` comes out with `projected` seconds to the leader, against the cars on track. */
export function rejoinFrom(field: Field, board: PitBoard, number: string, projected: number): Rejoin {
  const gaps = new Map(board.leaderGaps.map((g) => [g.number, g.gap]));
  const others = field.cars
    .filter((c) => c.number !== number && !c.out)
    .map((c) => ({ car: c, gap: gaps.get(c.number) ?? null }))
    // A lapped car (no gap) is always behind.
    .sort((a, b) => (a.gap ?? Infinity) - (b.gap ?? Infinity));
  const front = others.filter((o) => o.gap !== null && o.gap < projected);
  const back = others.filter((o) => !(o.gap !== null && o.gap < projected));
  const a = front.at(-1);
  const b = back.find((o) => o.gap !== null);
  const round = (n: number) => Math.round(n * 10) / 10;
  return {
    position: front.length + 1,
    ahead: a ? { number: a.car.number, tla: a.car.tla, colour: a.car.colour, margin: round(projected - a.gap!) } : null,
    behind: b ? { number: b.car.number, tla: b.car.tla, colour: b.car.colour, margin: round(b.gap! - projected) } : null,
  };
}

/** The stop one driver is making right now (in the pit lane or on the out lap). */
export type OwnStop = {
  stop: PitStop;
  /** 1 for the first stop of the session. */
  count: number;
  /** Seconds since pit entry, while in the pit lane and the clock is known. */
  elapsed: number | null;
};

export function currentStop(board: PitBoard | null, number: string): OwnStop | null {
  if (!board || !number) return null;
  const own = board.stops.filter((s) => s.number === number && !s.pitLaneStart);
  const stop = own.at(-1);
  if (!stop || stop.stage === "done") return null;
  const clock = board.now ?? null;
  const elapsed =
    stop.stage === "inLane" && clock !== null && stop.at !== null && clock >= stop.at ? (clock - stop.at) / 1000 : null;
  return { stop, count: own.length, elapsed };
}

/**
 * Where a car in the pit lane is expected to rejoin: its gap to the leader just
 * before it came in plus the pit loss, and the time penalty it serves. Null when that gap is unknown.
 */
export function rejoinAfterEntry(field: Field | null, board: PitBoard | null, stop: PitStop, loss: number): Rejoin | null {
  if (!field || !board || stop.gapBefore === null || stop.gapBefore === undefined) return null;
  return rejoinFrom(field, board, stop.number, stop.gapBefore + loss + (stop.penalty ?? 0));
}

/** The duel to show first: a running one, else the newest. */
export function defaultDuel(duels: Duel[]): number {
  for (let i = duels.length - 1; i >= 0; i--) if (duels[i].status === "waiting") return i;
  return duels.length - 1;
}
