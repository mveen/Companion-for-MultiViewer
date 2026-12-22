// Test: kan Companion MultiViewer terugspoelen, en gaan alle vensters mee?
// Verstuurt alleen "spoel" en "sync" naar de MultiViewer op deze computer.
// Gebruik:   node tools/replay-test.mjs          (15 seconden terug)
//            node tools/replay-test.mjs 30       (30 seconden terug)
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

// Spelers en de klok van de live timing apart: zonder live timing moet de rest nog werken.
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
const nameOf = (p) => p.driverData?.tla ?? p.streamData?.title ?? `speler ${p.id}`;
const fmt = (s) => `${s >= 0 ? "+" : ""}${s.toFixed(1)} s`;

// Hoeveel is iets verschoven, bovenop de tijd die gewoon is verstreken?
const shift = (before, after, paused, elapsed) => after - before - (paused ? 0 : elapsed);

function report(label, moved, tolerance) {
  if (moved === null) return console.log(`  ?     ${label}: geen tijd bekend`) ?? false;
  const ok = Math.abs(moved + BACK) <= tolerance;
  console.log(`  ${ok ? "OK  " : "NIET"}  ${label}: verschoven ${fmt(moved)} (verwacht ${fmt(-BACK)})`);
  return ok;
}

async function main() {
  if (!(BACK > 0)) throw new Error("Geef het aantal seconden als positief getal.");
  const before = await snapshot();
  if (!before.players?.length) throw new Error("Geen speler open in MultiViewer. Open een replay en probeer opnieuw.");
  const lead =
    before.players.find((p) => /INTERNATIONAL|F1 LIVE/i.test(p.streamData?.title ?? "")) ?? before.players[0];

  console.log(`Spelers: ${before.players.map((p) => nameOf(p) + (p.state?.live ? " (LIVE)" : "")).join(", ")}`);
  console.log(`Hoofdbeeld: ${nameOf(lead)}`);
  console.log(`Live timing: ${before.clock ? "gevonden" : "niet gevonden (open ook een live-timingvenster)"}`);
  console.log(`\nSpoelt ${BACK} s terug en synchroniseert...`);

  await gql("mutation ($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }", { id: lead.id, by: -BACK });
  await sleep(1500);
  await gql("mutation ($id: ID!) { playerSync(id: $id) }", { id: lead.id });
  await sleep(WAIT_MS);

  const after = await snapshot();
  const elapsed = (after.at - before.at) / 1000;
  console.log("\nResultaat:");
  const results = before.players.map((p) => {
    const now = after.players.find((q) => q.id === p.id);
    const a = timeOf(p);
    const b = timeOf(now);
    const moved = a === null || b === null ? null : shift(a, b, p.state?.paused, elapsed);
    return report(nameOf(p), moved, 2);
  });
  const clockMoved =
    before.clock && after.clock ? shift(before.clock.time, after.clock.time, before.clock.paused, elapsed) : null;
  results.push(report("Live timing (klok)", clockMoved, 3));
  // De gegevens waar de Companion-vensters op draaien. De hartslag komt maar om de ~15 s.
  const beatMoved = before.beat !== null && after.beat !== null ? after.beat - before.beat : null;
  console.log(
    beatMoved === null
      ? "  ?     Gegevens voor Companion: geen hartslag gevonden"
      : `  ${beatMoved < 0 ? "OK  " : "?   "}  Gegevens voor Companion: ${fmt(beatMoved)}`,
  );
  console.log(results.every(Boolean) ? "\nAlles ging mee." : "\nNiet alles ging mee. Kopieer deze uitvoer naar Claude.");

  const ask = readline.createInterface({ input: process.stdin, output: process.stdout });
  await ask.question(`\nKijk even naar MultiViewer. Druk op Enter om weer ${BACK} s vooruit te gaan. `);
  ask.close();
  await gql("mutation ($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }", { id: lead.id, by: BACK });
  await sleep(1500);
  await gql("mutation ($id: ID!) { playerSync(id: $id) }", { id: lead.id });
  console.log("Klaar.");
}

main().catch((e) => {
  const offline = e.cause?.code === "ECONNREFUSED";
  console.error(`\nMislukt: ${offline ? "MultiViewer is niet bereikbaar. Staat het aan?" : e.message}`);
  process.exit(1);
});
