// Measures how much a pit stop under the Virtual Safety Car saves at each circuit,
// from OpenF1 (https://openf1.org, open source; data from 2023 on). Writes
// src/lib/openf1/vsc-pit-loss.json, which src/lib/vscGain.ts reads. That folder is under the
// licence of OpenF1 (CC BY-NC-SA 4.0), not under the MIT licence of the code: keep the values there.
//
//   NODE_USE_ENV_PROXY=1 node tools/pit-loss-openf1.mjs [cache folder] [years...]
//
// OpenF1 allows 30 requests a minute, so a full run takes a while; answers are
// kept in the cache folder (default /tmp/openf1-cache) and a rerun is fast.
//
// Loss of one stop = change in his gap to the leader from well before the stop to
// well after it, minus the median change of the cars that did not stop in that time
// (so a pitting leader or a closing field does not count). Only stops with that
// whole window inside one VSC period (or, for the normal loss, outside any
// neutralisation) count. The gain is the circuit's median normal loss minus its
// median VSC loss.
import fs from "node:fs";
const CACHE = process.argv[2] && !/^\d+$/.test(process.argv[2]) ? process.argv[2] : "/tmp/openf1-cache";
fs.mkdirSync(CACHE, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let last = 0;
async function get(path) {
  const file = `${CACHE}/${Buffer.from(path).toString("base64url").slice(0, 200)}.json`;
  if (fs.existsSync(file)) return JSON.parse(fs.readFileSync(file, "utf8"));
  for (let attempt = 0; attempt < 6; attempt++) {
    const wait = 2100 - (Date.now() - last);
    if (wait > 0) await sleep(wait);
    last = Date.now();
    const res = await fetch(`https://api.openf1.org/v1/${path}`);
    if (res.status === 429 || res.status >= 500) { await sleep(2000 * (attempt + 1)); continue; }
    if (res.status === 404) { fs.writeFileSync(file, "[]"); return []; }
    const data = await res.json();
    if (!Array.isArray(data)) { await sleep(5000 * (attempt + 1)); continue; }
    fs.writeFileSync(file, JSON.stringify(data));
    return data;
  }
  throw new Error("failed " + path);
}
const t = (s) => Date.parse(s);
const iso = (ms) => new Date(ms).toISOString().replace("Z", "");
const median = (a) => { if (!a.length) return null; const v = [...a].sort((x, y) => x - y); const m = v.length >> 1; return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2; };

function periods(rc, end) {
  // [{kind, from, to}] from race control messages.
  const out = [];
  let open = null;
  const close = (at) => { if (open) { out.push({ ...open, to: at }); open = null; } };
  for (const m of rc) {
    const msg = (m.message || "").toUpperCase();
    const at = t(m.date);
    const vsc = /VIRTUAL SAFETY CAR|^VSC /.test(msg);
    if (/DEPLOYED/.test(msg) && (vsc || /SAFETY CAR/.test(msg))) { close(at); open = { kind: vsc ? "vsc" : "sc", from: at }; }
    else if (open?.kind === "vsc" && vsc && /ENDING/.test(msg)) close(at);
    else if (open?.kind === "sc" && /SAFETY CAR IN THIS LAP/.test(msg)) close(at + 30000); // still bunched until the restart
    else if (/RED FLAG/.test(msg) || (m.category === "Flag" && m.flag === "RED")) { close(at); out.push({ kind: "red", from: at, to: at + 3600e3 }); }
  }
  close(end);
  return out;
}

const years = process.argv.slice(2).filter((a) => /^\d{4}$/.test(a)).map(Number);
const results = [];
for (const year of years.length ? years : [2023, 2024, 2025, 2026]) {
  const sessions = (await get(`sessions?year=${year}&session_name=Race`)).filter((s) => !s.is_cancelled);
  for (const s of sessions) {
    const rc = await get(`race_control?session_key=${s.session_key}`);
    const all = rc.filter((m) => m.category === "SafetyCar" || m.category === "Flag");
    const ps = periods(all, t(s.date_end));
    const pits = await get(`pit?session_key=${s.session_key}`);
    for (const p of pits) {
      const lane = p.lane_duration ?? p.pit_duration;
      if (!lane || lane > 45 || p.lap_number < 2) continue;
      // OpenF1's pit "date" is not exactly pit entry, so measure well outside the stop:
      // before = more than one lane time plus 8 s earlier, after = lane time plus 20 s later.
      const entry = t(p.date) - lane * 1000 - 8000, exit = t(p.date) + lane * 1000 + 20000;
      const from = entry - 25000, to = exit + 25000;
      const inside = ps.find((x) => x.from <= from && x.to >= to);
      const touching = ps.find((x) => x.from < to && x.to > from);
      let kind = inside ? inside.kind : touching ? null : "green";
      if (!kind || kind === "red") continue;
      // Only sample green stops thinly (enough per circuit).
      if (kind === "green" && results.filter((r) => r.circuit === s.circuit_key && r.kind === "green").length >= 25) continue;
      const iv = await get(`intervals?session_key=${s.session_key}&date>=${iso(from)}&date<=${iso(to)}`);
      const byDriver = new Map();
      for (const r of iv) if (typeof r.gap_to_leader === "number") (byDriver.get(r.driver_number) ?? byDriver.set(r.driver_number, []).get(r.driver_number)).push([t(r.date), r.gap_to_leader]);
      const at = (rows, when, before) => {
        const c = rows.filter(([d]) => (before ? d <= when : d >= when));
        return c.length ? (before ? c.at(-1) : c[0]) : null;
      };
      const pitting = new Set(pits.filter((q) => t(q.date) > from - 30000 && t(q.date) < to + 30000).map((q) => q.driver_number));
      const mine = byDriver.get(p.driver_number);
      if (!mine) continue;
      const b = at(mine, entry, true), a = at(mine, exit, false);
      if (!b || !a || entry - b[0] > 20000 || a[0] - exit > 20000) continue;
      const deltas = [];
      for (const [n, rows] of byDriver) {
        if (n === p.driver_number || pitting.has(n)) continue;
        const ob = at(rows, b[0], true), oa = at(rows, a[0], false);
        if (ob && oa && Math.abs(ob[0] - b[0]) < 15000 && Math.abs(oa[0] - a[0]) < 15000) deltas.push(oa[1] - ob[1]);
      }
      if (deltas.length < 5) continue;
      const loss = a[1] - b[1] - median(deltas);
      results.push({ year, circuit: s.circuit_key, name: s.circuit_short_name, kind, loss: Math.round(loss * 10) / 10, lane, driver: p.driver_number, lap: p.lap_number });
    }
    process.stderr.write(`${year} ${s.circuit_short_name}: ${results.filter((r) => r.year === year && r.circuit === s.circuit_key).map((r) => r.kind[0]).join("")}\n`);
  }
}

// Per circuit: the median normal and VSC loss, and the gain.
const out = {};
const r1 = (x) => Math.round(x * 10) / 10;
const keys = [...new Set(results.map((r) => r.circuit))].sort((a, b) => a - b);
const ratios = { vsc: [], sc: [] };
for (const key of keys) {
  const here = results.filter((r) => r.circuit === key);
  const green = median(here.filter((r) => r.kind === "green").map((r) => r.loss));
  const vsc = here.filter((r) => r.kind === "vsc").map((r) => r.loss);
  if (green === null) continue;
  for (const kind of ["vsc", "sc"]) for (const r of here.filter((r) => r.kind === kind)) ratios[kind].push(r.loss / green);
  if (!vsc.length) continue;
  // A gain outside 1–15 s is measuring noise (too few or odd stops), not the circuit.
  const gain = green - median(vsc);
  if (gain < 1 || gain > 15) continue;
  out[key] = { name: here[0].name, gain: r1(green - median(vsc)), stops: vsc.length, normal: r1(green), vsc: r1(median(vsc)) };
}
const LICENCE = "CC BY-NC-SA 4.0 (https://creativecommons.org/licenses/by-nc-sa/4.0/), not the MIT licence of the code; see LICENSE.md in this folder";
const CHANGES = "Calculated from the lap gaps and pit stops of OpenF1 by tools/pit-loss-openf1.mjs";
const share = (k) => (ratios[k].length ? Math.round(median(ratios[k]) * 100) : null);
const file = new URL("../src/lib/openf1/vsc-pit-loss.json", import.meta.url);
fs.mkdirSync(new URL("./", file), { recursive: true });
fs.writeFileSync(file, JSON.stringify({ source: "OpenF1 (openf1.org)", licence: LICENCE, changes: CHANGES, years: [...new Set(results.map((r) => r.year))].sort((a, b) => a - b), shares: { vsc: share("vsc"), sc: share("sc"), vscStops: ratios.vsc.length, scStops: ratios.sc.length }, circuits: out }, null, 2) + "\n");
console.log(`VSC: ${ratios.vsc.length} stops, median ${share("vsc")} % of the normal loss; SC: ${ratios.sc.length} stops, median ${share("sc")} %`);
for (const [key, c] of Object.entries(out)) console.log(`${String(key).padStart(4)} ${c.name.padEnd(20)} normal ${c.normal} s, VSC ${c.vsc} s, gain ${c.gain} s (${c.stops} stops)`);
