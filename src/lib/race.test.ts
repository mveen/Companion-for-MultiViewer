import { describe, expect, it } from "vitest";
import { closingRate, filterMoments, findBattles, isNeutralised, isUnderway, messagesFor, openPenalties, type Car, type Field, type Moment } from "./race";
import { DEFAULT_SETTINGS } from "./settings";

const rules = DEFAULT_SETTINGS.battle;

/** A car whose gap to `ahead` was `gaps` at the end of the last laps up to lap 20. */
function car(number: string, position: number, gaps: number[] = [], ahead = "", extra: Partial<Car> = {}): Car {
  return {
    number, tla: `D${number}`, name: `Driver ${number}`, team: "", colour: "", position,
    gap: gaps.length ? gaps[gaps.length - 1] : null, laps: 20, inPit: false, out: false, compound: "HARD", tyreAge: 5,
    history: gaps.map((gap, i) => ({ lap: 21 - gaps.length + i, gap, ahead, disturbed: false, time: null, compound: "" })),
    gapToLeader: null,
    stopped: false,
    lastLap: null,
    sectors: [],
    ...extra,
  };
}
const field = (cars: Car[], extra: Partial<Field> = {}): Field => ({ race: true, lap: 20, totalLaps: 50, cars, ...extra });
const leader = car("1", 1);

describe("isNeutralised", () => {
  it("is true whenever overtaking is not allowed", () => {
    for (const t of ["safetyCar", "virtualSafetyCar", "virtualSafetyCarEnding", "red"] as const) expect(isNeutralised(t)).toBe(true);
    for (const t of ["allClear", "yellow", "unknown", undefined] as const) expect(isNeutralised(t)).toBe(false);
  });
});

describe("closingRate", () => {
  it("averages the last three clean laps", () => {
    const c = car("2", 2, [4.0, 3.5, 3.0, 2.7, 2.4], "1");
    const r = closingRate(c, "1", 2)!;
    expect(r.rate).toBeCloseTo((0.5 + 0.3 + 0.3) / 3);
    expect(r.closing).toBe(3);
  });

  it("says nothing during the first clean laps after a restart or pit stop", () => {
    const c = car("2", 2, [3.0, 2.5, 2.0, 1.5], "1");
    c.history[1].disturbed = true;
    expect(closingRate(c, "1", 2)).toBeNull();
  });

  it("only compares laps behind the same car, one lap apart", () => {
    const other = car("2", 2, [3.0, 2.5, 2.0], "9");
    expect(closingRate(other, "1", 2)).toBeNull();
    const holes = car("2", 2, [3.0, 2.5, 2.0], "1");
    holes.history[0].lap = 10;
    expect(closingRate(holes, "1", 2)).toBeNull();
  });
});

