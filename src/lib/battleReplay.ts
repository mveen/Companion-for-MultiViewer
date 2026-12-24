// Replays a finished race lap by lap through the battle radar, to see how often
// its "coming" predictions come true. Used to tune the default battle rules
// (see tools/battle-backtest.md); not used by the app itself.
import { findBattles, type BattleRules, type Car, type Field, type LapGap } from "./race";

/** One finished race, as plain lap data (from OpenF1 or a recording). */
export type RaceLaps = {
  totalLaps: number;
  /** Per driver: the time (seconds from any fixed point) at which they finished each lap; index 0 = lap 1. */
  crossings: Record<string, (number | null)[]>;
  /** Per driver: laps on which they were in the pit lane (in lap and out lap). */
  pitLaps: Record<string, number[]>;
  /** Laps under Safety Car, VSC or red flag. */
  neutralLaps: number[];
};

export type Outcome = "hit" | "miss" | "interrupted";
export type Prediction = { lap: number; key: string; gap: number; rate: number; inLaps: number; outcome: Outcome; actual: number | null };
export type ReplayResult = {
  predictions: Prediction[];
  /** Fights that started on a clean lap (gap from above the drop gap to within the "now" gap). */
  onsets: number;
  /** ...of which the radar announced beforehand. */
  announced: number;
  /** Evaluated laps, rows shown per lap summed, laps with more fights than rows. */
  laps: number;
  rows: number;
  comingRows: number;
  overflow: number;
};

const key = (ahead: string, car: string) => `${ahead}-${car}`;
/** Laps of leeway after the predicted lap before a prediction counts as wrong. */
const SLACK = 2;

/** The field at the moment the last car finishes `lap`, as the timing screen would show it. */
function fieldAt(race: RaceLaps, lap: number, history: Map<string, LapGap[]>): Field {
  const at = (d: string, l: number) => race.crossings[d]?.[l - 1] ?? null;
  const order = Object.keys(race.crossings)
    .filter((d) => at(d, lap) !== null)
    .sort((a, b) => (at(a, lap) as number) - (at(b, lap) as number));
  const cars: Car[] = order.map((d, i) => {
    const ahead = i > 0 ? order[i - 1] : "";
    let gap: number | null = null;
    if (ahead) {
      const own = at(d, lap) as number;
      const next = at(ahead, lap + 1);
      // Lapped by the car ahead: the timing screen shows "1L", not seconds.
      gap = next !== null && next < own ? null : Math.round((own - (at(ahead, lap) as number)) * 1000) / 1000;
    }
    const pitting = race.pitLaps[d]?.includes(lap) ?? false;
    const h = history.get(d) ?? [];
    const disturbed = pitting || race.neutralLaps.includes(lap) || lap === 1;
    h.push({ lap, gap, ahead, disturbed, time: null, compound: "" });
    history.set(d, h.slice(-20));
    return {
      number: d, tla: d, name: d, team: "", colour: "", position: i + 1, gap, gapToLeader: null, laps: lap,
      inPit: pitting, out: false, stopped: false, compound: "", tyreAge: null, lastLap: null, history: [...(history.get(d) as LapGap[])],
      sectors: [],
    };
  });
  return { race: true, lap, totalLaps: race.totalLaps, cars };
}

/** Gap of `car` to `ahead` at the end of `lap`, if `ahead` was directly in front. */
function pairGap(fields: Field[], lap: number, ahead: string, car: string): number | null | undefined {
  const f = fields[lap - 1];
  if (!f) return undefined;
  const i = f.cars.findIndex((c) => c.number === car);
  if (i <= 0 || f.cars[i - 1].number !== ahead) return undefined;
  return f.cars[i].gap;
}

