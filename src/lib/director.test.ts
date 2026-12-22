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
  PIT_MS,
  QUIET_MIN_MS,
  QUIET_SHOT_MS,
  quietCars,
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
    battle: DEFAULT_SETTINGS.battle, triggers: { ...DEFAULT_TRIGGERS, quiet: false }, mine: [], ...extra,
  };
}

function seen(memory: Memory, ...fields: Field[]) {
  fields.forEach((f, i) => observe(memory, f, i * 1000));
}

describe("pit stops", () => {
  it("only cars in the top ten, for a while, and only when switched on", () => {
    const m = newMemory();
    const start = grid();
    const next = start.map((c) => (c.number === "3" || c.number === "11" ? { ...c, inPit: true } : c));
    seen(m, field(start), field(next));
    expect(candidates(m, input({ now: 2000 })).map((c) => c.tla)).toEqual(["D3"]);
    expect(candidates(m, input({ now: 2000, triggers: { ...DEFAULT_TRIGGERS, quiet: false, pit: false } }))).toEqual([]);
    observe(m, field(next), 1000 + PIT_MS + 1);
    expect(candidates(m, input({ now: 1000 + PIT_MS + 1 }))).toEqual([]);
  });

  it("a rewind or a jump to another lap does not count as a pit stop", () => {
    const m = newMemory();
    const start = grid();
    seen(m, field(start, 30), field(start.map((c) => (c.number === "3" ? { ...c, inPit: true } : c)), 12));
    expect(candidates(m, input({ now: 2000 }))).toEqual([]);
  });
});

