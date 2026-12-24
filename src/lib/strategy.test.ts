import { describe, expect, it } from "vitest";
import type { PitBoard, PitStop } from "./pits";
import type { Car, Field } from "./race";
import { airOf, slotFor, strategyRows, stripCars } from "./strategy";

function car(number: string, position: number, extra: Partial<Car> = {}): Car {
  return {
    number,
    tla: `T${number}`,
    name: "",
    team: "",
    colour: "",
    position,
    gap: null,
    laps: 30,
    inPit: false,
    out: false,
    compound: "MEDIUM",
    tyreAge: 10,
    history: [],
    gapToLeader: null,
    stopped: false,
    lastLap: null,
    sectors: [],
    ...extra,
  };
}
const stop = (number: string, extra: Partial<PitStop> = {}) => ({ id: `${number}-${Math.random()}`, number, pitLaneStart: false, ...extra }) as PitStop;
const board = (gaps: [string, number | null][], stops: PitStop[] = []): PitBoard => ({
  stops,
  duels: [],
  loss: { seconds: null, stops: 0 },
  leaderGaps: gaps.map(([number, gap]) => ({ number, gap })),
  penalties: [],
  now: null,
});
const field = (cars: Car[]): Field => ({ race: true, lap: 30, totalLaps: 58, cars });

// Leader A, then B +3, C +10, D +20, E +25.5, F +30, G +40, H lapped.
const cars = ["A", "B", "C", "D", "E", "F", "G", "H"].map((n, i) => car(n, i + 1));
const gaps: [string, number | null][] = [["A", 0], ["B", 3], ["C", 10], ["D", 20], ["E", 25.5], ["F", 30], ["G", 40], ["H", null]];

describe("strategyRows", () => {
  it("gives every running car its rejoin place, places lost, air and stops", () => {
    const rows = strategyRows(field(cars), board(gaps, [stop("A"), stop("A"), stop("C"), stop("D", { pitLaneStart: true })]), 21);
    expect(rows.map((r) => r.car.number)).toEqual(["A", "B", "C", "D", "E", "F", "G", "H"]);
    const a = rows[0];
    // A: 0 + 21 = 21 → behind D (+20) by 1.0, ahead of E by 4.5 → P4.
    expect(a.rejoin?.position).toBe(4);
    expect(a.lost).toBe(3);
    expect(a.air).toBe("close");
    expect(a.stops).toBe(2);
    // B: 24 → 4.0 behind D, 1.5 ahead of E → clear air.
    expect(rows[1].air).toBe("clear");
    // A pit lane start is not a stop.
    expect(rows[3].stops).toBe(0);
    // E: 46.5 → behind G: loses 2 places, 6.5 s clear.
    expect(rows[4].lost).toBe(2);
    // G: 61 → nobody with a gap behind, no places lost → free stop.
    expect(rows[6].air).toBe("free");
    expect(rows[6].lost).toBe(0);
    // A lapped car has no gap: no projection.
    expect(rows[7].rejoin).toBeNull();
    expect(rows[7].air).toBeNull();
  });

  it("leaves out retired cars and is empty without a field", () => {
    const withOut = cars.map((c) => (c.number === "B" ? { ...c, out: true } : c));
    expect(strategyRows(field(withOut), board(gaps), 21).map((r) => r.car.number)).not.toContain("B");
    expect(strategyRows(null, board(gaps), 21)).toEqual([]);
  });
});

describe("airOf", () => {
  const r = (position: number, margin: number | null) => ({
    position,
    ahead: margin === null ? null : { number: "X", tla: "X", colour: "", margin },
    behind: null,
  });
  it("calls it traffic under 1.0 s, close under 2.0 s, else clear; no places lost is a free stop", () => {
    expect(airOf(r(5, 0.9), 3)).toBe("traffic");
    expect(airOf(r(5, 1.0), 3)).toBe("close");
    expect(airOf(r(5, 2.0), 3)).toBe("clear");
    expect(airOf(r(3, 0.2), 3)).toBe("free");
  });
});

describe("stripCars", () => {
  it("puts cars that would touch in the next lane and lapped cars at the end", () => {
    const s = stripCars(field(cars), board(gaps), 4);
    expect(s.map((c) => [c.car.number, c.lane])).toEqual([
      ["A", 0],
      ["B", 1],
      ["C", 0],
      ["D", 0],
      ["E", 0],
      ["F", 0],
      ["G", 0],
      ["H", 0],
    ]);
    expect(s.at(-1)?.gap).toBeNull();
  });
  it("reuses the emptiest lane when all lanes are full", () => {
    const close = [car("A", 1), car("B", 2), car("C", 3), car("D", 4)];
    const s = stripCars(field(close), board([["A", 0], ["B", 0.5], ["C", 1], ["D", 1.5]]), 4, 3);
    expect(s.map((c) => c.lane)).toEqual([0, 1, 2, 0]);
  });
});

describe("slotFor", () => {
  const f = field(cars);
  const b = board(gaps);
  it("says how much is missing when he rejoins behind the slot", () => {
    // A rejoins at 21; slot between C (+10) and D (+20): needs 21 - 20 + 0.5 = 1.5 s.
    const s = slotFor(f, b, "A", 21, 15, 14);
    expect(s).toMatchObject({ kind: "short", need: 1.5, maxLoss: 19.5, underVsc: true, between: 10 });
    expect(s?.front.number).toBe("C");
    expect(s?.back.number).toBe("D");
    // Between B (+3) and C (+10): needs 11.5 s, a loss of 9.5 s is less than a VSC stop (14 s).
    expect(slotFor(f, b, "A", 21, 5, 14)).toMatchObject({ kind: "short", need: 11.5, underVsc: false });
    // Without a VSC value it says nothing about a VSC.
    expect(slotFor(f, b, "A", 21, 5)).toMatchObject({ kind: "short", underVsc: null });
  });
  it("says it fits, and how close, when he rejoins in the slot", () => {
    expect(slotFor(f, b, "A", 21, 22)).toMatchObject({ kind: "fits", behindFront: 1, aheadOfBack: 4.5 });
  });
  it("gives the time to spare when he already rejoins ahead of both", () => {
    expect(slotFor(f, b, "A", 21, 35)).toMatchObject({ kind: "ahead", spare: 19 });
  });
  it("ignores his own car and has no answer without a car on both sides", () => {
    // Around his own place the neighbours are the other cars.
    expect(slotFor(f, b, "C", 21, 10)?.front.number).toBe("B");
    expect(slotFor(f, b, "A", 21, 50)).toBeNull();
    expect(slotFor(f, b, "H", 21, 15)).toBeNull();
    expect(slotFor(null, b, "A", 21, 15)).toBeNull();
  });
});
