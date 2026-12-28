import { describe, expect, it } from "vitest";
import { withRest } from "./qualiTesting";
import { buildBoard, lapNow, lapTime, marginTone, nowFor, outlook, runningTime, signed, type Quali, type QualiCar } from "./quali";

function car(n: number, best: number | null, extra: Partial<QualiCar> = {}): QualiCar {
  return withRest({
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
    bestSectors: [28, 30, 29],
    sessionBest: null,
    lapMs: null, minis: [[], [], []], toBeat: [null, null, null], running: null, rest: null, finished: null,
    ...extra,
  });
}

/** Q2 with 16 cars, 10 through; car n has best 87 + n/10. */
function q2(changes: Record<number, Partial<QualiCar>> = {}): Quali {
  return {
    part: 2,
    through: 10,
    cars: Array.from({ length: 16 }, (_, i) => car(i + 1, 87 + (i + 1) / 10, changes[i + 1])),
    out: [],
    paused: false,
    practice: false,
  };
}

describe("nowFor", () => {
  it("names pit, out lap and stopped", () => {
    expect(nowFor(car(1, null))).toEqual({ kind: "pit", noTime: true });
    expect(nowFor(car(1, 88, { phase: "outLap" }))).toEqual({ kind: "outLap" });
    expect(nowFor(car(1, 88, { phase: "stopped" }))).toEqual({ kind: "stopped" });
    expect(nowFor(car(1, 88, { phase: "unknown" }))).toEqual({ kind: "none" });
  });

  it("a lap after the out lap is a push lap before the first sector", () => {
    expect(nowFor(car(1, 88, { phase: "lap", afterOutLap: true }))).toEqual({ kind: "flying", done: 0, estimate: null });
    expect(nowFor(car(1, 88, { phase: "lap" }))).toEqual({ kind: "none" });
  });

  it("adds what is still to come to the sectors done", () => {
    const now = nowFor(car(1, 88, { phase: "lap", sectors: [27.9, null] }));
    if (now.kind !== "flying") throw new Error(now.kind);
    expect(now.done).toBe(1);
    expect(now.estimate).toBeCloseTo(86.9, 6);
    const two = nowFor(car(1, 88, { phase: "lap", sectors: [28.1, 30.2] }));
    if (two.kind !== "flying") throw new Error(two.kind);
    expect(two.estimate).toBeCloseTo(87.3, 6);
  });

  it("a slow sector means a cool-down lap", () => {
    expect(nowFor(car(1, 88, { phase: "lap", sectors: [33, null] }))).toEqual({ kind: "slow" });
  });

  it("without a time for what is still to come there is no estimate", () => {
    expect(nowFor(car(1, 88, { phase: "lap", sectors: [28, null], bestSectors: [28, null, 29] }))).toEqual({ kind: "flying", done: 1, estimate: null });
  });
});

