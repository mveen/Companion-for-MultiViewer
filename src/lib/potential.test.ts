import { describe, expect, it } from "vitest";
import { buildPotential } from "./potential";
import type { Quali, QualiCar } from "./quali";

function car(n: number, best: number | null, bestSectors: QualiCar["bestSectors"], extra: Partial<QualiCar> = {}): QualiCar {
  return {
    number: String(n),
    tla: `C${n}`,
    name: `CAR ${n}`,
    colour: "",
    position: n,
    best,
    knockedOut: false,
    phase: "pit",
    afterOutLap: false,
    sectors: [null, null],
    bestSectors,
    sessionBest: null,
    lapMs: null, minis: [[], [], []], toBeat: [null, null, null], running: null, rest: null, finished: null,
    ...extra,
  };
}

const quali = (cars: QualiCar[]): Quali => ({ part: 2, through: 10, cars, out: [], paused: false, practice: false });

describe("buildPotential", () => {
  it("adds up the best sectors and sorts by ideal lap", () => {
    const p = buildPotential(
      quali([
        car(1, 87.3, [28.1, 30.0, 29.1]),
        car(2, 87.4, [27.9, 29.9, 29.0]),
        car(3, 87.5, [28.3, 30.1, 29.05]),
      ]),
    );
    expect(p.rows.map((r) => r.car.number)).toEqual(["2", "1", "3"]);
    expect(p.rows.map((r) => r.rank)).toEqual([1, 2, 3]);
    expect(p.rows[0].ideal).toBe(86.8);
    expect(p.rows[0].inHand).toBe(0.6);
    expect(p.rows[1].ideal).toBe(87.2);
    expect(p.rows[1].inHand).toBe(0.1);
  });

  it("measures each sector against the fastest and names who holds it", () => {
    const p = buildPotential(quali([car(1, 87.3, [28.1, 30.0, 29.1]), car(2, 87.4, [27.9, 29.9, 29.2])]));
    expect(p.rows.find((r) => r.car.number === "1")?.toFastest).toEqual([0.2, 0.1, 0]);
    expect(p.rows.find((r) => r.car.number === "2")?.toFastest).toEqual([0, 0, 0.1]);
    expect(p.holders.map((h) => h?.number)).toEqual(["2", "2", "1"]);
    expect(p.theoretical).toBe(86.9);
    expect(p.fastestLap).toBe(87.3);
  });

  it("puts cars without all three sectors last, by best lap, without a rank", () => {
    const p = buildPotential(
      quali([car(1, null, [28.0, null, null]), car(2, 88.0, [28.2, 30.0, null]), car(3, 87.5, [28.1, 30.1, 29.1])]),
    );
    expect(p.rows.map((r) => r.car.number)).toEqual(["3", "2", "1"]);
    expect(p.rows.map((r) => r.rank)).toEqual([1, null, null]);
    expect(p.rows[1].ideal).toBeNull();
    expect(p.rows[1].inHand).toBeNull();
    expect(p.rows[2].toFastest).toEqual([0, null, null]);
    expect(p.theoretical).toBe(87.1);
  });

  it("uses the best lap of the whole session, never a negative gain", () => {
    const p = buildPotential(quali([car(1, null, [28, 30, 29], { sessionBest: 87.2 }), car(2, 87.0, [28, 30, 29.1])]));
    expect(p.rows[0].best).toBe(87.2);
    expect(p.rows[0].inHand).toBe(0.2);
    expect(p.rows[1].inHand).toBe(0);
  });

  it("leaves out cars that are knocked out and copes with nobody", () => {
    const p = buildPotential(quali([car(1, 87.3, [28, 30, 29], { knockedOut: true })]));
    expect(p.rows).toEqual([]);
    expect(p.theoretical).toBeNull();
    expect(p.holders).toEqual([null, null, null]);
    expect(p.fastestLap).toBeNull();
  });

  it("lists cars knocked out earlier below the others, without rank, fastest or state", () => {
    const p = buildPotential({
      ...quali([car(1, 87.3, [28.1, 30.0, 29.1], { phase: "outLap" }), car(2, 87.4, [28.0, 30.1, 29.2])]),
      out: [car(11, 87.8, [27.9, 30.3, null], { knockedOut: true, phase: "pit" })],
    });
    expect(p.rows.map((r) => [r.car.number, r.out, r.rank])).toEqual([
      ["1", false, 1],
      ["2", false, 2],
      ["11", true, null],
    ]);
    expect(p.rows[2].toFastest).toEqual([-0.1, 0.3, null]);
    expect(p.rows[2].now).toEqual({ kind: "none" });
    // The theoretical pole and holders only count cars still in.
    expect(p.holders.map((h) => h?.number)).toEqual(["2", "1", "1"]);
    expect(p.theoretical).toBe(87.1);
    expect(p.fastestLap).toBe(87.3);
  });

  it("tells what the car is doing", () => {
    const p = buildPotential(quali([car(1, 87.3, [28, 30, 29], { phase: "outLap" })]));
    expect(p.rows[0].now).toEqual({ kind: "outLap" });
  });
});
