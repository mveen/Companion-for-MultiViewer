// The director: which onboard to put on the director screen, and when.
// Pure functions, covered by director.test.ts. The window calls `observe` with every
// new field, then `decide`; the Rust core does the actual switch in MultiViewer.
import type { Crash } from "./crash";
import { buildBoard, type Quali } from "./quali";
import { findBattles, type BattleRules, type Field } from "./race";

/** Kinds of moments, most important first. "quiet": nothing happens, so my drivers and the top 3 take turns. */
export const TRIGGERS = ["stopped", "pit", "quali", "battle", "quiet"] as const;
export type Trigger = (typeof TRIGGERS)[number];
export type Triggers = Record<Trigger, boolean>;
export const DEFAULT_TRIGGERS: Triggers = { stopped: true, pit: true, quali: true, battle: true, quiet: true };

/** Why a car is worth showing: a text key with its values. */
export type Reason = { key: string; params: Record<string, string | number> };
export type Candidate = {
  tla: string;
  number: string;
  colour: string;
  trigger: Trigger;
  reason: Reason;
  /** Lower is better, among candidates of the same trigger. */
  rank: number;
};
export type Shot = { tla: string; trigger: Trigger; reason: Reason; since: number };

/** A battle or flying lap stays at least this long, so the picture does not flicker. */
export const MIN_SHOT_MS = 20_000;
/** A stopped car is shown right away, once, for this long (its onboard often shows a still picture). */
export const STOPPED_SHOT_MS = 20_000;
/** When nothing happens, each of my drivers and the top 3 get this long in turn. */
export const QUIET_SHOT_MS = 30_000;
/** A battle or flying lap may take over from such a turn after this long. */
export const QUIET_MIN_MS = 10_000;
/** A pit stop: from entering the pit lane, for this long. */
export const PIT_MS = 25_000;
/** "Car stopped" from race control counts for this long. */
export const STOPPED_MESSAGE_MS = 30_000;
/** Only pit stops of cars this high up. */
export const PIT_TOP = 10;
/** The top this many take turns with my drivers when nothing happens. */
export const QUIET_TOP = 3;

type Seen = { position: number; inPit: boolean };
type Event = Candidate & { until: number };

/** What the director remembers between two looks at the field. */
export type Memory = {
  lap: number | null;
  cars: Map<string, Seen>;
  events: Event[];
  /** Stopped cars that already had their shot: never again (until a jump in time). */
  stoppedDone: Set<string>;
  /** Battles that were "now" last time (see findBattles). */
  running: Set<string>;
};

export function newMemory(): Memory {
  return { lap: null, cars: new Map(), events: [], stoppedDone: new Set(), running: new Set() };
}

/**
 * Looks at a new field: who just entered the pits. A jump in the lap count (rewind,
 * jump to a moment) starts over.
 */
export function observe(memory: Memory, field: Field | null, now: number): void {
  memory.events = memory.events.filter((e) => e.until > now);
  if (!field || !field.race) {
    memory.cars.clear();
    memory.lap = null;
    return;
  }
  const lap = field.lap;
  const jumped = memory.lap !== null && lap !== null && (lap < memory.lap || lap > memory.lap + 1);
  if (jumped) {
    memory.cars.clear();
    memory.events = [];
    memory.stoppedDone.clear();
  }
  const before = memory.cars;
  for (const car of field.cars) {
    const was = before.get(car.number);
    if (!was || !car.inPit || was.inPit || car.out || was.position > PIT_TOP) continue;
    memory.events = memory.events.filter((e) => e.number !== car.number);
    memory.events.push({
      tla: car.tla,
      number: car.number,
      colour: car.colour,
      trigger: "pit",
      reason: { key: "director.why.pit", params: { position: was.position } },
      rank: was.position,
      until: now + PIT_MS,
    });
  }
  memory.cars = new Map(field.cars.map((c) => [c.number, { position: c.position, inPit: c.inPit }]));
  memory.lap = lap;
}

