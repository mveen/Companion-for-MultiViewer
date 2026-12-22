// Meet hoe de regisseur een onboard wisselt, op dezelfde manier als Companion (director.rs).
// MultiViewer kan de coureur van een open speler niet veranderen. Wisselen kan alleen
// door een nieuwe speler op dezelfde plek te openen en de oude te sluiten. Deze test meet
// elke stap: verborgen laden, gelijkzetten met sync, in beeld zetten.
//
// Gebruik:   node tools/director-check.mjs            alleen lezen (schema en open spelers)
//            node tools/director-check.mjs --switch   wisselt één onboard naar een andere
//                                                     coureur en na 10 s weer terug
// MultiViewer moet open zijn met een replay (of live sessie) en minstens één onboard.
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
const nameOf = (p) => p.driverData?.tla ?? p.streamData?.title ?? `speler ${p.id}`;
const s = (ms) => `${(ms / 1000).toFixed(1)} s`;

async function schema() {
  const q = `{ __schema {
    mutationType { fields { name args { name type { name kind ofType { name } } } } }
    types { name kind enumValues { name } inputFields { name type { name kind ofType { name } } } } } }`;
  const sc = (await gql(q)).__schema;
  const typeName = (t) => t.name ?? `${t.ofType?.name}!`;
  console.log("Speler-opdrachten in deze MultiViewer:");
  for (const f of sc.mutationType.fields.filter((f) => /^player/i.test(f.name)))
    console.log(`  ${f.name}(${f.args.map((a) => `${a.name}: ${typeName(a.type)}`).join(", ")})`);
  const input = sc.types.find((t) => t.name === "PlayerCreateInput");
  console.log(`\nWat je bij het openen van een speler kunt meegeven:`);
  console.log(`  ${input ? input.inputFields.map((f) => `${f.name}: ${typeName(f.type)}`).join(", ") : "ONBEKEND"}`);
  const kind = sc.types.find((t) => t.name === "PlayerType");
  console.log(`Soorten spelers: ${kind?.enumValues?.map((v) => v.name).join(", ") ?? "onbekend"}`);
  const other = sc.mutationType.fields.map((f) => f.name).filter((n) => !/^player/i.test(n));
  console.log(`Overige opdrachten: ${other.join(", ") || "geen"}\n`);
  return sc.mutationType.fields;
}

// Zoals Companion wisselt (director.rs): nieuwe onboard verborgen achter de oude laden,
// gedempt, wachten tot hij speelt, sync met het hoofdbeeld en controleren, dan naar voren
// halen en de oude sluiten. Meet elke stap.
async function swap(old, tla, lead) {
  const start = await players();
  const before = new Set(start.map((p) => p.id));
  const raise = !old.alwaysOnTop;
  console.log(`\nWissel ${nameOf(old)} -> ${tla}${raise ? " (oude even bovenop gelegd)" : ""}`);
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
    // Laadt hij niet zolang hij bedekt is? Na 5 s eerst syncen, dan naar voren (zoals Companion).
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
  if (!fresh) throw new Error("Nieuwe speler verscheen niet binnen 30 s.");
  console.log(`  nieuwe speler in de API na ${s(tId)} (soort ${fresh.type}, ${nameOf(fresh)})`);
  console.log(`  beeldtijd bekend na ${tTime === null ? "NOOIT" : s(tTime)}, speelt (verborgen) na ${tPlay === null ? "NOOIT (30 s)" : s(tPlay)}`);
  console.log(`  verborgen laden: ${tReveal === null ? "werkt" : `liep niet, na ${s(tReveal)} naar voren gehaald`}`);

  const gap = async () => {
    const all = await players();
    const a = timeOf(all.find((p) => p.id === fresh.id));
    const b = timeOf(all.find((p) => p.id === lead.id));
    return a === null || b === null ? null : a - b;
  };
  const f = (x) => (x === null ? "?" : `${x >= 0 ? "+" : ""}${x.toFixed(2)} s`);
  console.log(`  t.o.v. ${nameOf(lead)} na laden: ${f(await gap())}`);
  if (!fresh.state?.live) {
    for (let i = 1; i <= 3; i++) {
      await gql("mutation($id: ID!) { playerSync(id: $id) }", { id: lead.id });
      await sleep(1500);
      const g = await gap();
      console.log(`  sync ${i}: nu ${f(g)}`);
      if (g !== null && Math.abs(g) <= 5) break;
      if (i === 2 && g !== null) {
        await gql("mutation($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }", { id: fresh.id, by: -g });
        await sleep(1500);
        console.log(`  zelf gespoeld ${f(-g)}: nu ${f(await gap())}`);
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
  console.log(`  in beeld gezet en oude gesloten (${s(Date.now() - tShow)}); hele wissel ${s(Date.now() - t0)}`);
  console.log(`  zelfde plek en grootte: ${same ? "ja" : `NEE (${JSON.stringify(b)})`}; t.o.v. hoofdbeeld: ${f(await gap())}`);
  return now ?? fresh;
}

async function main() {
  console.log(`MultiViewer op ${URL_}\n`);
  const fields = await schema();
  const list = await players();
  console.log("Open spelers:");
  if (!list.length) console.log("  (geen)");
  for (const p of list)
    console.log(`  ${p.id}: ${nameOf(p)}, soort ${p.type}, content ${p.streamData?.contentId ?? "?"}, kanaal ${p.streamData?.channelId ?? "-"}, ${p.state?.live ? "LIVE" : "replay"}, ${p.state?.muted ? "geluid uit" : "geluid aan"}`);
  if (!SWITCH) return console.log("\nAlleen gelezen. Voor de wisseltest: node tools/director-check.mjs --switch");

  const old = list.find((p) => p.type === "OBC");
  if (!old) throw new Error("Geen onboard open. Open één onboard en probeer opnieuw.");
  const lead =
    list.find((p) => p.id !== old.id && /INTERNATIONAL|F1 LIVE/i.test(p.streamData?.title ?? "")) ??
    list.find((p) => p.id !== old.id);
  if (!lead) throw new Error("Open naast de onboard ook het hoofdbeeld (bijvoorbeeld International).");
  const { f1LiveTimingState: st } = await gql("{ f1LiveTimingState { DriverList TimingData } }");
  const open = new Set(list.map((p) => p.driverData?.tla).filter(Boolean));
  const lines = st?.TimingData?.Lines ?? {};
  const drivers = Object.entries(st?.DriverList ?? {})
    .filter(([, d]) => d?.Tla && !open.has(d.Tla))
    .sort(([a], [b]) => Number(lines[a]?.Position ?? 99) - Number(lines[b]?.Position ?? 99));
  if (!drivers.length) throw new Error("Geen andere coureur gevonden in de live timing.");
  const target = drivers[0][1].Tla;
  const back = old.driverData.tla;

  const swapped = await swap(old, target, lead);
  console.log("\n10 s kijken...");
  await sleep(10000);
  await swap(swapped, back, lead);
  console.log("\nKlaar: de onboard staat weer op de oorspronkelijke coureur.");
}

main().catch((e) => {
  console.error(`\n${e.message}`);
  process.exit(2);
});
