// Measures how the director switches an onboard, in the same way as Companion (director.rs).
// MultiViewer cannot change the driver of an open player. The only way to switch is to open
// a new player in the same place and close the old one. This test measures every step:
// loading hidden, lining up with sync, bringing it into view.
//
// Usage:   node tools/director-check.mjs            read only (schema and open players)
//          node tools/director-check.mjs --switch   switches one onboard to another
//                                                   driver, and back again after 10 s
// MultiViewer must be open with a replay (or live session) and at least one onboard.
const URL_ = process.env.COMPANION_MV_URL ?? "http://127.0.0.1:10101/api/graphql";
const SWITCH = process.argv.includes("--switch");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function gql(query, variables) {
  const res = await fetch(URL_, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ query, variables }),
    signal: AbortSignal.timeout(10000),
  });
  if (!res.ok && res.status !== 400) throw new Error(`HTTP ${res.status}`);
  const json = await res.json();
  if (json.errors?.length) throw new Error(json.errors.map((e) => e.message).join("; "));
  return json.data;
}

const PLAYERS = `{ players { id type fullscreen alwaysOnTop maintainAspectRatio
  bounds { x y width height }
  state { paused muted volume live currentTime interpolatedCurrentTime }
  driverData { tla driverNumber } streamData { contentId channelId title } } }`;

const players = async () => (await gql(PLAYERS)).players ?? [];
const timeOf = (p) => p?.state?.interpolatedCurrentTime ?? p?.state?.currentTime ?? null;
const nameOf = (p) => p.driverData?.tla ?? p.streamData?.title ?? `player ${p.id}`;
const s = (ms) => `${(ms / 1000).toFixed(1)} s`;

async function schema() {
  const q = `{ __schema {
    mutationType { fields { name args { name type { name kind ofType { name } } } } }
    types { name kind enumValues { name } inputFields { name type { name kind ofType { name } } } } } }`;
  const sc = (await gql(q)).__schema;
  const typeName = (t) => t.name ?? `${t.ofType?.name}!`;
  console.log("Player commands in this MultiViewer:");
  for (const f of sc.mutationType.fields.filter((f) => /^player/i.test(f.name)))
    console.log(`  ${f.name}(${f.args.map((a) => `${a.name}: ${typeName(a.type)}`).join(", ")})`);
  const input = sc.types.find((t) => t.name === "PlayerCreateInput");
  console.log(`\nWhat you can pass when opening a player:`);
  console.log(`  ${input ? input.inputFields.map((f) => `${f.name}: ${typeName(f.type)}`).join(", ") : "UNKNOWN"}`);
  const kind = sc.types.find((t) => t.name === "PlayerType");
  console.log(`Player types: ${kind?.enumValues?.map((v) => v.name).join(", ") ?? "unknown"}`);
  const other = sc.mutationType.fields.map((f) => f.name).filter((n) => !/^player/i.test(n));
  console.log(`Other commands: ${other.join(", ") || "none"}\n`);
  return sc.mutationType.fields;
}

