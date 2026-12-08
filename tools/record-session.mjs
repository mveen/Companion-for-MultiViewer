// Neemt op wat MultiViewer doorgeeft, om de crashdetectie te analyseren.
// Alleen lezen, alleen lokaal. Stoppen met Ctrl+C.
// Gebruik:   node tools/record-session.mjs                (bestand komt in Downloads)
//            node tools/record-session.mjs opname.jsonl.gz
import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";

const URL_ = process.env.COMPANION_MV_URL ?? "http://127.0.0.1:10101/api/graphql";
const stamp = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
const file = process.argv[2] ?? path.join(os.homedir(), "Downloads", `crash-opname-${stamp}.jsonl.gz`);
const query = "{ f1LiveTimingState { TrackStatus SessionStatus SessionInfo RaceControlMessages DriverList CarData TimingData TimingAppData LapCount } }";

const gz = zlib.createGzip();
const out = fs.createWriteStream(file);
gz.pipe(out);
out.on("error", (e) => { console.error(`\nKan niet schrijven: ${e.message}`); process.exit(1); });

// Alleen wat de detectie gebruikt: van CarData de nieuwste meting.
function reduce(s) {
  if (!s) return s;
  const entries = s.CarData?.Entries;
  let latest = null;
  if (Array.isArray(entries))
    for (const e of entries) if (e?.Cars && (!latest || String(e.Utc ?? "") >= String(latest.Utc ?? ""))) latest = e;
  return { ...s, CarData: latest ? { Entries: [latest] } : s.CarData };
}

function fetchState() {
  return new Promise((resolve, reject) => {
    const body = JSON.stringify({ query });
    const req = http.request(URL_, { method: "POST", timeout: 3000,
      headers: { "content-type": "application/json", "content-length": Buffer.byteLength(body) } }, (res) => {
      const chunks = [];
      res.on("data", (c) => chunks.push(c));
      res.on("end", () => {
        try {
          const json = JSON.parse(Buffer.concat(chunks).toString());
          if (res.statusCode !== 200 || json.errors) throw new Error(`HTTP ${res.statusCode} ${JSON.stringify(json.errors ?? "")}`);
          resolve(json.data?.f1LiveTimingState ?? null);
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
  await new Promise((r) => setTimeout(r, 250));
}
gz.end();
out.on("finish", () => { console.log(`\nKlaar: ${count} metingen in ${file}`); process.exit(0); });
