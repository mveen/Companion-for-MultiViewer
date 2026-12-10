import { describe, expect, it } from "vitest";
import { buildBoard, lapTime, marginTone, nowFor, signed, type Quali, type QualiCar } from "./quali";

function car(n: number, best: number | null, extra: Partial<QualiCar> = {}): QualiCar {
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
    bestSectors: [28, 30, 29],
    ...extra,
  };
}

/** Q2 with 16 cars, 10 through; car n has best 87 + n/10. */
function q2(changes: Record<number, Partial<QualiCar>> = {}): Quali {
  return {
    part: 2,
    through: 10,
    cars: Array.from({ length: 16 }, (_, i) => car(i + 1, 87 + (i + 1) / 10, changes[i + 1])),
  };
}

describe("nowFor", () => {
  it("names pit, out lap and stopped", () => {
    expect(nowFor(car(1, null), 88)).toEqual({ kind: "pit", noTime: true });
    expect(nowFor(car(1, 88, { phase: "outLap" }), 88)).toEqual({ kind: "outLap" });
    expect(nowFor(car(1, 88, { phase: "stopped" }), 88)).toEqual({ kind: "stopped" });
    expect(nowFor(car(1, 88, { phase: "unknown" }), 88)).toEqual({ kind: "none" });
  });

  it("a lap after the out lap is a push lap before the first sector", () => {
    expect(nowFor(car(1, 88, { phase: "lap", afterOutLap: true }), 88)).toEqual({ kind: "flying", done: 0, delta: null });
    expect(nowFor(car(1, 88, { phase: "lap" }), 88)).toEqual({ kind: "none" });
  });

  it("estimates with the best remaining sectors", () => {
    // 27.9 + 30 + 29 = 86.9 against 87.0
    const now = nowFor(car(1, 88, { phase: "lap", sectors: [27.9, null] }), 87);
    expect(now.kind).toBe("flying");
    if (now.kind === "flying") {
      expect(now.done).toBe(1);
      expect(now.delta).toBeCloseTo(-0.1, 6);
    }
    const two = nowFor(car(1, 88, { phase: "lap", sectors: [28.1, 30.2] }), 87);
    if (two.kind !== "flying") throw new Error(two.kind);
    expect(two.delta).toBeCloseTo(0.3, 6);
  });

  it("a slow sector means a cool-down lap", () => {
    expect(nowFor(car(1, 88, { phase: "lap", sectors: [33, null] }), 87)).toEqual({ kind: "slow" });
  });

  it("without best sectors or reference there is no number", () => {
    expect(nowFor(car(1, 88, { phase: "lap", sectors: [28, null], bestSectors: [28, null, 29] }), 87)).toEqual({ kind: "flying", done: 1, delta: null });
    expect(nowFor(car(1, 88, { phase: "lap", sectors: [28, null] }), null)).toEqual({ kind: "flying", done: 1, delta: null });
  });
});

describe("buildBoard", () => {
  it("shows the cars around the line with margins to the car on the line", () => {
    const b = buildBoard(q2(), 4);
    expect(b.rows.map((r) => r.car.number)).toEqual(["7", "8", "9", "10", "11", "12", "13", "14"]);
    expect(b.lineAfter).toBe(4);
    expect(b.reference).toBeCloseTo(88, 6);
    expect(b.rows[0].margin).toBeCloseTo(0.3, 6);
    expect(b.rows[3].margin).toBeCloseTo(0, 6);
    expect(b.rows[4].margin).toBeCloseTo(-0.1, 6);
    expect(b.rows.every((r) => r.skipped === 0)).toBe(true);
  });

  it("adds a car further down on a push lap and marks it as a threat", () => {
    const b = buildBoard(q2({ 16: { phase: "lap", sectors: [27.5, null] } }), 2);
    expect(b.rows.map((r) => r.car.number)).toEqual(["9", "10", "11", "12", "16"]);
    const last = b.rows[4];
    expect(last.skipped).toBe(3);
    // 27.5 + 30 + 29 = 86.5 < 88
    expect(last.threat).toBe(true);
    expect(b.rows[1].threat).toBe(false);
  });

  it("a car above the line on a push lap is no threat", () => {
    const b = buildBoard(q2({ 9: { phase: "lap", sectors: [27.5, null] } }), 4);
    expect(b.rows.find((r) => r.car.number === "9")?.threat).toBe(false);
  });

  it("lists only cars with a time: the board fills up as times come in", () => {
    const withTimes = (n: number) => {
      const quali = q2();
      quali.cars = quali.cars.map((c, i) => (i >= n ? { ...c, best: null, phase: "outLap" as const } : c));
      return buildBoard(quali, 4);
    };
    // Nobody at P7 or below has a time: empty, and it says from which car on.
    const empty = withTimes(5);
    expect(empty.rows).toHaveLength(0);
    expect(empty.firstShown).toBe(7);
    expect(empty.lineAfter).toBeNull();
    // Eight times: P7 and P8, no reference yet, the line at the bottom.
    const some = withTimes(8);
    expect(some.rows.map((r) => r.car.number)).toEqual(["7", "8"]);
    expect(some.reference).toBeNull();
    expect(some.rows.every((r) => r.margin === null)).toBe(true);
    expect(some.lineAfter).toBe(2);
    // Ten times: a car sits on the line, still nobody below it.
    const ten = withTimes(10);
    expect(ten.reference).toBeCloseTo(88, 6);
    expect(ten.lineAfter).toBe(4);
    expect(ten.knockout).toBe(true);
  });

  it("a car without a time on a push lap is not listed", () => {
    const quali = q2({ 16: { best: null, phase: "lap", afterOutLap: true } });
    expect(buildBoard(quali, 2).rows.map((r) => r.car.number)).toEqual(["9", "10", "11", "12"]);
  });

  it("Q3 lists everyone against pole, without a line", () => {
    const quali: Quali = { part: 3, through: null, cars: [car(1, 86), car(2, 86.3), car(3, null, { phase: "lap", sectors: [27, null] })] };
    const pushing = buildBoard({ ...quali, cars: [car(1, 86), car(2, 86.3, { phase: "lap", sectors: [27, null] })] }, 4);
    // 27 + 30 + 29 = 86 is not under 86.
    expect(pushing.rows[1].threat).toBe(false);
    const b = buildBoard(quali, 4);
    expect(b.lineAfter).toBeNull();
    expect(b.knockout).toBe(false);
    // The car without a time is left out.
    expect(b.rows.map((r) => r.margin)).toEqual([0, expect.closeTo(0.3, 6)]);
  });

  it("fewer cars than places through: no line", () => {
    const b = buildBoard({ part: 1, through: 16, cars: [car(1, 90), car(2, 91)] }, 4);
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
