// Example data for the screen tests. The files in data/ are what the real core sends
// for the fake MultiViewer (renew them with `npm run screens:data`). The rest is not
// in the fake MultiViewer and is written out here, checked against the types.
import type { CrashAlert } from "../lib/coreTypes";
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

/**
 * The first lap behind the Safety Car, with the field close together: a stop costs
 * most cars a lot of places. Gaps as at Spa 2026, lap 2.
 */
const bunched: [number: string, tla: string, colour: string, gap: number][] = [
  ["12", "ANT", "#27F4D2", 0], ["16", "LEC", "#E8002D", 1.0], ["1", "VER", "#3671C6", 2.2], ["81", "PIA", "#FF8000", 2.7],
  ["44", "HAM", "#E8002D", 3.3], ["30", "LAW", "#6692FF", 4.2], ["41", "LIN", "#6692FF", 5.8], ["43", "COL", "#00A1E8", 7.0],
  ["5", "BOR", "#F50537", 7.8], ["4", "NOR", "#FF8000", 9.8], ["10", "GAS", "#00A1E8", 10.4], ["27", "HUL", "#F50537", 12.0],
  ["55", "SAI", "#1868DB", 12.9], ["14", "ALO", "#229971", 15.4], ["18", "STR", "#229971", 16.1],
];
const template = raceFile.shared.field.cars[0];
export const safetyCar: Capture = {
  ...race,
  shared: {
    ...race.shared,
    snapshot: { ...raceFile.shared.snapshot, track: "safetyCar", trackMessage: "SCDeployed" },
    field: {
      ...raceFile.shared.field,
      cars: bunched.map(([number, tla, colour, gap], i) => ({
        ...template,
        number,
        tla,
        name: tla === "HAM" ? "Lewis Hamilton" : tla,
        colour,
        position: i + 1,
        gap: i === 0 ? null : Math.round((gap - bunched[i - 1][3]) * 10) / 10,
        history: [],
        inPit: false,
        out: false,
        tyreAge: 1,
      })),
    },
    pits: {
      ...raceFile.shared.pits,
      stops: [],
      loss: { seconds: 18.5, stops: 3 },
      leaderGaps: bunched.map(([number, , , gap]) => ({ number, gap })),
      // Leclerc still has a time penalty to serve.
      penalties: [{ number: "16", seconds: 5 }],
    },
  },
};

/** A made-up round circuit with twelve sectors: 5 double yellow, 9 slippery, and the race's cars spread over it. */
const around = (part: number, radius = 5000): [number, number] => [
  Math.round(radius * 1.6 * Math.cos(part * 2 * Math.PI)),
  Math.round(radius * Math.sin(part * 2 * Math.PI)),
];
export const onCircuit: Capture = {
  ...race,
  shared: {
    ...race.shared,
    sectors: { highest: 9, total: 12, flagged: [{ sector: 5, flag: "doubleYellow" }, { sector: 9, flag: "slippery" }] },
    trackShape: {
      key: 1,
      points: Array.from({ length: 240 }, (_, i) => around(i / 240)),
      sectors: Array.from({ length: 12 }, (_, i) => around(i / 12)),
      rotation: 49,
    },
    // The first car is in the middle of sector 5, the others are at least a sector away.
    positions: {
      at: raceFile.at,
      cars: raceFile.shared.field.cars.map((c, i) => {
        const [x, y] = around(i === 0 ? 4.5 / 12 : 0.05 + i * 0.03);
        return { number: c.number, x, y };
      }),
    },
    field: { ...raceFile.shared.field, cars: raceFile.shared.field.cars.map((c) => ({ ...c, inPit: false, out: false })) },
  },
};

const crashes: CrashAlert[] = [{ id: 1, number: "43", name: "Franco Colapinto", tla: "COL", color: "#2293D1" }];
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
  fuelPerLap: 0.04,
  sessions: [
    { key: 1, name: "Practice 1", kind: "practice", state: "archive", readyMs: null, runs: 2 },
    { key: 2, name: "Practice 2", kind: "practice", state: "live", readyMs: null, runs: 2 },
  ],
  drivers: [
    { number: "1", tla: "VER", name: "Max Verstappen", team: "Red Bull Racing", colour: "3671C6", runs: [run(76.4)] },
    { number: "44", tla: "HAM", name: "Lewis Hamilton", team: "Ferrari", colour: "E8002D", runs: [run(76.7)] },
  ],
  running: [{ number: "44", compound: "MEDIUM", laps: 6, average: 76.8 }],
};
export const practised: Capture = { ...race, shared: { ...race.shared, weekend } };
