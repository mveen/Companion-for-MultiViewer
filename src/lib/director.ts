// The director: which onboard to put on the director screen, and when.
// Pure functions, covered by director.test.ts. The window calls `observe` with every
// new field, then `decide`; the Rust core does the actual switch in MultiViewer.
import type { CrashAlert } from "./coreTypes";
import { buildBoard, type Quali } from "./quali";
import { findBattles, type BattleRules, type Car, type Field } from "./race";

/** Kinds of moments, most important first. "quiet": nothing happens, so my drivers and the top 3 take turns. */
export const TRIGGERS = [
  "stopped",
  "start",
  "pitExit",
  "pit",
  "lastLap",
  "quali",
  "rain",
  "teammates",
  "battle",
  "lapping",
  "quiet",
] as const;
export type Trigger = (typeof TRIGGERS)[number];
export type Triggers = Record<Trigger, boolean>;
export const DEFAULT_TRIGGERS: Triggers = Object.fromEntries(TRIGGERS.map((t) => [t, true])) as Triggers;
/** These cut in right away; the others wait until the current shot had its time. */
export const URGENT: readonly Trigger[] = ["stopped", "start", "pit", "pitExit", "lastLap"];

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
/** Lights out or a restart: my first driver until this long after the green. */
export const START_MS = 10_000;
/** A car that rejoins from the pits next to another: watched for this long after leaving. */
export const PIT_EXIT_MS = 15_000;
/** The winner after the chequered flag: this long. */
export const WINNER_MS = 20_000;
/** On the last lap, the car in second this close to the leader is a fight for the win. */
export const LAST_LAP_GAP = 2.0;
/** The leader this close behind a car he is about to lap (his last lap minus that car's gap). */
export const LAPPING_GAP = 1.5;
/** After the leader passed that car: this long more, then the director may switch. */
export const LAPPED_MS = 3_000;
/** The last lap counts from this long before the leader is expected at the line. */
export const LAST_LAP_LEAD_MS = 10_000;
/** The first car on intermediates or wets: worth a look for this long. */
export const RAIN_MS = 60_000;
/** "Car stopped" from race control counts for this long. */
export const STOPPED_MESSAGE_MS = 30_000;
/** Only pit stops of cars this high up. */
export const PIT_TOP = 10;
/** The top this many take turns with my drivers when nothing happens. */
export const QUIET_TOP = 3;

type Seen = { position: number; inPit: boolean; compound: string; laps: number };
const WET = ["INTERMEDIATE", "WET"];
type Event = Candidate & { until: number };

/** What the director remembers between two looks at the field. */
export type Memory = {
  /** Which session this is about (see Status.id). */
  id: string | null;
  lap: number | null;
  cars: Map<string, Seen>;
  events: Event[];
  /** Stopped cars that already had their shot: never again (until a jump in time). */
  stoppedDone: Set<string>;
  /** Battles that were "now" last time (see findBattles). */
  running: Set<string>;
  /** Cars that just left the pits, until when they count. */
  exits: Map<string, number>;
  /** The first car on wet-weather tyres was shown (once a session). */
  rainDone: boolean;
  /** Last session status and track status seen, to notice a start or a restart. */
  session: string | null;
  track: string | null;
  /** Cars the leader is about to lap, with how far he is behind them on track (s). */
  lapping: Map<string, number>;
  /** When the leader started the last lap, and how long his lap before took. */
  lastLap: { at: number; seconds: number | null } | null;
};

export function newMemory(): Memory {
  return {
    id: null, lap: null, cars: new Map(), events: [], stoppedDone: new Set(), running: new Set(), exits: new Map(),
    rainDone: false, session: null, track: null, lastLap: null, lapping: new Map(),
  };
}

/** Another session, or a jump in time: nothing seen so far still counts. */
function forget(memory: Memory): void {
  Object.assign(memory, { ...newMemory(), id: memory.id, session: memory.session, track: memory.track });
}