describe("findBattles", () => {
  const battles = (f: Field, running?: Set<string>, neutral = false) => findBattles(f, rules, neutral, running).battles;

  it("shows a fight within one second", () => {
    const [b] = battles(field([leader, car("2", 2, [0.9], "1")]));
    expect([b.position, b.inLaps, b.cars.map((c) => c.number)]).toEqual([1, 0, ["1", "2"]]);
  });

  it("predicts a car that closes fast enough", () => {
    const [b] = battles(field([leader, car("2", 2, [2.9, 2.5, 2.1], "1")]));
    expect(b.inLaps).toBe(3);
    expect(b.rate).toBeCloseTo(0.4);
  });

  it.each([
    ["too slow (0.1 s per lap)", [2.2, 2.1, 2.0]],
    ["too far", [4.4, 3.9, 3.4]],
    ["pulling away", [1.4, 1.6, 1.8]],
  ])("does not show a car that is %s", (_name, gaps) => {
    expect(battles(field([leader, car("2", 2, gaps, "1")]))).toEqual([]);
  });

  it("does not predict beyond the finish, in the first laps or without a lap count", () => {
    const chasing = car("2", 2, [2.9, 2.5, 2.1], "1");
    expect(battles(field([leader, chasing], { totalLaps: 22 }))).toEqual([]);
    expect(battles(field([leader, chasing], { lap: 2 }))).toEqual([]);
    expect(battles(field([leader, chasing], { lap: null }))).toEqual([]);
  });

  it("shows nothing behind the Safety Car, outside a race or for cars in the pits", () => {
    const close = [leader, car("2", 2, [0.5], "1")];
    expect(battles(field(close), undefined, true)).toEqual([]);
    expect(battles(field(close, { race: false }))).toEqual([]);
    expect(battles(field([leader, car("2", 2, [0.5], "1", { inPit: true })]))).toEqual([]);
    expect(battles(field([leader, car("2", 2, [0.5], "1", { laps: 18 })]))).toEqual([]);
  });

  it("keeps a running battle until the gap is above 1.5 s", () => {
    const first = findBattles(field([leader, car("2", 2, [0.9], "1")]), rules, false);
    const wider = field([leader, car("2", 2, [1.4], "1")]);
    expect(battles(wider, first.running)).toHaveLength(1);
    expect(battles(wider)).toHaveLength(0);
    expect(battles(field([leader, car("2", 2, [1.6], "1")]), first.running)).toHaveLength(0);
  });

  it("makes one row of a train and puts fights before predictions", () => {
    const cars = [
      leader,
      car("2", 2, [2.9, 2.5, 2.1], "1"),
      car("3", 3, [5], "2"),
      car("4", 4, [0.8], "3"),
      car("5", 5, [0.6], "4"),
    ];
    const list = battles(field(cars));
    expect(list.map((b) => b.cars.map((c) => c.number))).toEqual([["3", "4", "5"], ["1", "2"]]);
  });

  it("shows at most the configured number of rows", () => {
    const cars = [leader, ...[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14].map((n) => car(String(n), n, [n % 2 ? 5 : 0.5], String(n - 1)))];
    expect(battles(field(cars))).toHaveLength(5);
  });
});

const moment = (at: number, tag: Moment["tag"], text: string, number = "43"): Moment => ({
  id: String(at), at, lap: 1, tag, text, detected: false, drivers: [{ number, tla: "COL", colour: "#000000" }],
});

describe("moments", () => {
  const list = [
    moment(1, "penalty", "5 SECOND TIME PENALTY FOR CAR 43 (COL)"),
    moment(2, "penalty", "DRIVE THROUGH PENALTY FOR CAR 43 (COL)"),
    moment(3, "served", "PENALTY SERVED - 5 SECOND TIME PENALTY FOR CAR 43 (COL)"),
    moment(4, "flag", "RED FLAG", "5"),
  ];

  it("keeps only the penalties that are not served", () => {
    expect(openPenalties(list, "43")).toEqual([{ kind: "driveThrough" }]);
    expect(openPenalties(list, "5")).toEqual([]);
  });

  it("filters, newest first", () => {
    expect(filterMoments(list, "all", []).map((m) => m.at)).toEqual([4, 3, 2, 1]);
    expect(filterMoments(list, "incidents", []).map((m) => m.at)).toEqual([4]);
    expect(filterMoments(list, "penalties", []).map((m) => m.at)).toEqual([3, 2, 1]);
    expect(filterMoments(list, "mine", ["5"]).map((m) => m.at)).toEqual([4]);
  });
});

describe("messages about one car (My driver)", () => {
  const m = (at: number, tag: Moment["tag"], number = "3"): Moment => ({
    id: String(at),
    at,
    lap: 1,
    tag,
    text: "",
    detected: tag === "overtake" || tag === "stop",
    drivers: [{ number, tla: "VER", colour: "#fff" }],
  });

  it("leaves out overtakes, so they do not push real messages away", () => {
    const list = [m(1, "penalty"), m(2, "stop"), m(3, "check", "44"), m(4, "overtake"), m(5, "overtake"), m(6, "overtake"), m(7, "overtake")];
    expect(messagesFor(list, "3", 4).map((x) => x.at)).toEqual([2, 1]);
  });

  it("keeps the newest ones, newest first", () => {
    expect(messagesFor([1, 2, 3, 4, 5].map((at) => m(at, "check")), "3", 4).map((x) => x.at)).toEqual([5, 4, 3, 2]);
  });
});

describe("isUnderway", () => {
  it("is false on the grid, in the formation lap and when stopped", () => {
    expect(["Inactive", "Aborted"].map(isUnderway)).toEqual([false, false]);
    expect(["Started", "Finished", "", undefined].map(isUnderway)).toEqual([true, true, true, true]);
  });
});
