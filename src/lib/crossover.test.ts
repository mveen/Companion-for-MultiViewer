import { describe, expect, it } from "vitest";
import { buildCrossover, firstGamble, kindOf, recentLap } from "./crossover";
import type { PitStop } from "./pits";
import type { Car, Field, LapGap } from "./race";

/** Laps 20..22 (current lap 23) on one compound, with these times. */
function laps(compound: string, times: (number | null)[], extra: Partial<LapGap> = {}): LapGap[] {
  return times.map((time, i) => ({ lap: 23 - times.length + i, gap: null, ahead: "", disturbed: false, time, compound, ...extra }));
}

function car(number: string, position: number, compound: string, history: LapGap[], extra: Partial<Car> = {}): Car {
  return {
    number,
    tla: `T${number}`,
    name: `DRIVER ${number}`,
    team: "",
    colour: "",
    position,
    gap: null,
    laps: 23,
    inPit: false,
    out: false,
    compound,
    tyreAge: 3,
    history,
    ...extra,
  };
}

function stop(number: string, lap: number, from: string, to: string, extra: Partial<PitStop> = {}): PitStop {
  return {
    id: `${number}-${lap}`,
    number,
    tla: `T${number}`,
    name: `DRIVER ${number}`,
    colour: "",
    lap,
    at: lap * 100_000,
    pitLane: 21,
    official: false,
    stationary: null,
    compoundBefore: from,
    ageBefore: 10,
    compoundAfter: to,
    newAfter: true,
    positionBefore: 9,
    positionAfter: 12,
    neutralised: false,
    stage: "done",
    loss: null,
    pitLaneStart: false,
    ...extra,
  };
}

const field = (cars: Car[], lap = 23, totalLaps = 44): Field => ({ race: true, lap, totalLaps, cars });

describe("kindOf", () => {
  it("groups the compounds into slicks, inters and wets", () => {
    expect(["SOFT", "MEDIUM", "hard"].map(kindOf)).toEqual(["slick", "slick", "slick"]);
    expect(kindOf("INTERMEDIATE")).toBe("inter");
    expect(kindOf("WET")).toBe("wet");
    expect(kindOf("")).toBeNull();
    expect(kindOf("UNKNOWN")).toBeNull();
  });
});

describe("recentLap", () => {
  it("takes the newest clean lap on the tyre he has now", () => {
    expect(recentLap(car("1", 1, "MEDIUM", laps("MEDIUM", [110, 111, 111.2])), 23)).toBe(111.2);
  });

  it("skips disturbed laps and laps without a time", () => {
    const h = [...laps("MEDIUM", [110, 111]), { lap: 22, gap: null, ahead: "", disturbed: true, time: 125, compound: "MEDIUM" }];
    expect(recentLap(car("1", 1, "MEDIUM", h), 23)).toBe(111);
    expect(recentLap(car("1", 1, "MEDIUM", laps("MEDIUM", [110, null])), 23)).toBe(110);
  });

  it("never uses a lap on the tyre type he had before, nor an old lap", () => {
    expect(recentLap(car("1", 1, "INTERMEDIATE", laps("MEDIUM", [110, 111, 111.2])), 23)).toBeNull();
    // Laps 20..22 are too old at lap 27.
    expect(recentLap(car("1", 1, "MEDIUM", laps("MEDIUM", [110, 111, 111.2])), 27)).toBeNull();
  });

  it("has nothing while the car is in the pit lane", () => {
    expect(recentLap(car("1", 1, "MEDIUM", laps("MEDIUM", [110]), { inPit: true }), 23)).toBeNull();
  });

  it("works with history from an older core that has no times", () => {
    const old = [{ lap: 22, gap: 1, ahead: "", disturbed: false }];
    expect(recentLap(car("1", 1, "MEDIUM", old), 23)).toBeNull();
  });
});

describe("firstGamble", () => {
  const cars = [car("44", 4, "INTERMEDIATE", []), car("6", 8, "INTERMEDIATE", [])];

  it("is the first switch to wetter tyres, with the places gained since", () => {
    const g = firstGamble([stop("6", 21, "HARD", "INTERMEDIATE"), stop("44", 19, "MEDIUM", "INTERMEDIATE")], cars);
    expect(g?.stop.number).toBe("44");
    expect([g?.from, g?.to, g?.gained]).toEqual(["slick", "inter", 5]);
  });

  it("ignores stops for the same tyre type, pit lane starts and stops still in the lane", () => {
    const stops = [
      stop("1", 5, "MEDIUM", "HARD"),
      stop("2", 1, "MEDIUM", "INTERMEDIATE", { pitLaneStart: true }),
      stop("3", 18, "MEDIUM", "INTERMEDIATE", { stage: "inLane" }),
    ];
    expect(firstGamble(stops, cars)).toBeNull();
  });

  it("starts again when the track dries and the race goes back to slicks", () => {
    const stops = [
      stop("44", 19, "MEDIUM", "INTERMEDIATE"),
      stop("6", 35, "INTERMEDIATE", "SOFT", { positionBefore: 8 }),
      stop("44", 36, "INTERMEDIATE", "SOFT"),
    ];
    const g = firstGamble(stops, [car("44", 4, "SOFT", []), car("6", 3, "SOFT", [])]);
    expect(g?.stop.number).toBe("6");
    expect([g?.from, g?.to, g?.gained]).toEqual(["inter", "slick", 5]);
  });

  it("reports places lost as a negative number", () => {
    const g = firstGamble([stop("44", 19, "MEDIUM", "INTERMEDIATE", { positionBefore: 2 })], cars);
    expect(g?.gained).toBe(-2);
  });
});

