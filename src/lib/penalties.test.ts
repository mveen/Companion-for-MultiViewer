import { describe, expect, it } from "vitest";
import type { Field, PitBoard } from "./coreTypes";
import { placeWithPenalties } from "./penalties";
import { freeStops, ladder } from "./safetyCar";
import { slotFor, strategyRows } from "./strategy";

// A leads, then B +3, C +7, D +9, E a lap down.
const gaps: [string, number | null][] = [["A", 0], ["B", 3], ["C", 7], ["D", 9], ["E", null]];
const field = (out: string[] = []) =>
  ({
    race: true,
    lap: 30,
    totalLaps: 58,
    cars: gaps.map(([number], i) => ({ number, tla: number, name: "", colour: "", position: i + 1, compound: "", tyreAge: 1, inPit: false, stopped: false, out: out.includes(number) })),
  }) as unknown as Field;
const board = (penalties: Record<string, number>): PitBoard => ({
  stops: [],
  duels: [],
  loss: { seconds: null, stops: 0 },
  leaderGaps: gaps.map(([number, gap]) => ({ number, gap })),
  penalties: Object.entries(penalties).map(([number, seconds]) => ({ number, seconds })),
  now: null,
});

describe("placeWithPenalties", () => {
  const place = (number: string, penalties: Record<string, number>, out?: string[]) => placeWithPenalties(field(out), board(penalties), number);

  it("drops a driver behind everyone within his penalty", () => {
    expect(place("A", { A: 5 })).toBe(2);
    expect(place("A", { A: 10 })).toBe(4);
  });
  it("moves a driver up when a car in front has the penalty", () => {
    expect(place("B", { A: 5 })).toBe(1);
  });
  it("says nothing when his place stays the same", () => {
    expect(place("C", { A: 5 })).toBeNull();
    expect(place("A", {})).toBeNull();
    expect(place("A", { A: 5, B: 5 })).toBeNull();
  });
  it("never puts him behind a lapped car or one that is out, and stays silent without a gap", () => {
    expect(place("D", { D: 10 })).toBeNull();
    expect(place("A", { A: 5 }, ["B"])).toBeNull();
    expect(place("E", { E: 5 })).toBeNull();
  });
  it("only counts in a race", () => {
    expect(placeWithPenalties({ ...field(), race: false }, board({ A: 5 }), "A")).toBeNull();
  });
});

describe("a stop with an open penalty", () => {
  it("takes that much longer, in the strategy and under a Safety Car", () => {
    // 4 s for the stop alone drops A behind B; with his 5 s he comes out level with D, behind B and C.
    expect(strategyRows(field(), board({}), 4)[0].rejoin?.position).toBe(2);
    const row = strategyRows(field(), board({ A: 5 }), 4)[0];
    expect([row.rejoin?.position, row.lost, row.penalty]).toEqual([3, 2, 5]);
    const stop = freeStops(field(), board({ A: 5 }), 4)[0];
    expect([stop.rejoin, stop.passedBy.length, stop.penalty]).toEqual([3, 2, 5]);
    const bar = ladder(field(), board({ A: 5 }), "A", 4)!;
    expect(bar.zone.to - bar.zone.from).toBeCloseTo(9 / 19);
  });
  it("does not change the stops of the others", () => {
    expect(strategyRows(field(), board({ A: 5 }), 4)[1].rejoin).toEqual(strategyRows(field(), board({}), 4)[1].rejoin);
  });
  it("counts in what it takes to rejoin somewhere, with the pit loss he needs without it", () => {
    // 0 + 10 + 5 = 15 s, to come out between C (7) and D (9): 6.5 s short, so a loss of 3.5 s.
    expect(slotFor(field(), board({ A: 5 }), "A", 10, 8, 4)).toMatchObject({ kind: "short", need: 6.5, maxLoss: 3.5, underVsc: false });
  });
});