describe("buildBoard", () => {
  it("shows the cars above the line and everyone below it, with margins to the car on the line", () => {
    const b = buildBoard(q2(), 4);
    expect(b.rows.map((r) => r.car.number)).toEqual(["7", "8", "9", "10", "11", "12", "13", "14", "15", "16"]);
    expect(b.rows.some((r) => r.atRisk)).toBe(false);
    expect(b.lineAfter).toBe(4);
    expect(b.reference).toBeCloseTo(88, 6);
    expect(b.rows[0].margin).toBeCloseTo(0.3, 6);
    expect(b.rows[3].margin).toBeCloseTo(0, 6);
    expect(b.rows[4].margin).toBeCloseTo(-0.1, 6);
  });

  it("a flying lap below the line that gets through puts the car on the line at risk", () => {
    // 27.5 + 30 + 29 = 86.5: faster than everyone, P1.
    const b = buildBoard(q2({ 16: { phase: "lap", sectors: [27.5, null] } }), 2);
    expect(b.rows.map((r) => r.car.number)).toEqual(["9", "10", "11", "12", "13", "14", "15", "16"]);
    expect(b.lineAfter).toBe(2);
    const last = b.rows[7];
    expect(last.place).toBe(1);
    expect(last.threat).toBe(true);
    expect(b.rows[1].threat).toBe(false);
    // Car 10 sits on the line: car 16 would push it to P11.
    expect(b.rows.filter((r) => r.atRisk).map((r) => r.car.number)).toEqual(["10"]);
    // 28.6 + 30 + 29 = 87.6: P7, also through.
    expect(buildBoard(q2({ 16: { phase: "lap", sectors: [28.6, null], bestSectors: [28.5, 30, 29] } }), 2).rows.at(-1)?.place).toBe(7);
    // 29 + 30 + 29 = 88.0 ties P10 (88.0): the earlier time stays ahead, P11, not through, nobody at risk.
    const tie = buildBoard(q2({ 16: { phase: "lap", sectors: [29, null], bestSectors: [28.5, 30, 29] } }), 2);
    expect(tie.rows.at(-1)?.threat).toBe(false);
    expect(tie.rows.some((r) => r.atRisk)).toBe(false);
  });

  it("two cars through push the two cars above the line out", () => {
    const fast = { phase: "lap" as const, sectors: [27.5, null] as [number, null] };
    const two = buildBoard(q2({ 15: fast, 16: fast }), 4);
    expect(two.rows.filter((r) => r.atRisk).map((r) => r.car.number)).toEqual(["9", "10"]);
    // A driver at risk on a flying lap that saves them: 27.0 + 30 + 29 = 86.0 takes car 9
    // to P1, so car 8 drops to P11 and is at risk instead.
    const saved = buildBoard(q2({ 15: fast, 16: fast, 9: { phase: "lap", sectors: [27.0, null] } }), 4);
    expect(saved.rows.filter((r) => r.atRisk).map((r) => r.car.number)).toEqual(["8", "10"]);
  });

  it("a car in the window gets its expected position, and yellow only below the line", () => {
    const b = buildBoard(q2({ 12: { phase: "lap", sectors: [28.0, 30.0], bestSectors: [28, 30, 29.5] } }), 4);
    // 28 + 30 + 29.5 = 87.5: ties P5 (87.5), so P6.
    const row = b.rows.find((r) => r.car.number === "12");
    expect(row?.place).toBe(6);
    expect(row?.threat).toBe(true);
    const slow = buildBoard(q2({ 12: { phase: "lap", sectors: [29.4, null], bestSectors: [29, 30, 29.5] } }), 4);
    // 29.4 + 30 + 29.5 = 88.9: would only be P17, keeps P12.
    expect(slow.rows.find((r) => r.car.number === "12")?.place).toBe(12);
  });

  it("a car above the line on a push lap is no threat", () => {
    const b = buildBoard(q2({ 9: { phase: "lap", sectors: [27.5, null] } }), 4);
    expect(b.rows.find((r) => r.car.number === "9")?.threat).toBe(false);
  });

  it("shows nothing until the first shown position has a time, then every car without one below the line", () => {
    const withTimes = (n: number) => {
      const quali = q2();
      quali.cars = quali.cars.map((c, i) => (i >= n ? { ...c, best: null, phase: "outLap" as const } : c));
      return buildBoard(quali, 4);
    };
    // Nobody at P7 or below has a time: empty, and it says from which car on.
    const empty = withTimes(6);
    expect(empty.rows).toHaveLength(0);
    expect(empty.firstShown).toBe(7);
    expect(empty.lineAfter).toBeNull();
    // Eight times: still four above the line (P5 to P8), the line right under them,
    // all cars without a time below it.
    const some = withTimes(8);
    expect(some.rows.map((r) => r.car.number)).toEqual(["5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16"]);
    expect(some.reference).toBeNull();
    expect(some.lineAfter).toBe(4);
    expect(some.rows.slice(4).every((r) => r.car.best === null)).toBe(true);
    // Ten times: a car sits on the line, the six without a time below it.
    const ten = withTimes(10);
    expect(ten.reference).toBeCloseTo(88, 6);
    expect(ten.lineAfter).toBe(4);
    expect(ten.rows).toHaveLength(10);
    // Everyone has a time: back to four below the line.
    expect(withTimes(16).rows).toHaveLength(10);
  });

  it("cars without a time follow the timing feed, cars that stopped come last", () => {
    const quali = q2();
    quali.cars = quali.cars.map((c, i) => (i >= 12 ? { ...c, best: null, phase: i === 12 ? ("stopped" as const) : ("pit" as const) } : c));
    const b = buildBoard(quali, 4);
    expect(b.rows.map((r) => r.car.number)).toEqual(["7", "8", "9", "10", "11", "12", "14", "15", "16", "13"]);
    expect(b.rows.at(-1)?.now).toEqual({ kind: "stopped" });
    expect(b.rows.at(-1)?.margin).toBeNull();
  });

  it("a car without a time on a flying lap that gets it through is yellow", () => {
    const quali = q2();
    quali.cars = quali.cars.map((c, i) => (i >= 12 ? { ...c, best: null, phase: "pit" as const } : c));
    quali.cars[15] = { ...quali.cars[15], phase: "lap", sectors: [28.5, null], rest: 59 };
    const row = buildBoard(quali, 4).rows.find((r) => r.car.number === "16");
    // 28.5 + 30 + 29 = 87.5: P6.
    expect(row?.place).toBe(6);
    expect(row?.threat).toBe(true);
  });

  it("sees a push lap in the first mini sectors, also without an out lap before it", () => {
    const lap = (minis: QualiCar["minis"][0]) => nowFor(car(1, 88, { phase: "lap", minis: [minis, ["none"], ["none"]] })).kind;
    expect(lap(["slower", "own", "best", "none"])).toBe("flying");
    expect(lap(["slower", "own", "slower", "none"])).toBe("none");
  });

  it("gives the flying cars above the first row only when asked", () => {
    const flying = q2({ 2: { phase: "lap", sectors: [28, null] }, 3: { phase: "outLap" }, 9: { phase: "lap", sectors: [28, null] } });
    expect(buildBoard(flying, 4, true).above.map((r) => r.car.number)).toEqual(["2"]);
    expect(buildBoard(flying, 4, true).rows).toEqual(buildBoard(flying, 4).rows);
    expect(buildBoard(flying, 4).above).toEqual([]);
  });

  it("Q3 lists everyone against pole, without a line", () => {
    const quali: Quali = { part: 3, through: null, cars: [car(1, 86), car(2, 86.3), car(3, null, { phase: "lap", sectors: [27, null] })], out: [], paused: false, practice: false };
    const pushing = buildBoard({ ...quali, cars: [car(1, 86), car(2, 86.3, { phase: "lap", sectors: [27, null] })] }, 4);
    // 27 + 30 + 29 = 86 is not under 86.
    expect(pushing.rows[1].threat).toBe(false);
    const b = buildBoard(quali, 4);
    expect(b.lineAfter).toBeNull();
    expect(b.knockout).toBe(false);
    // The car without a time is listed too, without a margin; 86.0 ties pole, so P2.
    expect(b.rows.map((r) => r.margin)).toEqual([0, expect.closeTo(0.3, 6), null]);
    expect(b.rows[2].place).toBe(2);
    expect(b.rows[2].threat).toBe(false);
  });

  it("counts the flying lap of who finishes first, not of who comes later", () => {
    // Car 3: 27.0 + 30 + 29 = 86.0, car 2: 27.2 + 30 + 29 = 86.2, both under pole (86.5).
    const places = (car2: number, car3: number) =>
      buildBoard(
        {
          part: 3,
          through: null,
          cars: [
            car(1, 86.5),
            car(2, 86.8, { phase: "lap", sectors: [27.2, null], lapMs: car2 }),
            car(3, 87, { phase: "lap", sectors: [27.0, null], lapMs: car3 }),
          ],
          out: [], paused: false, practice: false,
        },
        4,
      ).rows.map((r) => r.place);
    expect(places(40_000, 50_000)).toEqual([null, 2, 1]);
    // Car 2 is on pole until car 3 is there.
    expect(places(50_000, 40_000)).toEqual([null, 1, 1]);
  });

  it("without a running clock, who has more sectors done finishes first", () => {
    const ahead = car(3, 87, { phase: "lap", sectors: [27.0, 30.0] });
    const behind = car(2, 86.8, { phase: "lap", sectors: [27.2, null] });
    const of = outlook([car(1, 86.5), behind, ahead]);
    expect([of(behind).place, of(ahead).place]).toEqual([2, 1]);
  });

  it("Q3 shows all cars right away, before anyone has a time", () => {
    const b = buildBoard({ part: 3, through: null, cars: [car(1, null), car(2, null, { phase: "lap", sectors: [27, null] })], out: [], paused: false, practice: false }, 4);
    expect(b.rows.map((r) => r.car.number)).toEqual(["1", "2"]);
    // Nobody to beat yet: no green.
    expect(b.rows.some((r) => r.threat)).toBe(false);
  });

  it("fewer cars than places through: no line", () => {
    const b = buildBoard({ part: 1, through: 16, cars: [car(1, 90), car(2, 91)], out: [], paused: false, practice: false }, 4);
    expect(b.lineAfter).toBeNull();
    expect(b.rows).toHaveLength(2);
  });
});

