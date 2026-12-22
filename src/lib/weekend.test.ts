import { describe, expect, it } from "vitest";
import {
  againstPace,
  axisTime,
  bestRun,
  chartScale,
  chartSeries,
  defaultSelection,
  practicePace,
  referenceCompound,
  runRows,
  teams,
  toggle,
  toggleTeam,
  wearText,
  type DriverWeekend,
  type LongRun,
  type WeekendBoard,
} from "./weekend";

function run(compound: string, average: number, session = "Practice 2"): LongRun {
  const laps = Array.from({ length: 8 }, (_, i) => ({ lap: 10 + i, time: average + i * 0.05, corrected: average + i * 0.05, counted: i !== 3 }));
  return { session, compound, new: true, startAge: 0, laps, count: 7, average, wear: 0.05 };
}

function driver(number: string, team: string, runs: LongRun[]): DriverWeekend {
  return { number, tla: `D${number}`, name: `Driver ${number}`, team, colour: "FF8000", runs };
}

const board: WeekendBoard = {
  current: 3,
  currentKind: "race",
  fuelPerLap: 0.04,
  sessions: [],
  running: [],
  drivers: [
    driver("4", "McLaren", [run("MEDIUM", 75.34), run("SOFT", 75.1)]),
    driver("81", "McLaren", [run("HARD", 75.66)]),
    driver("63", "Mercedes", [run("MEDIUM", 75.21)]),
    driver("1", "Red Bull", [run("HARD", 75.48), run("MEDIUM", 75.9)]),
    driver("44", "Ferrari", []),
  ],
};

describe("long run rows", () => {
  it("takes each driver's best run and sorts by average", () => {
    const rows = runRows(board, "all");
    expect(rows.map((r) => r.driver.number)).toEqual(["4", "63", "1", "81"]);
    expect(rows[0].run.compound).toBe("SOFT");
    expect(rows[0].gap).toBeNull();
    expect(rows[1].gap).toBeCloseTo(0.11);
  });

  it("can show one tyre only", () => {
    expect(runRows(board, "MEDIUM").map((r) => r.driver.number)).toEqual(["63", "4", "1"]);
    expect(bestRun(board.drivers[1], "SOFT")).toBeNull();
    expect(runRows(null, "all")).toEqual([]);
  });
});

describe("practice pace", () => {
  it("compares on the tyre most drivers ran, the harder one on a tie", () => {
    expect(referenceCompound(board)).toBe("MEDIUM");
    const tie: WeekendBoard = { ...board, drivers: [driver("1", "A", [run("HARD", 75)]), driver("2", "B", [run("MEDIUM", 75)])] };
    expect(referenceCompound(tie)).toBe("HARD");
    expect(referenceCompound(null)).toBeNull();
  });

  it("gives a rank on that tyre, or the best run without a rank", () => {
    expect(practicePace(board, "1")).toMatchObject({ rank: 3, of: 3, compound: "MEDIUM" });
    const piastri = practicePace(board, "81");
    expect(piastri?.rank).toBeNull();
    expect(piastri?.run?.compound).toBe("HARD");
    expect(practicePace(board, "44")).toBeNull();
    expect(practicePace(board, "99")).toBeNull();
  });

  it("says how many places a driver is ahead of his practice pace", () => {
    expect(againstPace(6, 8)).toBe(-2);
    expect(againstPace(3, 2)).toBe(1);
    expect(againstPace(null, 2)).toBeNull();
    expect(againstPace(3, 0)).toBeNull();
  });
});

describe("chart", () => {
  it("draws one line per chosen driver from lap 1 of the run", () => {
    const s = chartSeries(board, ["1", "63", "44"], "all");
    expect(s.map((x) => x.number)).toEqual(["1", "63"]);
    expect(s[0].run.compound).toBe("HARD");
    expect(s[0].points[0]).toMatchObject({ x: 1, lap: 10 });
    expect(s[0].colour).toBe("#FF8000");
  });

  it("scales over counted laps, at least a second high", () => {
    const sc = chartScale(chartSeries(board, ["63"], "all"))!;
    expect(sc.maxY - sc.minY).toBeGreaterThanOrEqual(1 - 1e-9);
    expect(sc.minY).toBeLessThanOrEqual(75.21);
    expect(sc.maxY).toBeGreaterThanOrEqual(75.21 + 7 * 0.05);
    expect(sc.maxX).toBe(8);
    expect(sc.ticksY.length).toBeGreaterThan(1);
    expect(chartScale([])).toBeNull();
  });

  it("starts with my drivers, else the fastest three, and keeps at most six", () => {
    const rows = runRows(board, "all");
    expect(defaultSelection(rows, ["44", "81", ""])).toEqual(["81", "4", "63"]);
    expect(defaultSelection(rows, [])).toEqual(["4", "63", "1"]);
    expect(toggle(["1", "2", "3", "4", "5", "6"], "7")).toEqual(["2", "3", "4", "5", "6", "7"]);
    expect(toggle(["1", "2"], "1")).toEqual(["2"]);
  });

  it("offers teams with two drivers on a run", () => {
    expect(teams(board)).toEqual([{ team: "McLaren", colour: "FF8000", numbers: ["4", "81"] }]);
  });

  it("adds up to three teams and takes one out again", () => {
    let s = toggleTeam(["16"], ["4", "81"]);
    expect(s).toEqual(["16", "4", "81"]);
    s = toggleTeam(s, ["1", "22"]);
    s = toggleTeam(s, ["63", "12"]);
    expect(s).toEqual(["4", "81", "1", "22", "63", "12"]);
    expect(toggleTeam(s, ["1", "22"])).toEqual(["4", "81", "63", "12"]);
    expect(toggleTeam(["4"], ["4", "81"])).toEqual(["4", "81"]);
  });

  it("dashes the second driver of a team in the chart", () => {
    const s = chartSeries(board, ["81", "63", "4"], "all");
    expect(s.map((x) => [x.number, x.dashed])).toEqual([["81", false], ["63", false], ["4", true]]);
  });
});

describe("texts", () => {
  it("formats wear and the axis", () => {
    expect(wearText(0.051)).toBe("+0.05");
    expect(wearText(-0.02)).toBe("≈0");
    expect(wearText(-0.004)).toBe("+0.00");
    expect(wearText(0.001)).toBe("+0.00");
    expect(wearText(null)).toBe("–");
    expect(axisTime(75.2)).toBe("1:15.2");
    expect(axisTime(65)).toBe("1:05.0");
  });
});
