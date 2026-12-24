// Safety Car calculator: under a Safety Car or VSC a pit stop costs less, because
// the cars on track drive slowly while the pit lane speed limit stays the same.
// This works out, per car, where he would rejoin if he pitted now and whether
// that stop is "free" (no places lost). Pure logic, so it can be tested.
import type { Field } from "./race";
import { pitLoss, type Loss, type PitBoard } from "./pits";
import type { Settings } from "./settings";
import { penaltiesOf } from "./penalties";
import { VSC_GAIN_BY_CIRCUIT } from "./vscGain";
import type { Snapshot } from "./coreTypes";

export type NeutralPhase = "safetyCar" | "virtualSafetyCar";

/** Less than this to spare to the car behind after the stop counts as tight. */
export const TIGHT_MARGIN = 1.5;

/**
 * The phase in which the calculator is shown: Safety Car until race control says
 * "SAFETY CAR IN THIS LAP", VSC until F1 says "VSC ending". Otherwise null.
 */
export function neutralPhase(snapshot: Snapshot | null | undefined): NeutralPhase | null {
  if (snapshot?.track === "safetyCar" && !snapshot.safetyCarEnding) return "safetyCar";
  if (snapshot?.track === "virtualSafetyCar") return "virtualSafetyCar";
  return null;
}

/** What a stop costs now: the normal pit loss times the share for this phase (in per cent). */
export function neutralLoss(normal: number, phase: NeutralPhase, shares: { scLossShare: number; vscLossShare: number }): number {
  const share = phase === "safetyCar" ? shares.scLossShare : shares.vscLossShare;
  return Math.round(normal * share) / 100;
}

export type NeutralSource = "own" | "circuit" | "share";
export type StopCost = {
  /** The normal pit loss and where it comes from. */
  normal: Loss;
  /** What a stop costs right now (the normal loss when nothing is neutralised). */
  now: number;
  /** Where `now` comes from, only under a Safety Car or VSC. */
  nowSource: NeutralSource | null;
  /** Stops at this circuit that the VSC value was measured from. */
  nowStops: number;
};

/** A circuit's own VSC loss is used from this many stops measured there. */
export const MIN_VSC_STOPS = 4;

/**
 * What a stop costs now. Normal: see `pitLoss`. Under the VSC: the user's own value,
 * else the loss measured under the VSC at this circuit in past races, else a share
 * of the normal loss. Under the Safety Car always a share: there the loss depends
 * too much on where the Safety Car picks up the field.
 */
export function stopCost(
  board: PitBoard | null,
  settings: Pick<Settings, "pitLoss" | "pitLossOwn" | "scLossShare" | "vscLossShare">,
  circuit: number | null,
  phase: NeutralPhase | null,
): StopCost {
  const own = circuit === null ? undefined : settings.pitLossOwn[String(circuit)];
  const normal = pitLoss(board, settings.pitLoss, circuit, own?.normal ?? null);
  if (!phase) return { normal, now: normal.seconds, nowSource: null, nowStops: 0 };
  if (phase === "virtualSafetyCar") {
    if (own?.vsc) return { normal, now: own.vsc, nowSource: "own", nowStops: 0 };
    const vsc = circuit === null ? undefined : VSC_GAIN_BY_CIRCUIT[circuit];
    if (vsc && vsc.stops >= MIN_VSC_STOPS) {
      // Stored as the time saved against a normal stop, so it also follows the user's own normal value.
      return { normal, now: Math.max(1, Math.round((normal.seconds - vsc.gain) * 10) / 10), nowSource: "circuit", nowStops: vsc.stops };
    }
  }
  return { normal, now: neutralLoss(normal.seconds, phase, settings), nowSource: "share", nowStops: 0 };
}

export type Verdict = "free" | "tight" | "costs" | "inPit" | "unknown";
export type CarRef = { number: string; tla: string; colour: string };
export type FreeStop = CarRef & {
  name: string;
  position: number;
  compound: string;
  tyreAge: number | null;
  verdict: Verdict;
  /** Seconds of time penalty he would serve in this stop, counted in the rest. */
  penalty: number;
  /** Position after the stop, when known. */
  rejoin: number | null;
  /** Cars that would get past him during the stop. */
  passedBy: CarRef[];
  /** The car he would come out behind, and by how much. */
  ahead: (CarRef & { margin: number }) | null;
  /** The car he would come out in front of, and by how much. */
  behind: (CarRef & { margin: number }) | null;
};

