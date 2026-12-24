import { describe, expect, it } from "vitest";
import { translate } from "./i18n/core";
import type { MessageKey, Params } from "./i18n/core";
import {
  NO_AWAY,
  autoCloseSeconds,
  isRecent,
  missedRows,
  momentText,
  normalizeAway,
  placeChanges,
  rowSegments,
  rowText,
  summarise,
  summaryLine,
  titleLine,
  type AwayStatus,
} from "./missed";
import type { PitStop } from "./pits";
import type { Moment } from "./race";

const t = (key: MessageKey, params?: Params) => translate("en", key, params);
const MIN = 60_000;

const place = (number: string, position: number, out = false) => ({ number, tla: `T${number}`, colour: "#fff", position, out });

const back: AwayStatus = {
  ...NO_AWAY,
  state: "back",
  since: 10 * MIN,
  sinceLap: 31,
  until: 22 * MIN,
  untilLap: 38,
  markedAt: 1,
  backAt: 2,
  before: [place("1", 1), place("4", 2), place("16", 3), place("44", 4), place("18", 5)],
  after: [place("4", 1), place("44", 2), place("1", 3), place("16", 4), place("18", 5, true)],
};

const moment = (id: string, at: number, tag: Moment["tag"], text = "", extra: Partial<Moment> = {}): Moment => ({
  id,
  at,
  lap: 33,
  tag,
  text,
  detected: false,
  drivers: [],
  ...extra,
});

const stop = (id: string, at: number | null, lap: number, extra: Partial<PitStop> = {}): PitStop => ({
  id,
  number: "1",
  tla: "T1",
  name: "One",
  colour: "#ff0000",
  lap,
  at,
  pitLane: 21.4,
  official: true,
  stationary: null,
  compoundBefore: "HARD",
  ageBefore: 20,
  compoundAfter: "MEDIUM",
  newAfter: true,
  positionBefore: 1,
  positionAfter: 3,
  neutralised: false,
  stage: "done",
  loss: null,
  pitLaneStart: false,
  penalty: null,
  gapBefore: null,
  ...extra,
});