describe("battles", () => {
  it("every battle within the gap, also below the rows of the battle radar", () => {
    const cars = grid().map((c) => (Number(c.number) > 1 ? { ...c, gap: 0.5 } : c));
    const list = candidates(newMemory(), input({ field: field(cars), battle: { ...DEFAULT_SETTINGS.battle, maxRows: 2 } }));
    expect(list).toHaveLength(11);
  });

  it("the chasing car of a battle within the gap, the highest place first", () => {
    const cars = grid().map((c) => (c.number === "6" ? { ...c, gap: 0.4 } : c.number === "3" ? { ...c, gap: 0.8 } : c));
    const list = candidates(newMemory(), input({ field: field(cars) }));
    expect(list.map((c) => c.tla)).toEqual(["D3", "D6"]);
    expect(list[0].reason).toEqual({ key: "director.why.battle", params: { position: 2, gap: "0.8", tla: "D2" } });
  });

  it("switched off: nothing", () => {
    const cars = grid().map((c) => (c.number === "6" ? { ...c, gap: 0.4 } : c));
    expect(candidates(newMemory(), input({ field: field(cars), triggers: { ...DEFAULT_TRIGGERS, quiet: false, battle: false } }))).toEqual([]);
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

  it("are shown once, also when race control reports them again later", () => {
    const m = newMemory();
    const [first] = candidates(m, input({ crashes: [crash] }));
    cutDone(m, first, 0);
    expect(candidates(m, input({ now: 40_000, crashes: [crash] }))).toEqual([]);
    expect(candidates(m, input({ now: 45_000, stoppedMessages: [{ number: "23", tla: "ALB", colour: "", at: 40_000 }] }))).toEqual([]);
  });

  it("after a jump in time they can be shown again", () => {
    const m = newMemory();
    cutDone(m, candidates(m, input({ crashes: [crash] }))[0], 0);
    seen(m, field(grid(), 30), field(grid(), 10));
    expect(candidates(m, input({ crashes: [crash] })).map((c) => c.tla)).toEqual(["ALB"]);
  });
});

describe("quiet moments", () => {
  it("my drivers and the top 3 take turns, each car once", () => {
    const f = field(grid());
    expect(quietCars(f, ["8", "2"]).map((c) => [c.tla, c.reason.key])).toEqual([
      ["D8", "director.why.mine"], ["D1", "director.why.top"],
      ["D2", "director.why.mine"], ["D2", "director.why.top"], ["D3", "director.why.top"],
    ]);
    const list = candidates(newMemory(), input({ field: f, mine: ["8", "2"], triggers: { ...DEFAULT_TRIGGERS } }));
    expect(list.map((c) => c.tla)).toEqual(["D8", "D1", "D2", "D3"]);
  });

  it("come after anything that happens, and not when switched off", () => {
    const cars = grid().map((c) => (c.number === "6" ? { ...c, gap: 0.4 } : c));
    const list = candidates(newMemory(), input({ field: field(cars), mine: ["9"], triggers: { ...DEFAULT_TRIGGERS } }));
    expect(list.map((c) => [c.tla, c.trigger])).toEqual([["D6", "battle"], ["D9", "quiet"], ["D1", "quiet"], ["D2", "quiet"], ["D3", "quiet"]]);
    expect(candidates(newMemory(), input({ field: field(grid()), mine: ["9"] }))).toEqual([]);
  });

  it("cars that are out or in the pits do not get a turn as top 3", () => {
    const cars = grid().map((c) => (c.number === "1" ? { ...c, inPit: true } : c.number === "9" ? { ...c, out: true } : c));
    expect(quietCars(field(cars), ["9"]).map((c) => c.tla)).toEqual(["D2", "D3"]);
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
    expect(decide([c("VER", "battle"), c("NOR", "battle")], null, ["VER"], 0, false).cut?.tla).toBe("NOR");
  });

  it("keeps a battle at least the minimum time", () => {
    const d = decide([c("NOR", "quali")], shot("VER", "battle"), [], MIN_SHOT_MS - 1, false);
    expect(d.cut).toBeNull();
    expect(d.next.map((x) => x.tla)).toEqual(["NOR"]);
    expect(decide([c("NOR", "quali")], shot("VER", "battle"), [], MIN_SHOT_MS, false).cut?.tla).toBe("NOR");
  });

  it("a stopped car cuts in right away and stays on for its time", () => {
    expect(decide([c("ALB", "stopped")], shot("VER", "battle"), [], 1000, false).cut?.tla).toBe("ALB");
    expect(decide([c("SAI", "stopped"), c("VER", "pit")], shot("ALB", "stopped"), [], STOPPED_SHOT_MS - 1, false).cut).toBeNull();
    expect(decide([c("VER", "pit")], shot("ALB", "stopped"), [], STOPPED_SHOT_MS, false).cut?.tla).toBe("VER");
  });

  it("a pit stop cuts in right away, but not over a stopped car or another pit stop", () => {
    expect(decide([c("VER", "pit"), c("NOR", "battle")], shot("NOR", "battle"), [], 1000, false).cut?.tla).toBe("VER");
    expect(decide([c("VER", "pit")], shot("ALB", "stopped"), [], 1000, false).cut).toBeNull();
    expect(decide([c("PIA", "pit"), c("VER", "pit")], shot("PIA", "pit"), [], 5000, false).cut).toBeNull();
  });

  it("stays on a car that still has an equally good reason", () => {
    const list = [c("NOR", "battle", 1), c("VER", "battle", 2)];
    expect(decide(list, shot("VER", "battle"), [], MIN_SHOT_MS * 3, false).cut).toBeNull();
    // A better reason elsewhere wins once the minimum time is over.
    expect(decide([c("NOR", "quali"), ...list], shot("VER", "battle"), [], MIN_SHOT_MS, false).cut?.tla).toBe("NOR");
  });

  it("when nothing happens, the quiet cars take turns", () => {
    const quiet = [c("HAM", "quiet", 0), c("VER", "quiet", 1), c("LEC", "quiet", 2)];
    expect(decide(quiet, shot("VER", "quiet"), [], QUIET_SHOT_MS - 1, false).cut).toBeNull();
    expect(decide(quiet, shot("VER", "quiet"), [], QUIET_SHOT_MS, false).cut?.tla).toBe("LEC");
    expect(decide(quiet, shot("LEC", "quiet"), [], QUIET_SHOT_MS, false).cut?.tla).toBe("HAM");
    // After a battle is over: the first in turn, once the battle had its time.
    expect(decide(quiet, shot("NOR", "battle"), [], MIN_SHOT_MS, false).cut?.tla).toBe("HAM");
  });

  it("a battle takes over from a quiet turn after a short while", () => {
    const list = [c("NOR", "battle"), c("VER", "quiet")];
    expect(decide(list, shot("VER", "quiet"), [], QUIET_MIN_MS - 1, false).cut).toBeNull();
    expect(decide(list, shot("VER", "quiet"), [], QUIET_MIN_MS, false).cut?.tla).toBe("NOR");
  });

  it("holding the shot or nothing to show changes nothing", () => {
    expect(decide([c("ALB", "stopped")], shot("VER", "battle"), [], 60_000, true).cut).toBeNull();
    expect(decide([], shot("VER", "battle"), [], 60_000, false).cut).toBeNull();
  });

  it("next by hand skips the current car and cars on other screens", () => {
    const list = [c("VER", "battle"), c("NOR", "battle"), c("PIA", "pit")];
    expect(nextByHand(list, shot("VER", "battle"), ["NOR"])?.tla).toBe("PIA");
    expect(nextByHand([c("VER", "battle")], shot("VER", "battle"), [])).toBeNull();
  });
});

describe("normalizeTriggers", () => {
  it("keeps valid switches and fills in the rest", () => {
    expect(normalizeTriggers({ pit: false, battle: "yes", overtake: true })).toEqual({ ...DEFAULT_TRIGGERS, pit: false });
    expect(normalizeTriggers(null)).toEqual(DEFAULT_TRIGGERS);
  });
});
