// Fake MultiViewer API for testing without MultiViewer.
// Usage:   node tools/mock-multiviewer.mjs                       (changes status every few seconds)
//          MODE=nosession node tools/mock-multiviewer.mjs        (MultiViewer runs, but without a session)
//          PORT=10102 node tools/mock-multiviewer.mjs
//          MODE=race node tools/mock-multiviewer.mjs             (green race with laps, gaps and penalties)
//          MODE=race WET=1 node tools/mock-multiviewer.mjs       (race that turns wet: slicks ever slower, who stops gets inters)
//          MODE=race NEUTRAL=sc node tools/mock-multiviewer.mjs  (same, with a Safety Car: out 20 s after the start,
//                                                                "SAFETY CAR IN THIS LAP" after 45 s, green after 60 s; NEUTRAL=vsc: VSC, "ending" after 45 s)
//          MODE=quali node tools/mock-multiviewer.mjs            (Q2: runs of pits, out lap, push lap, cool-down lap)
//          LIVE=1 ...                                            (players show live video)
//          REPLAY=1 MODE=race ...                                (the session is in the past: Companion asks OpenF1)
// The shape of the messages is taken from a real MultiViewer replay.
import http from "node:http";

const PORT = Number(process.env.PORT ?? 10101);
const MODE = process.env.MODE ?? "cycle";
// F1 circuit key, e.g. CIRCUIT=10 for Melbourne (rain radar window).
const CIRCUIT = Number(process.env.CIRCUIT ?? 55);

const phases = [
  { seconds: 8, track: { Status: "1", Message: "AllClear" }, session: "Started",
    rcm: { Category: "Flag", Flag: "CLEAR", Scope: "Track", Message: "TRACK CLEAR" } },
  { seconds: 6, track: { Status: "2", Message: "Yellow" }, session: "Started",
    rcm: { Category: "Flag", Flag: "DOUBLE YELLOW", Scope: "Sector", Sector: 7, Message: "DOUBLE YELLOW IN TRACK SECTOR 7" } },
  { seconds: 8, track: { Status: "4", Message: "SCDeployed" }, session: "Started",
    rcm: { Category: "SafetyCar", Mode: "SAFETY CAR", Message: "SAFETY CAR DEPLOYED" } },
  { seconds: 5, track: { Status: "6", Message: "VSCDeployed" }, session: "Started",
    rcm: { Category: "SafetyCar", Mode: "VIRTUAL SAFETY CAR", Message: "VIRTUAL SAFETY CAR DEPLOYED" } },
  { seconds: 4, track: { Status: "7", Message: "VSCEnding" }, session: "Started",
    rcm: { Category: "SafetyCar", Mode: "VIRTUAL SAFETY CAR", Message: "VIRTUAL SAFETY CAR ENDING" } },
  { seconds: 6, track: { Status: "5", Message: "Red" }, session: "Aborted",
    rcm: { Category: "Flag", Flag: "RED", Scope: "Track", Message: "RED FLAG" } },
];
// Steward-style messages for the race control window (the window shows these, not the flag messages).
const stewards = [
  { Category: "Other", SubCategory: "LapTimeDeleted", Message: "CAR 43 (COL) TIME 1:31.500 DELETED - TRACK LIMITS AT TURN 3 LAP 6 15:30:00" },
  { Category: "Other", SubCategory: "IncidentUnderInvestigation", Message: "FIA STEWARDS: TURN 14 INCIDENT INVOLVING CAR 43 (COL) UNDER INVESTIGATION - YELLOW FLAG INFRINGEMENT (15:10:00)" },
  { Category: "Other", SubCategory: "DriveThroughPenalty", Message: "FIA STEWARDS: DRIVE THROUGH PENALTY FOR CAR 43 (COL) - YELLOW FLAG INFRINGEMENT (15:10:00)" },
  { Category: "Other", SubCategory: "IncidentNoted", Message: "INCIDENT INVOLVING CAR 5 (BOR) NOTED - LEAVING PIT EXIT ON RED LIGHT (15:20:00)" },
  { Category: "Flag", Flag: "BLACK AND WHITE", Scope: "Driver", Message: "BLACK AND WHITE FLAG FOR CAR 5 (BOR) - TRACK LIMITS" },
  { Category: "Other", SubCategory: "OvertakeMode", Flag: "ENABLED", Message: "OVERTAKE ENABLED" },
  { Category: "Other", Message: "PIT EXIT OPEN" },
  { Category: "Other", Message: "STANDING START" },
  { Category: "Other", Message: "EXTRA FORMATION LAP" },
  { Category: "Other", Message: "FIA STEWARDS: PENALTY SERVED - 5 SECOND TIME PENALTY FOR CAR 43 (COL) (14:40:00)" },
];
// Assumed shape (from UF1): no sector field, the number is in the text.
const slippery = { Category: "Other", SubCategory: "TrackSurfaceSlippery", Message: "TRACK SURFACE SLIPPERY IN TRACK SECTOR 12" };
const driverList = {
  "43": { Tla: "COL", TeamColour: "2293D1" },
  "5": { Tla: "BOR", TeamColour: "52E252" },
  "1": { Tla: "VER", TeamColour: "3671C6" },
};
// Where the cars are, on the real circuit (internet needed, like the app itself). Without it: no positions.
let track = null;
if (MODE === "race")
  fetch(`https://api.multiviewer.app/api/v1/circuits/${CIRCUIT}/2025`)
    .then((r) => r.json())
    .then((c) => (track = c.x.map((x, i) => [x, c.y[i]])))
    .catch(() => {});
