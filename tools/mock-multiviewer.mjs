// Nagebootste MultiViewer-API voor testen zonder MultiViewer.
// Gebruik:   node tools/mock-multiviewer.mjs                       (wisselt elke paar seconden van status)
//            MODE=nosession node tools/mock-multiviewer.mjs        (MultiViewer draait, maar geen sessie)
//            PORT=10102 node tools/mock-multiviewer.mjs
// De berichtvorm is overgenomen van een echte MultiViewer-replay.
import http from "node:http";

const PORT = Number(process.env.PORT ?? 10101);
const MODE = process.env.MODE ?? "cycle";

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
  }));
  return {
    TrackStatus: phase.track,
    SessionStatus: { Status: phase.session },
    RaceControlMessages: { Messages },
  };
}

const server = http.createServer((req, res) => {
  if (req.method === "POST" && req.url === "/api/graphql") {
    req.on("data", () => {});
    req.on("end", () => {
      res.writeHead(200, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ data: { f1LiveTimingState: liveTimingState() } }));
    });
    return;
  }
  res.writeHead(404).end();
});

server.listen(PORT, "127.0.0.1", () => {
  console.log(`Nagebootste MultiViewer op http://127.0.0.1:${PORT}/api/graphql (modus: ${MODE})`);
});