// Switches as Companion does (director.rs): load the new onboard hidden behind the old one,
// muted, wait until it plays, sync with the main feed and check, then bring it to the front
// and close the old one. Measures every step.
async function swap(old, tla, lead) {
  const start = await players();
  const before = new Set(start.map((p) => p.id));
  const raise = !old.alwaysOnTop;
  console.log(`\nSwitch ${nameOf(old)} -> ${tla}${raise ? " (old one kept on top for now)" : ""}`);
  if (raise) await gql("mutation($id: ID!) { playerSetAlwaysOnTop(id: $id, alwaysOnTop: true) }", { id: old.id });
  const input = {
    contentId: old.streamData.contentId,
    driverTla: tla,
    bounds: old.bounds,
    alwaysOnTop: false,
    maintainAspectRatio: old.maintainAspectRatio,
  };
  const t0 = Date.now();
  await gql("mutation($input: PlayerCreateInput!) { playerCreate(input: $input) }", { input });
  let fresh = null;
  let tId = null;
  let tTime = null;
  let tPlay = null;
  let tReveal = null;
  let last = null;
  let steady = 0;
  while (Date.now() - t0 < 30000) {
    const all = await players();
    fresh = all.find((p) => !before.has(p.id)) ?? null;
    if (fresh && tId === null) {
      tId = Date.now() - t0;
      await gql("mutation($id: ID!) { playerSetMuted(id: $id, muted: true) }", { id: fresh.id });
    }
    const t = timeOf(fresh);
    if (fresh && typeof t === "number" && tTime === null) tTime = Date.now() - t0;
    const moving = typeof t === "number" && last !== null && t > last + 0.02;
    steady = moving ? steady + 1 : 0;
    if (steady >= 2) {
      tPlay = Date.now() - t0;
      break;
    }
    if (typeof t === "number") last = t;
    // Does it not load while covered? After 5 s, sync first, then bring it to the front (like Companion).
    if (fresh && tReveal === null && Date.now() - t0 - tId > 5000) {
      tReveal = Date.now() - t0;
      if (!fresh.state?.live) {
        await gql("mutation($id: ID!) { playerSync(id: $id) }", { id: lead.id });
        await sleep(1500);
      }
      await gql("mutation($id: ID!) { playerSetAlwaysOnTop(id: $id, alwaysOnTop: true) }", { id: fresh.id });
    }
    await sleep(150);
  }
  if (!fresh) throw new Error("The new player did not appear within 30 s.");
  console.log(`  new player in the API after ${s(tId)} (type ${fresh.type}, ${nameOf(fresh)})`);
  console.log(`  video time known after ${tTime === null ? "NEVER" : s(tTime)}, plays (hidden) after ${tPlay === null ? "NEVER (30 s)" : s(tPlay)}`);
  console.log(`  loading hidden: ${tReveal === null ? "works" : `did not run, brought to the front after ${s(tReveal)}`}`);

  const gap = async () => {
    const all = await players();
    const a = timeOf(all.find((p) => p.id === fresh.id));
    const b = timeOf(all.find((p) => p.id === lead.id));
    return a === null || b === null ? null : a - b;
  };
  const f = (x) => (x === null ? "?" : `${x >= 0 ? "+" : ""}${x.toFixed(2)} s`);
  console.log(`  relative to ${nameOf(lead)} after loading: ${f(await gap())}`);
  if (!fresh.state?.live) {
    for (let i = 1; i <= 3; i++) {
      await gql("mutation($id: ID!) { playerSync(id: $id) }", { id: lead.id });
      await sleep(1500);
      const g = await gap();
      console.log(`  sync ${i}: now ${f(g)}`);
      if (g !== null && Math.abs(g) <= 5) break;
      if (i === 2 && g !== null) {
        await gql("mutation($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }", { id: fresh.id, by: -g });
        await sleep(1500);
        console.log(`  own seek of ${f(-g)}: now ${f(await gap())}`);
      }
    }
  }
  await gql("mutation($id: ID!, $m: Boolean) { playerSetMuted(id: $id, muted: $m) }", { id: fresh.id, m: old.state.muted });
  const tShow = Date.now();
  await gql("mutation($id: ID!) { playerSetAlwaysOnTop(id: $id, alwaysOnTop: true) }", { id: fresh.id });
  await sleep(300);
  await gql("mutation($id: ID!) { playerDelete(id: $id) }", { id: old.id });
  if (raise) await gql("mutation($id: ID!) { playerSetAlwaysOnTop(id: $id, alwaysOnTop: false) }", { id: fresh.id });
  const now = (await players()).find((p) => p.id === fresh.id);
  const b = now?.bounds;
  const same = b && ["x", "y", "width", "height"].every((k) => Math.abs(b[k] - old.bounds[k]) <= 2);
  console.log(`  brought into view and old one closed (${s(Date.now() - tShow)}); whole switch ${s(Date.now() - t0)}`);
  console.log(`  same place and size: ${same ? "yes" : `NO (${JSON.stringify(b)})`}; relative to the main feed: ${f(await gap())}`);
  return now ?? fresh;
}

async function main() {
  console.log(`MultiViewer at ${URL_}\n`);
  const fields = await schema();
  const list = await players();
  console.log("Open players:");
  if (!list.length) console.log("  (none)");
  for (const p of list)
    console.log(`  ${p.id}: ${nameOf(p)}, type ${p.type}, content ${p.streamData?.contentId ?? "?"}, channel ${p.streamData?.channelId ?? "-"}, ${p.state?.live ? "LIVE" : "replay"}, ${p.state?.muted ? "sound off" : "sound on"}`);
  if (!SWITCH) return console.log("\nRead only. For the switch test: node tools/director-check.mjs --switch");

  const old = list.find((p) => p.type === "OBC");
  if (!old) throw new Error("No onboard open. Open one onboard and try again.");
  const lead =
    list.find((p) => p.id !== old.id && /INTERNATIONAL|F1 LIVE/i.test(p.streamData?.title ?? "")) ??
    list.find((p) => p.id !== old.id);
  if (!lead) throw new Error("Also open the main feed next to the onboard (International, for example).");
  const { f1LiveTimingState: st } = await gql("{ f1LiveTimingState { DriverList TimingData } }");
  const open = new Set(list.map((p) => p.driverData?.tla).filter(Boolean));
  const lines = st?.TimingData?.Lines ?? {};
  const drivers = Object.entries(st?.DriverList ?? {})
    .filter(([, d]) => d?.Tla && !open.has(d.Tla))
    .sort(([a], [b]) => Number(lines[a]?.Position ?? 99) - Number(lines[b]?.Position ?? 99));
  if (!drivers.length) throw new Error("No other driver found in the live timing.");
  const target = drivers[0][1].Tla;
  const back = old.driverData.tla;

  const swapped = await swap(old, target, lead);
  console.log("\nWatching for 10 s...");
  await sleep(10000);
  await swap(swapped, back, lead);
  console.log("\nDone: the onboard is back on the original driver.");
}

main().catch((e) => {
  console.error(`\n${e.message}`);
  process.exit(2);
});
