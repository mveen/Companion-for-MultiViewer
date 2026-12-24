// Test: can Companion rewind MultiViewer, and do all windows follow?
// Only sends "seek" and "sync" to the MultiViewer on this computer.
// Usage:   node tools/replay-test.mjs          (back 15 seconds)
//          node tools/replay-test.mjs 30       (back 30 seconds)
import readline from "node:readline/promises";

const URL_ = process.env.COMPANION_MV_URL ?? "http://127.0.0.1:10101/api/graphql";
const BACK = Number(process.argv[2] ?? 15);
const WAIT_MS = Number(process.env.WAIT_MS ?? 5000);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function gql(query, variables) {
  const res = await fetch(URL_, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ query, variables }),
    signal: AbortSignal.timeout(10000),
  });
  const json = await res.json();
  if (json.errors?.length) throw new Error(json.errors.map((e) => e.message).join("; "));
  return json.data;
}

// Players and the live timing clock separately: without live timing the rest must still work.
async function snapshot() {
  const { players } = await gql(
    "{ players { id type state { paused live currentTime interpolatedCurrentTime } driverData { tla } streamData { title } } }",
  );
  const optional = (q) => gql(q).catch(() => ({}));
  const { liveTimingClock: c } = await optional("{ liveTimingClock: f1LiveTimingClock { paused systemTime trackTime } }");
  const { f1LiveTimingState: s } = await optional("{ f1LiveTimingState { Heartbeat } }");
  const now = Date.now();
  const clock = c ? { paused: c.paused, time: (Number(c.trackTime) + (c.paused ? 0 : now - Number(c.systemTime))) / 1000 } : null;
  const beat = Date.parse(s?.Heartbeat?.Utc ?? "");
  return { at: now, players, clock, beat: Number.isNaN(beat) ? null : beat / 1000 };
}

const timeOf = (p) => p?.state?.interpolatedCurrentTime ?? p?.state?.currentTime ?? null;
const nameOf = (p) => p.driverData?.tla ?? p.streamData?.title ?? `player ${p.id}`;
const fmt = (s) => `${s >= 0 ? "+" : ""}${s.toFixed(1)} s`;

// How far has something shifted, on top of the time that simply passed?
const shift = (before, after, paused, elapsed) => after - before - (paused ? 0 : elapsed);

function report(label, moved, tolerance) {
  if (moved === null) return console.log(`  ?     ${label}: no time known`) ?? false;
  const ok = Math.abs(moved + BACK) <= tolerance;
  console.log(`  ${ok ? "OK  " : "FAIL"}  ${label}: shifted ${fmt(moved)} (expected ${fmt(-BACK)})`);
  return ok;
}

async function main() {
  if (!(BACK > 0)) throw new Error("Give the number of seconds as a positive number.");
  const before = await snapshot();
  if (!before.players?.length) throw new Error("No player open in MultiViewer. Open a replay and try again.");
  const lead =
    before.players.find((p) => /INTERNATIONAL|F1 LIVE/i.test(p.streamData?.title ?? "")) ?? before.players[0];

  console.log(`Players: ${before.players.map((p) => nameOf(p) + (p.state?.live ? " (LIVE)" : "")).join(", ")}`);
  console.log(`Main feed: ${nameOf(lead)}`);
  console.log(`Live timing: ${before.clock ? "found" : "not found (open a live timing window too)"}`);
  console.log(`\nSeeking back ${BACK} s and synchronising...`);

  await gql("mutation ($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }", { id: lead.id, by: -BACK });
  await sleep(1500);
  await gql("mutation ($id: ID!) { playerSync(id: $id) }", { id: lead.id });
  await sleep(WAIT_MS);

  const after = await snapshot();
  const elapsed = (after.at - before.at) / 1000;
  console.log("\nResult:");
  const results = before.players.map((p) => {
    const now = after.players.find((q) => q.id === p.id);
    const a = timeOf(p);
    const b = timeOf(now);
    const moved = a === null || b === null ? null : shift(a, b, p.state?.paused, elapsed);
    return report(nameOf(p), moved, 2);
  });
  const clockMoved =
    before.clock && after.clock ? shift(before.clock.time, after.clock.time, before.clock.paused, elapsed) : null;
  results.push(report("Live timing (clock)", clockMoved, 3));
  // The data the Companion windows run on. The heartbeat only comes every ~15 s.
  const beatMoved = before.beat !== null && after.beat !== null ? after.beat - before.beat : null;
  console.log(
    beatMoved === null
      ? "  ?     Data for Companion: no heartbeat found"
      : `  ${beatMoved < 0 ? "OK  " : "?   "}  Data for Companion: ${fmt(beatMoved)}`,
  );
  console.log(results.every(Boolean) ? "\nEverything followed." : "\nNot everything followed. Copy this output to Claude.");

  const ask = readline.createInterface({ input: process.stdin, output: process.stdout });
  await ask.question(`\nHave a look at MultiViewer. Press Enter to go forward ${BACK} s again. `);
  ask.close();
  await gql("mutation ($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }", { id: lead.id, by: BACK });
  await sleep(1500);
  await gql("mutation ($id: ID!) { playerSync(id: $id) }", { id: lead.id });
  console.log("Done.");
}

main().catch((e) => {
  const offline = e.cause?.code === "ECONNREFUSED";
  console.error(`\nFailed: ${offline ? "MultiViewer cannot be reached. Is it running?" : e.message}`);
  process.exit(1);
});
