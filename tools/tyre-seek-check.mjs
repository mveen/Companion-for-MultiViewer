// Test voor het bandenslijtagevenster: wat gebeurt er met de ronde- en bandengegevens
// van MultiViewer als je in de tijd springt (terug, terug naar waar je was, vooruit)?
//
// 1. Kijkt welke onderdelen MultiViewer kent (alleen lezen), en of er een rondegeschiedenis
//    bij zit (LapSeries, TyreStintSeries, ...).
// 2. Spoelt het hoofdbeeld 10 min terug, weer terug naar waar je was, 10 min vooruit en
//    weer terug. Na elke sprong synchroniseert het de live timing en leest het de stand.
//    Aan het eind sta je weer (ongeveer) waar je begon.
//
// Gebruik:   node tools/tyre-seek-check.mjs          (sprongen van 600 s)
//            node tools/tyre-seek-check.mjs 300      (sprongen van 300 s)
// Uitvoer ook als JSON in ~/Downloads/tyre-seek-check-<tijd>.json
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const URL_ = process.env.COMPANION_MV_URL ?? "http://127.0.0.1:10101/api/graphql";
const JUMP = Number(process.argv[2] ?? 600);
const WAIT_MS = Number(process.env.WAIT_MS ?? 6000);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function gql(query, variables) {
  const res = await fetch(URL_, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ query, variables }),
    signal: AbortSignal.timeout(10000),
  });
  if (!res.ok && res.status !== 400) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

// Onderdelen die een geschiedenis per ronde kunnen bevatten (namen uit de F1-live-timingfeed).
const HISTORY = ["LapSeries", "TyreStintSeries", "TimingDataF1", "DriverRaceInfo", "PitStopSeries", "PitLaneTimeCollection", "TimingStats"];

async function topics() {
  const q = await gql("{ __schema { queryType { fields { name type { name kind ofType { name } } } } } }").catch(() => null);
  const field = q?.data?.__schema?.queryType?.fields?.find((f) => f.name === "f1LiveTimingState");
  const typeName = field?.type?.name ?? field?.type?.ofType?.name;
  if (!typeName) return null;
  const t = await gql(`{ __type(name: "${typeName}") { fields { name } } }`).catch(() => null);
  return t?.data?.__type?.fields?.map((f) => f.name) ?? null;
}

const stintsOf = (s) => (Array.isArray(s) ? s : Object.entries(s ?? {}).sort((a, b) => a[0] - b[0]).map(([, v]) => v));

async function read(extra) {
  const q = `{ f1LiveTimingState { LapCount TrackStatus TimingData TimingAppData DriverList ${extra.join(" ")} } liveTimingClock: f1LiveTimingClock { paused systemTime trackTime } players { id state { interpolatedCurrentTime currentTime } streamData { title } } }`;
  const body = await gql(q);
  if (body.errors?.length) throw new Error(body.errors.map((e) => e.message).join("; "));
  const s = body.data.f1LiveTimingState ?? {};
  const c = body.data.liveTimingClock;
  const lines = s.TimingData?.Lines ?? {};
  const drivers = {};
  for (const [n, l] of Object.entries(lines)) {
    drivers[s.DriverList?.[n]?.Tla ?? n] = {
      pos: Number(l.Position),
      laps: Number(l.NumberOfLaps ?? 0),
      last: l.LastLapTime?.Value ?? "",
      stints: stintsOf(s.TimingAppData?.Lines?.[n]?.Stints).map((x) => `${(x.Compound ?? "?")[0]}${x.New === "false" || x.New === false ? "u" : ""}:${x.StartLaps ?? "?"}+${x.TotalLaps ?? "?"}`),
    };
  }
  const sizes = {};
  for (const t of extra) sizes[t] = s[t] == null ? "leeg" : `${JSON.stringify(s[t]).length} tekens`;
  const clock = c ? (Number(c.trackTime) + (c.paused ? 0 : Date.now() - Number(c.systemTime))) / 1000 : null;
  return { at: new Date().toISOString(), lap: s.LapCount?.CurrentLap ?? null, track: s.TrackStatus?.Message ?? "", clock, drivers, sizes, raw: Object.fromEntries(extra.map((t) => [t, s[t] ?? null])), players: body.data.players ?? [] };
}

function show(label, snap) {
  const d = Object.entries(snap.drivers).sort((a, b) => a[1].pos - b[1].pos).slice(0, 5);
  const clock = snap.clock ? new Date(snap.clock * 1000).toISOString().slice(11, 19) : "?";
  console.log(`\n${label}: ronde ${snap.lap ?? "?"}, klok ${clock} UTC, baan ${snap.track || "?"}`);
  for (const [tla, x] of d) console.log(`  ${String(x.pos).padStart(2)} ${tla}  ronden ${x.laps}  laatste ${x.last || "-"}  stints ${x.stints.join(" ")}`);
  for (const [t, v] of Object.entries(snap.sizes)) console.log(`  ${t}: ${v}`);
}

async function jump(lead, by) {
  await gql("mutation ($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }", { id: lead.id, by });
  await sleep(1500);
  await gql("mutation ($id: ID!) { playerSync(id: $id) }", { id: lead.id });
  await sleep(WAIT_MS);
}

async function main() {
  if (!(JUMP > 0)) throw new Error("Geef het aantal seconden als positief getal.");
  const known = await topics();
  console.log(known ? `MultiViewer kent: ${known.join(", ")}` : "MultiViewer laat de onderdelen niet zien (schema).");
  const extra = known ? HISTORY.filter((t) => known.includes(t)) : [];
  console.log(`Geschiedenis-onderdelen gevonden: ${extra.length ? extra.join(", ") : "geen"}`);

  const start = await read(extra);
  if (!start.players.length) throw new Error("Geen speler open in MultiViewer. Open een replay van een race en probeer opnieuw.");
  const lead = start.players.find((p) => /INTERNATIONAL|F1 LIVE/i.test(p.streamData?.title ?? "")) ?? start.players[0];
  console.log(`Hoofdbeeld: ${lead.streamData?.title ?? lead.id}`);
  const steps = [["1 start", start]];
  show("1 start", start);
  for (const [label, by] of [["2 terug", -JUMP], ["3 terug naar start", JUMP], ["4 vooruit", JUMP], ["5 weer naar start", -JUMP]]) {
    console.log(`\nSpringt ${by > 0 ? "+" : ""}${by} s...`);
    await jump(lead, by);
    const snap = await read(extra);
    steps.push([label, snap]);
    show(label, snap);
  }
  const file = path.join(os.homedir(), "Downloads", `tyre-seek-check-${new Date().toISOString().replace(/[:.]/g, "-")}.json`);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, JSON.stringify({ jump: JUMP, topics: known, steps: Object.fromEntries(steps) }, null, 1));
  console.log(`\nKlaar. Alles staat in ${file}`);
}

main().catch((e) => {
  const offline = e.cause?.code === "ECONNREFUSED";
  console.error(`\nMislukt: ${offline ? "MultiViewer is niet bereikbaar. Staat het aan?" : e.message}`);
  process.exit(1);
});
