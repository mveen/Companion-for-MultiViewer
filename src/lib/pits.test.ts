import { describe, expect, it } from "vitest";
import { currentStop, defaultDuel, pitLoss, rejoin, rejoinAfterEntry, stopNotes, type Duel, type PitBoard, type PitStop } from "./pits";
import type { Car, Field } from "./race";

function stop(id: string, pitLane: number | null, extra: Partial<PitStop> = {}): PitStop {
  return {
    id,
    number: id,
    tla: `T${id}`,
    name: `DRIVER${id}`,
    colour: "",
    lap: 20,
    at: null,
    pitLane,
    official: false,
    stationary: null,
    compoundBefore: "MEDIUM",
    ageBefore: 19,
    compoundAfter: "HARD",
    newAfter: true,
    positionBefore: 3,
    positionAfter: 5,
    neutralised: false,
    stage: "done",
    loss: null,
    pitLaneStart: false,
    penalty: null,
    gapBefore: null,
    ...extra,
  };
}

function duel(id: string, status: Duel["status"]): Duel {
  const d = { number: "16", tla: "LEC", name: "LECLERC", colour: "", lap: null, compound: "" };
  return { id, attacker: { ...d, number: id, tla: "HAM" }, defender: d, gapBefore: -1.6, laps: [], status, gain: null };
}

