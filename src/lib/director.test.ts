import { describe, expect, it } from "vitest";
import { withRest } from "./qualiTesting";
import {
  candidates,
  chosenShot,
  cutDone,
  decide,
  DEFAULT_TRIGGERS,
  MIN_SHOT_MS,
  newMemory,
  nextByHand,
  normalizeTriggers,
  observe,
  LAPPED_MS,
  PIT_EXIT_MS,
  PIT_MS,
  START_MS,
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
    inPit: false, out: false, compound: "HARD", tyreAge: 5, history: [], gapToLeader: null, stopped: false, lastLap: null, sectors: [], ...extra,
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

describe("start and restart", () => {
  it("at lights out: my first driver until 10 s after the green", () => {
    const m = newMemory();
    const f = field(grid(), 1);
    observe(m, f, 0, { session: "Inactive", track: "allClear", mine: ["7", "3"] });
    observe(m, f, 1000, { session: "Started", track: "allClear", mine: ["7", "3"] });
    expect(candidates(m, input({ now: 2000 }))).toMatchObject([{ tla: "D7", trigger: "start", reason: { key: "director.why.start" } }]);
    expect(candidates(m, input({ now: 1000 + START_MS }))).toEqual([]);
  });

  it("without my driver: the car in second", () => {
    const m = newMemory();
    observe(m, field(grid(), 1), 0, { session: "Inactive" });
    observe(m, field(grid(), 1), 1000, { session: "Started" });
    expect(candidates(m, input({ now: 2000 })).map((c) => c.tla)).toEqual(["D2"]);
  });

  it("a restart: from Safety Car in this lap until 10 s after the green", () => {
    const m = newMemory();
    const status = { session: "Started", mine: ["5"] };
    observe(m, field(grid(), 10), 0, { ...status, track: "safetyCar" });
    expect(candidates(m, input({ now: 500 }))).toEqual([]);
    observe(m, field(grid(), 11), 1000, { ...status, track: "safetyCar", safetyCarEnding: true });
    observe(m, field(grid(), 11), 40_000, { ...status, track: "safetyCar", safetyCarEnding: true });
    observe(m, field(grid(), 12), 60_000, { ...status, track: "allClear" });
    expect(candidates(m, input({ now: 60_000 + START_MS - 1 }))).toMatchObject([{ tla: "D5", trigger: "start", reason: { key: "director.why.restart" } }]);
    expect(candidates(m, input({ now: 60_000 + START_MS }))).toEqual([]);
  });

  it("not when the app starts in the middle of a race", () => {
    const m = newMemory();
    observe(m, field(grid()), 0, { session: "Started", track: "allClear" });
    observe(m, field(grid()), 1000, { session: "Started", track: "allClear" });
    expect(candidates(m, input({ now: 2000 }))).toEqual([]);
  });
});

describe("out of the pits", () => {
  it("a car that rejoins right next to another one", () => {
    const m = newMemory();
    const inPit = grid().map((c) => (c.number === "7" ? { ...c, inPit: true } : c));
    const out = grid().map((c) => (c.number === "8" ? { ...c, gap: 0.6 } : c));
    seen(m, field(inPit), field(out));
    const pitExit = candidates(m, input({ now: 2000, field: field(out) })).filter((c) => c.trigger === "pitExit");
    expect(pitExit).toMatchObject([{ tla: "D7", reason: { key: "director.why.pitExit", params: { tla: "D8" } } }]);
    // Far from anyone, or too long ago: nothing.
    const m2 = newMemory();
    seen(m2, field(inPit), field(grid()));
    expect(candidates(m2, input({ now: 2000, field: field(grid()) })).filter((c) => c.trigger === "pitExit")).toEqual([]);
    observe(m, field(out), 1000 + PIT_EXIT_MS);
    expect(candidates(m, input({ now: 1000 + PIT_EXIT_MS, field: field(out) })).filter((c) => c.trigger === "pitExit")).toEqual([]);
  });
});

describe("last lap", () => {
  const onLap = (cars: Car[], laps: number) => cars.map((c) => ({ ...c, laps }));

  it("the fight for the win, or else the leader, and then the winner", () => {
    const close = onLap(grid(), 49).map((c) => (c.number === "2" ? { ...c, gap: 1.2 } : c));
    const list = candidates(newMemory(), input({ field: field(close, 50) }));
    expect(list.filter((c) => c.trigger === "lastLap").map((c) => [c.tla, c.reason.key])).toEqual([
      ["D2", "director.why.lastLapFight"], ["D1", "director.why.lastLap"],
    ]);
    const alone = candidates(newMemory(), input({ field: field(onLap(grid(), 49), 50) }));
    expect(alone.filter((c) => c.trigger === "lastLap").map((c) => c.tla)).toEqual(["D1"]);
    expect(candidates(newMemory(), input({ field: field(onLap(grid(), 48), 49) }))).toEqual([]);

    const m = newMemory();
    seen(m, field(onLap(grid(), 49), 50), field(onLap(grid(), 50).map((c) => (c.number === "1" ? c : { ...c, laps: 49 })), 50));
    expect(candidates(m, input({ now: 2000 }))[0]).toMatchObject({ tla: "D1", trigger: "lastLap", reason: { key: "director.why.winner" } });
  });
});

describe("last lap timing", () => {
  it("counts from 10 s before the leader is expected at the line", () => {
    const m = newMemory();
    const before = grid().map((c) => ({ ...c, laps: 48 }));
    const last = grid().map((c) => ({ ...c, laps: 49, lastLap: 80 }));
    observe(m, field(before, 49), 0);
    observe(m, field(last, 50), 1000);
    const at = (now: number) => candidates(m, input({ now, field: field(last, 50) })).filter((c) => c.trigger === "lastLap");
    expect(at(60_000)).toEqual([]);
    expect(at(1000 + 70_000).map((c) => c.tla)).toEqual(["D1"]);
  });
});

describe("team-mates", () => {
  it("a battle between team-mates comes before other battles; switched off it is a battle", () => {
    const cars = grid().map((c) =>
      c.number === "3" ? { ...c, gap: 0.5 } : c.number === "8" ? { ...c, gap: 0.6, team: "Ferrari" } : c.number === "7" ? { ...c, team: "Ferrari" } : c,
    );
    expect(candidates(newMemory(), input({ field: field(cars) })).map((c) => [c.tla, c.trigger])).toEqual([["D8", "teammates"], ["D3", "battle"]]);
    const off = candidates(newMemory(), input({ field: field(cars), triggers: { ...DEFAULT_TRIGGERS, quiet: false, teammates: false } }));
    expect(off.map((c) => [c.tla, c.trigger])).toEqual([["D3", "battle"], ["D8", "battle"]]);
  });
});

describe("lapping", () => {
  const lap = (gap: number | null, laps = 20) =>
    grid().map((c) => (c.number === "1" ? { ...c, lastLap: 90 } : c.number === "12" ? { ...c, gapToLeader: gap, laps } : c));

  it("the leader within 1.5 s of a car he is about to lap, until 3 s after the pass", () => {
    const m = newMemory();
    observe(m, field(lap(80)), 0);
    expect(candidates(m, input({ now: 0, field: field(lap(80)) }))).toEqual([]);
    observe(m, field(lap(88.8)), 1000);
    expect(candidates(m, input({ now: 1000, field: field(lap(88.8)) }))).toMatchObject([
      { tla: "D1", trigger: "lapping", reason: { key: "director.why.lapping", params: { tla: "D12", gap: "1.2" } } },
    ]);
    // Passed: F1 shows "1 LAP" instead of seconds.
    observe(m, field(lap(null, 19)), 9000);
    expect(candidates(m, input({ now: 9000, field: field(lap(null, 19)) }))).toMatchObject([{ tla: "D1", reason: { key: "director.why.lapped" } }]);
    observe(m, field(lap(null, 19)), 9000 + LAPPED_MS);
    expect(candidates(m, input({ now: 9000 + LAPPED_MS, field: field(lap(null, 19)) }))).toEqual([]);
  });

  it("not when the leader's last lap was disturbed or behind the Safety Car", () => {
    const m = newMemory();
    const disturbed = lap(88.8).map((c) => (c.number === "1" ? { ...c, history: [{ lap: 19, gap: null, ahead: "", disturbed: true, time: null, compound: "" }] } : c));
    observe(m, field(disturbed), 0);
    expect(candidates(m, input({ field: field(disturbed) }))).toEqual([]);
    observe(m, field(lap(88.8)), 1000, { track: "safetyCar" });
    expect(candidates(m, input({ field: field(lap(88.8)) }))).toEqual([]);
  });
});

describe("rain", () => {
  it("only the first car on intermediates", () => {
    const m = newMemory();
    const inters = (n: string[]) => grid().map((c) => (n.includes(c.number) ? { ...c, compound: "INTERMEDIATE" } : c));
    seen(m, field(grid()), field(inters(["9"])));
    expect(candidates(m, input({ now: 2000 }))).toMatchObject([{ tla: "D9", trigger: "rain", reason: { key: "director.why.inters" } }]);
    observe(m, field(inters(["9", "4"])), 2000);
    expect(candidates(m, input({ now: 3000 })).map((c) => c.tla)).toEqual(["D9"]);
  });
});

describe("qualifying", () => {
  function qcar(n: number, best: number | null, extra: Partial<QualiCar> = {}): QualiCar {
    return withRest({
      number: String(n), tla: `C${n}`, name: "", colour: "", position: n, best, knockedOut: false, phase: "pit",
      afterOutLap: false, sectors: [null, null], bestSectors: [28, 30, 29], sessionBest: null, lapMs: null, minis: [[], [], []], toBeat: [null, null, null], running: null, rest: null, finished: null, ...extra,
    });
  }

  it("a flying lap that gets a car through the cut-off", () => {
    const quali: Quali = {
      part: 2,
      through: 10,
      cars: Array.from({ length: 16 }, (_, i) =>
        qcar(i + 1, 87 + (i + 1) / 10, i + 1 === 13 ? { phase: "lap", sectors: [27.9, 29.8] } : {}),
      ),
      out: [],
      paused: false,
      practice: false,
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

  it("lights out or the last lap cut in right away, and stay on their car", () => {
    expect(decide([c("VER", "start")], shot("NOR", "battle"), [], 1000, false).cut?.tla).toBe("VER");
    const last = [c("PIA", "lastLap", 0), c("VER", "lastLap", 1)];
    expect(decide(last, shot("VER", "lastLap"), [], 60_000, false).cut).toBeNull();
    // A pit stop does not break into the start, but a stopped car does.
    expect(decide([c("HAM", "pit")], shot("VER", "start"), [], 1000, false).cut).toBeNull();
    expect(decide([c("ALB", "stopped")], shot("VER", "start"), [], 1000, false).cut?.tla).toBe("ALB");
  });

  it("a pit stop higher up takes over from one lower down", () => {
    expect(decide([c("VER", "pit", 2), c("ALB", "pit", 10)], shot("ALB", "pit"), [], 3000, false).cut?.tla).toBe("VER");
    expect(decide([c("VER", "pit", 2), c("ALB", "pit", 10)], shot("VER", "pit"), [], 3000, false).cut).toBeNull();
  });

  it("a lapping shot ends once its reason is gone, without the 20 s", () => {
    expect(decide([c("VER", "lapping"), c("NOR", "battle")], shot("VER", "lapping"), [], 5000, false).cut).toBeNull();
    expect(decide([c("NOR", "battle")], shot("VER", "lapping"), [], 5000, false).cut?.tla).toBe("NOR");
    expect(decide([c("HAM", "quiet")], shot("VER", "lapping"), [], 5000, false).cut?.tla).toBe("HAM");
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

describe("another session or a jump in time", () => {
  const crash = { tla: "D3", number: "3", color: "#ff0000" } as Input["crashes"][number];
  const stopped = (m: Memory, now: number) => candidates(m, input({ now, crashes: [crash] })).filter((c) => c.trigger === "stopped");

  it("a car that stopped in practice is shown again when it stops in the race", () => {
    const m = newMemory();
    observe(m, { ...field(grid()), race: false, lap: null }, 0, { id: "practice" });
    cutDone(m, stopped(m, 0)[0], 0);
    expect(stopped(m, 1000)).toEqual([]);
    observe(m, null, 2000, { id: "practice" });
    observe(m, field(grid(), 1), 3000, { id: "race" });
    expect(stopped(m, 3000)).toHaveLength(1);
  });

  it("a short loss of data in the same session does not show it twice", () => {
    const m = newMemory();
    observe(m, field(grid(), 20), 0, { id: "race" });
    cutDone(m, stopped(m, 0)[0], 0);
    observe(m, null, 1000, { id: "race" });
    observe(m, field(grid(), 20), 2000, { id: "race" });
    expect(stopped(m, 2000)).toEqual([]);
  });

  it("a jump from before the start into the race is not lights out", () => {
    for (const lap of [1, null]) {
      const before = { ...field(grid()), lap };
      const m = newMemory();
      observe(m, before, 0, { session: "Inactive" });
      observe(m, field(grid(), 30), 1000, { session: "Started" });
      expect(candidates(m, input({ now: 1000 }))).toEqual([]);
      // The session status may come in just before the new lap.
      const n = newMemory();
      observe(n, before, 0, { session: "Inactive" });
      observe(n, before, 500, { session: "Started" });
      observe(n, field(grid(), 30), 1000, { session: "Started" });
      expect(candidates(n, input({ now: 1000 }))).toEqual([]);
    }
  });

  it("the driver on a screen the user picked is on air, and not cut away at once", () => {
    const s = chosenShot("VER", 1000);
    expect(s).toMatchObject({ tla: "VER", trigger: "quiet", since: 1000 });
    const battle = { tla: "NOR", number: "4", colour: "", trigger: "battle", reason: { key: "", params: {} }, rank: 0 } as Candidate;
    expect(decide([battle], s, [], 1000 + QUIET_MIN_MS - 1, false).cut).toBeNull();
    expect(decide([battle], s, [], 1000 + QUIET_MIN_MS, false).cut?.tla).toBe("NOR");
    expect(chosenShot("", 0)).toBeNull();
  });
});
