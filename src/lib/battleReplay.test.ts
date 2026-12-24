import { describe, expect, it } from "vitest";
import { crossingsFromOpenF1, neutralLapsFromOpenF1, raceFromOpenF1, replay, summarise, type RaceLaps } from "./battleReplay";
import { DEFAULT_SETTINGS } from "./settings";

const rules = DEFAULT_SETTINGS.battle;

/** Car 1 laps in 90 s; car 2 starts `start` s behind and is `faster` s per lap quicker. */
function duel(start: number, faster: number, laps = 20): RaceLaps {
  const one: number[] = [];
  const two: number[] = [];
  for (let l = 1; l <= laps; l++) {
    one.push(l * 90);
    two.push(l * 90 + Math.max(0.5, start - faster * (l - 1)));
  }
  return { totalLaps: laps, crossings: { "1": one, "2": two }, pitLaps: {}, neutralLaps: [] };
}

describe("replay", () => {
  it("counts a prediction that comes true", () => {
    const r = replay(duel(4.2, 0.8), rules);
    expect(r.predictions.map((p) => p.outcome)).toEqual(["hit"]);
    expect(r.onsets).toBe(1);
    expect(r.announced).toBe(1);
  });

  it("counts a prediction that does not come true", () => {
    const race = duel(4, 0.5);
    // Car 2 stops closing after the prediction.
    const two = race.crossings["2"] as number[];
    for (let l = 6; l < two.length; l++) two[l] = (race.crossings["1"][l] as number) + 2.4;
    const r = replay(race, rules);
    expect(r.predictions[0].outcome).toBe("miss");
  });

  it("calls a pit stop in between interrupted", () => {
    const race = duel(4, 0.5);
    race.pitLaps["1"] = [6, 7];
    expect(replay(race, rules).predictions[0].outcome).toBe("interrupted");
  });

  it("says nothing under the Safety Car", () => {
    const race = duel(4, 0.5);
    race.neutralLaps = [...Array(20).keys()].map((i) => i + 1);
    const r = replay(race, rules);
    expect([r.predictions.length, r.laps]).toEqual([0, 0]);
  });
});

describe("OpenF1 conversion", () => {
  it("uses the start of the next lap as the end of a lap", () => {
    const c = crossingsFromOpenF1([
      { driver_number: 1, lap_number: 1, date_start: "2025-01-01T13:00:00Z", lap_duration: null },
      { driver_number: 1, lap_number: 2, date_start: "2025-01-01T13:01:40Z", lap_duration: 90 },
    ]);
    const start = Date.parse("2025-01-01T13:00:00Z") / 1000;
    expect(c["1"]).toEqual([start + 100, start + 190]);
  });

  it("finds Safety Car and VSC laps", () => {
    expect(
      neutralLapsFromOpenF1([
        { lap_number: 23, message: "SAFETY CAR DEPLOYED", flag: null },
        { lap_number: 26, message: "SAFETY CAR IN THIS LAP", flag: null },
        { lap_number: 31, message: "VIRTUAL SAFETY CAR DEPLOYED", flag: null },
        { lap_number: 32, message: "VIRTUAL SAFETY CAR ENDING", flag: null },
        { lap_number: 46, message: "VSC DEPLOYED", flag: null },
        { lap_number: 47, message: "VSC ENDING", flag: null },
      ]),
    ).toEqual([23, 24, 25, 26, 31, 32, 46, 47]);
    // Finished behind the Safety Car.
    expect(
      neutralLapsFromOpenF1([
        { lap_number: 50, message: "SAFETY CAR DEPLOYED", flag: null },
        { lap_number: 52, message: "CHEQUERED FLAG", flag: "CHEQUERED" },
      ]),
    ).toEqual([50, 51, 52]);
  });
});

describe("raceFromOpenF1 and summarise", () => {
  it("marks the pit lap, the lap after and the out lap", () => {
    const race = raceFromOpenF1(
      [{ driver_number: 4, lap_number: 1, date_start: null, lap_duration: 90, is_pit_out_lap: false }],
      [{ driver_number: 4, lap_number: 20 }],
      [],
    );
    expect(race.pitLaps["4"]).toEqual([20, 21]);
  });

  it("adds up the outcomes", () => {
    const s = summarise([replay(duel(4.2, 0.8), rules), replay(duel(4, 0.5), rules)]);
    expect([s.races, s.perRace, s.right]).toEqual([2, 1, 1]);
    expect(s.byLaps[1]?.hit ?? 0).toBeGreaterThan(0);
  });
});
