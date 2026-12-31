// Checks whether the MultiViewer on this computer still knows everything Companion
// uses: the queries, the player controls (sync and seeking) and the player type.
// Read only: sends no sync or seek command.
// Usage:   node tools/mv-check.mjs       (MultiViewer must be open)
//
// For the data itself (driver list, times, ...): record a session with
// tools/record-session.mjs and run  COMPANION_RECORDINGS=~/Downloads npm run contract
const URL_ = process.env.COMPANION_MV_URL ?? "http://127.0.0.1:10101/api/graphql";

async function gql(query, variables) {
  const res = await fetch(URL_, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ query, variables }),
    signal: AbortSignal.timeout(10000),
  });
  // To an unknown field, MultiViewer answers with HTTP 400 and an ordinary GraphQL error.
  if (!res.ok && res.status !== 400) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

const TOPICS =
  "TrackStatus SessionStatus SessionInfo RaceControlMessages DriverList CarData TimingData TimingAppData LapCount ExtrapolatedClock";

// Exactly the queries Companion sends (client.rs, pit_topics.rs, sync/players.rs).
const QUERIES = {
  "live timing (all windows)": `{ f1LiveTimingState { ${TOPICS} } }`,
  "best sector times (knockout board)": "{ f1LiveTimingState { TimingStats } }",
  "pit lane times (pit stop board)": "{ f1LiveTimingState { PitLaneTimeCollection } }",
  "stationary times (pit stop board)": "{ f1LiveTimingState { PitStopSeries } }",
  "car positions (sector overview)": "{ f1LiveTimingState { Position } }",
  "Live Timing clock": "{ liveTimingClock: f1LiveTimingClock { paused systemTime trackTime liveTimingStartTime } }",
  "players (keeping in sync)":
    "{ players { id type state { paused live currentTime interpolatedCurrentTime } streamData { title } driverData { tla } } }",
};

// Commands Companion uses, with their arguments (only looked up in the schema).
const MUTATIONS = {
  playerSync: ["id"],
  playerSeekTo: ["id", "relative"],
  // The shortcut for pause (all screens in one request).
  playerSetPaused: ["id", "paused"],
  // The director (director.rs) switches an onboard with these.
  playerCreate: ["input"],
  playerDelete: ["id"],
  playerSetMuted: ["id", "muted"],
  playerSetVolume: ["id", "volume"],
  // Setups with the video windows of MultiViewer (player_layout.rs).
  playerSetBounds: ["id", "bounds"],
  playerSetFullscreen: ["id", "fullscreen"],
  playerSetAlwaysOnTop: ["id", "alwaysOnTop"],
};

// Not every MultiViewer knows these; Companion then works without (only that part stays empty).
const OPTIONAL = new Set(["car positions (sector overview)", "pit lane times (pit stop board)", "stationary times (pit stop board)"]);

let failed = 0;
const ok = (label, extra = "") => console.log(`  OK    ${label}${extra ? `: ${extra}` : ""}`);
const bad = (label, why) => {
  failed++;
  console.log(`  FAIL  ${label}: ${why}`);
};

async function main() {
  console.log(`MultiViewer at ${URL_}\n`);
  console.log("Queries:");
  let players = [];
  let state = null;
  for (const [label, query] of Object.entries(QUERIES)) {
    try {
      const body = await gql(query);
      const why = body.errors?.map((e) => e.message).join("; ");
      if (why && OPTIONAL.has(label)) console.log(`  NOTE  ${label}: ${why} (Companion carries on without it)`);
      else if (why) bad(label, why);
      else {
        ok(label);
        if (body.data?.players) players = body.data.players;
        if (body.data?.f1LiveTimingState?.TrackStatus !== undefined) state = body.data.f1LiveTimingState;
      }
    } catch (e) {
      if (e instanceof SyntaxError) throw new Error(`MultiViewer gave an unreadable answer to "${label}".`, { cause: e });
      throw new Error(`MultiViewer cannot be reached (${e.message}). Is MultiViewer open?`, { cause: e });
    }
  }

  console.log("\nPlayer controls:");
  const schema = await gql("{ __schema { mutationType { fields { name args { name } } } } }").catch(() => null);
  const fields = schema?.data?.__schema?.mutationType?.fields;
  if (!fields) bad("schema", "MultiViewer does not show the schema; sync and seeking cannot be checked");
  else
    for (const [name, args] of Object.entries(MUTATIONS)) {
      const f = fields.find((x) => x.name === name);
      const missing = f ? args.filter((a) => !f.args.some((x) => x.name === a)) : args;
      if (!f) bad(name, "no longer exists");
      else if (missing.length) bad(name, `lacks argument ${missing.join(", ")}`);
      else ok(name);
    }

  console.log("\nOpen players:");
  if (players.length === 0) console.log("  (none; open a replay to see the player type too)");
  for (const p of players) {
    const name = p.driverData?.tla ?? p.streamData?.title ?? `player ${p.id}`;
    const time = p.state?.interpolatedCurrentTime ?? p.state?.currentTime;
    const timeOk = typeof time === "number";
    const line = `${name}: type ${p.type ?? "unknown"}, time ${timeOk ? time.toFixed(1) + " s" : "missing"}`;
    if (timeOk) ok(line);
    else bad(line, "no video time: keeping in sync does not work then");
  }

  console.log("\nLive timing now:");
  if (!state) console.log("  (no session open)");
  else {
    const present = TOPICS.split(" ").filter((t) => state[t] != null);
    const absent = TOPICS.split(" ").filter((t) => state[t] == null);
    console.log(`  present: ${present.join(", ") || "nothing"}`);
    if (absent.length) console.log(`  empty:   ${absent.join(", ")} (may be right, e.g. LapCount in qualifying)`);
  }

  console.log(failed ? `\n${failed} item(s) NOT in order.` : "\nEverything in order.");
  process.exit(failed ? 1 : 0);
}

main().catch((e) => {
  console.error(`\n${e.message}`);
  process.exit(2);
});