const ref = (c: CarRef): CarRef => ({ number: c.number, tla: c.tla, colour: c.colour });
const round = (n: number) => Math.round(n * 10) / 10;

/**
 * Every running car, in race order, with what a stop now would cost him.
 * A time penalty he still has to serve comes on top of `loss`. Assumes nobody else stops. A car that stands still on track makes no pit stop and
 * nobody has to fear it, so it is left out.
 */
export function freeStops(field: Field | null, board: PitBoard | null, loss: number): FreeStop[] {
  if (!field) return [];
  const gaps = new Map((board?.leaderGaps ?? []).map((g) => [g.number, g.gap]));
  const penalties = penaltiesOf(board);
  const running = field.cars.filter((c) => !c.out && !c.stopped);
  return running.map((car) => {
    const base = {
      ...ref(car),
      name: car.name,
      position: car.position,
      compound: car.compound,
      tyreAge: car.tyreAge,
      penalty: penalties.get(car.number) ?? 0,
      rejoin: null,
      passedBy: [],
      ahead: null,
      behind: null,
    };
    if (car.inPit) return { ...base, verdict: "inPit" as const };
    const mine = gaps.get(car.number);
    if (mine === null || mine === undefined) return { ...base, verdict: "unknown" as const };
    const projected = mine + loss + base.penalty;
    const others = running
      .filter((o) => o.number !== car.number)
      .map((o) => ({ car: o, gap: gaps.get(o.number) ?? null }))
      // A car without a gap (lapped, or not yet known) is always behind.
      .sort((a, b) => (a.gap ?? Infinity) - (b.gap ?? Infinity));
    const front = others.filter((o) => o.gap !== null && o.gap < projected);
    const passedBy = front.filter((o) => o.gap! >= mine).map((o) => ref(o.car));
    const last = front.at(-1);
    const ahead = last ? { ...ref(last.car), margin: round(projected - last.gap!) } : null;
    const next = others.find((o) => o.gap !== null && o.gap >= projected);
    const behind = next ? { ...ref(next.car), margin: round(next.gap! - projected) } : null;
    const verdict: Verdict = passedBy.length > 0 ? "costs" : behind && behind.margin < TIGHT_MARGIN ? "tight" : "free";
    return { ...base, verdict, rejoin: front.length + 1, passedBy, ahead, behind };
  });
}

export type LadderCar = CarRef & { me: boolean; at: number };
export type Ladder = {
  /** Every car near him, `at` from 0 to 1 along the bar (left = ahead on track). */
  cars: LadderCar[];
  /** Start and end of the zone a stop costs, from 0 to 1. */
  zone: { from: number; to: number };
  stop: FreeStop;
};

/** Seconds shown in front of him on the bar, and behind the end of the zone. */
export const LADDER_BEFORE = 4;
export const LADDER_AFTER = 6;

/** The bar for one driver: his gap, the zone a stop costs, and the cars around it. */
export function ladder(field: Field | null, board: PitBoard | null, number: string, loss: number): Ladder | null {
  const stop = freeStops(field, board, loss).find((s) => s.number === number);
  if (!field || !board || !stop || stop.verdict === "inPit" || stop.verdict === "unknown") return null;
  const gaps = new Map(board.leaderGaps.map((g) => [g.number, g.gap]));
  const mine = gaps.get(number)!;
  const start = mine - LADDER_BEFORE;
  const cost = loss + stop.penalty;
  const span = LADDER_BEFORE + cost + LADDER_AFTER;
  const at = (gap: number) => (gap - start) / span;
  const cars = field.cars
    .filter((c) => !c.out && !c.stopped && !(c.inPit && c.number !== number))
    .map((c) => ({ c, gap: gaps.get(c.number) }))
    .filter((x): x is { c: (typeof field.cars)[number]; gap: number } => typeof x.gap === "number")
    .filter((x) => x.gap >= start && x.gap <= start + span)
    .sort((a, b) => a.gap - b.gap)
    .map((x) => ({ ...ref(x.c), me: x.c.number === number, at: at(x.gap) }));
  return { cars, zone: { from: at(mine), to: at(mine + cost) }, stop };
}
