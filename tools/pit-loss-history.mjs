// Builds src/lib/pitLossHistory.ts: the usual pit loss per circuit, measured from
// past races in TracingInsights/RaceData (Ergast format, CC0 1.0, public domain).
//
//   git clone --depth 1 https://github.com/TracingInsights/RaceData /tmp/racedata
//   node tools/pit-loss-history.mjs /tmp/racedata/data
//
// It also takes the time a stop under the VSC saves per circuit from
// tools/data/vsc-pit-loss.json (made by tools/pit-loss-openf1.mjs from OpenF1).
//
// Pit loss of one stop = in-lap + out-lap − 2 × the driver's own laps around it
// (two before, two after), only when nothing around it was neutralised (Safety
// Car, VSC, red flag: laps where the field is 20 % slower than usual) and those
// laps are consistent (within 3 s). Per circuit the median, from 2022 on (the
// current cars and pit lane limits) when there are at least 10 stops, else from 2017.
import fs from "node:fs";
import path from "node:path";

const dir = process.argv[2];
if (!dir) {
  console.error("Usage: node tools/pit-loss-history.mjs <folder with races.csv, lap_times.csv, pit_stops.csv, circuits.csv>");
  process.exit(1);
}

// Ergast circuit → F1 circuit key (SessionInfo.Meeting.Circuit.Key), as in src/lib/radar/circuits.ts.
const F1_KEY = {
  albert_park: 10, americas: 9, bahrain: 63, baku: 144, catalunya: 15, hungaroring: 4, imola: 6, interlagos: 14,
  istanbul: 59, jeddah: 149, losail: 150, madring: 153, marina_bay: 61, miami: 151, monaco: 22, monza: 39,
  portimao: 147, red_bull_ring: 19, sepang: 12, rodriguez: 65, shanghai: 49, silverstone: 2, spa: 7, suzuka: 46, vegas: 152,
  villeneuve: 23, yas_marina: 70, zandvoort: 55,
};
const RECENT = 2022;
const OLDER = 2017;
const MIN_STOPS = 10;

function csv(name) {
  const [head, ...rows] = fs.readFileSync(path.join(dir, name), "utf8").trim().split(/\r?\n/);
  const cols = head.split(",");
  return rows.map((r) => {
    const v = r.match(/("([^"]*)"|[^,]*)(,|$)/g).map((x) => x.replace(/,$/, "").replace(/^"|"$/g, ""));
    return Object.fromEntries(cols.map((c, i) => [c, v[i]]));
  });
}
const median = (a) => {
  if (!a.length) return null;
  const v = [...a].sort((x, y) => x - y);
  const m = v.length >> 1;
  return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2;
};

const races = csv("races.csv").filter((r) => +r.year >= OLDER);
const raceIds = new Set(races.map((r) => r.raceId));
const circuits = Object.fromEntries(csv("circuits.csv").map((c) => [c.circuitId, c]));
const laps = new Map();
for (const l of csv("lap_times.csv")) {
  if (!raceIds.has(l.raceId)) continue;
  const race = laps.get(l.raceId) ?? laps.set(l.raceId, new Map()).get(l.raceId);
  const driver = race.get(l.driverId) ?? race.set(l.driverId, new Map()).get(l.driverId);
  driver.set(+l.lap, +l.milliseconds);
}
const stops = csv("pit_stops.csv").filter((s) => raceIds.has(s.raceId));

const byCircuit = {};
for (const race of races) {
  const R = laps.get(race.raceId);
  const ref = circuits[race.circuitId]?.circuitRef;
  if (!R || !(ref in F1_KEY)) continue;
  const maxLap = Math.max(...[...R.values()].flatMap((d) => [...d.keys()]));
  const field = [];
  for (let l = 1; l <= maxLap; l++) field[l] = median([...R.values()].map((d) => d.get(l)).filter(Boolean));
  const usual = median(field.slice(2).filter(Boolean));
  const neutral = (l) => !field[l] || field[l] > usual * 1.2;
  const raceStops = stops.filter((s) => s.raceId === race.raceId);
  const pitted = (driver, l) => raceStops.some((s) => s.driverId === driver && (+s.lap === l || +s.lap + 1 === l));
  const entry = (byCircuit[ref] ??= { name: circuits[race.circuitId].name, stops: [] });
  for (const s of raceStops) {
    const L = +s.lap;
    const d = R.get(s.driverId);
    // Lap 1 and long stops (repairs, red flag) say nothing about the usual loss.
    if (!d || L < 2 || +s.milliseconds > 60000) continue;
    if ([L - 3, L - 2, L - 1, L, L + 1, L + 2, L + 3, L + 4].some(neutral)) continue;
    const around = [L - 3, L - 2, L + 3, L + 4];
    if (around.some((l) => pitted(s.driverId, l))) continue;
    const ownLaps = around.map((l) => d.get(l));
    if (ownLaps.some((x) => !x) || Math.max(...ownLaps) - Math.min(...ownLaps) > 3000) continue;
    const loss = (d.get(L) + d.get(L + 1) - 2 * median(ownLaps)) / 1000;
    if (d.get(L) && d.get(L + 1) && loss > 8 && loss < 45) entry.stops.push({ year: +race.year, loss });
  }
}

const rows = Object.entries(byCircuit)
  .map(([ref, c]) => {
    const recent = c.stops.filter((s) => s.year >= RECENT);
    const used = recent.length >= MIN_STOPS ? recent : c.stops;
    if (used.length < MIN_STOPS) return null;
    const years = used.map((s) => s.year);
    return {
      key: F1_KEY[ref],
      ref,
      seconds: Math.round(median(used.map((s) => s.loss)) * 10) / 10,
      stops: used.length,
      from: Math.min(...years),
      to: Math.max(...years),
    };
  })
  .filter(Boolean)
  .sort((a, b) => a.key - b.key);

const vscFile = new URL("./data/vsc-pit-loss.json", import.meta.url);
const vscData = fs.existsSync(vscFile) ? JSON.parse(fs.readFileSync(vscFile, "utf8")) : { circuits: {} };
const lines = rows.map((r) => {
  const v = vscData.circuits[r.key];
  const vsc = v ? `, vsc: { gain: ${v.gain}, stops: ${v.stops} }` : "";
  return `  ${r.key}: { seconds: ${r.seconds}, stops: ${r.stops}, from: ${r.from}, to: ${r.to}${vsc} }, // ${r.ref}`;
});
const out = `// Generated by tools/pit-loss-history.mjs from TracingInsights/RaceData
// (https://github.com/TracingInsights/RaceData, CC0 1.0) and tools/data/vsc-pit-loss.json
// (from OpenF1, https://openf1.org). Do not edit by hand.
// The usual pit loss per circuit (median of clean stops in past races), by F1 circuit key.
// \`vsc\`: how much less a stop under the Virtual Safety Car cost there, and from how many stops.

export type CircuitPitLoss = { seconds: number; stops: number; from: number; to: number; vsc?: { gain: number; stops: number } };

export const PIT_LOSS_BY_CIRCUIT: Readonly<Record<number, CircuitPitLoss>> = {
${lines.join("\n")}
};
`;
fs.writeFileSync(new URL("../src/lib/pitLossHistory.ts", import.meta.url), out);
console.log(`${rows.length} circuits written to src/lib/pitLossHistory.ts`);
for (const r of rows) console.log(`${r.ref.padEnd(14)} ${String(r.seconds).padStart(5)} s  ${r.stops} stops ${r.from}-${r.to}`);
