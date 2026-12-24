import { describe, expect, it } from "vitest";
import type { PitBoard } from "./pits";
import type { Car, Field } from "./race";
import { freeStops, ladder, neutralLoss, neutralPhase } from "./safetyCar";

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
const field = (cars: Car[]): Field => ({ race: true, lap: 34, totalLaps: 57, cars });
const board = (gaps: [string, number | null][]): PitBoard => ({
  stops: [],
  duels: [],
  loss: { seconds: null, stops: 0 },
  leaderGaps: gaps.map(([number, gap]) => ({ number, gap })),
  penalties: [],
  now: null,
});

// The field from the sketch: lap 34, a stop costs 12.0 s under the Safety Car.
const gaps: [string, number | null][] = [
  ["1", 0], ["4", 3.1], ["16", 15.8], ["81", 16.9], ["63", 29.4], ["44", 30.2], ["12", 44.8], ["23", 46.0], ["6", 47.1], ["55", null],
];
const cars = gaps.map(([n], i) => car(n, i + 1));

describe("neutralPhase", () => {
  it("shows under the Safety Car until it comes in this lap, and under the VSC until it ends", () => {
    const s = (track: string, safetyCarEnding = false) => ({ track, trackMessage: "", session: "Started", safetyCarEnding }) as never;
    expect(neutralPhase(s("safetyCar"))).toBe("safetyCar");
    expect(neutralPhase(s("safetyCar", true))).toBeNull();
    expect(neutralPhase(s("virtualSafetyCar"))).toBe("virtualSafetyCar");
    expect(neutralPhase(s("virtualSafetyCarEnding"))).toBeNull();
    expect(neutralPhase(s("red"))).toBeNull();
    expect(neutralPhase(s("allClear"))).toBeNull();
    expect(neutralPhase(null)).toBeNull();
  });
});

describe("neutralLoss", () => {
  it("takes the share for the phase", () => {
    const shares = { scLossShare: 55, vscLossShare: 65 };
    expect(neutralLoss(20, "safetyCar", shares)).toBe(11);
    expect(neutralLoss(20, "virtualSafetyCar", shares)).toBe(13);
    expect(neutralLoss(21.4, "safetyCar", shares)).toBeCloseTo(11.77);
  });
});

describe("freeStops", () => {
  const by = (n: string) => freeStops(field(cars), board(gaps), 12).find((s) => s.number === n)!;

  it("says who loses places and to whom", () => {
    expect(by("16")).toMatchObject({ verdict: "costs", rejoin: 4, ahead: { number: "81", margin: 10.9 }, behind: { number: "63", margin: 1.6 } });
    expect(by("16").passedBy.map((c) => c.number)).toEqual(["81"]);
    expect(by("12").passedBy.map((c) => c.number)).toEqual(["23", "6"]);
    expect(by("1")).toMatchObject({ verdict: "costs", rejoin: 2 });
  });

  it("has nobody ahead when he keeps the lead", () => {
    const [leader] = freeStops(field(cars.slice(0, 1)), board(gaps.slice(0, 1)), 12);
    expect(leader).toMatchObject({ verdict: "free", rejoin: 1, ahead: null, behind: null });
  });

  it("marks a free stop, and a tight one with less than 1.5 s to spare", () => {
    expect(by("44")).toMatchObject({ verdict: "free", rejoin: 6, behind: { number: "12", margin: 2.6 } });
    expect(by("4")).toMatchObject({ verdict: "tight", rejoin: 2, behind: { number: "16", margin: 0.7 } });
  });

  it("keeps race order, leaves out retired cars and knows cars in the pits or without a gap", () => {
    const list = freeStops(field(cars.map((c) => (c.number === "23" ? { ...c, out: true } : c.number === "63" ? { ...c, inPit: true } : c))), board(gaps), 12);
    expect(list.map((s) => s.number)).toEqual(["1", "4", "16", "81", "63", "44", "12", "6", "55"]);
    expect(list.find((s) => s.number === "63")?.verdict).toBe("inPit");
    expect(list.find((s) => s.number === "55")?.verdict).toBe("unknown");
    // With ALB out, only HAD gets past ANT.
    expect(list.find((s) => s.number === "12")?.passedBy.map((c) => c.number)).toEqual(["6"]);
    // The last car with a gap has nobody behind him: free.
    expect(list.find((s) => s.number === "6")).toMatchObject({ verdict: "free", behind: null });
  });

  it("leaves out a car that stands still on track", () => {
    const list = freeStops(field(cars.map((c) => (c.number === "81" ? { ...c, stopped: true } : c))), board(gaps), 12);
    expect(list.some((s) => s.number === "81")).toBe(false);
    expect(list.find((s) => s.number === "16")).toMatchObject({ verdict: "free", passedBy: [], ahead: { number: "4" } });
  });

  it("gives nothing without data", () => {
    expect(freeStops(null, board(gaps), 12)).toEqual([]);
  });
});

describe("ladder", () => {
  it("puts him, the zone and the cars around him on a bar from 0 to 1", () => {
    const l = ladder(field(cars), board(gaps), "16", 12)!;
    // From 4 s ahead of him to 6 s after the zone: 22 s.
    expect(l.zone.from).toBeCloseTo(4 / 22);
    expect(l.zone.to).toBeCloseTo(16 / 22);
    expect(l.cars.map((c) => c.number)).toEqual(["16", "81", "63", "44"]);
    expect(l.cars[0].me).toBe(true);
    expect(l.stop.verdict).toBe("costs");
  });

  it("gives nothing for a car that stands still on track", () => {
    const stopped = cars.map((c) => (c.number === "16" ? { ...c, stopped: true } : c));
    expect(ladder(field(stopped), board(gaps), "16", 12)).toBeNull();
  });

  it("gives nothing for a car in the pits, without a gap or unknown", () => {
    const inPit = cars.map((c) => (c.number === "16" ? { ...c, inPit: true } : c));
    expect(ladder(field(inPit), board(gaps), "16", 12)).toBeNull();
    expect(ladder(field(cars), board(gaps), "55", 12)).toBeNull();
    expect(ladder(field(cars), board(gaps), "99", 12)).toBeNull();
  });
});
