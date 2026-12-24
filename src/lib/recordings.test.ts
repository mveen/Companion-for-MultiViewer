// @ts-expect-error Node type definitions are not installed
import { existsSync, readdirSync, readFileSync } from "node:fs";
// @ts-expect-error Node type definitions are not installed
import { gunzipSync } from "node:zlib";
import { describe, expect, it } from "vitest";
import { differences, states } from "../../tools/compare-recordings.mjs";
import { FOLDER, recordings } from "../../tools/made-up-recordings.mjs";

describe("the recordings of the tests", () => {
  const made: Record<string, string> = recordings();

  it("are exactly what the script makes, so none is a real recording", () => {
    expect(existsSync(FOLDER)).toBe(true);
    const saved = (readdirSync(FOLDER) as string[]).filter((name) => name.includes(".jsonl"));
    expect(saved.sort()).toEqual(Object.keys(made).sort());
    for (const [name, text] of Object.entries(made)) {
      // Not the zipped bytes: those can differ per version of Node.
      const kept = gunzipSync(readFileSync(new URL(name, FOLDER))).toString("utf8");
      expect(kept === text, `${name} is outdated: run node tools/made-up-recordings.mjs`).toBe(true);
    }
  });

  type Line = {
    GapToLeader?: string; Position: string; BestLapTime: { Value: string }; NumberOfLaps?: number; Sectors: { Value: string }[]; LastLapTime: { Value: string };
  };
  const linesOf = (state: unknown) => Object.values((state as { TimingData: { Lines: Record<string, Line> } }).TimingData.Lines);
  const seconds = (text: string) => text.split(":").reduce((total, part) => total * 60 + Number(part), 0);

  it("hold laps that are the sum of their sectors, and an order that follows the best laps", () => {
    let checked = 0;
    for (const name of ["made-up-quali.jsonl.gz", "made-up-practice.jsonl.gz"]) {
      for (const state of states(made[name])) {
        const lines = linesOf(state).sort((a, b) => Number(a.Position) - Number(b.Position));
        expect(lines.map((l) => l.Position)).toEqual(lines.map((_, i) => String(i + 1)));
        const best = lines.map((l) => l.BestLapTime.Value).filter(Boolean).map(seconds);
        expect(best).toEqual([...best].sort((a, b) => a - b));
        for (const line of lines) {
          // Three sectors on show with a timed lap that is just as long: the lap he just finished.
          if (line.LastLapTime.Value !== line.BestLapTime.Value || line.Sectors.some((s) => !s.Value)) continue;
          const lap = line.Sectors.reduce((total, s) => total + seconds(s.Value), 0);
          if (Math.abs(lap - seconds(line.LastLapTime.Value)) < 5) {
            expect(lap).toBeCloseTo(seconds(line.LastLapTime.Value), 3);
            checked++;
          }
        }
      }
    }
    expect(checked).toBeGreaterThan(20);
  });

  it("can be compared with another recording: the form counts, not the values", () => {
    const of = (gap: unknown) => [{ TimingData: { Lines: { 7: { GapToLeader: gap } } } }];
    expect(differences(of("+1.234"), of("+5.678"))).toEqual({ onlyFirst: [], onlySecond: [] });
    expect(differences(of("+1.234"), of(1.234))).toEqual({
      onlyFirst: ['.TimingData.Lines.#.GapToLeader: text like "+9.999"'],
      onlySecond: [".TimingData.Lines.#.GapToLeader: fraction"],
    });
    expect(differences(of("LAP 1"), [{ TimingData: { Lines: { 7: {} } } }]).onlySecond).toEqual([".TimingData.Lines.#: object with nothing"]);
  });
});
