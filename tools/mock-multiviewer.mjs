// Nagebootste MultiViewer-API voor testen zonder MultiViewer.
// Gebruik:   node tools/mock-multiviewer.mjs                       (wisselt elke paar seconden van status)
//            MODE=nosession node tools/mock-multiviewer.mjs        (MultiViewer draait, maar geen sessie)
//            PORT=10102 node tools/mock-multiviewer.mjs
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

const server = http.createServer((req, res) => {
  if (req.method === "POST" && req.url === "/api/graphql") {
    req.on("data", () => {});
    req.on("end", () => {
      res.writeHead(200, { "Content-Type": "application/json" });
      const clock = { paused: false, systemTime: String(startedAt), trackTime: String(startedAt) };
      res.end(JSON.stringify({ data: { f1LiveTimingState: liveTimingState(), liveTimingClock: clock } }));
    });
    return;
  }
  res.writeHead(404).end();
});

server.listen(PORT, "127.0.0.1", () => {
  console.log(`Nagebootste MultiViewer op http://127.0.0.1:${PORT}/api/graphql (modus: ${MODE})`);
});