describe("buildCrossover", () => {
  // Slicks getting slower, inters fast: the race is turning wet.
  const ver = car("1", 1, "MEDIUM", laps("MEDIUM", [109, 110.5, 111.2]));
  const nor = car("4", 2, "MEDIUM", laps("MEDIUM", [109.2, 110.9, 111.6]));
  const pia = car("81", 3, "HARD", laps("HARD", [109.5, 111.3, 112.0]));
  const ham = car("44", 4, "INTERMEDIATE", laps("INTERMEDIATE", [110.6, 110.0, 109.8]));
  const rus = car("63", 5, "INTERMEDIATE", laps("MEDIUM", [109.4, 111.0]), { inPit: true });
  const stops = [stop("44", 19, "MEDIUM", "INTERMEDIATE")];

  it("compares the best recent lap on slicks with the best on inters", () => {
    const x = buildCrossover(field([ver, nor, pia, ham, rus]), stops, 21.5);
    expect(x.pair).toEqual(["slick", "inter"]);
    expect(x.best[0]?.car.number).toBe("1");
    expect(x.best[1]?.car.number).toBe("44");
    expect(x.gap).toBeCloseTo(-1.4);
    expect(x.payback).toBe(16);
    expect(x.lapsLeft).toBe(21);
    expect(x.counts).toEqual({ slick: 3, inter: 2, wet: 0 });
  });

  it("suggests a stop for slick runners when it pays back before the finish", () => {
    const x = buildCrossover(field([ver, nor, pia, ham, rus]), stops, 21.5);
    const row = (n: string) => x.rows.find((r) => r.car.number === n)!;
    expect(row("1").difference).toBeCloseTo(1.4);
    expect(row("1").box).toBe(true);
    expect(row("81").payback).toBe(10);
    // The cars on the faster tyre are never told to switch.
    expect(row("44").box).toBe(false);
    expect(row("44").difference).toBeCloseTo(-1.4);
    expect(row("44").gambledFirst).toBe(true);
    // Just pitted: no lap yet on the new tyre.
    expect(row("63").lastLap).toBeNull();
    expect(row("63").box).toBe(false);
  });

  it("does not suggest a stop that only pays back after the flag", () => {
    const x = buildCrossover(field([ver, nor, pia, ham], 40, 44), stops, 21.5);
    // At lap 40 the laps 20..22 are too old: nothing to compare.
    expect(x.gap).toBeNull();
    const late = (c: Car) => ({ ...c, history: c.history.map((h) => ({ ...h, lap: h.lap + 17 })) });
    const y = buildCrossover(field([late(ver), late(nor), late(pia), late(ham)], 40, 44), stops, 21.5);
    expect(y.gap).toBeCloseTo(-1.4);
    expect(y.rows.every((r) => !r.box)).toBe(true);
  });

  it("ignores a difference that is too small to bother", () => {
    const close = car("44", 4, "INTERMEDIATE", laps("INTERMEDIATE", [111, 111.1, 111.0]));
    const x = buildCrossover(field([ver, close]), [], 21.5);
    expect(x.gap).toBeCloseTo(-0.2);
    expect(x.payback).toBeNull();
    expect(x.rows.every((r) => !r.box)).toBe(true);
  });

  it("compares inters with wets when nobody is on slicks", () => {
    const wet = car("10", 6, "WET", laps("WET", [118, 117.5, 117.2]));
    const x = buildCrossover(field([ham, wet]), [], 21.5);
    expect(x.pair).toEqual(["inter", "wet"]);
    expect(x.gap).toBeCloseTo(7.4);
    // The wet runner is the slower one: he could go to inters.
    expect(x.rows.find((r) => r.car.number === "10")!.box).toBe(true);
  });

  it("has nothing to compare when every car is on the same tyre type", () => {
    const x = buildCrossover(field([ver, nor, pia]), [], 21.5);
    expect(x.pair).toBeNull();
    expect(x.gap).toBeNull();
    expect(x.rows.every((r) => r.difference === null && !r.box)).toBe(true);
  });

  it("leaves out cars that are out of the race", () => {
    const x = buildCrossover(field([ver, { ...ham, out: true }]), [], 21.5);
    expect(x.rows.map((r) => r.car.number)).toEqual(["1"]);
    expect(x.pair).toBeNull();
  });
});