/** What the window knows about the session besides the field. */
export type Status = {
  /** The session itself, the same for as long as it lasts (see readSessionType). */
  id?: string | null;
  session?: string;
  track?: string;
  /** Safety Car, and race control said "SAFETY CAR IN THIS LAP". */
  safetyCarEnding?: boolean;
  /** Racing numbers of "my drivers", in order. */
  mine?: readonly string[];
};
const NEUTRAL = ["safetyCar", "red", "virtualSafetyCar", "virtualSafetyCarEnding", "unknown"];

function event(car: Car, trigger: Trigger, key: string, params: Reason["params"], rank: number, until: number): Event {
  return { tla: car.tla, number: car.number, colour: car.colour, trigger, reason: { key, params }, rank, until };
}

/**
 * Looks at a new field: lights out or a restart, who just entered or left the pits,
 * the winner, and the first car on wet-weather tyres. Another session, or a jump in the
 * lap count (rewind, jump to a moment), starts over.
 */
export function observe(memory: Memory, field: Field | null, now: number, status: Status = {}): void {
  memory.events = memory.events.filter((e) => e.until > now);
  for (const [n, until] of memory.exits) if (until <= now) memory.exits.delete(n);
  const session = status.session ?? null;
  const track = status.track ?? null;
  const id = status.id ?? null;
  if (id !== null && id !== memory.id) {
    if (memory.id !== null) {
      forget(memory);
      memory.session = null;
      memory.track = null;
    }
    memory.id = id;
  }
  const wasSession = memory.session;
  const wasTrack = memory.track;
  memory.session = session;
  memory.track = track;
  if (!field || !field.race) {
    // The lap stays: after a short loss of data the same race simply goes on.
    memory.cars.clear();
    memory.lapping.clear();
    return;
  }
  const lap = field.lap;
  const jumped = memory.lap !== null && lap !== null && (lap < memory.lap || lap > memory.lap + 1);
  if (jumped) forget(memory);
  // From before the start (no lap yet) straight into the race: also a jump, not lights out.
  const intoRace = memory.lap === null && lap !== null && lap > 1;
  if (intoRace) memory.events = memory.events.filter((e) => e.trigger !== "start");
  const before = memory.cars;
  const leader = field.cars.find((c) => c.position === 1 && !c.out);
  const add = (e: Event) => {
    memory.events = memory.events.filter((o) => o.number !== e.number || o.trigger !== e.trigger);
    memory.events.push(e);
  };

  // Lights out (also after a red flag), or a restart after the Safety Car: my first driver
  // (or else the car in second) from "Safety Car in this lap" until 10 s after the green.
  const lightsOut = !jumped && !intoRace && wasSession !== null && wasSession !== "Started" && session === "Started";
  const restart = (!jumped && wasTrack === "safetyCar" && track !== null && !NEUTRAL.includes(track)) || (track === "safetyCar" && status.safetyCarEnding === true);
  const firstMine = (status.mine ?? []).map((n) => field.cars.find((c) => c.number === n && !c.out)).find((c) => c !== undefined);
  const starter = firstMine ?? field.cars.find((c) => c.position === 2 && !c.out);
  if (starter && (lightsOut || restart)) {
    const known = memory.events.find((e) => e.trigger === "start");
    const key = lightsOut || known?.reason.key === "director.why.start" ? "director.why.start" : "director.why.restart";
    add(event(starter, "start", key, {}, 0, now + START_MS));
  }

  // The leader starts the last lap: remember when, and how long his lap before took.
  const total = field.totalLaps;
  const wasLeader = leader ? before.get(leader.number) : undefined;
  if (leader && total !== null && wasLeader && wasLeader.laps < total - 1 && leader.laps === total - 1) {
    memory.lastLap = { at: now, seconds: leader.lastLap ?? null };
  }
  // The leader crosses the line at the end: the winner.
  if (leader && total !== null && wasLeader && wasLeader.laps < total && leader.laps >= total) {
    add(event(leader, "lastLap", "director.why.winner", {}, -1, now + WINNER_MS));
  }

  let firstWet: Car | null = null;
  for (const car of field.cars) {
    const was = before.get(car.number);
    if (!was || car.out) continue;
    if (car.inPit && !was.inPit && was.position <= PIT_TOP) {
      add(event(car, "pit", "director.why.pit", { position: was.position }, was.position, now + PIT_MS));
    }
    if (!car.inPit && was.inPit) memory.exits.set(car.number, now + PIT_EXIT_MS);
    if (WET.includes(car.compound) && !WET.includes(was.compound) && !firstWet) firstWet = car;
  }
  // Only the very first car of the session: the others follow anyway.
  if (firstWet && !memory.rainDone && !field.cars.some((c) => WET.includes(before.get(c.number)?.compound ?? ""))) {
    memory.rainDone = true;
    add(event(firstWet, "rain", firstWet.compound === "WET" ? "director.why.wets" : "director.why.inters", {}, 0, now + RAIN_MS));
  }
  // The leader about to lap a car: on the same lap, its gap to the leader is just under
  // the leader's last lap. Once lapped, F1 gives "1 LAP" instead of seconds: passed.
  const lapping = new Map<string, number>();
  const lastLapTime = leader?.lastLap ?? null;
  const clean = leader && !leader.inPit && lastLapTime !== null && !(leader.history.at(-1)?.disturbed ?? false) && (track === null || !NEUTRAL.includes(track) || track === "unknown");
  if (leader && clean) {
    for (const car of field.cars) {
      if (car.number === leader.number || car.out || car.inPit) continue;
      const behind = car.gapToLeader == null ? null : lastLapTime - car.gapToLeader;
      if (behind !== null && behind > 0 && behind <= LAPPING_GAP) lapping.set(car.number, behind);
      else if (memory.lapping.has(car.number) && (behind === null || behind <= 0)) {
        add(event(leader, "lapping", "director.why.lapped", { tla: car.tla }, 0, now + LAPPED_MS));
      }
    }
  }
  memory.lapping = lapping;
  memory.cars = new Map(field.cars.map((c) => [c.number, { position: c.position, inPit: c.inPit, compound: c.compound, laps: c.laps }]));
  memory.lap = lap;
}

