import { describe, expect, it } from "vitest";
import {
  candidates,
  cutDone,
  decide,
  DEFAULT_TRIGGERS,
  MIN_SHOT_MS,
  newMemory,
  nextByHand,
  normalizeTriggers,
  observe,
  OVERTAKE_MS,
  STOPPED_SHOT_MS,
  type Candidate,
  type Input,
  type Memory,
  type Shot,
} from "./director";
import type { Quali, QualiCar } from "./quali";
import type { Car, Field } from "./race";
import { DEFAULT_SETTINGS } from "./settings";

function car(number: string, position: number, gap: number | null = 2.5, extra: Partial<Car> = {}): Car {
  return {
    number, tla: `D${number}`, name: "", team: "", colour: "#ff0000", position, gap, laps: 20,
    inPit: false, out: false, compound: "HARD", tyreAge: 5, history: [], ...extra,
  };
}
const field = (cars: Car[], lap = 20): Field => ({ race: true, lap, totalLaps: 50, cars: [...cars].sort((a, b) => a.position - b.position) });
const grid = () => Array.from({ length: 12 }, (_, i) => car(String(i + 1), i + 1));

function input(extra: Partial<Input> = {}): Input {
  return {
    now: 0, field: null, neutral: false, crashes: [], stoppedMessages: [], quali: null,
    battle: DEFAULT_SETTINGS.battle, triggers: { ...DEFAULT_TRIGGERS }, ...extra,
  };
}

/** Puts `a` ahead of `b` (both by number) and returns the new field. */
function swap(cars: Car[], a: string, b: string): Car[] {
  const ca = cars.find((c) => c.number === a)!;
  const cb = cars.find((c) => c.number === b)!;
  return cars.map((c) => (c === ca ? { ...c, position: cb.position } : c === cb ? { ...c, position: ca.position } : c));
}

function seen(memory: Memory, ...fields: Field[]) {
  fields.forEach((f, i) => observe(memory, f, false, i * 1000));
}

describe("overtakes", () => {
  it("a car that passes the car ahead on track is worth a shot for a while", () => {
    const m = newMemory();
    const start = grid();
    seen(m, field(start), field(swap(start, "5", "4")));
    const list = candidates(m, input({ now: 2000 }));
    expect(list[0]).toMatchObject({ tla: "D5", trigger: "overtake", reason: { key: "director.why.overtake", params: { tla: "D4", position: 4 } } });
    expect(candidates(m, input({ now: 1000 + OVERTAKE_MS + 1 }))).toEqual([]);
  });

  it("gaining a place because someone pits or retires is no overtake", () => {
    const m = newMemory();
    const start = grid();
    const pitted = start.map((c) => (c.number === "4" ? { ...c, inPit: true, position: 9 } : c.position > 4 && c.position <= 9 ? { ...c, position: c.position - 1 } : c));
    seen(m, field(start), field(pitted));
    expect(candidates(m, input({ now: 2000 })).filter((c) => c.trigger === "overtake")).toEqual([]);

    const m2 = newMemory();
    const out = start.map((c) => (c.number === "3" ? { ...c, out: true, position: 12 } : c.position > 3 ? { ...c, position: c.position - 1 } : c));
    seen(m2, field(start), field(out));
    expect(candidates(m2, input({ now: 2000 })).filter((c) => c.trigger === "overtake")).toEqual([]);
  });

  it("a rewind or a jump to another lap does not count as overtakes", () => {
    const m = newMemory();
    const start = grid();
    seen(m, field(start, 30), field(swap(start, "5", "4"), 12));
    expect(candidates(m, input({ now: 2000 }))).toEqual([]);
  });

  it("not behind the Safety Car", () => {
    const m = newMemory();
    const start = grid();
    observe(m, field(start), true, 0);
    observe(m, field(swap(start, "5", "4")), true, 1000);
    expect(candidates(m, input({ now: 2000 }))).toEqual([]);
  });
});

describe("pit stops", () => {
  it("only cars in the top ten, and only when switched on", () => {
    const m = newMemory();
    const start = grid();
    const next = start.map((c) => (c.number === "3" || c.number === "11" ? { ...c, inPit: true } : c));
    seen(m, field(start), field(next));
    expect(candidates(m, input({ now: 2000 }))).toEqual([]);
    const list = candidates(m, input({ now: 2000, triggers: { ...DEFAULT_TRIGGERS, pit: true } }));
    expect(list.map((c) => c.tla)).toEqual(["D3"]);
  });
});

describe("battles", () => {
  it("the chasing car of a battle within the gap, the highest place first", () => {
    const cars = grid().map((c) => (c.number === "6" ? { ...c, gap: 0.4 } : c.number === "3" ? { ...c, gap: 0.8 } : c));
    const list = candidates(newMemory(), input({ field: field(cars) }));
    expect(list.map((c) => c.tla)).toEqual(["D3", "D6"]);
    expect(list[0].reason).toEqual({ key: "director.why.battle", params: { position: 2, gap: "0.8", tla: "D2" } });
  });

  it("switched off: nothing", () => {
    const cars = grid().map((c) => (c.number === "6" ? { ...c, gap: 0.4 } : c));
    expect(candidates(newMemory(), input({ field: field(cars), triggers: { ...DEFAULT_TRIGGERS, battle: false } }))).toEqual([]);
  });
});

