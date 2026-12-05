import { describe, expect, it } from "vitest";
import { circuitByKey, CIRCUITS } from "./circuits";
import { barHeight, intensity, outlookUrl, parseOutlook, SLOTS, viewAt } from "./outlook";

// 13:30 UTC on 5 Dec 2026; times are the ends of the periods, as Open-Meteo gives them.
const START = 1796477400;
const times = (first: number, step: number, count: number) => Array.from({ length: count }, (_, i) => first + i * step);
const quarters = times(START, 900, 13);
const hours = times(1796475600, 3600, 6); // 13:00 … 18:00
const dry = quarters.map(() => 0);

function answer(own: Array<number | null>, general: Array<number | null> = dry) {
  return {
    minutely_15: { time: quarters, precipitation_best_match: general, precipitation_icon_seamless: own },
    hourly: { time: hours, precipitation_probability_best_match: [5, 10, 40, 80, 20, 90] },
  };
}
const NOW = (START + 60) * 1000;
const view = (own: Array<number | null>, now = NOW) => viewAt(parseOutlook(answer(own), "icon_seamless")!, now)!;

describe("rain outlook", () => {
  it("asks for the circuit's model next to the general forecast", () => {
    const url = outlookUrl(circuitByKey(7)!);
    expect(url).toContain("https://api.open-meteo.com/v1/forecast?latitude=50.4372&longitude=5.9714");
    expect(url).toContain("models=best_match,icon_seamless");
    expect(outlookUrl(circuitByKey(14)!)).toMatch(/models=best_match$/);
    for (const circuit of CIRCUITS) expect(outlookUrl(circuit)).toContain("timeformat=unixtime");
  });

  it("shows the next three hours, skipping what is over", () => {
    const v = view(dry);
    expect(v.slots).toHaveLength(SLOTS);
    expect(v.from).toBe(START);
    expect(v.until).toBe(START + 3 * 3600);
    expect(v.rainFrom).toBeNull();
    expect(v.raining).toBe(false);
  });

  it("says when rain starts, and whether that is now", () => {
    const later = dry.map((mm, i) => (i === 5 ? 0.4 : mm));
    expect(view(later)).toMatchObject({ rainFrom: quarters[4], raining: false });
    const now = dry.map((mm, i) => (i === 1 ? 0.4 : mm));
    expect(view(now)).toMatchObject({ rainFrom: START, raining: true });
  });

  it("groups quarters by clock hour with that hour's chance", () => {
    const v = view(dry);
    // 13:30-14:00 belongs to the hour ending at 14:00, and so on.
    expect(v.hours).toEqual([
      { slots: 2, chance: 10 }, { slots: 4, chance: 40 }, { slots: 4, chance: 80 }, { slots: 2, chance: 20 },
    ]);
    expect(v.chance).toBe(80);
  });

  it("does not call it dry when values are missing", () => {
    const holes = quarters.map((_, i) => (i === 4 ? null : 0));
    expect(view(holes).incomplete).toBe(true);
  });

  it("shrinks as data ages and gives up when too little is left", () => {
    expect(view(dry, (START + 3600) * 1000).slots).toHaveLength(8);
    expect(viewAt(parseOutlook(answer(dry), "icon_seamless")!, (START + 3 * 3600) * 1000)).toBeNull();
  });

  it("uses the general forecast when the circuit's model is empty, and says so", () => {
    const outlook = parseOutlook(answer(quarters.map(() => null), dry.map(() => 1)), "icon_seamless")!;
    expect(outlook.fallback).toBe(true);
    expect(outlook.rain[0].value).toBe(1);
  });

  it("reads an answer without a named model", () => {
    const outlook = parseOutlook(
      { minutely_15: { time: quarters, precipitation: dry }, hourly: { time: hours, precipitation_probability: [1, 2, 3, 4, 5, 6] } },
      null,
    )!;
    expect(outlook.fallback).toBe(false);
    expect(outlook.chance).toHaveLength(6);
  });

  it("rejects answers it cannot use", () => {
    expect(parseOutlook(null, null)).toBeNull();
    expect(parseOutlook({ error: true, reason: "limit" }, "icon_seamless")).toBeNull();
    expect(parseOutlook({ minutely_15: { time: quarters, precipitation: quarters.map(() => "1") } }, null)).toBeNull();
  });

  it("sizes and colours bars by intensity", () => {
    expect([0, 0.04, 0.1, 1, 3].map(intensity)).toEqual(["dry", "dry", "light", "moderate", "heavy"]);
    expect(barHeight(0)).toBe(0);
    expect(barHeight(0.05)).toBe(0.2);
    expect(barHeight(1)).toBe(0.5);
    expect(barHeight(20)).toBe(1);
  });
});