/** "Car 23 (ALB) stopped" from race control, with when it came in. */
export type StoppedMessage = { number: string; tla: string; colour: string; at: number };

export type Input = {
  now: number;
  field: Field | null;
  neutral: boolean;
  crashes: readonly CrashAlert[];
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
    if (c.trigger === "teammates" && !triggers.teammates) c = { ...c, trigger: "battle", reason: { ...c.reason, key: "director.why.battle" } };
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
    const nowGap = input.battle.nowGap;
    const racing = field.cars.filter((c) => !c.out);

    // A car back from the pits right next to another one.
    for (const [number] of memory.exits) {
      const i = racing.findIndex((c) => c.number === number);
      const car = racing[i];
      if (!car || car.inPit) continue;
      const ahead = racing[i - 1];
      const behind = racing[i + 1];
      const near =
        ahead && !ahead.inPit && car.gap !== null && car.gap <= nowGap
          ? ahead
          : behind && !behind.inPit && behind.gap !== null && behind.gap <= nowGap
            ? behind
            : null;
      if (!near) continue;
      add({ tla: car.tla, number: car.number, colour: car.colour, trigger: "pitExit", reason: { key: "director.why.pitExit", params: { tla: near.tla } }, rank: car.position });
    }

    // The last lap, from 10 s before the leader is expected at the line (his lap before as
    // a guide; unknown: the whole lap): a fight for the win, or else the leader.
    const total = field.totalLaps;
    const [first, second] = racing;
    const lap = memory.lastLap;
    const nearFlag = !lap || lap.seconds === null || now >= lap.at + lap.seconds * 1000 - LAST_LAP_LEAD_MS;
    if (first && total !== null && field.lap === total && first.laps < total && first.position === 1 && nearFlag) {
      if (second && second.gap !== null && second.gap <= LAST_LAP_GAP && !second.inPit) {
        const params = { gap: second.gap.toFixed(1), tla: first.tla };
        add({ tla: second.tla, number: second.number, colour: second.colour, trigger: "lastLap", reason: { key: "director.why.lastLapFight", params }, rank: 0 });
      }
      add({ tla: first.tla, number: first.number, colour: first.colour, trigger: "lastLap", reason: { key: "director.why.lastLap", params: {} }, rank: 1 });
    }

    // Every battle within the gap right now, not only the rows the battle radar shows.
    const result = findBattles(field, { ...input.battle, maxRows: field.cars.length }, input.neutral, memory.running);
    memory.running = result.running;
    for (const b of result.battles) {
      if (b.inLaps !== 0) continue;
      // A train of cars: every car in it chases the one ahead.
      for (let i = 1; i < b.cars.length; i++) {
        const [ahead, chaser] = [b.cars[i - 1], b.cars[i]];
        const gap = chaser.gap ?? b.gap;
        const team = ahead.team !== "" && ahead.team === chaser.team;
        add({
          tla: chaser.tla,
          number: chaser.number,
          colour: chaser.colour,
          trigger: team ? "teammates" : "battle",
          reason: { key: team ? "director.why.teammates" : "director.why.battle", params: { position: ahead.position, gap: gap.toFixed(1), tla: ahead.tla } },
          rank: ahead.position * 10 + gap,
        });
      }
    }

    // The leader about to lap a car (see observe).
    const leader = first?.position === 1 ? first : undefined;
    for (const [number, behind] of memory.lapping) {
      const backmarker = racing.find((c) => c.number === number);
      if (!leader || !backmarker || input.neutral) continue;
      const params = { tla: backmarker.tla, gap: behind.toFixed(1) };
      add({ tla: leader.tla, number: leader.number, colour: leader.colour, trigger: "lapping", reason: { key: "director.why.lapping", params }, rank: behind });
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
 *  - lights out or a restart, a pit stop of a top-10 car, a car rejoining next to
 *    another, the last lap: right away, unless a more important one is on;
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
  if (URGENT.includes(best.trigger)) {
    // Stays: a car that still has an urgent reason at least as good (a car still in the
    // pits, the leader on the last lap), or a shot that started for such a reason just now.
    // A pit stop of a car higher up takes over from a pit stop lower down.
    const higherPit = best.trigger === "pit" && (current?.trigger ?? shot.trigger) === "pit" && best.rank < (current?.rank ?? Infinity);
    if (!higherPit) {
      if (current && rankOf(current.trigger) <= rankOf(best.trigger)) return none;
      if (URGENT.includes(shot.trigger) && age < MIN_SHOT_MS && rankOf(shot.trigger) <= rankOf(best.trigger)) return none;
    }
    return { cut: best, next };
  }
  if (best.trigger !== "quiet") {
    // A lapping shot ends 3 s after the pass (its reason is gone then), without the 20 s.
    const lapped = shot.trigger === "lapping" && current?.trigger !== "lapping";
    const least = shot.trigger === "quiet" ? QUIET_MIN_MS : lapped ? 0 : MIN_SHOT_MS;
    if (age < least) return none;
    if (current && rankOf(current.trigger) <= rankOf(best.trigger)) return none;
    return { cut: best, next };
  }
  // Nothing happens. A shot that still has a better reason stays; otherwise take turns.
  if (current && current.trigger !== "quiet") return none;
  const limit = shot.trigger === "quiet" ? QUIET_SHOT_MS : shot.trigger === "lapping" ? 0 : MIN_SHOT_MS;
  if (age < limit) return none;
  const quiet = usable.filter((c) => c.trigger === "quiet");
  const at = quiet.findIndex((c) => c.tla === shot.tla);
  const turn = quiet.slice(at + 1).concat(quiet.slice(0, at + 1)).find((c) => c.tla !== shot.tla) ?? null;
  return { cut: turn, next };
}

/** The user picked another screen: its driver is on air now, and gets a turn like the quiet ones. */
export function chosenShot(tla: string, now: number): Shot | null {
  return tla ? { tla, trigger: "quiet", reason: { key: "director.why.chosen", params: {} }, since: now } : null;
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