describe("missed", () => {
  it("reads whatever the core sends without breaking", () => {
    expect(normalizeAway(null)).toEqual(NO_AWAY);
    expect(normalizeAway({ state: "weird" }).state).toBe("off");
    const s = normalizeAway({ state: "back", since: 5, before: [{ number: "1", position: 2 }, { bad: true }] });
    expect(s.state).toBe("back");
    expect(s.since).toBe(5);
    expect(s.before).toEqual([{ number: "1", tla: "", colour: "", position: 2, out: false }]);
  });

  it("lists only what happened while away, oldest first, with pit stops", () => {
    const moments = [
      moment("before", 9 * MIN, "penalty"),
      moment("pass", 12 * MIN, "overtake", "", { drivers: [{ number: "44", tla: "T44", colour: "#0f0" }, { number: "16", tla: "T16", colour: "#f00" }], position: 3 }),
      moment("pen", 15 * MIN, "penalty", "5 SECOND TIME PENALTY FOR CAR 30 (LAW) - CAUSING A COLLISION"),
      moment("after", 23 * MIN, "flag"),
    ];
    const stops = [stop("a", 13 * MIN, 33), stop("b", null, 36, { number: "4" }), stop("c", null, 30), stop("d", 14 * MIN, 34, { pitLaneStart: true })];
    const rows = missedRows(back, moments, stops);
    // Stop b has no clock time: lap 36 of 31-38 puts it after the penalty.
    expect(rows.map((r) => r.id)).toEqual(["pass", "pit|a", "pen", "pit|b"]);
  });

  it("uses the moments kept when you came back, so rewinding does not hide them", () => {
    const kept = { ...back, moments: [moment("kept", 12 * MIN, "flag", "YELLOW IN TRACK SECTOR 7")], stops: [stop("a", 13 * MIN, 33)] };
    expect(missedRows(kept).map((r) => r.id)).toEqual(["kept", "pit|a"]);
    expect(normalizeAway(JSON.parse(JSON.stringify(kept))).moments).toHaveLength(1);
  });

  it("shows nothing while still away", () => {
    expect(missedRows({ ...back, state: "away", until: null }, [moment("x", 12 * MIN, "flag")], [])).toEqual([]);
  });

  it("works out who gained and who lost places", () => {
    const rows = missedRows(back, [], [stop("a", 13 * MIN, 33)]);
    const { gained, lost } = placeChanges(back, rows);
    expect(gained.map((c) => [c.tla, c.from, c.to, c.delta])).toEqual([
      ["T44", 4, 2, 2],
      ["T4", 2, 1, 1],
    ]);
    expect(lost.map((c) => [c.tla, c.from, c.to, c.delta, c.pitted])).toEqual([
      ["T1", 1, 3, -2, true],
      ["T16", 3, 4, -1, false],
      ["T18", 5, null, null, false],
    ]);
  });

  it("sums it up in one line", () => {
    const moments = [
      moment("p1", 11 * MIN, "overtake"),
      moment("p2", 12 * MIN, "overtake"),
      moment("pen", 13 * MIN, "penalty"),
      moment("vsc", 14 * MIN, "safetyCar", "VIRTUAL SAFETY CAR DEPLOYED"),
      moment("red", 15 * MIN, "flag", "RED FLAG"),
    ];
    const rows = missedRows(back, moments, [stop("a", 13 * MIN, 33)]);
    const sum = summarise(back, rows);
    expect(sum).toEqual({ minutes: 12, overtakes: 2, stops: 1, penalties: 1, safetyCar: true, redFlag: true, stopped: 0, total: 6 });
    const { gained } = placeChanges(back, rows);
    expect(summaryLine(sum, gained, t)).toBe("2 overtakes · 1 stop · 1 penalty · red flag · Safety Car · biggest gain T44 ▲2");
    expect(titleLine(back, sum, t)).toBe("Away 12 min · lap 31 → 38");
    expect(titleLine({ ...back, sinceLap: null }, sum, t)).toBe("Away 12 min");
    const quiet = summarise(back, []);
    expect(summaryLine(quiet, [], t)).toBe("nothing happened");
    const flags = missedRows(back, [moment("y1", 11 * MIN, "flag", "YELLOW IN TRACK SECTOR 7"), moment("y2", 12 * MIN, "other", "DRS ENABLED")], []);
    expect(summaryLine(summarise(back, flags), [], t)).toBe("2 race control messages");
  });

  it("writes overtakes and stops in words, names in team colour", () => {
    const pass = missedRows(back, [moment("pass", 12 * MIN, "overtake", "", { drivers: [{ number: "44", tla: "HAM", colour: "#0f0" }, { number: "16", tla: "LEC", colour: "#f00" }], position: 6 })], [])[0];
    expect(rowText(pass, t)).toBe("HAM passes LEC for P6");
    expect(rowSegments(pass, t)).toEqual([
      { text: "HAM", colour: "#0f0" },
      { text: " passes " },
      { text: "LEC", colour: "#f00" },
      { text: " for P6" },
    ]);
    const pit = missedRows(back, [], [stop("a", 13 * MIN, 33, { tla: "RUS", official: false })])[0];
    expect(rowText(pit, t)).toBe("RUS pits · ~21.4 s · P1 → P3");
    const unknown = missedRows(back, [], [stop("a", 13 * MIN, 33, { tla: "RUS", pitLane: null })])[0];
    expect(rowText(unknown, t)).toBe("RUS pits");
    const pen = missedRows(back, [moment("pen", 15 * MIN, "penalty", "5 SECOND TIME PENALTY FOR CAR 30 (LAW) - CAUSING A COLLISION")], [])[0];
    expect(rowText(pen, t)).toBe("5 SECOND TIME PENALTY FOR CAR 30 (LAW) – CAUSING A COLLISION");
  });

  it("closes by itself sooner when less happened", () => {
    expect([0, 1, 4, 5, 30].map(autoCloseSeconds)).toEqual([3, 5, 5, 10, 10]);
  });

  it("knows whether something just happened", () => {
    expect(isRecent(1_000, 20_000, 30)).toBe(true);
    expect(isRecent(1_000, 40_000, 30)).toBe(false);
    expect(isRecent(null, 40_000, 30)).toBe(false);
    expect(isRecent(50_000, 40_000, 30)).toBe(false);
  });
});

describe("momentText", () => {
  it("only says 'stopped on track' for a car that stopped", () => {
    const stop = moment("s", 1, "stop", "Max Verstappen", { detected: true });
    expect(momentText(stop, t)).toBe("Max Verstappen stopped on track");
    const pass = moment("p", 1, "overtake", "BOR passes VER for P9", {
      detected: true,
      position: 9,
      drivers: [{ number: "5", tla: "BOR", colour: "#f00" }, { number: "3", tla: "VER", colour: "#00f" }],
    });
    expect(momentText(pass, t)).toBe("BOR passes VER for P9");
  });
});
