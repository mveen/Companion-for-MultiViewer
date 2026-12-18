// The director: which onboard to put on the director screen, and when.
// Pure functions, covered by director.test.ts. The window calls `observe` with every
// new field, then `decide`; the Rust core does the actual switch in MultiViewer.
import type { Crash } from "./crash";
import { buildBoard, type Quali } from "./quali";
import { findBattles, type BattleRules, type Field } from "./race";

/** Kinds of moments, most important first. */
export const TRIGGERS = ["stopped", "overtake", "quali", "battle", "pit"] as const;
export type Trigger = (typeof TRIGGERS)[number];
export type Triggers = Record<Trigger, boolean>;
export const DEFAULT_TRIGGERS: Triggers = { stopped: true, overtake: true, quali: true, battle: true, pit: false };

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

/** A shot stays at least this long, so the picture does not flicker. */
export const MIN_SHOT_MS = 20_000;
/** A stopped car may cut in sooner, but not before the current shot had this long. */
export const URGENT_AFTER_MS = 5_000;
/** A stopped car's onboard often shows a still picture: after this long, move on. */
export const STOPPED_SHOT_MS = 20_000;
/** An overtake is worth showing for this long after it happened. */
export const OVERTAKE_MS = 15_000;
/** A pit stop: from entering the pit lane, for this long. */
export const PIT_MS = 25_000;
/** "Car stopped" from race control counts for this long. */
export const STOPPED_MESSAGE_MS = 30_000;
/** Only pit stops of cars this high up. */
export const PIT_TOP = 10;

type Seen = { position: number; inPit: boolean; out: boolean; tla: string; colour: string };
type Event = Candidate & { until: number };

/** What the director remembers between two looks at the field. */
export type Memory = {
  lap: number | null;
  cars: Map<string, Seen>;
  events: Event[];
  /** Stopped cars: when their shot started (a stopped car is shown once). */
  stoppedShown: Map<string, number>;
  /** Battles that were "now" last time (see findBattles). */
  running: Set<string>;
};

export function newMemory(): Memory {
  return { lap: null, cars: new Map(), events: [], stoppedShown: new Map(), running: new Set() };
}

/**
 * Looks at a new field: who overtook whom, who just entered the pits. A jump in the
 * lap count (rewind, jump to a moment) starts over, so it is not seen as overtakes.
 */
export function observe(memory: Memory, field: Field | null, neutral: boolean, now: number): void {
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
  }
  const before = memory.cars;
  if (before.size > 0 && !neutral) {
    for (const car of field.cars) {
      const was = before.get(car.number);
      if (!was || car.out || car.inPit || was.inPit) continue;
      if (car.position < was.position) {
        // The car it passed on track: right behind it now, also not in the pits, and lost a place.
        const passed = field.cars.find((c) => c.position === car.position + 1);
        const passedWas = passed ? before.get(passed.number) : undefined;
        if (!passed || !passedWas || passed.inPit || passedWas.inPit || passed.out || passedWas.position >= passed.position) continue;
        addEvent(memory, {
          tla: car.tla,
          number: car.number,
          colour: car.colour,
          trigger: "overtake",
          reason: { key: "director.why.overtake", params: { tla: passed.tla, position: car.position } },
          rank: car.position,
          until: now + OVERTAKE_MS,
        });
      }
    }
    for (const car of field.cars) {
      const was = before.get(car.number);
      if (!was || !car.inPit || was.inPit || car.out || was.position > PIT_TOP) continue;
      addEvent(memory, {
        tla: car.tla,
        number: car.number,
        colour: car.colour,
        trigger: "pit",
        reason: { key: "director.why.pit", params: { position: was.position } },
        rank: was.position,
        until: now + PIT_MS,
      });
    }
  }
  memory.cars = new Map(
    field.cars.map((c) => [c.number, { position: c.position, inPit: c.inPit, out: c.out, tla: c.tla, colour: c.colour }]),
  );
  memory.lap = lap;
}

function addEvent(memory: Memory, event: Event) {
  memory.events = memory.events.filter((e) => !(e.number === event.number && e.trigger === event.trigger));
  memory.events.push(event);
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
};

