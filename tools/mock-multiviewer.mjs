// Nagebootste MultiViewer-API voor testen zonder MultiViewer.
// Gebruik:   node tools/mock-multiviewer.mjs                       (wisselt elke paar seconden van status)
//            MODE=nosession node tools/mock-multiviewer.mjs        (MultiViewer draait, maar geen sessie)
//            PORT=10102 node tools/mock-multiviewer.mjs
//            MODE=race node tools/mock-multiviewer.mjs             (groene race met rondes, gaten en straffen)
//            LIVE=1 ...                                            (spelers tonen live beeld)
// De berichtvorm is overgenomen van een echte MultiViewer-replay.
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
  { Category: "Other", SubCategory: "LapTimeDeleted", Message: "CAR 43 (COL) TIME 1:29.772 DELETED - TRACK LIMITS AT TURN 3 LAP 6 15:41:36" },
  { Category: "Other", SubCategory: "IncidentUnderInvestigation", Message: "FIA STEWARDS: TURN 14 INCIDENT INVOLVING CAR 43 (COL) UNDER INVESTIGATION - YELLOW FLAG INFRINGEMENT (15:04:50)" },
  { Category: "Other", SubCategory: "DriveThroughPenalty", Message: "FIA STEWARDS: DRIVE THROUGH PENALTY FOR CAR 43 (COL) - YELLOW FLAG INFRINGEMENT (15:04:50)" },
  { Category: "Other", SubCategory: "IncidentNoted", Message: "INCIDENT INVOLVING CAR 5 (BOR) NOTED - LEAVING PIT EXIT ON RED LIGHT (15:33:53)" },
  { Category: "Flag", Flag: "BLACK AND WHITE", Scope: "Driver", Message: "BLACK AND WHITE FLAG FOR CAR 5 (BOR) - TRACK LIMITS" },
  { Category: "Other", SubCategory: "OvertakeMode", Flag: "ENABLED", Message: "OVERTAKE ENABLED" },
  { Category: "Other", Message: "PIT EXIT OPEN" },
  { Category: "Other", Message: "STANDING START" },
  { Category: "Other", Message: "EXTRA FORMATION LAP" },
  { Category: "Other", Message: "FIA STEWARDS: PENALTY SERVED - 5 SECOND TIME PENALTY FOR CAR 43 (COL) (14:50:05)" },
];
// Assumed shape (from UF1): no sector field, the number is in the text.
const slippery = { Category: "Other", SubCategory: "TrackSurfaceSlippery", Message: "TRACK SURFACE SLIPPERY IN TRACK SECTOR 12" };
const driverList = {
  "43": { Tla: "COL", TeamColour: "2293D1" },
  "5": { Tla: "BOR", TeamColour: "52E252" },
  "1": { Tla: "VER", TeamColour: "3671C6" },
};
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
  const Messages = phases.slice(0, index + 1).map((p, i) => ({
    Utc: new Date(startedAt + i * 1000).toISOString().slice(0, 19),
    Lap: 1,
    ...p.rcm,
  })).concat(
    stewards.slice(0, index + 1).map((m, i) => ({
      Utc: new Date(startedAt + (100 + i) * 1000).toISOString().slice(0, 19),
      Lap: 1,
      ...m,
    })),
  );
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
const gaps = [[0, 0], [4.0, 0], [3.4, -0.4], [0.7, 0], [0.9, 0.0], [2.9, -0.35], [6.0, 0.1], [2.2, -0.1], [8.0, 0]];
let raceStart = Date.now();
let offsetMs = 0;
const trackTime = () => Date.now() + offsetMs;
/// De videostream begint zoveel eerder dan de race (zoals een echte replay).
const STREAM_LEAD_MS = 10 * 60 * 1000;
/// STALE_CLOCK=1: de klok van de live timing loopt niet mee met spoelen (om Companion daartegen te testen).
const STALE_CLOCK = process.env.STALE_CLOCK === "1";
let staleOffsetMs = 0;
function raceState() {
  const elapsed = Math.max(0, trackTime() - raceStart);
  const done = Math.floor(elapsed / LAP_MS);
  const lap = 10 + done;
  const Lines = {};
  const Apps = {};
  const DriverList = {};
  grid.forEach(([n, Tla, FirstName, LastName, TeamName, TeamColour], i) => {
    DriverList[n] = { Tla, FirstName, LastName, TeamName, TeamColour };
    const [start, change] = gaps[i];
    const gap = Math.max(0.2, start + change * Math.min(done, 8));
    Lines[n] = { Position: String(i + 1), NumberOfLaps: lap, IntervalToPositionAhead: { Value: i ? `+${gap.toFixed(3)}` : `LAP ${lap}` } };
    Apps[n] = { Stints: [{ Compound: ["MEDIUM", "HARD", "SOFT"][i % 3], TotalLaps: 5 + i + done }] };
  });
  const at = (s) => new Date(raceStart + s * 1000).toISOString().slice(0, 19);
  const Messages = [
    { Utc: at(-300), Lap: 5, Category: "Other", SubCategory: "CarStopped", Message: "CAR 27 (HUL) STOPPED AT TURN 4" },
    { Utc: at(-280), Lap: 5, Category: "SafetyCar", Message: "VIRTUAL SAFETY CAR DEPLOYED" },
    { Utc: at(-120), Lap: 8, Category: "Other", SubCategory: "IncidentUnderInvestigation", Message: "FIA STEWARDS: TURN 1 INCIDENT INVOLVING CARS 43 (COL) AND 5 (BOR) UNDER INVESTIGATION - CAUSING A COLLISION" },
    { Utc: at(-60), Lap: 9, Category: "Other", SubCategory: "TimePenalty", Message: "FIA STEWARDS: 5 SECOND TIME PENALTY FOR CAR 43 (COL) - CAUSING A COLLISION" },
    { Utc: at(-20), Lap: 10, Category: "Other", SubCategory: "LapTimeDeleted", Message: "CAR 1 (VER) TIME 1:29.772 DELETED - TRACK LIMITS AT TURN 3 LAP 9" },
  ].filter((m) => Date.parse(m.Utc + "Z") <= trackTime());
  return {
    ExtrapolatedClock: { Utc: new Date(raceStart).toISOString(), Remaining: "01:30:00", Extrapolating: true },
    // Zoals bij F1: de hartslag komt elke ~15 s, dus hij loopt wat achter.
    Heartbeat: { Utc: new Date(Math.floor(trackTime() / 15000) * 15000).toISOString() },
    TrackStatus: { Status: "1", Message: "AllClear" },
    SessionStatus: { Status: "Started" },
    SessionInfo: { Type: "Race", Name: "Race", StartDate: "2026-08-30T15:00:00", Meeting: { Circuit: { Key: CIRCUIT } } },
    RaceControlMessages: { Messages },
    LapCount: { CurrentLap: lap, TotalLaps: 72 },
    DriverList,
    TimingData: { Lines },
    TimingAppData: { Lines: Apps },
  };
}
const players = () =>
  ["INTERNATIONAL", "F1 LIVE", "TRACKER", "VER"].map((title, i) => ({
    id: String(i + 1),
    state: { paused: false, live: process.env.LIVE === "1", currentTime: (trackTime() - raceStart + STREAM_LEAD_MS) / 1000 },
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
          if (typeof absolute === "number") offsetMs = raceStart - STREAM_LEAD_MS + absolute * 1000 - Date.now();
          else offsetMs += (relative ?? 0) * 1000;
          offsetMs = Math.max(offsetMs, raceStart - STREAM_LEAD_MS - Date.now());
        }
        res.end(JSON.stringify({ data: {} }));
        return;
      }
      const race = MODE === "race";
      const clock = race
        ? { paused: false, systemTime: String(Date.now()), trackTime: String(STALE_CLOCK ? Date.now() + staleOffsetMs : trackTime()) }
        : { paused: false, systemTime: String(startedAt), trackTime: String(startedAt) };
      const state = race ? raceState() : liveTimingState();
      res.end(JSON.stringify({ data: { f1LiveTimingState: state, liveTimingClock: clock, players: players() } }));
    });
    return;
  }
  res.writeHead(404).end();
});

server.listen(PORT, "127.0.0.1", () => {
  console.log(`Nagebootste MultiViewer op http://127.0.0.1:${PORT}/api/graphql (modus: ${MODE})`);
});