/** "Car 23 (ALB) stopped" from race control, with when it came in. */
export type StoppedMessage = { number: string; tla: string; colour: string; at: number };

export type Input = {
  now: number;
  field: Field | null;
  neutral: boolean;
  crashes: readonly Crash[];
  stoppedMessages: readonly StoppedMessage[];
  quali: Quali | null;
  battle: BattleRules;
  triggers: Triggers;
  /** Racing numbers of "my drivers", in order. */
  mine: readonly string[];
};

/** Everything worth showing right now: best first, then the "quiet" cars in their turn order. */
export function candidates(memory: Memory, input: Input): Candidate[] {
  const { now, field, triggers } = input;
  const found: Candidate[] = [];
  const add = (c: Candidate) => {
    if (c.tla && triggers[c.trigger]) found.push(c);
  };

  // A stopped car: from the crash detection, or from race control. Shown once.
  const stopped: Candidate[] = [];
  const why = { key: "director.why.stopped", params: {} };
  input.crashes.forEach((c, i) => stopped.push({ tla: c.tla, number: c.number, colour: c.color, trigger: "stopped", reason: why, rank: i }));
  for (const m of input.stoppedMessages) {
    if (now - m.at > STOPPED_MESSAGE_MS || stopped.some((s) => s.number === m.number)) continue;
    stopped.push({ tla: m.tla, number: m.number, colour: m.colour, trigger: "stopped", reason: why, rank: 100 });
  }
  stopped.filter((s) => !memory.stoppedDone.has(s.number)).forEach(add);

  memory.events.filter((e) => e.until > now).forEach(({ until: _until, ...e }) => add(e));

  if (input.quali) {
    const board = buildBoard(input.quali, input.quali.cars.length);
    for (const row of board.rows) {
      if (!row.threat || row.now.kind !== "flying") continue;
      add({
        tla: row.car.tla,
        number: row.car.number,
        colour: row.car.colour,
        trigger: "quali",
        reason: { key: board.knockout ? "director.why.through" : "director.why.pole", params: { position: row.place ?? 0 } },
        // The further into the lap, the sooner it counts.
        rank: (3 - row.now.done) * 100 + (row.place ?? 99),
      });
    }
  }

  if (field) {
    // Every battle within the gap right now, not only the rows the battle radar shows.
    const result = findBattles(field, { ...input.battle, maxRows: field.cars.length }, input.neutral, memory.running);
    memory.running = result.running;
    for (const b of result.battles) {
      if (b.inLaps !== 0) continue;
      // A train of cars: every car in it chases the one ahead.
      for (let i = 1; i < b.cars.length; i++) {
        const [ahead, chaser] = [b.cars[i - 1], b.cars[i]];
        const gap = chaser.gap ?? b.gap;
        add({
          tla: chaser.tla,
          number: chaser.number,
          colour: chaser.colour,
          trigger: "battle",
          reason: { key: "director.why.battle", params: { position: ahead.position, gap: gap.toFixed(1), tla: ahead.tla } },
          rank: ahead.position * 10 + gap,
        });
      }
    }
  }

  const order = (c: Candidate) => TRIGGERS.indexOf(c.trigger);
  found.sort((a, b) => order(a) - order(b) || a.rank - b.rank);
  if (field) quietCars(field, input.mine).forEach(add);
  // One line per car: its best reason.
  return found.filter((c, i) => found.findIndex((o) => o.number === c.number) === i);
}

/** When nothing happens: my drivers and the top 3 in turn (mine 1, P1, mine 2, P2, ...). */
export function quietCars(field: Field, mine: readonly string[]): Candidate[] {
  const running = field.cars.filter((c) => !c.out);
  const my = mine.map((n) => running.find((c) => c.number === n)).filter((c) => c !== undefined);
  const top = running.filter((c) => !c.inPit && c.position >= 1 && c.position <= QUIET_TOP).sort((a, b) => a.position - b.position);
  const turns = [];
  for (let i = 0; i < Math.max(my.length, top.length); i++) {
    if (my[i]) turns.push({ car: my[i], key: "director.why.mine" });
    if (top[i]) turns.push({ car: top[i], key: "director.why.top" });
  }
  return turns.map(({ car, key }, i) => ({
    tla: car.tla,
    number: car.number,
    colour: car.colour,
    trigger: "quiet" as const,
    reason: { key, params: { position: car.position } },
    rank: i,
  }));
}

