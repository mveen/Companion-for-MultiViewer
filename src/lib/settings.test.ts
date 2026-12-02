import { describe, expect, it } from "vitest";
import {
  DEFAULT_SETTINGS,
  DISPLAY_SECONDS_MAX,
  DISPLAY_SECONDS_MIN,
  SECTOR_COUNT_MAX,
  SECTOR_COUNT_MIN,
  normalizeSettings,
  parseSettings,
} from "./settings";

describe("normalizeSettings", () => {
  it("keeps valid values", () => {
    const s = { raceControlDisplaySeconds: 7, raceControlShowLap: true, sectorCount: 24 };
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
      normalizeSettings({ raceControlDisplaySeconds: "7", raceControlShowLap: "yes", sectorCount: "19" }),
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
    const text = JSON.stringify({ raceControlDisplaySeconds: 6, raceControlShowLap: true, sectorCount: 21 });
    expect(parseSettings(text)).toEqual({ raceControlDisplaySeconds: 6, raceControlShowLap: true, sectorCount: 21 });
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
