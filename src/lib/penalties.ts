// What time penalties that still have to be served mean for the race. The core decides which
// are open (src-tauri/src/pits/penalties.rs). A driver serves one at his next stop; without
// another stop it is added after the finish.
import type { Field, PitBoard } from "./coreTypes";

/** Seconds of penalty still to serve, per racing number. */
export type Penalties = ReadonlyMap<string, number>;

export const penaltiesOf = (board: PitBoard | null): Penalties => new Map((board?.penalties ?? []).map((p) => [p.number, p.seconds]));

/**
 * The place a car would have if everyone finished like this, with every open penalty added.
 * Null when that changes nothing for him, or his gap to the leader is not known.
 */
export function placeWithPenalties(field: Field | null, board: PitBoard | null, number: string): number | null {
  const open = penaltiesOf(board);
  if (!field?.race || !board || open.size === 0) return null;
  const gaps = new Map(board.leaderGaps.map((g) => [g.number, g.gap]));
  const me = field.cars.find((c) => c.number === number);
  const mine = gaps.get(number);
  if (!me || me.out || typeof mine !== "number") return null;
  const myPenalty = open.get(number) ?? 0;
  let place = me.position;
  for (const c of field.cars) {
    const gap = gaps.get(c.number);
    // A lapped car (no gap) stays behind. Two cars without a penalty keep their order, also
    // when their gaps are not from the same moment.
    if (c.number === number || c.out || typeof gap !== "number") continue;
    const penalty = open.get(c.number) ?? 0;
    if (myPenalty === penalty) continue;
    const difference = gap + penalty - (mine + myPenalty);
    if (c.position < me.position && difference > 0) place--;
    else if (c.position > me.position && difference < 0) place++;
  }
  return place === me.position ? null : place;
}