export function replay(race: RaceLaps, rules: BattleRules): ReplayResult {
  const history = new Map<string, LapGap[]>();
  const fields: Field[] = [];
  for (let lap = 1; lap <= race.totalLaps; lap++) fields.push(fieldAt(race, lap, history));

  const clean = (lap: number, ...drivers: string[]) =>
    !race.neutralLaps.includes(lap) && drivers.every((d) => !(race.pitLaps[d]?.includes(lap) ?? false));

  const result: ReplayResult = { predictions: [], onsets: 0, announced: 0, laps: 0, rows: 0, comingRows: 0, overflow: 0 };
  let running = new Set<string>();
  let previous = new Set<string>();
  const comingSince = new Map<string, number>();
  for (const field of fields) {
    const lap = field.lap as number;
    const neutral = race.neutralLaps.includes(lap);
    const all = findBattles(field, { ...rules, maxRows: 99 }, neutral, running);
    running = all.running;
    const shown = all.battles.slice(0, rules.maxRows);
    if (!neutral) {
      result.laps++;
      result.rows += shown.length;
      result.comingRows += shown.filter((b) => b.inLaps > 0).length;
      if (all.battles.length > rules.maxRows) result.overflow++;
    }
    const coming = new Set<string>();
    for (const b of all.battles) {
      if (b.inLaps === 0) continue;
      coming.add(b.key);
      comingSince.set(b.key, lap);
      if (previous.has(b.key)) continue;
      const [ahead, car] = b.key.split("-");
      let outcome: Outcome = "miss";
      let actual: number | null = null;
      // Judged over the predicted laps plus two, so a long prediction is not judged more leniently.
      for (let l = lap + 1; l <= Math.min(race.totalLaps, lap + b.inLaps + SLACK); l++) {
        const g = pairGap(fields, l, ahead, car);
        if (!clean(l, ahead, car) || g === undefined) {
          // Pit stop, Safety Car or someone in between: the prediction could not come true.
          // A car that got past counts as a hit.
          const f = fields[l - 1];
          const passed = f && f.cars.findIndex((c) => c.number === car) === f.cars.findIndex((c) => c.number === ahead) - 1;
          if (passed && clean(l, ahead, car)) {
            outcome = "hit";
            actual = l - lap;
          } else outcome = "interrupted";
          break;
        }
        if (g !== null && g <= rules.nowGap + 1e-6) {
          outcome = "hit";
          actual = l - lap;
          break;
        }
      }
      result.predictions.push({ lap, key: b.key, gap: b.gap, rate: b.rate as number, inLaps: b.inLaps, outcome, actual });
    }
    // A fight starts: within the "now" gap this lap, clearly apart the lap before, on clean laps.
    if (lap > rules.skipStart + 1) {
      for (let i = 1; i < field.cars.length; i++) {
        const ahead = field.cars[i - 1].number;
        const car = field.cars[i].number;
        const g = field.cars[i].gap;
        const before = pairGap(fields, lap - 1, ahead, car);
        if (g === null || g > rules.nowGap + 1e-6 || before == null || before <= rules.dropGap + 1e-6) continue;
        if (!clean(lap, ahead, car) || !clean(lap - 1, ahead, car)) continue;
        result.onsets++;
        const since = comingSince.get(key(ahead, car));
        if (since !== undefined && since < lap && since >= lap - rules.maxLaps) result.announced++;
      }
    }
    previous = coming;
  }
  return result;
}

/** Crossing times from OpenF1 `/v1/laps` rows. */
export function crossingsFromOpenF1(
  laps: { driver_number: number; lap_number: number; date_start: string | null; lap_duration: number | null }[],
): Record<string, (number | null)[]> {
  const starts = new Map<string, Map<number, { start: number | null; duration: number | null }>>();
  for (const l of laps) {
    const d = String(l.driver_number);
    if (!starts.has(d)) starts.set(d, new Map());
    starts.get(d)!.set(l.lap_number, { start: l.date_start ? Date.parse(l.date_start) / 1000 : null, duration: l.lap_duration });
  }
  const out: Record<string, (number | null)[]> = {};
  for (const [d, byLap] of starts) {
    const max = Math.max(...byLap.keys());
    const row: (number | null)[] = [];
    for (let lap = 1; lap <= max; lap++) {
      const own = byLap.get(lap);
      const nextStart = byLap.get(lap + 1)?.start ?? null;
      // Lap 1 starts at the lights for everyone, so use its duration only as a fallback.
      const end = nextStart ?? (own?.start != null && own.duration != null ? own.start + own.duration : null);
      row.push(end);
    }
    out[d] = row;
  }
  return out;
}

