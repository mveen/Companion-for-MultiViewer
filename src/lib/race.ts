// Pure race logic for the battle radar, "my driver" and moments windows.
// The core sends the field and the gap per lap; every rule lives here.
import type { DriverTag } from "./rcm";
import type { TrackState } from "./tone";

export type LapGap = {
  lap: number;
  gap: number | null;
  ahead: string;
  disturbed: boolean;
  /** Official lap time in seconds, when F1 sent a new one. */
  time?: number | null;
  /** The tyre this lap was driven on. */
  compound?: string;
};
/** One sector driven: time, tyre and whether something special happened in it. */
export type SectorRun = {
  lap: number;
  /** 0, 1 or 2 (S1, S2, S3). */
  sector: number;
  time: number;
  compound: string;
  /** Pit entry or exit during this sector (exit falls in S1, entry in S3). */
  pit: boolean;
  /** Safety Car, VSC or red flag during this sector, or not fully seen. */
  neutral: boolean;
};

export type Car = {
  number: string;
  tla: string;
  name: string;
  team: string;
  colour: string;
  position: number;
  gap: number | null;
  /** Seconds behind the leader; null for the leader and for cars a lap or more down. */
  gapToLeader?: number | null;
  laps: number;
  inPit: boolean;
  out: boolean;
  /** Stands still on track (crash detection), also before F1 reports it as stopped. */
  stopped?: boolean;
  compound: string;
  tyreAge: number | null;
  /** Last official lap time in seconds. */
  lastLap?: number | null;
  history: LapGap[];
  /** The last sectors driven, oldest first. */
  sectors?: SectorRun[];
};
export type Field = { race: boolean; lap: number | null; totalLaps: number | null; cars: Car[] };

export type MomentTag = "stop" | "flag" | "safetyCar" | "check" | "penalty" | "served" | "overtake" | "other";
export type Moment = {
  id: string;
  at: number;
  lap: number | null;
  tag: MomentTag;
  text: string;
  detected: boolean;
  drivers: DriverTag[];
  /** Overtakes only: the place the overtaking car won. */
  position?: number;
};

export type SyncState = "offline" | "noPlayers" | "paused" | "ready" | "failed";
export type SyncStatus = {
  enabled: boolean;
  lead: string;
  /** The screen everything follows now: the chosen one, or a stand-in when it is not open. */
  following: string | null;
  state: SyncState;
  titles: string[];
  followers: number;
  lastSync: number | null;
  live: boolean;
  canReturn: boolean;
};

export type BattleRules = {
  /** "Now": gap at most this (seconds). */
  nowGap: number;
  /** A running battle disappears above this gap. */
  dropGap: number;
  /** "Coming": gap at most this. */
  comingGap: number;
  /** "Coming": at least this much faster per lap (seconds). */
  minClosing: number;
  /** "Coming": within the "now" gap in at most this many laps. */
  maxLaps: number;
  /** No prediction in the first laps of the race. */
  skipStart: number;
  /** No prediction in the first clean laps after a restart or pit stop. */
  skipAfter: number;
  maxRows: number;
};

/** How many laps the pace difference is averaged over. */
const AVERAGE_LAPS = 3;
/** Gaps are in thousandths; this avoids 1.0000001 counting as "more than 1.0". */
const EPS = 1e-6;

/**
 * Seconds per lap that `car` gains on the car `ahead` of it, from the clean laps
 * since the last Safety Car or pit stop. Null while there is not enough to go on.
 */
export function closingRate(car: Car, ahead: string, skipAfter: number): { rate: number; closing: number } | null {
  const clean: LapGap[] = [];
  for (let i = car.history.length - 1; i >= 0; i--) {
    const s = car.history[i];
    const next = clean[0];
    if (s.disturbed || s.gap === null || s.ahead !== ahead || (next && next.lap !== s.lap + 1)) break;
    clean.unshift(s);
  }
  if (clean.length <= skipAfter || clean.length < 3) return null;
  const last = clean.slice(-(AVERAGE_LAPS + 1));
  const deltas = last.slice(1).map((s, i) => (last[i].gap as number) - (s.gap as number));
  return {
    rate: deltas.reduce((sum, d) => sum + d, 0) / deltas.length,
    closing: deltas.filter((d) => d > EPS).length,
  };
}

export type Battle = {
  key: string;
  /** The position being fought for. */
  position: number;
  /** Front car first. Two cars, or more for a train. */
  cars: Car[];
  gap: number;
  rate: number | null;
  /** 0 = now; otherwise the expected number of laps. */
  inLaps: number;
};

const pairKey = (ahead: Car, car: Car) => `${ahead.number}-${car.number}`;

/**
 * The battles to show. `running` holds the pairs that were "now" the previous
 * time (so a battle does not flicker around the limit); the new set is returned.
 */
