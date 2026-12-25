import { describe, expect, it } from "vitest";
import type { Mini } from "./coreTypes";
import { buildFlying, estimated } from "./flying";
import type { Quali, QualiCar } from "./quali";

const EMPTY: Mini[] = ["none", "none", "none"];

function car(n: number, best: number | null, extra: Partial<QualiCar> = {}): QualiCar {
  return {
    number: String(n), tla: `C${n}`, name: `CAR ${n}`, colour: "", position: n, best, sessionBest: best, knockedOut: false,
    phase: "pit", afterOutLap: false, sectors: [null, null], bestSectors: [28, 30, 29], lapMs: null,
    minis: [[], [], []], toBeat: [28, 30, 29], running: null, finished: null, ...extra,
  };
}

/** Three cars, two go through: 87.0, 87.5, 88.0. */
const quali = (changes: Record<number, Partial<QualiCar>> = {}, more: Partial<Quali> = {}): Quali => ({
  part: 2, through: 2, out: [], paused: false, practice: false,
  cars: [car(1, 87, changes[1]), car(2, 87.5, changes[2]), car(3, 88, changes[3])],
  ...more,
});

describe("laps in progress", () => {
  it("shows the time and the difference per sector, against the best from before this lap", () => {
    const flying = { phase: "lap", sectors: [27.8, 30.1], bestSectors: [27.8, 30, 29], minis: [["own", "best", "own"], ["own", "slower", "slower"], ["own", "none", "none"]] } as const;
    const [row] = buildFlying(quali({ 3: flying as unknown as Partial<QualiCar> })).rows;
    expect(row.sectors.map((s) => s.time)).toEqual([27.8, 30.1, null]);
    expect(row.sectors[0].diff).toBeCloseTo(-0.2, 6);
    expect(row.sectors[1].diff).toBeCloseTo(0.1, 6);
    // The fastest S1 of everyone; S2 slower than his own.
    expect(row.sectors.map((s) => s.tone)).toEqual(["best", "slower", null]);
    expect(row.sectors[2].blocks).toEqual(["own", "here", "none"]);
    // 27.8 + 30.1 + 29 = 86.9: P1, 0.6 inside the cut-off of 87.5.
    expect(row).toMatchObject({ place: 1, good: true, finished: false, done: 2 });
    expect(row.margin).toBeCloseTo(0.6, 6);
  });

  it("runs along within the sector he is in, and over the lap", () => {
    const rowOf = (extra: Partial<QualiCar>) => buildFlying(quali({ 3: { phase: "lap", afterOutLap: true, ...extra } })).rows[0];
    expect(rowOf({ sectors: [27.8, null], running: 0.12 }).sectors.map((s) => s.running)).toEqual([null, 0.12, null]);
    expect(rowOf({ sectors: [27.8, null], running: 0.12 }).total).toBeCloseTo(-0.08, 6);
    expect(rowOf({ sectors: [27.8, null] }).total).toBeCloseTo(-0.2, 6);
    expect(rowOf({ running: -0.3 }).total).toBeCloseTo(-0.3, 6);
    expect(rowOf({}).total).toBeNull();
    expect(rowOf({ sectors: [27.8, null], toBeat: [null, 30, 29], running: 0.1 }).total).toBeNull();
  });

  it("shows an estimate with one decimal", () => {
    expect([-0.12, 0.26, 0.04, -0.04].map(estimated)).toEqual([
      { text: "~ −0.1", tone: "own" },
      { text: "~ +0.3", tone: "slower" },
      { text: "~ 0.0", tone: null },
      { text: "~ 0.0", tone: null },
    ]);
  });

  it("green is his own best, when someone else is faster", () => {
    const q = quali({ 1: { bestSectors: [27, 30, 29] }, 3: { phase: "lap", sectors: [27.9, null], bestSectors: [27.9, 30, 29] } });
    expect(buildFlying(q).rows[0].sectors[0].tone).toBe("own");
    // Also when that someone is out already.
    const out = quali({ 3: { phase: "lap", sectors: [27.9, null], bestSectors: [27.9, 30, 29] } }, { out: [car(9, null, { bestSectors: [27, 30, 29] })] });
    expect(buildFlying(out).rows[0].sectors[0].tone).toBe("own");
  });

  it("a lap that is not fast enough says how much is missing", () => {
    // 28.5 + 30 + 29.1 = 87.6
    const [row] = buildFlying(quali({ 3: { phase: "lap", sectors: [28.5, null], bestSectors: [28.4, 30, 29.1] } })).rows;
    expect(row).toMatchObject({ place: 3, good: false });
    expect(row.margin).toBeCloseTo(-0.1, 6);
  });

  it("puts whoever is closest to the finish line first, and lists the out laps", () => {
    const minis: QualiCar["minis"] = [["own", "own", "none"], [...EMPTY], [...EMPTY]];
    const q = quali({
      1: { phase: "lap", afterOutLap: true, minis: [["own", "none", "none"], EMPTY, EMPTY] },
      2: { phase: "lap", afterOutLap: true, minis },
      3: { phase: "outLap" },
    });
    const { rows, outLap } = buildFlying(q);
    expect(rows.map((r) => r.car.number)).toEqual(["2", "1"]);
    // No sector yet: nothing to expect.
    expect(rows[0]).toMatchObject({ place: null, time: null, margin: null, done: 0 });
    expect(outLap.map((c) => c.number)).toEqual(["3"]);
  });

  it("leaves out cool-down laps and cars in the pits", () => {
    expect(buildFlying(quali({ 1: { phase: "lap", sectors: [35, null] } })).rows).toEqual([]);
  });

  it("a sector that has not begun shows nothing of the lap before", () => {
    const old: Mini[] = ["own", "own", "own"];
    const [row] = buildFlying(quali({ 1: { phase: "lap", afterOutLap: true, minis: [EMPTY, old, old] } })).rows;
    expect(row.sectors.map((s) => s.blocks)).toEqual([["here", "none", "none"], EMPTY, EMPTY]);
  });

  it("without mini sectors every sector is one block", () => {
    const [row] = buildFlying(quali({ 1: { phase: "lap", sectors: [28.1, null] } })).rows;
    expect(row.sectors.map((s) => s.blocks)).toEqual([["slower"], ["here"], ["none"]]);
  });

  it("warns who is pushed out by the others", () => {
    const { rows } = buildFlying(quali({ 2: { phase: "lap", afterOutLap: true }, 3: { phase: "lap", sectors: [27.5, null] } }));
    expect(rows.map((r) => [r.car.number, r.atRisk])).toEqual([["3", false], ["2", true]]);
  });

  it("before anyone has a time it still expects a place", () => {
    const q = quali({ 3: { phase: "lap", sectors: [28, null] } });
    q.cars = q.cars.map((c) => ({ ...c, best: null }));
    expect(buildFlying(q).rows[0]).toMatchObject({ place: 1, good: true, margin: null });
  });
});