const cycleLength = phases.reduce((sum, p) => sum + p.seconds, 0);
const startedAt = Date.now();

function currentIndex() {
  let t = ((Date.now() - startedAt) / 1000) % cycleLength;
  for (let i = 0; i < phases.length; i++) {
    if (t < phases[i].seconds) return i;
    t -= phases[i].seconds;
  }
  return 0;
}

function liveTimingState() {
  if (MODE === "nosession") return null;
  const index = currentIndex();
  const phase = phases[index];
  // Like the real thing: the list of messages grows during the session.
  /** @type {object[]} */
  const Messages = [...phases.slice(0, index + 1).map((p, i) => ({
    Utc: new Date(startedAt + i * 1000).toISOString().slice(0, 19),
    Lap: 1,
    ...p.rcm,
  })),
    ...stewards.slice(0, index + 1).map((m, i) => ({
      Utc: new Date(startedAt + (100 + i) * 1000).toISOString().slice(0, 19),
      Lap: 1,
      ...m,
    })),
  ];
  if (index >= 1) Messages.push({ Utc: new Date(startedAt).toISOString().slice(0, 19), Lap: 1, ...slippery });
  return {
    ExtrapolatedClock: { Utc: new Date(startedAt).toISOString(), Remaining: "02:00:00", Extrapolating: true },
    TrackStatus: phase.track,
    SessionStatus: { Status: phase.session },
    // Zandvoort: the app looks up its sector count from MultiViewer's circuit data (internet needed).
    SessionInfo: { Type: "Race", StartDate: "2025-08-29T12:30:00", Meeting: { Circuit: { Key: CIRCUIT } } },
    RaceControlMessages: { Messages },
    DriverList: driverList,
  };
}

