import { describe, expect, it } from "vitest";
import { buildCrossover, firstGamble, kindOf, recentSectors } from "./crossover";
import type { PitStop } from "./pits";
import type { Car, Field, SectorRun } from "./race";

/** Full clean laps (S1, S2, S3) on one compound, ending with lap 22 (current lap 23). */
function laps(compound: string, times: [number, number, number][], extra: Partial<SectorRun> = {}): SectorRun[] {
  return times.flatMap((t, k) =>
    t.map((time, sector) => ({ lap: 23 - times.length + k, sector, time, compound, pit: false, neutral: false, ...extra })),
  );
}
const run = (lap: number, sector: number, time: number, compound: string, extra: Partial<SectorRun> = {}): SectorRun => ({
  lap, sector, time, compound, pit: false, neutral: false, ...extra,
});
function car(number: string, position: number, compound: string, sectors: SectorRun[], extra: Partial<Car> = {}): Car {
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
    history: [],
    sectors,
    gapToLeader: null,
    stopped: false,
    lastLap: null,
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
    penalty: null,
    gapBefore: null,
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

describe("recentSectors", () => {
  it("takes the newest clean time per sector on the tyre he has now", () => {
    const s = recentSectors(car("1", 1, "MEDIUM", laps("MEDIUM", [[30, 31, 32], [30.5, 31.5, 32.5]])), 23);
    expect(s.map((x) => x.time)).toEqual([30.5, 31.5, 32.5]);
  });

  it("uses the out lap's S2 and S3, but never a sector with the pit lane in it", () => {
    const runs = [
      ...laps("MEDIUM", [[30, 31, 32]]),
      run(22, 2, 40, "MEDIUM", { pit: true }),
      run(23, 0, 45, "INTERMEDIATE", { pit: true }),
      run(23, 1, 30.8, "INTERMEDIATE"),
    ];
    const s = recentSectors(car("1", 1, "INTERMEDIATE", runs), 23);
    expect(s.map((x) => x.time)).toEqual([null, 30.8, null]);
    expect(s.map((x) => x.pit)).toEqual([true, false, false]);
  });

  it("skips sectors behind the Safety Car and old sectors", () => {
    const runs = [run(22, 0, 30, "SOFT"), run(23, 0, 45, "SOFT", { neutral: true })];
    expect(recentSectors(car("1", 1, "SOFT", runs), 23)[0].time).toBe(30);
    expect(recentSectors(car("1", 1, "SOFT", runs), 27)[0].time).toBeNull();
  });

  it("has nothing while the car is in the pit lane, or from an older core", () => {
    expect(recentSectors(car("1", 1, "MEDIUM", laps("MEDIUM", [[30, 31, 32]]), { inPit: true }), 23)[0].time).toBeNull();
    expect(recentSectors(car("1", 1, "MEDIUM", [], { sectors: undefined }), 23)[0].time).toBeNull();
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
  // Slicks getting slower, inters fast: the race is turning wet. Laps 20..22.
  const ver = car("1", 1, "MEDIUM", laps("MEDIUM", [[36, 36.5, 36.5], [36.5, 37, 37], [37, 37.2, 37]]));
  const nor = car("4", 2, "MEDIUM", laps("MEDIUM", [[36, 36.6, 36.6], [36.6, 37.2, 37.1], [37.2, 37.3, 37.1]]));
  const pia = car("81", 3, "HARD", laps("HARD", [[36, 36.8, 36.7], [36.8, 37.4, 37.1], [37.4, 37.4, 37.2]]));
  const ham = car("44", 4, "INTERMEDIATE", laps("INTERMEDIATE", [[37, 37, 36.6], [36.7, 36.8, 36.5], [36.6, 36.7, 36.5]]));
  const rus = car("63", 5, "INTERMEDIATE", laps("MEDIUM", [[36, 36.5, 36.5]]), { inPit: true });
  const stops = [stop("44", 19, "MEDIUM", "INTERMEDIATE")];

  it("compares the best full lap on slicks with the best on inters", () => {
    const x = buildCrossover(field([ver, nor, pia, ham, rus]), stops, 21.5);
    expect(x.pair).toEqual(["slick", "inter"]);
    expect(x.best[0]?.car.number).toBe("1");
    expect(x.best[0]?.time).toBeCloseTo(111.2);
    expect(x.best[1]?.time).toBeCloseTo(109.8);
    expect(x.gap).toBeCloseTo(-1.4);
    expect(x.gapEstimate).toBe(false);
    expect(x.payback).toBe(16);
    expect(x.lapsLeft).toBe(21);
    expect(x.counts).toEqual({ slick: 3, inter: 2, wet: 0 });
  });

  it("gives each sector against the best on the other tyre, and a stop for slick runners", () => {
    const x = buildCrossover(field([ver, nor, pia, ham, rus]), stops, 21.5);
    const row = (n: string) => x.rows.find((r) => r.car.number === n)!;
    expect(row("1").sectors.map((s) => s.vs?.toFixed(1))).toEqual(["0.4", "0.5", "0.5"]);
    expect(row("1").difference).toBeCloseTo(1.4);
    expect(row("1").lap).toBeCloseTo(111.2);
    expect(row("1").box).toBe(true);
    expect(row("81").payback).toBe(10);
    // The cars on the faster tyre are never told to switch.
    expect(row("44").box).toBe(false);
    expect(row("44").difference).toBeCloseTo(-1.4);
    expect(row("44").gambledFirst).toBe(true);
    // In the pit lane: nothing yet.
    expect(row("63").done).toBe(0);
    expect(row("63").lap).toBeNull();
  });

  it("gives a first signal from the out lap, before any full lap on the new tyre", () => {
    const early = car("44", 4, "INTERMEDIATE", [
      ...laps("MEDIUM", [[36.5, 37, 37]]),
      run(23, 0, 45, "INTERMEDIATE", { pit: true }),
      run(23, 1, 36.5, "INTERMEDIATE"),
    ]);
    const x = buildCrossover(field([ver, nor, pia, early]), [], 21.5);
    const row = x.rows.find((r) => r.car.number === "44")!;
    expect(row.done).toBe(1);
    // −0.7 in S2, scaled to a lap.
    expect(row.difference).toBeCloseTo(-2.1);
    expect(row.differenceEstimate).toBe(true);
    // S1 and S3 filled in from the best on slicks.
    expect(row.lap).toBeCloseTo(37 + 36.5 + 37);
    expect(row.estimate).toBe(true);
    expect(row.box).toBe(false);
    // The headline already has an estimate from that one sector, scaled to a lap.
    expect(x.best[1]).toBeNull();
    expect(x.gap).toBeCloseTo(-2.1);
    expect(x.gapEstimate).toBe(true);
    // Per sector at the top: only S2 can be compared yet.
    expect(x.sectorBest?.[0].map((b) => b?.car.number)).toEqual(["1", "1", "1"]);
    expect(x.sectorBest?.[1].map((b) => b?.time ?? null)).toEqual([null, 36.5, null]);
    expect(x.sectorGap[0]).toBeNull();
    expect(x.sectorGap[1]).toBeCloseTo(-0.7);
    expect(x.sectorGap[2]).toBeNull();
    // The slick runners already hear it: their own laps are full, the inter side is an estimate.
    const v = x.rows.find((r) => r.car.number === "1")!;
    expect(v.difference).toBeCloseTo(2.1);
    expect(v.differenceEstimate).toBe(true);
    expect(v.box).toBe(true);
  });

  it("does not suggest a stop that only pays back after the flag", () => {
    const late = (c: Car) => ({ ...c, sectors: c.sectors!.map((s) => ({ ...s, lap: s.lap + 17 })) });
    const y = buildCrossover(field([late(ver), late(nor), late(pia), late(ham)], 40, 44), stops, 21.5);
    expect(y.gap).toBeCloseTo(-1.4);
    expect(y.rows.every((r) => !r.box)).toBe(true);
    // Laps 20..22 are too old at lap 40.
    expect(buildCrossover(field([ver, ham], 40, 44), [], 21.5).gap).toBeNull();
  });

  it("ignores a difference that is too small to bother", () => {
    const close = car("44", 4, "INTERMEDIATE", laps("INTERMEDIATE", [[37, 37.1, 37]]));
    const x = buildCrossover(field([ver, close]), [], 21.5);
    expect(x.gap).toBeCloseTo(-0.1);
    expect(x.payback).toBeNull();
    expect(x.rows.every((r) => !r.box)).toBe(true);
  });

  it("compares inters with wets when nobody is on slicks", () => {
    const wet = car("10", 6, "WET", laps("WET", [[40, 39, 38.2]]));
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
    expect(x.sectorBest).toBeNull();
    expect(x.sectorGap).toEqual([null, null, null]);
    expect(x.rows.every((r) => r.difference === null && !r.box)).toBe(true);
    expect(x.rows[0].lap).toBeCloseTo(111.2);
  });

  it("leaves out cars that are out of the race", () => {
    const x = buildCrossover(field([ver, { ...ham, out: true }]), [], 21.5);
    expect(x.rows.map((r) => r.car.number)).toEqual(["1"]);
    expect(x.pair).toBeNull();
  });
});
