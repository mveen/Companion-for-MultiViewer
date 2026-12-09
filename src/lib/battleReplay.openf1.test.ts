// Checks the battle radar against every race of a season, with open data from OpenF1
// (https://openf1.org). Skipped unless asked for, because it downloads data:
//
//   OPENF1=2026 npx vitest run battleReplay.openf1
//
// Set the rules to try with BATTLE='{"maxLaps":3}' (missing ones use the defaults).
import { describe, expect, it } from "vitest";
import { raceFromOpenF1, replay, summarise, type ReplayResult } from "./battleReplay";
import { DEFAULT_SETTINGS } from "./settings";

const env = (globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env ?? {};
const year = env.OPENF1;
const BASE = "https://api.openf1.org/v1";
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** OpenF1 allows a few requests per second; wait and retry when it says "too many". */
async function get<T>(path: string): Promise<T> {
  for (let attempt = 0; attempt < 8; attempt++) {
    const response = await fetch(BASE + path);
    if (response.status === 429) {
      await sleep(3000);
      continue;
    }
    if (!response.ok) throw new Error(`${response.status} ${path}`);
    await sleep(800);
    return (await response.json()) as T;
  }
  throw new Error(`OpenF1 keeps refusing ${path}`);
}

describe.skipIf(!year)("battle radar on real races", () => {
  it(
    `predicts fights in ${year}`,
    async () => {
      const rules = { ...DEFAULT_SETTINGS.battle, ...JSON.parse(env.BATTLE ?? "{}") };
      const sessions = await get<{ session_key: number; circuit_short_name: string }[]>(
        `/sessions?year=${year}&session_name=Race`,
      );
      const results: ReplayResult[] = [];
      for (const s of sessions) {
        const laps = await get<unknown>(`/laps?session_key=${s.session_key}`);
        if (!Array.isArray(laps) || laps.length === 0) continue; // Not raced, or no data yet.
        const pits = await get<[]>(`/pit?session_key=${s.session_key}`);
        const messages = await get<[]>(`/race_control?session_key=${s.session_key}`);
        const r = replay(raceFromOpenF1(laps, pits, messages), rules);
        results.push(r);
        const hits = r.predictions.filter((p) => p.outcome === "hit").length;
        console.log(`${s.circuit_short_name}: ${r.predictions.length} predictions, ${hits} came true`);
      }
      const sum = summarise(results);
      const pct = (x: number) => `${Math.round(x * 100)}%`;
      console.log(
        [
          `Rules: ${JSON.stringify(rules)}`,
          `${sum.races} races, ${sum.perRace.toFixed(1)} "coming" predictions per race`,
          `Came true: ${pct(sum.right)} (cut short by a pit stop or Safety Car: ${pct(sum.interrupted)})`,
          `Fights announced beforehand: ${pct(sum.announced)}`,
          ...Object.entries(sum.byLaps).map(
            ([n, b]) => `  "in ${n} laps": ${b.hit} right, ${b.miss} wrong, ${b.interrupted} cut short`,
          ),
        ].join("\n"),
      );
      expect(sum.races).toBeGreaterThan(0);
    },
    30 * 60 * 1000,
  );
});
