import { describe, expect, it } from "vitest";
import {
  CRASH_SECONDS_MAX,
  CRASH_SECONDS_MIN,
  DEFAULT_SETTINGS,
  DISPLAY_SECONDS_MAX,
  DISPLAY_SECONDS_MIN,
  normalizeSettings,
  parseSettings,
} from "./settings";

describe("normalizeSettings", () => {
  it("keeps valid values", () => {
    const s = { raceControlDisplaySeconds: 7, raceControlShowLap: true, crashDisplaySeconds: 45, radarCircuit: 10, radarRangeKm: 150 as const };
    expect(normalizeSettings(s)).toEqual(s);
  });

  it("shows messages for 4 seconds by default", () => {
    expect(DEFAULT_SETTINGS.raceControlDisplaySeconds).toBe(4);
  });

  it("falls back to defaults for missing or wrong types", () => {
    expect(normalizeSettings(undefined)).toEqual(DEFAULT_SETTINGS);
    expect(normalizeSettings(null)).toEqual(DEFAULT_SETTINGS);
    expect(normalizeSettings("x")).toEqual(DEFAULT_SETTINGS);
    expect(normalizeSettings({})).toEqual(DEFAULT_SETTINGS);
    expect(
      normalizeSettings({ raceControlDisplaySeconds: "7", raceControlShowLap: "yes" }),
    ).toEqual(DEFAULT_SETTINGS);
  });

  it("ignores settings that no longer exist (like the old line setting)", () => {
    expect(normalizeSettings({ raceControlMaxLines: 2 })).toEqual(DEFAULT_SETTINGS);
  });

  it("limits and rounds the display time", () => {
    expect(normalizeSettings({ raceControlDisplaySeconds: 0 }).raceControlDisplaySeconds).toBe(DISPLAY_SECONDS_MIN);
    expect(normalizeSettings({ raceControlDisplaySeconds: 999 }).raceControlDisplaySeconds).toBe(DISPLAY_SECONDS_MAX);
    expect(normalizeSettings({ raceControlDisplaySeconds: 4.4 }).raceControlDisplaySeconds).toBe(4);
    expect(normalizeSettings({ raceControlDisplaySeconds: NaN }).raceControlDisplaySeconds).toBe(4);
  });

  it("limits and rounds the crash alert time, 30 seconds by default", () => {
    expect(DEFAULT_SETTINGS.crashDisplaySeconds).toBe(30);
    expect(normalizeSettings({ crashDisplaySeconds: 1 }).crashDisplaySeconds).toBe(CRASH_SECONDS_MIN);
    expect(normalizeSettings({ crashDisplaySeconds: 9999 }).crashDisplaySeconds).toBe(CRASH_SECONDS_MAX);
    expect(normalizeSettings({ crashDisplaySeconds: 20.4 }).crashDisplaySeconds).toBe(20);
    expect(normalizeSettings({ crashDisplaySeconds: "x" }).crashDisplaySeconds).toBe(30);
  });

  it("rejects unknown radar circuits and ranges", () => {
    for (const bad of [{ radarCircuit: 9999, radarRangeKm: 60 }, { radarCircuit: "10", radarRangeKm: "50" }]) {
      expect(normalizeSettings(bad)).toEqual(DEFAULT_SETTINGS);
    }
  });

  it("ignores the old sector count setting (the circuit decides now)", () => {
    expect(normalizeSettings({ sectorCount: 24 })).toEqual(DEFAULT_SETTINGS);
  });
});

describe("parseSettings", () => {
  it("reads saved text", () => {
    const text = JSON.stringify({ raceControlDisplaySeconds: 6, raceControlShowLap: true, radarCircuit: "auto", radarRangeKm: 25 });
    // Settings saved before the crash time existed get the 30 second default.
    expect(parseSettings(text)).toEqual({ raceControlDisplaySeconds: 6, raceControlShowLap: true, crashDisplaySeconds: 30, radarCircuit: "auto", radarRangeKm: 25 });
  });

  it("never throws on empty or broken text", () => {
    for (const bad of [null, undefined, "", "{kapot", "42"]) {
      expect(parseSettings(bad)).toEqual(DEFAULT_SETTINGS);
    }
  });

  it("returns a fresh object, not the shared default", () => {
    expect(parseSettings(null)).not.toBe(DEFAULT_SETTINGS);
  });
});