describe("just finished", () => {
  const lap = (time: number | null, from: number) => ({ time, sectors: [27.8, 30, 29] as [number, number, number], toBeat: [28, 30, 29] as [number, number, number], minis: [EMPTY, EMPTY, EMPTY] as QualiCar["minis"], from });

  it("comes first, with the official time and the new position", () => {
    const q = quali({ 1: { best: 86.8, finished: lap(86.8, 3) }, 2: { phase: "lap", sectors: [28, 30] } });
    const [row] = buildFlying(q).rows;
    expect(row).toMatchObject({ finished: true, time: 86.8, place: 1, from: 3, good: true });
    expect(row.margin).toBeCloseTo(0.7, 6);
  });

  it("has no blocks that look as if they were not driven", () => {
    const missed = { ...lap(86.8, 3), minis: [["own"], ["own"], ["best", "none"]] as QualiCar["minis"] };
    expect(buildFlying(quali({ 1: { finished: missed } })).rows[0].sectors[2].blocks).toEqual(["best", "unknown"]);
  });

  it("a new pole is measured against the best of the others", () => {
    const [row] = buildFlying(quali({ 1: { best: 86.8, finished: lap(86.8, 2) } }, { part: 3, through: null })).rows;
    expect(row.margin).toBeCloseTo(0.7, 6);
  });

  it("a slow lap does not count", () => {
    const slow = { ...lap(110, 3), sectors: [36, 38, 36] as [number, number, number] };
    expect(buildFlying(quali({ 1: { finished: slow } })).rows).toEqual([]);
  });
});
