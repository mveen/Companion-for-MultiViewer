// Example data for the screen tests. The files in data/ are what the real core sends
// for the fake MultiViewer (renew them with `npm run screens:data`). The rest is not
// in the fake MultiViewer and is written out here, checked against the types.
import type { Crash } from "../lib/crash";
import type { AwayStatus } from "../lib/missed";
import type { SyncStatus } from "../lib/race";
import type { WeekendBoard } from "../lib/weekend";
import flagsFile from "./data/flags.json";
import qualiFile from "./data/quali.json";
import raceFile from "./data/race.json";

/** `at` = when the data was made; the page's clock starts there. */
export type Capture = { at: number; shared: Record<string, unknown>; raceControl: unknown[] };

// The fake MultiViewer sends no car speeds; without this the settings window warns about it.
const clean = (c: Capture): Capture => ({ ...c, shared: { ...c.shared, dataIssues: [] } });

export const race = clean(raceFile);
export const quali = clean(qualiFile);
export const flags = clean(flagsFile);

/** Companion just started and MultiViewer shows no session yet. */
export const waiting: Capture = {
  at: raceFile.at,
  raceControl: [],
  shared: {
    connection: { kind: "waitingForSession" },
    snapshot: null,
    sectors: null,
    crashes: [],
    remaining: null,
    circuit: null,
    field: null,
    moments: [],
    quali: null,
    pits: null,
    tyres: null,
    weekend: null,
    sessionType: null,
    dataIssues: [],
  },
};

export const sync: SyncStatus = {
  enabled: true,
  lead: "F1 LIVE",
  following: "F1 LIVE",
  state: "ready",
  titles: ["F1 LIVE", "VER"],
  followers: 1,
  lastSync: raceFile.at - 60_000,
  live: false,
  canReturn: false,
};

const crashes: Crash[] = [{ id: 1, number: "43", name: "Franco Colapinto", tla: "COL", color: "#2293D1" }];
export const crashed: Capture = { ...race, shared: { ...race.shared, crashes } };

const place = (number: string, tla: string, position: number) => ({ number, tla, colour: "E8002D", position, out: false });
export const cameBack: AwayStatus = {
  state: "back",
  since: raceFile.at - 80_000,
  sinceLap: 10,
  until: raceFile.at,
  untilLap: 20,
  markedAt: raceFile.at - 80_000,
  backAt: raceFile.at,
  before: [place("44", "HAM", 5), place("16", "LEC", 4)],
  after: [place("44", "HAM", 4), place("16", "LEC", 5)],
  moments: raceFile.shared.moments as AwayStatus["moments"],
  stops: raceFile.shared.pits.stops as AwayStatus["stops"],
};

const run = (average: number) => ({
  session: "Practice 2",
  compound: "MEDIUM",
  new: true,
  startAge: 1,
  laps: Array.from({ length: 8 }, (_, i) => ({ lap: i + 1, time: average + i * 0.05, corrected: average + i * 0.08, counted: i !== 3 })),
  count: 7,
  average,
  wear: 0.08,
});
const weekend: WeekendBoard = {
  current: 3,
  currentKind: "practice",
  sprint: false,
  fuelPerLap: 0.04,
  sessions: [
    { key: 1, name: "Practice 1", kind: "practice", state: "archive", readyMs: null, runs: 2 },
    { key: 2, name: "Practice 2", kind: "practice", state: "live", readyMs: null, runs: 2 },
  ],
  drivers: [
    { number: "1", tla: "VER", name: "Max Verstappen", team: "Red Bull Racing", colour: "3671C6", runs: [run(76.4)], sets: [] },
    { number: "44", tla: "HAM", name: "Lewis Hamilton", team: "Ferrari", colour: "E8002D", runs: [run(76.7)], sets: [{ compound: "SOFT", laps: 4, seenNew: true }] },
  ],
  running: [{ number: "44", compound: "MEDIUM", laps: 6, average: 76.8 }],
};
export const practised: Capture = { ...race, shared: { ...race.shared, weekend } };