function car(number: string, extra: Partial<Car> = {}): Car {
  return {
    number,
    tla: `T${number}`,
    name: "",
    team: "",
    colour: "",
    position: 1,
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

const board = (gaps: [string, number | null][], loss: number | null = null): PitBoard => ({
  stops: [],
  duels: [],
  loss: { seconds: loss, stops: loss === null ? 0 : 3 },
  leaderGaps: gaps.map(([number, gap]) => ({ number, gap })),
  penalties: [],
  now: null,
});

const field = (cars: Car[]): Field => ({ race: true, lap: 30, totalLaps: 58, cars });

describe("stopNotes", () => {
  it("names a served penalty, and does not call that stop slow or count it for the others", () => {
    const notes = stopNotes([stop("1", 21), stop("2", 21.2), stop("3", 21.4), stop("4", 26.3, { penalty: 5 }), stop("5", 26.3)], []);
    expect(notes.get("4")).toEqual({ kind: "penalty", seconds: 5 });
    expect(notes.get("5")).toEqual({ kind: "slow", seconds: 5 });
  });
  it("marks the fastest, a slow stop, a stop in progress and one under Safety Car", () => {
    const stops = [stop("1", 21.0), stop("2", 20.4), stop("3", 24.1), stop("4", 21.2), stop("5", null, { stage: "inLane" }), stop("6", 15.0, { neutralised: true })];
    const notes = stopNotes(stops, []);
    expect(notes.get("2")).toEqual({ kind: "fastest" });
    expect(notes.get("3")).toEqual({ kind: "slow", seconds: 3 });
    expect(notes.get("1")).toEqual({ kind: "none" });
    expect(notes.get("5")).toEqual({ kind: "inLane" });
    expect(notes.get("6")).toEqual({ kind: "neutralised" });
  });

  it("does not call a single stop the fastest", () => {
    expect(stopNotes([stop("1", 21.0)], []).get("1")).toEqual({ kind: "none" });
  });

  it("shows a decided undercut, not a running one", () => {
    const stops = [stop("44", 21.0), stop("1", 22.0)];
    expect(stopNotes(stops, [duel("44", "worked")]).get("44")).toEqual({ kind: "undercut", worked: true, other: "LEC" });
    expect(stopNotes(stops, [duel("44", "waiting")]).get("44")).toEqual({ kind: "fastest" });
  });
});

describe("pitLoss", () => {
  it("uses the measured loss when there is one, else the setting", () => {
    expect(pitLoss(board([], 22.4), 21)).toEqual({ seconds: 22.4, source: "measured" });
    expect(pitLoss(board([]), 21)).toEqual({ seconds: 21, source: "setting" });
    expect(pitLoss(null, 19.5)).toEqual({ seconds: 19.5, source: "setting" });
  });

  it("uses the circuit's usual loss from past races before the setting", () => {
    // Spa (key 7) has a short pit lane, Imola (key 6) a long one.
    const spa = pitLoss(board([]), 21, 7);
    expect(spa.source).toBe("circuit");
    expect(spa.seconds).toBeGreaterThan(15);
    expect(spa.seconds).toBeLessThan(21);
    expect(pitLoss(board([]), 21, 6).seconds).toBeGreaterThan(25);
    expect(spa.circuit?.stops).toBeGreaterThanOrEqual(10);
    // Measured in this race wins; an unknown circuit falls back to the setting.
    expect(pitLoss(board([], 22.4), 21, 7)).toMatchObject({ seconds: 22.4, source: "measured" });
    // The user's own value (from the broadcast) goes above everything.
    expect(pitLoss(board([], 22.4), 21, 7, 19.5)).toMatchObject({ seconds: 19.5, source: "own" });
    expect(pitLoss(null, 21, null, 19.5)).toEqual({ seconds: 19.5, source: "own" });
    expect(pitLoss(board([]), 21, 99999)).toEqual({ seconds: 21, source: "setting" });
  });
});

describe("rejoin", () => {
  const cars = [car("1"), car("16"), car("44"), car("81"), car("63"), car("23")];
  const gaps: [string, number | null][] = [["1", 0], ["16", 5], ["44", 7], ["81", 26], ["63", 29.5], ["23", null]];

  it("puts him between the cars around his gap plus the pit loss", () => {
    const r = rejoin(field(cars), board(gaps), "16", 21);
    expect(r?.position).toBe(3);
    expect(r?.ahead).toMatchObject({ number: "44", margin: 19 });
    expect(r?.behind).toMatchObject({ number: "81", margin: 0 });
  });

  it("knows a lapped car is behind and the last car has nobody behind", () => {
    const r = rejoin(field(cars), board(gaps), "63", 21);
    expect(r?.position).toBe(5);
    expect(r?.ahead?.number).toBe("81");
    expect(r?.behind).toBeNull();
  });

  it("leaves out retired cars and gives nothing for a car in the pits or without a gap", () => {
    const withOut = cars.map((c) => (c.number === "44" ? { ...c, out: true } : c));
    expect(rejoin(field(withOut), board(gaps), "16", 21)?.ahead?.number).toBe("1");
    const inPit = cars.map((c) => (c.number === "16" ? { ...c, inPit: true } : c));
    expect(rejoin(field(inPit), board(gaps), "16", 21)).toBeNull();
    expect(rejoin(field(cars), board(gaps), "23", 21)).toBeNull();
    expect(rejoin(field(cars), board(gaps), "", 21)).toBeNull();
    expect(rejoin(null, board(gaps), "16", 21)).toBeNull();
  });
});

describe("currentStop", () => {
  const b = (stops: PitStop[], now: number | null = null): PitBoard => ({ ...board([]), stops, now });

  it("finds the running stop of one driver, counts it and runs the clock in the pit lane", () => {
    const first = stop("a", 21, { number: "44", lap: 12 });
    const second = stop("b", null, { number: "44", lap: 30, stage: "inLane", at: 1_000_000 });
    const other = stop("c", null, { number: "16", lap: 30, stage: "inLane", at: 990_000 });
    const own = currentStop(b([first, other, second], 1_018_400), "44");
    expect(own?.stop.id).toBe("b");
    expect(own?.count).toBe(2);
    expect(own?.elapsed).toBeCloseTo(18.4);
  });

  it("keeps the out lap without a clock, and gives nothing once the stop is done", () => {
    const out = currentStop(b([stop("a", 22.6, { number: "44", stage: "outLap" })]), "44");
    expect(out?.stop.stage).toBe("outLap");
    expect(out?.elapsed).toBeNull();
    expect(currentStop(b([stop("a", 22.6, { number: "44" })]), "44")).toBeNull();
    expect(currentStop(b([]), "44")).toBeNull();
    expect(currentStop(null, "44")).toBeNull();
  });

  it("has no clock when the track time is unknown or from before the stop (rewound)", () => {
    const s = stop("a", null, { number: "44", stage: "inLane", at: 1_000_000 });
    expect(currentStop(b([s]), "44")?.elapsed).toBeNull();
    expect(currentStop(b([s], 999_000), "44")?.elapsed).toBeNull();
  });

  it("does not count a pit lane start as a stop", () => {
    const start = stop("a", null, { number: "44", lap: 1, pitLaneStart: true, stage: "outLap" });
    expect(currentStop(b([start]), "44")).toBeNull();
    const real = stop("b", null, { number: "44", lap: 20, stage: "inLane" });
    expect(currentStop(b([start, real]), "44")?.count).toBe(1);
  });
});

describe("rejoinAfterEntry", () => {
  it("adds the penalty he serves in this stop", () => {
    const f = field([car("1", { position: 1 }), car("2", { position: 2 }), car("3", { position: 3 })]);
    const b = board([["1", 0], ["2", 5], ["3", 27]]);
    expect(rejoinAfterEntry(f, b, stop("1", null, { gapBefore: 0 }), 22)?.position).toBe(2);
    expect(rejoinAfterEntry(f, b, stop("1", null, { gapBefore: 0, penalty: 10 }), 22)?.position).toBe(3);
  });
  const cars = [car("1"), car("16", { inPit: true }), car("44"), car("81"), car("63")];
  // In the pit lane his own gap already grew; the stop kept the gap from before.
  const gaps: [string, number | null][] = [["1", 0], ["16", 14], ["44", 7], ["81", 26], ["63", 29.5]];

  it("uses the gap from before pit entry plus the loss", () => {
    const r = rejoinAfterEntry(field(cars), board(gaps), stop("x", null, { number: "16", stage: "inLane", gapBefore: 5 }), 21);
    expect(r?.position).toBe(3);
    expect(r?.ahead?.tla).toBe("T44");
    expect(r?.behind?.tla).toBe("T81");
  });

  it("gives nothing without the gap from before", () => {
    expect(rejoinAfterEntry(field(cars), board(gaps), stop("x", null, { number: "16", gapBefore: null }), 21)).toBeNull();
    expect(rejoinAfterEntry(field(cars), board(gaps), stop("x", null, { number: "16" }), 21)).toBeNull();
    expect(rejoinAfterEntry(null, board(gaps), stop("x", null, { number: "16", gapBefore: 5 }), 21)).toBeNull();
  });
});

describe("defaultDuel", () => {
  it("prefers a running duel, else the newest", () => {
    expect(defaultDuel([duel("1", "waiting"), duel("2", "worked")])).toBe(0);
    expect(defaultDuel([duel("1", "failed"), duel("2", "worked")])).toBe(1);
    expect(defaultDuel([])).toBe(-1);
  });
});

describe("pit lane start", () => {
  it("is labelled and left out of fastest and slow", () => {
    // Monza: two pit lane starts with ~41 s, then three real stops.
    const stops = [
      stop("14", null, { lap: 1, pitLaneStart: true, stage: "outLap" }),
      stop("30", null, { lap: 1, pitLaneStart: true, stage: "outLap" }),
      stop("1", 22.1),
      stop("4", 21.8),
      stop("16", 22.4),
    ];
    const notes = stopNotes(stops, []);
    expect(notes.get("14")).toEqual({ kind: "pitLaneStart" });
    expect(notes.get("30")).toEqual({ kind: "pitLaneStart" });
    expect(notes.get("4")).toEqual({ kind: "fastest" });
  });

  it("alone gives no fastest stop", () => {
    const stops = [stop("14", 41.3, { lap: 1, pitLaneStart: true }), stop("30", 43.1, { lap: 1, pitLaneStart: true })];
    const notes = stopNotes(stops, []);
    expect([...notes.values()].every((n) => n.kind === "pitLaneStart")).toBe(true);
  });
});