// --- A running race for the data windows (MODE=race) ---
const LAP_MS = Number(process.env.LAP_MS ?? 4000);
const grid = [
  ["4", "NOR", "Lando", "Norris", "McLaren", "FF8000"],
  ["81", "PIA", "Oscar", "Piastri", "McLaren", "FF8000"],
  ["1", "VER", "Max", "Verstappen", "Red Bull Racing", "3671C6"],
  ["16", "LEC", "Charles", "Leclerc", "Ferrari", "E8002D"],
  ["44", "HAM", "Lewis", "Hamilton", "Ferrari", "E8002D"],
  ["63", "RUS", "George", "Russell", "Mercedes", "27F4D2"],
  ["12", "ANT", "Kimi", "Antonelli", "Mercedes", "27F4D2"],
  ["43", "COL", "Franco", "Colapinto", "Alpine", "2293D1"],
  ["5", "BOR", "Gabriel", "Bortoleto", "Audi", "52E252"],
];
// Gap to the car ahead at the first lap and the change per lap.
const gaps = [[0, 0], [4.0, 0], [3.4, -0.2], [0.7, 0], [0.9, 0.0], [2.9, -0.35], [6.0, 0.1], [2.2, -0.1], [8.0, 0]];
let raceStart = Date.now();
let offsetMs = 0;
/// SLOW_SYNC=1 imitates the real MultiViewer: after a jump the video loads for 2 s, and the
/// live timing (clock and data) only follows on a sync after the video has loaded.
const SLOW_SYNC = process.env.SLOW_SYNC === "1";
let timingOffsetMs = 0;
let loadingUntil = 0;
let frozenVideo = 0;
/// Track time of the live timing (clock and data).
const trackTime = () => Date.now() + (SLOW_SYNC ? timingOffsetMs : offsetMs);
/// Track time shown by the video of the players.
const videoTrackTime = () => (Date.now() < loadingUntil ? frozenVideo : Date.now() + offsetMs);
/// The video stream starts this much earlier than the race (like a real replay).
const STREAM_LEAD_MS = 10 * 60 * 1000;
/// STALE_CLOCK=1: the live timing clock does not follow seeking (to test Companion against that).
const STALE_CLOCK = process.env.STALE_CLOCK === "1";
let staleOffsetMs = 0;
// Pit stops (MODE=race): seconds after the start, seconds in the pit lane, seconds lost.
// HAM stops first, LEC answers two laps later: an undercut. Only LEC's time comes
// "from F1" (PitLaneTimeCollection); the others the app measures itself.
const PIT_PLAN = {
  "44": { at: 6, lane: 7, loss: 20.0, compound: "HARD" },
  "16": { at: 14, lane: 7.3, loss: 21.5, compound: "HARD", official: true },
  "63": { at: 26, lane: 9.5, loss: 23.0, compound: "MEDIUM" },
};
/// WET=1: the track turns wet. Lap times on slicks get slower every lap; the cars
/// in PIT_PLAN switch to intermediates, which stay fast (for the Crossover window).
const WET = process.env.WET === "1";
if (WET) for (const plan of Object.values(PIT_PLAN)) plan.compound = "INTERMEDIATE";
/** Last lap time in seconds: on slicks slower every lap once it rains, on inters steady. */
function lapSeconds(i, done, onNew) {
  const base = 90 + i * 0.15;
  if (!WET) return base;
  return onNew ? base + 3.5 : base + Math.max(0, done - 1) * 0.9;
}
const fmtLap = (s) => `${Math.floor(s / 60)}:${(s % 60).toFixed(3).padStart(6, "0")}`;
/** Fresh tyres: this much faster per lap, for at most 3 laps. */
const FRESH_GAIN = 0.8;
/** Tyre wear (tyre wear window): seconds per lap per lap of tyre age, per compound. */
const WEAR = { SOFT: 0.12, MEDIUM: 0.07, HARD: 0.04 };
/** VER's softs fall off a cliff at this age: then 0.6 s per lap more. */
const CLIFF_AGE = 15;
/** The lap time of the lap just finished: base, wear, fuel (0.04 s per lap lighter) and a little noise. */
function lapTime(i, n, lap, compound, age, inPit) {
  const wear = (WEAR[compound] ?? 0.05) * age;
  const cliff = n === "1" && compound === "SOFT" && age > CLIFF_AGE ? 0.6 * (age - CLIFF_AGE) : 0;
  const t = 78 + i * 0.15 + wear + cliff - 0.04 * (lap - 10) + Math.sin(Number(n) * lap) * 0.08 + (inPit ? 20 : 0);
  return t;
}
function raceState() {
  const elapsed = Math.max(0, trackTime() - raceStart);
  const t = elapsed / 1000;
  const done = Math.floor(elapsed / LAP_MS);
  const lap = 10 + done;
  const lapS = LAP_MS / 1000;
  const Lines = {};
  const Apps = {};
  const DriverList = {};
  const PitTimes = {};
  let behind = 0;
  const cars = grid.map(([n, Tla, FirstName, LastName, TeamName, TeamColour], i) => {
    DriverList[n] = { Tla, FirstName, LastName, TeamName, TeamColour };
    const [start, change] = gaps[i];
    behind += i ? Math.max(0.2, start + change * Math.min(done, 8)) : 0;
    let gtl = behind;
    let inPit = false;
    let onNew = false;
    const base = { Compound: ["MEDIUM", "HARD", "SOFT"][i % 3], New: "true", StartLaps: 0, TotalLaps: 5 + i + done };
    let stints = [base];
    const plan = PIT_PLAN[n];
    if (plan && t >= plan.at) {
      const out = plan.at + plan.lane;
      if (t < out) {
        inPit = true;
        gtl += plan.loss * ((t - plan.at) / plan.lane);
      } else {
        const fresh = Math.min(3, (t - out) / lapS);
        gtl += plan.loss - FRESH_GAIN * fresh;
        const lapsOnNew = Math.floor((t - out) / lapS);
        stints = [{ ...base, TotalLaps: 5 + i + Math.floor(plan.at / lapS) }, { Compound: plan.compound, New: "true", StartLaps: 0, TotalLaps: lapsOnNew }];
        onNew = true;
        if (plan.official) PitTimes[n] = { RacingNumber: n, Duration: (plan.lane + 0.04).toFixed(3), Lap: String(10 + Math.floor(plan.at / lapS) + 1) };
      }
    }
    const now = stints[stints.length - 1];
    // WET=1: lap times from the rain model (Crossover window), otherwise tyre wear.
    const last = WET ? lapSeconds(i, done, onNew) : lapTime(i, n, lap, now.Compound, now.TotalLaps, inPit);
    return { n, gtl, inPit, stints, last };
  });
  cars.sort((a, b) => a.gtl - b.gtl);
  /** How far into the current lap (0..1). */
  const part = (elapsed % LAP_MS) / LAP_MS;
  cars.forEach((c, i) => {
    const gap = i ? c.gtl - cars[i - 1].gtl : 0;
    Lines[c.n] = {
      Position: String(i + 1),
      NumberOfLaps: lap,
      InPit: c.inPit,
      GapToLeader: i ? `+${(c.gtl - cars[0].gtl).toFixed(3)}` : `LAP ${lap}`,
      IntervalToPositionAhead: { Value: i ? `+${gap.toFixed(3)}` : `LAP ${lap}` },
      LastLapTime: { Value: fmtLap(c.last) },
      // As F1 sends them: S1 and S2 of the lap in progress once driven, S3 of the lap just finished.
      Sectors: [0.33, 0.34, 0.33].map((f, k) => ({ Value: k === 2 || part >= (k + 1) / 3 ? (c.last * f).toFixed(3) : "" })),
    };
    Apps[c.n] = { Stints: c.stints };
  });
  const at = (s) => new Date(raceStart + s * 1000).toISOString().slice(0, 19);
  // NEUTRAL=sc or vsc: a Safety Car or VSC during the race (see the top).
  const NEUTRAL = process.env.NEUTRAL;
  const sc = NEUTRAL === "sc";
  const neutralMessages = NEUTRAL === "sc" || NEUTRAL === "vsc"
    ? [
        { Utc: at(20), Lap: 10 + Math.floor(20 / lapS), Category: "SafetyCar", Message: sc ? "SAFETY CAR DEPLOYED" : "VIRTUAL SAFETY CAR DEPLOYED" },
        { Utc: at(45), Lap: 10 + Math.floor(45 / lapS), Category: "SafetyCar", Message: sc ? "SAFETY CAR IN THIS LAP" : "VIRTUAL SAFETY CAR ENDING" },
        { Utc: at(60), Lap: 10 + Math.floor(60 / lapS), Category: "Flag", Flag: "GREEN", Message: "TRACK CLEAR" },
      ]
    : [];
  const TrackStatus =
    !neutralMessages.length || t < 20 || t >= 60
      ? { Status: "1", Message: "AllClear" }
      : sc
        ? { Status: "4", Message: "SCDeployed" }
        : t < 45
          ? { Status: "6", Message: "VSCDeployed" }
          : { Status: "7", Message: "VSCEnding" };
  const Messages = [
    ...neutralMessages,
    { Utc: at(-300), Lap: 5, Category: "Other", SubCategory: "CarStopped", Message: "CAR 27 (HUL) STOPPED AT TURN 4" },
    { Utc: at(-280), Lap: 5, Category: "SafetyCar", Message: "VIRTUAL SAFETY CAR DEPLOYED" },
    { Utc: at(-120), Lap: 8, Category: "Other", SubCategory: "IncidentUnderInvestigation", Message: "FIA STEWARDS: TURN 1 INCIDENT INVOLVING CARS 43 (COL) AND 5 (BOR) UNDER INVESTIGATION - CAUSING A COLLISION" },
    { Utc: at(-60), Lap: 9, Category: "Other", SubCategory: "TimePenalty", Message: "FIA STEWARDS: 5 SECOND TIME PENALTY FOR CAR 43 (COL) - CAUSING A COLLISION" },
    { Utc: at(-20), Lap: 10, Category: "Other", SubCategory: "LapTimeDeleted", Message: "CAR 1 (VER) TIME 1:31.500 DELETED - TRACK LIMITS AT TURN 3 LAP 9" },
  ]
    .filter((m) => Date.parse(m.Utc + "Z") <= trackTime())
    .sort((a, b) => a.Utc.localeCompare(b.Utc));
  return {
    ExtrapolatedClock: { Utc: new Date(raceStart).toISOString(), Remaining: "01:30:00", Extrapolating: true },
    // As with F1: the heartbeat comes every ~15 s, so it lags a little.
    // As seen in the real MultiViewer: the heartbeat is 15 hours off from the clock.
    Heartbeat: { Utc: new Date(Math.floor(trackTime() / 15000) * 15000 - 15 * 3600 * 1000).toISOString() },
    TrackStatus,
    SessionStatus: { Status: "Started" },
    SessionInfo: {
      Type: "Race",
      Name: "Race",
      Key: 11353,
      Path: "2026/2026-08-30_Mock_Grand_Prix/2026-08-30_Race/",
      StartDate: "2026-08-30T15:00:00",
      EndDate: process.env.REPLAY === "1" ? "2026-08-30T17:00:00" : "2099-01-01T17:00:00",
      GmtOffset: "02:00:00",
      Meeting: { Circuit: { Key: CIRCUIT } },
    },
    RaceControlMessages: { Messages },
    LapCount: { CurrentLap: lap, TotalLaps: 72 },
    DriverList,
    TimingData: { Lines },
    TimingAppData: { Lines: Apps },
    PitLaneTimeCollection: { PitTimes },
    Position: track && {
      Position: [{
        Timestamp: new Date(trackTime()).toISOString(),
        Entries: Object.fromEntries(cars.map((c) => {
          // 90 s of gap is one lap here.
          const at = (((t / lapS - c.gtl / 90) % 1) + 1) % 1;
          const [X, Y] = track[Math.floor(at * track.length)];
          return [c.n, { Status: "OnTrack", X: Math.round(X), Y: Math.round(Y), Z: 0 }];
        })),
      }],
    },
  };
}

