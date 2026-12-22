// Neemt op wat MultiViewer doorgeeft: om een melding te analyseren, of als testopname
// (src-tauri/tests/fixtures). Vraagt hetzelfde als de app (TOPICS in src-tauri/src/client.rs).
// Alleen lezen, alleen lokaal. Stoppen met Ctrl+C.
// Gebruik:   node tools/record-session.mjs                (bestand komt in Downloads)
//            node tools/record-session.mjs opname.jsonl.gz
//            EVERY=5 node tools/record-session.mjs   (één meting per 5 seconden: klein bestand, voor een testopname)
import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";

const URL_ = process.env.COMPANION_MV_URL ?? "http://127.0.0.1:10101/api/graphql";
const stamp = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
const file = process.argv[2] ?? path.join(os.homedir(), "Downloads", `crash-opname-${stamp}.jsonl.gz`);
const every = Number(process.env.EVERY ?? 0.25) * 1000;
if (!(every >= 100)) { console.error("EVERY moet een aantal seconden zijn, minstens 0.1."); process.exit(1); }
const TOPICS = "TrackStatus SessionStatus SessionInfo RaceControlMessages DriverList CarData TimingData TimingAppData LapCount ExtrapolatedClock";
const CLOCK = "liveTimingClock: f1LiveTimingClock { paused systemTime trackTime }";
// Kent deze MultiViewer een onderdeel niet, dan net als de app de volgende vraag.
const queries = [
  `{ f1LiveTimingState { ${TOPICS} TimingStats Position } ${CLOCK} }`,
  `{ f1LiveTimingState { ${TOPICS} TimingStats } ${CLOCK} }`,
  `{ f1LiveTimingState { ${TOPICS} } ${CLOCK} }`,
  `{ f1LiveTimingState { ${TOPICS} } }`,
];
let working = 0;

const gz = zlib.createGzip();
const out = fs.createWriteStream(file);
gz.pipe(out);
out.on("error", (e) => { console.error(`\nKan niet schrijven: ${e.message}`); process.exit(1); });

// Alleen wat de detectie gebruikt: van CarData en Position de nieuwste meting.
function reduce(s) {
  if (!s) return s;
  const entries = s.CarData?.Entries;
  let latest = null;
  if (Array.isArray(entries))
    for (const e of entries) if (e?.Cars && (!latest || String(e.Utc ?? "") >= String(latest.Utc ?? ""))) latest = e;
  const reduced = { ...s, CarData: latest ? { Entries: [latest] } : s.CarData };
  const places = s.Position?.Position;
  if (Array.isArray(places) && places.length) {
    const newest = places.reduce((a, b) => (String(b?.Timestamp ?? "") >= String(a?.Timestamp ?? "") ? b : a));
    reduced.Position = { Position: [newest] };
  }
  return reduced;
}

async function fetchState() {
  for (let i = working; ; i++) {
    try {
      const data = await request(queries[i]);
      working = i;
      const state = data?.f1LiveTimingState;
      return state ? { ...state, liveTimingClock: data.liveTimingClock } : null;
    } catch (e) {
      if (!e.refused || i === queries.length - 1) throw e;
    }
  }
}

function request(query) {
  return new Promise((resolve, reject) => {
    const body = JSON.stringify({ query });
    const req = http.request(URL_, { method: "POST", timeout: 3000,
      headers: { "content-type": "application/json", "content-length": Buffer.byteLength(body) } }, (res) => {
      const chunks = [];
      res.on("data", (c) => chunks.push(c));
      res.on("end", () => {
        try {
          const json = JSON.parse(Buffer.concat(chunks).toString());
          if (res.statusCode !== 200 || json.errors)
            throw Object.assign(new Error(`HTTP ${res.statusCode} ${JSON.stringify(json.errors ?? "")}`), { refused: true });
          resolve(json.data);
        } catch (e) { reject(e); }
      });
      res.on("error", reject);
    });
    req.on("timeout", () => req.destroy(new Error("time-out")));
    req.on("error", reject);
    req.end(body);
  });
}

let running = true, count = 0;
const started = Date.now();
process.on("SIGINT", () => { running = false; });
process.on("SIGTERM", () => { running = false; });
console.log(`Opnemen naar ${file}\nStoppen met Ctrl+C.`);

while (running) {
  try {
    const state = reduce(await fetchState());
    gz.write(JSON.stringify({ ms: Date.now() - started, state }) + "\n");
    count++;
    const utc = state?.CarData?.Entries?.[0]?.Utc ?? "geen CarData";
    process.stdout.write(`\r${count} metingen, sessietijd ${utc}   `);
  } catch (e) {
    process.stdout.write(`\rMultiViewer niet bereikbaar: ${e.message}   `);
  }
  await new Promise((r) => setTimeout(r, every));
}
gz.end();
out.on("finish", () => { console.log(`\nKlaar: ${count} metingen in ${file}`); process.exit(0); });
