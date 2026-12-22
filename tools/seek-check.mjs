// Meting: loopt de klok van de live timing mee als je ver terug en weer vooruit spoelt?
// Spoelt het hoofdbeeld 5 minuten terug, meet 30 s lang, en zet het daarna terug.
// Gebruik:   node tools/seek-check.mjs        (300 s)
//            node tools/seek-check.mjs 600    (600 s)

const URL_ = process.env.COMPANION_MV_URL ?? "http://127.0.0.1:10101/api/graphql";
const BY = Number(process.argv[2] ?? 300);
const SAMPLES = [0.5, 1.5, 3, 5, 8, 12, 20, 30];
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

const optional = (q) => gql(q).catch(() => ({}));
const timeOf = (p) => p?.state?.interpolatedCurrentTime ?? p?.state?.currentTime ?? null;

async function look(leadId) {
  const { players } = await gql("{ players { id state { paused live currentTime interpolatedCurrentTime } streamData { title } } }");
  const { liveTimingClock: c } = await optional("{ liveTimingClock: f1LiveTimingClock { paused systemTime trackTime } }");
  const { f1LiveTimingState: s } = await optional("{ f1LiveTimingState { Heartbeat LapCount } }");
  const now = Date.now();
  const lead =
    players.find((p) => p.id === leadId) ??
    players.find((p) => /F1 LIVE/i.test(p.streamData?.title ?? "")) ??
    players.find((p) => /INTERNATIONAL/i.test(p.streamData?.title ?? "")) ??
    players[0];
  const clock = c ? Number(c.trackTime) + (c.paused ? 0 : now - Number(c.systemTime)) : null;
  const beat = Date.parse(s?.Heartbeat?.Utc ?? "");
  return { players, lead, clock, paused: c?.paused, beat: Number.isNaN(beat) ? null : beat, lap: s?.LapCount?.CurrentLap ?? null };
}

const hms = (ms) => (ms === null ? "?" : new Date(ms).toISOString().slice(11, 19));
const sec = (s) => (s === null ? "?" : `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`);

function line(label, l, base) {
  const t = timeOf(l.lead);
  const offset = l.clock !== null && t !== null ? (l.clock - t * 1000) / 1000 : null;
  const drift = offset !== null && base !== null ? (offset - base).toFixed(1) : "?";
  console.log(
    `${label.padEnd(10)} beeld ${sec(t).padStart(7)}  klok ${hms(l.clock)}${l.paused ? " (pauze)" : ""}  ` +
      `hartslag ${hms(l.beat)}  ronde ${l.lap ?? "?"}  afwijking klok ${drift} s`,
  );
  return offset;
}

async function phase(name, by, leadId, base) {
  console.log(`\n${name}: ${by > 0 ? "+" : ""}${by} s`);
  await gql("mutation ($id: ID!, $relative: Float) { playerSeekTo(id: $id, relative: $relative) }", { id: leadId, relative: by });
  await sleep(1500);
  await gql("mutation ($id: ID!) { playerSync(id: $id) }", { id: leadId });
  const start = Date.now();
  for (const s of SAMPLES) {
    await sleep(Math.max(0, start + s * 1000 - Date.now()));
    line(`na ${s} s`, await look(leadId), base);
  }
}

async function main() {
  const first = await look();
  if (!first.lead) throw new Error("Geen speler open in MultiViewer. Open een replay en probeer opnieuw.");
  if (first.lead.state?.live) throw new Error("Het hoofdbeeld is live; open een replay.");
  console.log(`Spelers: ${first.players.map((p) => p.streamData?.title ?? p.id).join(", ")}`);
  console.log(`Hoofdbeeld: ${first.lead.streamData?.title ?? first.lead.id}`);
  const base = line("vooraf", first, null);
  if (base === null) console.log("Let op: geen klok of geen beeldtijd gevonden.");
  await phase("Terug", -BY, first.lead.id, base);
  await phase("Weer vooruit", BY, first.lead.id, base);
  console.log("\nKlaar. Kopieer alles hierboven naar Claude.");
}

main().catch((e) => {
  const offline = e.cause?.code === "ECONNREFUSED";
  console.error(`\nMislukt: ${offline ? "MultiViewer is niet bereikbaar. Staat het aan?" : e.message}`);
  process.exit(1);
});
