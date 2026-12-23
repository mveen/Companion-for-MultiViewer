// Controleert of de MultiViewer op deze computer nog alles kent wat Companion
// gebruikt: de vragen, de spelerbediening (sync en spoelen) en het soort speler.
// Alleen lezen: verstuurt geen sync of spoelopdracht.
// Gebruik:   node tools/mv-check.mjs       (MultiViewer moet open zijn)
//
// Voor de gegevens zelf (rijderslijst, tijden, ...): neem een sessie op met
// tools/record-session.mjs en draai  COMPANION_RECORDINGS=~/Downloads npm run contract
const URL_ = process.env.COMPANION_MV_URL ?? "http://127.0.0.1:10101/api/graphql";

async function gql(query, variables) {
  const res = await fetch(URL_, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ query, variables }),
    signal: AbortSignal.timeout(10000),
  });
  // Bij een onbekend veld antwoordt MultiViewer met HTTP 400 en een gewone GraphQL-fout.
  if (!res.ok && res.status !== 400) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

const TOPICS =
  "TrackStatus SessionStatus SessionInfo RaceControlMessages DriverList CarData TimingData TimingAppData LapCount ExtrapolatedClock";

// Precies de vragen die Companion stelt (client.rs, sync.rs, pits.rs).
const QUERIES = {
  "live timing (alle vensters)": `{ f1LiveTimingState { ${TOPICS} } }`,
  "beste sectortijden (afvalbord)": "{ f1LiveTimingState { TimingStats } }",
  "pitstraattijden (pitstopbord)": "{ f1LiveTimingState { PitLaneTimeCollection } }",
  "stilstandtijden (pitstopbord)": "{ f1LiveTimingState { PitStopSeries } }",
  "autoposities (sectoroverzicht)": "{ f1LiveTimingState { Position } }",
  "Live Timing-klok": "{ liveTimingClock: f1LiveTimingClock { paused systemTime trackTime liveTimingStartTime } }",
  "spelers (gelijk houden)":
    "{ players { id type state { paused live currentTime interpolatedCurrentTime } streamData { title } driverData { tla } } }",
};

// Opdrachten die Companion gebruikt, met hun argumenten (alleen via het schema bekeken).
const MUTATIONS = {
  playerSync: ["id"],
  playerSeekTo: ["id", "relative"],
  // De sneltoets voor pauze (alle schermen in één verzoek).
  playerSetPaused: ["id", "paused"],
  // De regisseur (director.rs) wisselt een onboard hiermee.
  playerCreate: ["input"],
  playerDelete: ["id"],
  playerSetMuted: ["id", "muted"],
  playerSetVolume: ["id", "volume"],
};

// Kent niet elke MultiViewer; Companion werkt dan zonder (alleen dat onderdeel blijft leeg).
const OPTIONAL = new Set(["autoposities (sectoroverzicht)", "pitstraattijden (pitstopbord)", "stilstandtijden (pitstopbord)"]);

let failed = 0;
const ok = (label, extra = "") => console.log(`  OK    ${label}${extra ? `: ${extra}` : ""}`);
const bad = (label, why) => {
  failed++;
  console.log(`  NIET  ${label}: ${why}`);
};

async function main() {
  console.log(`MultiViewer op ${URL_}\n`);
  console.log("Vragen:");
  let players = [];
  let state = null;
  for (const [label, query] of Object.entries(QUERIES)) {
    try {
      const body = await gql(query);
      const why = body.errors?.map((e) => e.message).join("; ");
      if (why && OPTIONAL.has(label)) console.log(`  LET OP ${label}: ${why} (Companion werkt verder zonder)`);
      else if (why) bad(label, why);
      else {
        ok(label);
        if (body.data?.players) players = body.data.players;
        if (body.data?.f1LiveTimingState?.TrackStatus !== undefined) state = body.data.f1LiveTimingState;
      }
    } catch (e) {
      if (e instanceof SyntaxError) throw new Error(`MultiViewer gaf een onleesbaar antwoord op "${label}".`);
      throw new Error(`MultiViewer niet bereikbaar (${e.message}). Is MultiViewer open?`);
    }
  }

  console.log("\nSpelerbediening:");
  const schema = await gql("{ __schema { mutationType { fields { name args { name } } } } }").catch(() => null);
  const fields = schema?.data?.__schema?.mutationType?.fields;
  if (!fields) bad("schema", "MultiViewer laat het schema niet zien; sync en spoelen niet te controleren");
  else
    for (const [name, args] of Object.entries(MUTATIONS)) {
      const f = fields.find((x) => x.name === name);
      const missing = f ? args.filter((a) => !f.args.some((x) => x.name === a)) : args;
      if (!f) bad(name, "bestaat niet meer");
      else if (missing.length) bad(name, `mist argument ${missing.join(", ")}`);
      else ok(name);
    }

  console.log("\nOpen spelers:");
  if (players.length === 0) console.log("  (geen; open een replay om ook het soort speler te zien)");
  for (const p of players) {
    const name = p.driverData?.tla ?? p.streamData?.title ?? `speler ${p.id}`;
    const time = p.state?.interpolatedCurrentTime ?? p.state?.currentTime;
    const timeOk = typeof time === "number";
    const line = `${name}: soort ${p.type ?? "onbekend"}, tijd ${timeOk ? time.toFixed(1) + " s" : "ontbreekt"}`;
    if (timeOk) ok(line);
    else bad(line, "geen beeldtijd: gelijk houden werkt dan niet");
  }

  console.log("\nLive timing nu:");
  if (!state) console.log("  (geen sessie open)");
  else {
    const present = TOPICS.split(" ").filter((t) => state[t] != null);
    const absent = TOPICS.split(" ").filter((t) => state[t] == null);
    console.log(`  aanwezig: ${present.join(", ") || "niets"}`);
    if (absent.length) console.log(`  leeg:     ${absent.join(", ")} (kan kloppen, bv. LapCount in de kwalificatie)`);
  }

  console.log(failed ? `\n${failed} punt(en) NIET in orde.` : "\nAlles in orde.");
  process.exit(failed ? 1 : 0);
}

main().catch((e) => {
  console.error(`\n${e.message}`);
  process.exit(2);
});
