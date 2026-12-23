import { missedRows, type AwayStatus, type MissedRow } from "../missed";
import type { PitStop } from "../pits";
import type { Moment } from "../race";

/** A moment as a row, like those of "What I missed". */
export const momentRow = (m: Moment): MissedRow => ({ kind: "moment", id: m.id, at: m.at, lap: m.lap, tag: m.tag, moment: m });

/** What has happened so far while you are away: as if you came back now. */
export function missedSoFar(away: AwayStatus, moments: readonly Moment[], stops: readonly PitStop[], lap: number | null): MissedRow[] {
  if (away.state !== "away" || away.since === null) return [];
  const until = Math.max(away.since, ...moments.map((m) => m.at), ...stops.map((s) => s.at ?? 0));
  return missedRows({ ...away, state: "back", until, untilLap: lap }, moments, stops);
}