/** Everything worth showing right now, best first. */
export function candidates(memory: Memory, input: Input): Candidate[] {
  const { now, field, triggers } = input;
  const found: Candidate[] = [];
  const add = (c: Candidate) => {
    if (c.tla && triggers[c.trigger]) found.push(c);
  };

  // A stopped car: from the crash detection, or from race control. Shown once, for a while.
  const stopped: Candidate[] = [];
  input.crashes.forEach((c, i) =>
    stopped.push({ tla: c.tla, number: c.number, colour: c.color, trigger: "stopped", reason: { key: "director.why.stopped", params: {} }, rank: i }),
  );
  for (const m of input.stoppedMessages) {
    if (now - m.at > STOPPED_MESSAGE_MS || stopped.some((s) => s.number === m.number)) continue;
    stopped.push({ tla: m.tla, number: m.number, colour: m.colour, trigger: "stopped", reason: { key: "director.why.stopped", params: {} }, rank: 100 });
  }
  for (const number of [...memory.stoppedShown.keys()]) {
    if (!stopped.some((s) => s.number === number)) memory.stoppedShown.delete(number);
  }
  for (const s of stopped) {
    const since = memory.stoppedShown.get(s.number);
    if (since === undefined || now - since < STOPPED_SHOT_MS) add(s);
  }

  memory.events.filter((e) => e.until > now).forEach(({ until: _until, ...e }) => add(e));

  if (input.quali) {
    const board = buildBoard(input.quali, input.quali.cars.length);
    for (const row of board.rows) {
      if (!row.threat || row.now.kind !== "flying") continue;
      const key = board.knockout ? "director.why.through" : "director.why.pole";
      add({
        tla: row.car.tla,
        number: row.car.number,
        colour: row.car.colour,
        trigger: "quali",
        reason: { key, params: { position: row.place ?? 0 } },
        // The further into the lap, the sooner it counts.
        rank: (3 - row.now.done) * 100 + (row.place ?? 99),
      });
    }
  }

  if (field) {
    const result = findBattles(field, input.battle, input.neutral, memory.running);
    memory.running = result.running;
    for (const b of result.battles) {
      if (b.inLaps !== 0) continue;
      const [ahead, chaser] = b.cars;
      add({
        tla: chaser.tla,
        number: chaser.number,
        colour: chaser.colour,
        trigger: "battle",
        reason: { key: "director.why.battle", params: { position: b.position, gap: b.gap.toFixed(1), tla: ahead.tla } },
        rank: b.position * 10 + b.gap,
      });
    }
  }

  const order = (c: Candidate) => TRIGGERS.indexOf(c.trigger);
  found.sort((a, b) => order(a) - order(b) || a.rank - b.rank);
  // One line per car: its best reason.
  return found.filter((c, i) => found.findIndex((o) => o.number === c.number) === i);
}

export type Decision = { cut: Candidate | null; next: Candidate[] };

/**
 * Whether to cut, and to whom. `shown` are drivers already on another onboard screen
 * (no need to show them twice). `held`: keep the current shot whatever happens.
 */
export function decide(
  memory: Memory,
  list: readonly Candidate[],
  shot: Shot | null,
  shown: readonly string[],
  now: number,
  held: boolean,
): Decision {
  const usable = list.filter((c) => !shown.includes(c.tla));
  const next = usable.filter((c) => c.tla !== shot?.tla).slice(0, 3);
  if (held) return { cut: null, next };
  const best = usable[0] ?? null;
  if (!best || best.tla === shot?.tla) return { cut: null, next };
  if (!shot) return { cut: best, next };
  const age = now - shot.since;
  const rank = (t: Trigger) => TRIGGERS.indexOf(t);
  // A stopped car cuts in early, unless a stopped car is already on.
  const urgent = best.trigger === "stopped" && shot.trigger !== "stopped" && age >= URGENT_AFTER_MS;
  if (!urgent && age < MIN_SHOT_MS) return { cut: null, next };
  // The current car still has a reason at least as good: stay (no back and forth in a battle).
  const current = usable.find((c) => c.tla === shot.tla);
  if (current && rank(current.trigger) <= rank(best.trigger) && !(shot.trigger === "stopped" && stoppedTooLong(memory, current, now))) {
    return { cut: null, next };
  }
  return { cut: best, next };
}

function stoppedTooLong(memory: Memory, c: Candidate, now: number): boolean {
  const since = memory.stoppedShown.get(c.number);
  return since !== undefined && now - since >= STOPPED_SHOT_MS;
}

/** "Next" by hand: the best car that is not on screen now. */
export function nextByHand(list: readonly Candidate[], shot: Shot | null, shown: readonly string[]): Candidate | null {
  return list.find((c) => c.tla !== shot?.tla && !shown.includes(c.tla)) ?? null;
}

/** After a cut: remember when a stopped car got its shot. */
export function cutDone(memory: Memory, c: Candidate, now: number): Shot {
  if (c.trigger === "stopped" && !memory.stoppedShown.has(c.number)) memory.stoppedShown.set(c.number, now);
  return { tla: c.tla, trigger: c.trigger, reason: c.reason, since: now };
}

/** Turns whatever was saved into valid switches; unknown or missing ones take the default. */
export function normalizeTriggers(raw: unknown): Triggers {
  const input = typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {};
  const out = { ...DEFAULT_TRIGGERS };
  for (const t of TRIGGERS) if (typeof input[t] === "boolean") out[t] = input[t] as boolean;
  return out;
}
