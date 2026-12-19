// Haalbaarheidstest voor de regisseur: kan Companion een onboard zelf wisselen?
// MultiViewer kan de coureur van een open speler niet veranderen. Wisselen kan alleen
// door een nieuwe speler op dezelfde plek te openen en de oude te sluiten. Deze test meet
// hoe dat gaat: hoe lang het duurt, of de nieuwe speler meteen gelijk loopt, en of er een
// zwart gat is.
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

// Open een onboard van `tla` op de plek van `old`, wacht tot hij speelt, sync, sluit de oude.
async function swap(old, tla, lead, fields) {
  const start = await players();
  const before = new Set(start.map((p) => p.id));
  const tOld = timeOf(start.find((p) => p.id === old.id));
  const tLead = timeOf(start.find((p) => p.id === lead.id));
  const offsetOld = tOld === null || tLead === null ? null : tOld - tLead;
  const input = {
    contentId: old.streamData.contentId,
    driverTla: tla,
    bounds: old.bounds,
    alwaysOnTop: old.alwaysOnTop,
    maintainAspectRatio: old.maintainAspectRatio,
  };
  console.log(`\nWissel ${nameOf(old)} -> ${tla}`);
  const t0 = Date.now();
  await gql("mutation($input: PlayerCreateInput!) { playerCreate(input: $input) }", { input });
  let fresh = null;
  let tId = null;
  let tTime = null;
  let tPlay = null;
  let last = null;
  while (Date.now() - t0 < 30000) {
    const all = await players();
    fresh = all.find((p) => !before.has(p.id)) ?? null;
    if (fresh && tId === null) tId = Date.now() - t0;
    const t = timeOf(fresh);
    if (fresh && typeof t === "number" && tTime === null) tTime = Date.now() - t0;
    if (fresh && typeof t === "number" && last !== null && t > last + 0.05 && !fresh.state.paused) {
      tPlay = Date.now() - t0;
      break;
    }
    if (typeof t === "number") last = t;
    await sleep(100);
  }
  if (!fresh) throw new Error("Nieuwe speler verscheen niet binnen 30 s.");
  console.log(`  nieuwe speler zichtbaar in de API na ${s(tId)} (soort ${fresh.type}, ${nameOf(fresh)})`);
  console.log(`  beeldtijd bekend na ${tTime === null ? "NOOIT" : s(tTime)}, speelt na ${tPlay === null ? "NOOIT (30 s)" : s(tPlay)}`);

  const gap = async () => {
    const all = await players();
    const a = timeOf(all.find((p) => p.id === fresh.id));
    const b = timeOf(all.find((p) => p.id === lead.id));
    return a === null || b === null ? null : a - b;
  };
  const f = (x) => (x === null ? "?" : `${x >= 0 ? "+" : ""}${x.toFixed(2)} s`);
  // Zo ver liep de oude onboard voor of achter op het hoofdbeeld, terwijl alles gelijk stond.
  const want = offsetOld;
  const g0 = await gap();
  console.log(`  oude onboard t.o.v. ${nameOf(lead)}: ${f(want)}; nieuwe na laden: ${f(g0)}`);
  if (fresh.state?.live) {
    console.log("  live beeld: spoelen kan niet, alleen sync");
  } else if (g0 !== null && want !== null) {
    // Alleen de nieuwe speler spoelen: de andere schermen haperen dan niet.
    const t = Date.now();
    await gql("mutation($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }", { id: fresh.id, by: want - g0 });
    await sleep(2000);
    const g1 = await gap();
    console.log(`  alleen nieuwe gespoeld (${s(Date.now() - t - 2000)}): nu ${f(g1)}, afwijking ${f(g1 === null ? null : g1 - want)}`);
  }
  const tSync = Date.now();
  await gql("mutation($id: ID!) { playerSync(id: $id) }", { id: lead.id });
  await sleep(3000);
  const g2 = await gap();
  console.log(`  na sync van alles (${s(Date.now() - tSync - 3000)}): ${f(g2)}, afwijking t.o.v. oude onboard ${f(g2 === null || want === null ? null : g2 - want)}`);

  const now = (await players()).find((p) => p.id === fresh.id);
  console.log(`  geluid: oud ${old.state.muted ? "uit" : "aan"} ${old.state.volume}, nieuw ${now?.state.muted ? "uit" : "aan"} ${now?.state.volume}`);
  const muteArgs = fields.find((f) => f.name === "playerSetMuted")?.args.map((a) => a.name) ?? [];
  if (old.state.muted && now && !now.state.muted && muteArgs.includes("muted")) {
    await gql("mutation($id: ID!, $m: Boolean!) { playerSetMuted(id: $id, muted: $m) }", { id: fresh.id, m: true });
    console.log("  nieuw geluid uitgezet, zoals de oude");
  }
  const b = now?.bounds;
  const same = b && ["x", "y", "width", "height"].every((k) => Math.abs(b[k] - old.bounds[k]) <= 2);
  console.log(`  zelfde plek en grootte: ${same ? "ja" : `NEE (${JSON.stringify(b)} i.p.v. ${JSON.stringify(old.bounds)})`}`);

  const tDel = Date.now();
  await gql("mutation($id: ID!) { playerDelete(id: $id) }", { id: old.id });
  console.log(`  oude speler gesloten (${s(Date.now() - tDel)}); totale wissel ${s(Date.now() - t0)}`);
  return (await players()).find((p) => p.id === fresh.id) ?? fresh;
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

  const swapped = await swap(old, target, lead, fields);
  console.log("\n10 s kijken...");
  await sleep(10000);
  await swap(swapped, back, lead, fields);
  console.log("\nKlaar: de onboard staat weer op de oorspronkelijke coureur.");
}

main().catch((e) => {
  console.error(`\n${e.message}`);
  process.exit(2);
});
