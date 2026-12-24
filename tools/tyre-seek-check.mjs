// Test for the tyre wear window: what happens to MultiViewer's lap and tyre data when
// you jump in time (back, back to where you were, forward)?
//
// 1. Looks at which parts MultiViewer knows (read only), and whether they include a lap
//    history (LapSeries, TyreStintSeries, ...).
// 2. Seeks the main feed back 10 min, returns to where you were, 10 min forward and back
//    again. After every jump it synchronises the live timing and reads the state.
//    At the end you are (roughly) where you started.
//
// Usage:   node tools/tyre-seek-check.mjs          (jumps of 600 s)
//          node tools/tyre-seek-check.mjs 300      (jumps of 300 s)
// Output also as JSON in ~/Downloads/tyre-seek-check-<time>.json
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

// Parts that may hold a history per lap (names from the F1 live timing feed).
const HISTORY = ["LapSeries", "TyreStintSeries", "TimingDataF1", "DriverRaceInfo", "PitStopSeries", "PitLaneTimeCollection", "TimingStats"];

async function topics() {
  const q = await gql("{ __schema { queryType { fields { name type { name kind ofType { name } } } } } }").catch(() => null);
  const field = q?.data?.__schema?.queryType?.fields?.find((f) => f.name === "f1LiveTimingState");
  const typeName = field?.type?.name ?? field?.type?.ofType?.name;
  if (!typeName) return null;
  const t = await gql(`{ __type(name: "${typeName}") { fields { name } } }`).catch(() => null);
  return t?.data?.__type?.fields?.map((f) => f.name) ?? null;
}

const stintsOf = (s) => (Array.isArray(s) ? s : Object.entries(s ?? {}).sort((a, b) => Number(a[0]) - Number(b[0])).map(([, v]) => v));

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
  for (const t of extra) sizes[t] = s[t] == null ? "empty" : `${JSON.stringify(s[t]).length} characters`;
  const clock = c ? (Number(c.trackTime) + (c.paused ? 0 : Date.now() - Number(c.systemTime))) / 1000 : null;
  return { at: new Date().toISOString(), lap: s.LapCount?.CurrentLap ?? null, track: s.TrackStatus?.Message ?? "", clock, drivers, sizes, raw: Object.fromEntries(extra.map((t) => [t, s[t] ?? null])), players: body.data.players ?? [] };
}

function show(label, snap) {
  const d = Object.entries(snap.drivers).sort((a, b) => a[1].pos - b[1].pos).slice(0, 5);
  const clock = snap.clock ? new Date(snap.clock * 1000).toISOString().slice(11, 19) : "?";
  console.log(`\n${label}: lap ${snap.lap ?? "?"}, clock ${clock} UTC, track ${snap.track || "?"}`);
  for (const [tla, x] of d) console.log(`  ${String(x.pos).padStart(2)} ${tla}  laps ${x.laps}  last ${x.last || "-"}  stints ${x.stints.join(" ")}`);
  for (const [t, v] of Object.entries(snap.sizes)) console.log(`  ${t}: ${v}`);
}

async function jump(lead, by) {
  await gql("mutation ($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }", { id: lead.id, by });
  await sleep(1500);
  await gql("mutation ($id: ID!) { playerSync(id: $id) }", { id: lead.id });
  await sleep(WAIT_MS);
}

async function main() {
  if (!(JUMP > 0)) throw new Error("Give the number of seconds as a positive number.");
  const known = await topics();
  console.log(known ? `MultiViewer knows: ${known.join(", ")}` : "MultiViewer does not show its parts (schema).");
  const extra = known ? HISTORY.filter((t) => known.includes(t)) : [];
  console.log(`History parts found: ${extra.length ? extra.join(", ") : "none"}`);

  const start = await read(extra);
  if (!start.players.length) throw new Error("No player open in MultiViewer. Open a replay of a race and try again.");
  const lead = start.players.find((p) => /INTERNATIONAL|F1 LIVE/i.test(p.streamData?.title ?? "")) ?? start.players[0];
  console.log(`Main feed: ${lead.streamData?.title ?? lead.id}`);
  const steps = [["1 start", start]];
  show("1 start", start);
  for (const { label, by } of [{ label: "2 back", by: -JUMP }, { label: "3 back to start", by: JUMP }, { label: "4 forward", by: JUMP }, { label: "5 to start again", by: -JUMP }]) {
    console.log(`\nJumping ${by > 0 ? "+" : ""}${by} s...`);
    await jump(lead, by);
    const snap = await read(extra);
    steps.push([label, snap]);
    show(label, snap);
  }
  const file = path.join(os.homedir(), "Downloads", `tyre-seek-check-${new Date().toISOString().replace(/[:.]/g, "-")}.json`);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, JSON.stringify({ jump: JUMP, topics: known, steps: Object.fromEntries(steps) }, null, 1));
  console.log(`\nDone. Everything is in ${file}`);
}

main().catch((e) => {
  const offline = e.cause?.code === "ECONNREFUSED";
  console.error(`\nFailed: ${offline ? "MultiViewer cannot be reached. Is it running?" : e.message}`);
  process.exit(1);
});