export type Decision = { cut: Candidate | null; next: Candidate[] };

const rankOf = (t: Trigger) => TRIGGERS.indexOf(t);

/**
 * Whether to cut, and to whom. `shown` are drivers already on another onboard screen
 * (no need to show them twice). `held`: keep the current shot whatever happens.
 *  - a stopped car: right away, once, for 20 s;
 *  - a pit stop of a top-10 car: right away, unless a stopped car is on;
 *  - a flying lap or a battle: after the current shot had 20 s, and only if the
 *    current car has no reason that is at least as good;
 *  - nothing else: my drivers and the top 3 take turns, 30 s each.
 */
export function decide(
  list: readonly Candidate[],
  shot: Shot | null,
  shown: readonly string[],
  now: number,
  held: boolean,
): Decision {
  const usable = list.filter((c) => !shown.includes(c.tla));
  const next = usable.filter((c) => c.tla !== shot?.tla).slice(0, 3);
  const none = { cut: null, next };
  if (held) return none;
  const best = usable.find((c) => c.tla !== shot?.tla) ?? null;
  if (!shot) return { cut: usable[0] ?? null, next };
  if (!best) return none;
  const age = now - shot.since;
  if (shot.trigger === "stopped" && age < STOPPED_SHOT_MS) return none;
  if (best.trigger === "stopped") return { cut: best, next };
  const current = usable.find((c) => c.tla === shot.tla);
  if (best.trigger === "pit") {
    // A car in the pits stays on until its stop is over or 20 s passed.
    if (shot.trigger === "pit" && current?.trigger === "pit" && age < MIN_SHOT_MS) return none;
    return { cut: best, next };
  }
  if (best.trigger !== "quiet") {
    if (age < (shot.trigger === "quiet" ? QUIET_MIN_MS : MIN_SHOT_MS)) return none;
    if (current && rankOf(current.trigger) <= rankOf(best.trigger)) return none;
    return { cut: best, next };
  }
  // Nothing happens. A shot that still has a better reason stays; otherwise take turns.
  if (current && current.trigger !== "quiet") return none;
  const limit = shot.trigger === "quiet" ? QUIET_SHOT_MS : MIN_SHOT_MS;
  if (age < limit) return none;
  const quiet = usable.filter((c) => c.trigger === "quiet");
  const at = quiet.findIndex((c) => c.tla === shot.tla);
  const turn = quiet.slice(at + 1).concat(quiet.slice(0, at + 1)).find((c) => c.tla !== shot.tla) ?? null;
  return { cut: turn, next };
}

/** "Next" by hand: the best car that is not on screen now. */
export function nextByHand(list: readonly Candidate[], shot: Shot | null, shown: readonly string[]): Candidate | null {
  return list.find((c) => c.tla !== shot?.tla && !shown.includes(c.tla)) ?? null;
}

/** After a cut: a stopped car has had its shot. */
export function cutDone(memory: Memory, c: Candidate, now: number): Shot {
  if (c.trigger === "stopped") memory.stoppedDone.add(c.number);
  return { tla: c.tla, trigger: c.trigger, reason: c.reason, since: now };
}

/** Turns whatever was saved into valid switches; unknown or missing ones take the default. */
export function normalizeTriggers(raw: unknown): Triggers {
  const input = typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {};
  const out = { ...DEFAULT_TRIGGERS };
  for (const t of TRIGGERS) if (typeof input[t] === "boolean") out[t] = input[t] as boolean;
  return out;
}