describe("stopped cars", () => {
  const crash = { id: 1, number: "23", name: "Alex Albon", tla: "ALB", color: "#005aff" };

  it("come first, from the crash detection or a race control message", () => {
    const cars = grid().map((c) => (c.number === "6" ? { ...c, gap: 0.4 } : c));
    const list = candidates(newMemory(), input({ field: field(cars), crashes: [crash] }));
    expect(list.map((c) => [c.tla, c.trigger])).toEqual([["ALB", "stopped"], ["D6", "battle"]]);
    const fromMessage = candidates(newMemory(), input({ now: 5000, stoppedMessages: [{ number: "23", tla: "ALB", colour: "", at: 1000 }] }));
    expect(fromMessage.map((c) => c.tla)).toEqual(["ALB"]);
    expect(candidates(newMemory(), input({ now: 60_000, stoppedMessages: [{ number: "23", tla: "ALB", colour: "", at: 1000 }] }))).toEqual([]);
  });

  it("are shown once: after a while the director moves on", () => {
    const m = newMemory();
    const [first] = candidates(m, input({ crashes: [crash] }));
    cutDone(m, first, 0);
    expect(candidates(m, input({ now: STOPPED_SHOT_MS - 1, crashes: [crash] }))).toHaveLength(1);
    expect(candidates(m, input({ now: STOPPED_SHOT_MS, crashes: [crash] }))).toEqual([]);
  });
});

describe("qualifying", () => {
  function qcar(n: number, best: number | null, extra: Partial<QualiCar> = {}): QualiCar {
    return {
      number: String(n), tla: `C${n}`, name: "", colour: "", position: n, best, knockedOut: false, phase: "pit",
      afterOutLap: false, sectors: [null, null], bestSectors: [28, 30, 29], ...extra,
    };
  }

  it("a flying lap that gets a car through the cut-off", () => {
    const quali: Quali = {
      part: 2,
      through: 10,
      cars: Array.from({ length: 16 }, (_, i) =>
        qcar(i + 1, 87 + (i + 1) / 10, i + 1 === 13 ? { phase: "lap", sectors: [27.9, 29.8] } : {}),
      ),
    };
    const list = candidates(newMemory(), input({ quali }));
    expect(list).toHaveLength(1);
    expect(list[0]).toMatchObject({ tla: "C13", trigger: "quali", reason: { key: "director.why.through" } });
  });
});

describe("decide", () => {
  const c = (tla: string, trigger: Candidate["trigger"], rank = 1): Candidate => ({
    tla, number: tla, colour: "", trigger, reason: { key: "x", params: {} }, rank,
  });
  const shot = (tla: string, trigger: Candidate["trigger"], since = 0): Shot => ({ tla, trigger, reason: { key: "x", params: {} }, since });

  it("starts with the best car, skipping cars already on another screen", () => {
    expect(decide(newMemory(), [c("VER", "battle"), c("NOR", "battle")], null, ["VER"], 0, false).cut?.tla).toBe("NOR");
  });

  it("keeps a shot at least the minimum time", () => {
    const d = decide(newMemory(), [c("NOR", "overtake")], shot("VER", "battle"), [], MIN_SHOT_MS - 1, false);
    expect(d.cut).toBeNull();
    expect(d.next.map((x) => x.tla)).toEqual(["NOR"]);
    expect(decide(newMemory(), [c("NOR", "overtake")], shot("VER", "battle"), [], MIN_SHOT_MS, false).cut?.tla).toBe("NOR");
  });

  it("a stopped car cuts in after a few seconds", () => {
    expect(decide(newMemory(), [c("ALB", "stopped")], shot("VER", "battle"), [], 4000, false).cut).toBeNull();
    expect(decide(newMemory(), [c("ALB", "stopped")], shot("VER", "battle"), [], 6000, false).cut?.tla).toBe("ALB");
  });

  it("stays on a car that still has an equally good reason", () => {
    const list = [c("NOR", "battle", 1), c("VER", "battle", 2)];
    expect(decide(newMemory(), list, shot("VER", "battle"), [], MIN_SHOT_MS * 3, false).cut).toBeNull();
    // A better reason elsewhere wins once the minimum time is over.
    expect(decide(newMemory(), [c("NOR", "overtake"), ...list], shot("VER", "battle"), [], MIN_SHOT_MS, false).cut?.tla).toBe("NOR");
  });

  it("holding the shot or nothing to show changes nothing", () => {
    expect(decide(newMemory(), [c("ALB", "stopped")], shot("VER", "battle"), [], 60_000, true).cut).toBeNull();
    expect(decide(newMemory(), [], shot("VER", "battle"), [], 60_000, false).cut).toBeNull();
  });

  it("next by hand skips the current car and cars on other screens", () => {
    const list = [c("VER", "battle"), c("NOR", "battle"), c("PIA", "pit")];
    expect(nextByHand(list, shot("VER", "battle"), ["NOR"])?.tla).toBe("PIA");
    expect(nextByHand([c("VER", "battle")], shot("VER", "battle"), [])).toBeNull();
  });
});

describe("normalizeTriggers", () => {
  it("keeps valid switches and fills in the rest", () => {
    expect(normalizeTriggers({ pit: true, battle: "yes", bogus: true })).toEqual({ ...DEFAULT_TRIGGERS, pit: true });
    expect(normalizeTriggers(null)).toEqual(DEFAULT_TRIGGERS);
  });
});