export function findBattles(
  field: Field,
  rules: BattleRules,
  neutralised: boolean,
  running: ReadonlySet<string> = new Set(),
): { battles: Battle[]; running: Set<string> } {
  const now = new Set<string>();
  const found: Battle[] = [];
  if (!field.race || neutralised) return { battles: found, running: now };
  const lap = field.lap;
  let train: Battle | null = null;
  for (let i = 1; i < field.cars.length; i++) {
    const ahead = field.cars[i - 1];
    const car = field.cars[i];
    const gap = car.gap;
    const racing =
      gap !== null && !car.out && !ahead.out && !car.inPit && !ahead.inPit && Math.abs(ahead.laps - car.laps) <= 1;
    if (!racing) {
      train = null;
      continue;
    }
    const key = pairKey(ahead, car);
    const pace = closingRate(car, ahead.number, rules.skipAfter);
    const isNow = gap <= rules.nowGap + EPS || (running.has(key) && gap <= rules.dropGap + EPS);
    if (isNow) {
      now.add(key);
      if (train) {
        train.cars.push(car);
        train.key += `-${car.number}`;
        train.gap = Math.max(train.gap, gap);
        train.rate = null;
      } else {
        train = { key, position: ahead.position, cars: [ahead, car], gap, rate: pace?.rate ?? null, inLaps: 0 };
        found.push(train);
      }
      continue;
    }
    train = null;
    if (lap === null || lap <= rules.skipStart || !pace) continue;
    if (gap > rules.comingGap + EPS || pace.rate < rules.minClosing - EPS || pace.closing < 2) continue;
    const inLaps = Math.max(1, Math.ceil((gap - rules.nowGap) / pace.rate - EPS));
    const left = field.totalLaps === null ? null : field.totalLaps - lap;
    if (inLaps > rules.maxLaps || (left !== null && inLaps > left)) continue;
    found.push({ key, position: ahead.position, cars: [ahead, car], gap, rate: pace.rate, inLaps });
  }
  found.sort((a, b) => a.inLaps - b.inLaps || a.position - b.position);
  return { battles: found.slice(0, rules.maxRows), running: now };
}

export type Penalty = { kind: "seconds"; seconds: number } | { kind: "driveThrough" } | { kind: "stopGo" };

/** Penalties given to this car that race control has not reported as served. Oldest first. */
export function openPenalties(moments: readonly Moment[], number: string): Penalty[] {
  const open: Penalty[] = [];
  const same = (a: Penalty, b: Penalty) => a.kind === b.kind && (a.kind !== "seconds" || (b as typeof a).seconds === a.seconds);
  for (const m of [...moments].sort((a, b) => a.at - b.at)) {
    if ((m.tag !== "penalty" && m.tag !== "served") || !m.drivers.some((d) => d.number === number)) continue;
    const text = m.text.toUpperCase();
    const seconds = /(\d+)\s*SECOND/.exec(text);
    const penalty: Penalty | null = /DRIVE[ -]THROUGH/.test(text)
      ? { kind: "driveThrough" }
      : /STOP.{0,3}GO/.test(text)
        ? { kind: "stopGo" }
        : seconds
          ? { kind: "seconds", seconds: Number(seconds[1]) }
          : null;
    if (!penalty) continue;
    if (m.tag === "penalty") open.push(penalty);
    else {
      const at = open.findIndex((p) => same(p, penalty));
      if (at >= 0) open.splice(at, 1);
    }
  }
  return open;
}

/**
 * Whether cars can be racing. In a race F1 only sets the session status to "Started"
 * at lights out; on the grid and in the formation lap it is "Inactive", when stopped
 * "Aborted". An unknown status counts as underway. Same rule as `underway` in model/state.rs.
 */
export const isUnderway = (session: string | undefined): boolean => session !== "Inactive" && session !== "Aborted";

/** Overtaking is not allowed: Safety Car, VSC (also while it ends) or red flag. */
export const isNeutralised = (track: TrackState | undefined): boolean =>
  track === "safetyCar" || track === "virtualSafetyCar" || track === "virtualSafetyCarEnding" || track === "red";

/** The newest messages about one car, newest first. Overtakes are not race control messages. */
export function messagesFor(moments: readonly Moment[], number: string, max: number): Moment[] {
  return moments
    .filter((m) => m.tag !== "overtake" && m.drivers.some((d) => d.number === number))
    .slice(-max)
    .reverse();
}

export type MomentFilter = "all" | "incidents" | "penalties" | "mine";
export const MOMENT_FILTERS: readonly MomentFilter[] = ["all", "incidents", "penalties", "mine"];

/** Newest first. Overtakes (seen by Companion itself) only show in "What I missed". */
export function filterMoments(moments: readonly Moment[], filter: MomentFilter, mine: readonly string[]): Moment[] {
  const keep = (m: Moment) => {
    if (m.tag === "overtake") return false;
    if (filter === "incidents") return m.tag === "stop" || m.tag === "flag" || m.tag === "safetyCar" || m.tag === "check";
    if (filter === "penalties") return m.tag === "penalty" || m.tag === "served";
    if (filter === "mine") return m.drivers.some((d) => mine.includes(d.number));
    return true;
  };
  return moments.filter(keep).sort((a, b) => b.at - a.at);
}

/** "0.8" style, always one decimal. */
export const seconds = (value: number) => value.toFixed(1);