// --- Qualifying Q2 for the knockout board (MODE=quali) ---
const Q_LAP_MS = Number(process.env.LAP_MS ?? 6000);
const qualiGrid = [
  ["4", "NOR", "Norris", "FF8000"], ["81", "PIA", "Piastri", "FF8000"], ["1", "VER", "Verstappen", "3671C6"],
  ["16", "LEC", "Leclerc", "E8002D"], ["44", "HAM", "Hamilton", "E8002D"], ["63", "RUS", "Russell", "27F4D2"],
  ["12", "ANT", "Antonelli", "27F4D2"], ["14", "ALO", "Alonso", "229971"], ["10", "GAS", "Gasly", "0093CC"],
  ["23", "ALB", "Albon", "1868DB"], ["6", "HAD", "Hadjar", "6692FF"], ["55", "SAI", "Sainz", "1868DB"],
  ["31", "OCO", "Ocon", "B6BABD"], ["43", "COL", "Colapinto", "2293D1"], ["5", "BOR", "Bortoleto", "52E252"],
  ["87", "BEA", "Bearman", "B6BABD"],
];
const knockedOut = [["27", "HUL", "Hulkenberg", "52E252"], ["18", "STR", "Stroll", "229971"]];
const qualiStart = Date.now();
// Sector times of a push lap for car i on run k: close together, so the line moves.
const pushSectors = (i, k) => {
  const base = 87.2 + i * 0.07 + 0.25 * Math.sin(i * 1.7 + k * 2.3);
  return [base * 0.32, base * 0.35, base * 0.33];
};
const fmt = (s) => {
  const m = Math.floor(s / 60);
  const rest = (s - m * 60).toFixed(3).padStart(6, "0");
  return m ? `${m}:${rest}` : (s - m * 60).toFixed(3);
};
const Q_MINIS = [7, 9, 7];
// Mini sectors: driven ones get a colour (yellow, green, purple), on a slow lap all yellow.
const qualiMinis = (i, run, step, into, sector) =>
  Array.from({ length: Q_MINIS[sector] }, (_, j) => {
    const driven = step > 0 && into * 3 > sector + (j + 1) / Q_MINIS[sector];
    const colour = step === 2 ? [2049, 2049, 2048, 2049, 2051][(i * 3 + run + sector * 5 + j * 2) % 5] : 2048;
    return { Status: driven ? colour : 0 };
  });
