import { describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS, SECTOR_COUNT_MAX, SECTOR_COUNT_MIN, normalizeSettings, parseSettings } from "./settings";

describe("normalizeSettings", () => {
  it("keeps valid values", () => {
    const s = { raceControlMaxLines: 2, raceControlShowLap: true, sectorCount: 24 } as const;
    expect(normalizeSettings(s)).toEqual(s);
  });

  it("falls back to defaults for missing or wrong types", () => {
    expect(normalizeSettings(undefined)).toEqual(DEFAULT_SETTINGS);
    expect(normalizeSettings(null)).toEqual(DEFAULT_SETTINGS);
    expect(normalizeSettings("x")).toEqual(DEFAULT_SETTINGS);
    expect(normalizeSettings({})).toEqual(DEFAULT_SETTINGS);
    expect(
      normalizeSettings({ raceControlMaxLines: "2", raceControlShowLap: "yes", sectorCount: "19" }),
    ).toEqual(DEFAULT_SETTINGS);
  });

  it("only accepts 1 or 2 lines", () => {
    expect(normalizeSettings({ raceControlMaxLines: 3 }).raceControlMaxLines).toBe(1);
    expect(normalizeSettings({ raceControlMaxLines: 0 }).raceControlMaxLines).toBe(1);
    expect(normalizeSettings({ raceControlMaxLines: 2 }).raceControlMaxLines).toBe(2);
  });

  it("limits and rounds the sector count", () => {
    expect(normalizeSettings({ sectorCount: 0 }).sectorCount).toBe(SECTOR_COUNT_MIN);
    expect(normalizeSettings({ sectorCount: -5 }).sectorCount).toBe(SECTOR_COUNT_MIN);
    expect(normalizeSettings({ sectorCount: 999 }).sectorCount).toBe(SECTOR_COUNT_MAX);
    expect(normalizeSettings({ sectorCount: 20.6 }).sectorCount).toBe(21);
    expect(normalizeSettings({ sectorCount: NaN }).sectorCount).toBe(DEFAULT_SETTINGS.sectorCount);
    expect(normalizeSettings({ sectorCount: Infinity }).sectorCount).toBe(DEFAULT_SETTINGS.sectorCount);
  });
});

describe("parseSettings", () => {
  it("reads saved text", () => {
    const text = JSON.stringify({ raceControlMaxLines: 2, raceControlShowLap: true, sectorCount: 21 });
    expect(parseSettings(text)).toEqual({ raceControlMaxLines: 2, raceControlShowLap: true, sectorCount: 21 });
  });

  it("never throws on empty or broken text", () => {
    expect(parseSettings(null)).toEqual(DEFAULT_SETTINGS);
    expect(parseSettings(undefined)).toEqual(DEFAULT_SETTINGS);
    expect(parseSettings("")).toEqual(DEFAULT_SETTINGS);
    expect(parseSettings("{kapot")).toEqual(DEFAULT_SETTINGS);
    expect(parseSettings("42")).toEqual(DEFAULT_SETTINGS);
  });

  it("returns a fresh object, not the shared default", () => {
    expect(parseSettings(null)).not.toBe(DEFAULT_SETTINGS);
  });
});