/** Laps under SC, VSC or red flag from OpenF1 `/v1/race_control` rows. */
export function neutralLapsFromOpenF1(rows: { lap_number: number | null; message: string; flag: string | null }[]): number[] {
  const laps = new Set<number>();
  let from: number | null = null;
  let last = 0;
  for (const r of rows) {
    const m = r.message.toUpperCase();
    const lap = r.lap_number;
    if (lap === null) continue;
    last = Math.max(last, lap);
    // Older seasons write "VIRTUAL SAFETY CAR DEPLOYED", 2026 writes "VSC DEPLOYED".
    if (/(SAFETY CAR|VSC) DEPLOYED/.test(m) || r.flag === "RED") from ??= lap;
    const ends = /SAFETY CAR IN THIS LAP|(SAFETY CAR|VSC) ENDING|RESUME|RESTART/.test(m) || (r.flag === "GREEN" && from !== null && /TRACK CLEAR/.test(m));
    if (ends && from !== null) {
      for (let l = from; l <= lap; l++) laps.add(l);
      from = null;
    }
  }
  // Still going on at the end: the race finished that way.
  if (from !== null) for (let l = from; l <= last; l++) laps.add(l);
  return [...laps].sort((a, b) => a - b);
}

type OpenF1Lap = { driver_number: number; lap_number: number; date_start: string | null; lap_duration: number | null; is_pit_out_lap?: boolean };
type OpenF1Pit = { driver_number: number; lap_number: number };
type OpenF1Message = { lap_number: number | null; message: string; flag: string | null };

/** A race from OpenF1's `/v1/laps`, `/v1/pit` and `/v1/race_control` for one session. */
export function raceFromOpenF1(laps: OpenF1Lap[], pits: OpenF1Pit[], messages: OpenF1Message[]): RaceLaps {
  const crossings = crossingsFromOpenF1(laps);
  const pitLaps: Record<string, number[]> = {};
  const add = (driver: number, ...l: number[]) => (pitLaps[String(driver)] ??= []).push(...l);
  for (const p of pits) add(p.driver_number, p.lap_number, p.lap_number + 1);
  for (const l of laps) if (l.is_pit_out_lap) add(l.driver_number, l.lap_number);
  const totalLaps = Math.max(0, ...Object.values(crossings).map((r) => r.length));
  return { totalLaps, crossings, pitLaps, neutralLaps: neutralLapsFromOpenF1(messages) };
}

export type Summary = {
  races: number;
  /** "Coming" predictions per race. */
  perRace: number;
  /** Share of predictions that came true, leaving out those a pit stop or Safety Car cut short. */
  right: number;
  /** Share cut short by a pit stop, Safety Car or a car in between. */
  interrupted: number;
  /** Share of fights that started on a clean lap and were announced beforehand. */
  announced: number;
  /** Per predicted number of laps: right, wrong, interrupted. */
  byLaps: Record<number, { hit: number; miss: number; interrupted: number }>;
};

export function summarise(results: ReplayResult[]): Summary {
  const byLaps: Summary["byLaps"] = {};
  let hit = 0, miss = 0, cut = 0, onsets = 0, announced = 0;
  for (const r of results) {
    onsets += r.onsets;
    announced += r.announced;
    for (const p of r.predictions) {
      (byLaps[p.inLaps] ??= { hit: 0, miss: 0, interrupted: 0 })[p.outcome]++;
      if (p.outcome === "hit") hit++;
      else if (p.outcome === "miss") miss++;
      else cut++;
    }
  }
  const all = hit + miss + cut;
  const share = (a: number, b: number) => (b === 0 ? 0 : a / b);
  return {
    races: results.length,
    perRace: share(all, results.length),
    right: share(hit, hit + miss),
    interrupted: share(cut, all),
    announced: share(announced, onsets),
    byLaps,
  };
}