function qualiState() {
  const now = Date.now();
  const Lines = {};
  const DriverList = {};
  const timed = [];
  qualiGrid.forEach(([n, Tla, LastName, TeamColour], i) => {
    DriverList[n] = { Tla, LastName, TeamColour };
    // Each car: pit lap, out lap, push lap, cool-down lap; cars start at different moments.
    const t = Math.max(0, now - qualiStart + i * Q_LAP_MS * 0.37);
    const lapIndex = Math.floor(t / Q_LAP_MS);
    const into = (t % Q_LAP_MS) / Q_LAP_MS;
    const step = lapIndex % 4;
    const run = Math.floor(lapIndex / 4);
    const pushes = run + (step >= 3 ? 1 : 0); // completed push laps
    let best = null;
    for (let k = 0; k < pushes; k++) {
      const lap = pushSectors(i, k).reduce((a, b) => a + b, 0);
      best = best === null ? lap : Math.min(best, lap);
    }
    const sectors = ["", "", ""];
    const slow = (k) => pushSectors(i, k).map((v) => v * 1.25);
    if (step === 2) {
      const s = pushSectors(i, run);
      if (into > 1 / 3) sectors[0] = s[0].toFixed(3);
      if (into > 2 / 3) sectors[1] = s[1].toFixed(3);
    } else if (step === 3) {
      sectors[2] = pushSectors(i, run)[2].toFixed(3);
      if (into > 1 / 3) sectors[0] = slow(run)[0].toFixed(3);
      if (into > 2 / 3) sectors[1] = slow(run)[1].toFixed(3);
    }
    Lines[n] = {
      NumberOfLaps: lapIndex - run, // no lap counted for the pit stop
      InPit: step === 0,
      PitOut: step === 1 && into < 0.15,
      // The pushed lap of this run once it is done, else that of the run before.
      LastLapTime: { Value: step === 3 ? fmt(pushSectors(i, run).reduce((a, b) => a + b, 0)) : run > 0 ? fmt(pushSectors(i, run - 1).reduce((a, b) => a + b, 0)) : "" },
      BestLapTimes: [{ Value: fmt(87.5 + i * 0.12) }, { Value: best === null ? "" : fmt(best) }, { Value: "" }],
      Sectors: sectors.map((Value, k) => ({ Value, Segments: qualiMinis(i, run, step, into, k) })),
    };
    timed.push([n, best]);
  });
  timed.sort((a, b) => (a[1] ?? 1e9) - (b[1] ?? 1e9));
  timed.forEach(([n], i) => (Lines[n].Position = String(i + 1)));
  knockedOut.forEach(([n, Tla, LastName, TeamColour], i) => {
    DriverList[n] = { Tla, LastName, TeamColour };
    Lines[n] = { Position: String(17 + i), KnockedOut: true, NumberOfLaps: 8, BestLapTimes: [{ Value: "1:29.400" }] };
  });
  const BestSectors = {};
  qualiGrid.forEach(([n], i) => {
    const s = pushSectors(i, 0).map((v) => v * 1.004);
    BestSectors[n] = { BestSectors: s.map((v) => ({ Value: v.toFixed(3) })) };
  });
  return {
    ExtrapolatedClock: { Utc: new Date(qualiStart).toISOString(), Remaining: "00:15:00", Extrapolating: true },
    TrackStatus: { Status: "1", Message: "AllClear" },
    SessionStatus: { Status: "Started" },
    SessionInfo: { Type: "Qualifying", Name: "Qualifying", StartDate: "2026-08-29T14:00:00", Meeting: { Circuit: { Key: CIRCUIT } } },
    RaceControlMessages: { Messages: [] },
    DriverList,
    TimingData: { SessionPart: 2, NoEntries: [22, 16, 10], Lines },
    TimingStats: { Lines: BestSectors },
  };
}
const players = () =>
  ["INTERNATIONAL", "F1 LIVE", "TRACKER", "VER"].map((title, i) => ({
    id: String(i + 1),
    state: { paused: false, live: process.env.LIVE === "1", currentTime: (videoTrackTime() - raceStart + STREAM_LEAD_MS) / 1000 },
    streamData: { title },
  }));