describe("formatting", () => {
  it("lap times", () => {
    expect(lapTime(87.702)).toBe("1:27.702");
    expect(lapTime(65.05)).toBe("1:05.050");
    expect(lapTime(59.9999)).toBe("1:00.000");
    expect(lapTime(28.1)).toBe("28.100");
  });

  it("signed numbers use a real minus and no minus zero", () => {
    expect(signed(0.212)).toBe("+0.212");
    expect(signed(-0.038)).toBe("−0.038");
    expect(signed(-0.0001)).toBe("+0.000");
    expect(signed(-0.08, 2)).toBe("−0.08");
  });

  it("margin tones", () => {
    expect(marginTone(null)).toBe("none");
    expect(marginTone(0.3)).toBe("safe");
    expect(marginTone(0.1)).toBe("close");
    expect(marginTone(0)).toBe("close");
    expect(marginTone(-0.04)).toBe("out");
  });
});

describe("running lap time", () => {
  it("shows tenths, with minutes once past a minute", () => {
    expect(runningTime(0)).toBe("0.0");
    expect(runningTime(49.23)).toBe("49.2");
    expect(runningTime(59.99)).toBe("59.9");
    expect(runningTime(62.31)).toBe("1:02.3");
    expect(runningTime(-1)).toBe("0.0");
  });

  it("runs on from what the core sent, unless paused", () => {
    expect(lapNow(49_000, 1_000, 1_300, false)).toBe(49_300);
    expect(lapNow(49_000, 1_000, 1_300, true)).toBe(49_000);
    expect(lapNow(null, 1_000, 1_300, false)).toBeNull();
    expect(lapNow(undefined, 1_000, 1_300, false)).toBeNull();
  });
});