const server = http.createServer((req, res) => {
  if (req.method === "POST" && req.url === "/api/graphql") {
    let text = "";
    req.on("data", (chunk) => (text += chunk));
    req.on("end", () => {
      res.writeHead(200, { "Content-Type": "application/json" });
      let body = {};
      try {
        body = JSON.parse(text);
      } catch {
        /* an empty request gets the state */
      }
      const query = body.query ?? "";
      if (query.startsWith("mutation")) {
        console.log(new Date().toISOString(), query.includes("playerSeekTo") ? "seek" : "sync", JSON.stringify(body.variables));
        if (query.includes("playerSeekTo")) {
          const { relative, absolute } = body.variables ?? {};
          if (SLOW_SYNC) {
            frozenVideo = videoTrackTime();
            loadingUntil = Date.now() + 2000;
          }
          if (typeof absolute === "number") offsetMs = raceStart - STREAM_LEAD_MS + absolute * 1000 - Date.now();
          else offsetMs += (relative ?? 0) * 1000;
          offsetMs = Math.max(offsetMs, raceStart - STREAM_LEAD_MS - Date.now());
        } else if (SLOW_SYNC && Date.now() >= loadingUntil) {
          timingOffsetMs = offsetMs;
        }
        res.end(JSON.stringify({ data: {} }));
        return;
      }
      // Like an older MultiViewer that does not know this part.
      if (query.includes("PitStopSeries")) {
        res.end(JSON.stringify({ errors: [{ message: 'Cannot query field "PitStopSeries" on type "LiveTimingState".' }] }));
        return;
      }
      const race = MODE === "race";
      const qualifying = MODE === "quali";
      const clock = qualifying
        ? { paused: false, systemTime: String(Date.now()), trackTime: String(Date.now()) }
        : race
        ? { paused: false, systemTime: String(Date.now()), trackTime: String(STALE_CLOCK ? Date.now() + staleOffsetMs : trackTime()) }
        : { paused: false, systemTime: String(startedAt), trackTime: String(startedAt) };
      const state = qualifying ? qualiState() : race ? raceState() : liveTimingState();
      res.end(JSON.stringify({ data: { f1LiveTimingState: state, liveTimingClock: clock, players: players() } }));
    });
    return;
  }
  res.writeHead(404).end();
});

server.listen(PORT, "127.0.0.1", () => {
  console.log(`Fake MultiViewer at http://127.0.0.1:${PORT}/api/graphql (mode: ${MODE})`);
});
