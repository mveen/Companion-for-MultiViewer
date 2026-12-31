import { describe, expect, it } from "vitest";
import type { DriverView } from "./driverLine";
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
    const s = { raceControlDisplaySeconds: 7, raceControlShowLap: true, crashDisplaySeconds: 45, radarCircuit: 10, radarRangeKm: 150 as const, syncEnabled: false, syncLead: "INTERNATIONAL", jumpSeconds: 30, drivers: ["1", "", "44", ""], driverViews: ["line", "panel", "panel", "line"] as DriverView[], battle: { ...DEFAULT_SETTINGS.battle, nowGap: 0.8 }, qualiRows: 6, qualiLapBars: true, pitLoss: 23.5, pitDriver: "16", scLossShare: 50, vscLossShare: 70, pitLossOwn: { "39": { normal: 24.5, vsc: 15 } }, textSize: 18, textFollowsWindow: { ...DEFAULT_SETTINGS.textFollowsWindow, driver: true, quali: false }, appearance: "light" as const, autoProfile: false, startMultiViewer: false, openLiveSession: false, checkUpdates: false, shortcuts: { ...DEFAULT_SETTINGS.shortcuts, pauseAll: "", back: "Super+Shift+KeyJ" }, skipLeadIn: 45, directorTriggers: { stopped: false, start: true, pit: false, pitExit: true, lastLap: false, quali: false, teammates: true, battle: true, lapping: false, rain: true, quiet: true }, tyresShowRule: false, sectorsView: "circuit" as const, sectorsDrivers: "all" as const, sectorsTurn: { "46": 165 }, lights: { ...DEFAULT_SETTINGS.lights, enabled: true, group: "g-1", base: { kind: "scene" as const, id: "s-1", smart: false } } };
    expect(normalizeSettings(s)).toEqual(s);
  });

  it("keeps how far each circuit is turned, and leaves out north at the top and rubbish", () => {
    const turn = (sectorsTurn: unknown) => normalizeSettings({ sectorsTurn }).sectorsTurn;
    expect(turn({ "46": 12.4, "55": 0, "7": 400, "39": -999, "9": "x", bad: 5 })).toEqual({ "46": 12, "7": 180, "39": -180 });
    expect(turn(null)).toEqual({});
  });

  it("shows a driver as a panel unless a line was chosen", () => {
    expect(normalizeSettings({}).driverViews).toEqual(["panel", "panel", "panel", "panel"]);
    expect(normalizeSettings({ driverViews: ["line", "map", 3] }).driverViews).toEqual(["line", "panel", "panel", "panel"]);
  });

  it("falls back to blocks and my drivers in the sector overview", () => {
    expect(normalizeSettings({ sectorsView: "map", sectorsDrivers: 3 })).toMatchObject({ sectorsView: "blocks", sectorsDrivers: "mine" });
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
    expect(parseSettings(text)).toEqual({ ...DEFAULT_SETTINGS, raceControlDisplaySeconds: 6, raceControlShowLap: true, radarRangeKm: 25 });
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

describe("sync, drivers and battle rules", () => {
  it("syncs with F1 LIVE by default", () => {
    expect([DEFAULT_SETTINGS.syncEnabled, DEFAULT_SETTINGS.syncLead, DEFAULT_SETTINGS.jumpSeconds]).toEqual([true, "F1 LIVE", 15]);
  });

  it("keeps four driver slots and drops rubbish", () => {
    expect(normalizeSettings({ drivers: ["44", 5, "abc", "16", "1"] }).drivers).toEqual(["44", "", "", "16"]);
  });

  it("limits and rounds the battle rules", () => {
    const b = normalizeSettings({ battle: { nowGap: 1.2000000001, comingGap: 99, maxRows: 0, minClosing: "x", dropGap: 0.5 } }).battle;
    expect(b).toEqual({ ...DEFAULT_SETTINGS.battle, nowGap: 1.2, dropGap: 1.2, comingGap: 8, maxRows: 1 });
  });
});

describe("knockout board rows", () => {
  it("are kept within their limits", () => {
    expect(normalizeSettings({ qualiRows: 0 }).qualiRows).toBe(1);
    expect(normalizeSettings({ qualiRows: 99 }).qualiRows).toBe(11);
    expect(normalizeSettings({ qualiRows: 5.6 }).qualiRows).toBe(6);
    expect(normalizeSettings({ qualiRows: "3" }).qualiRows).toBe(4);
  });
});

describe("pit stop settings", () => {
  it("limits the pit loss to half seconds and keeps only racing numbers", () => {
    expect(normalizeSettings({ pitLoss: 3 }).pitLoss).toBe(10);
    expect(normalizeSettings({ pitLoss: 99 }).pitLoss).toBe(40);
    expect(normalizeSettings({ pitLoss: 22.3 }).pitLoss).toBe(22.5);
    expect(normalizeSettings({ pitLoss: "22" }).pitLoss).toBe(21);
    expect(normalizeSettings({ pitDriver: "44" }).pitDriver).toBe("44");
    expect(normalizeSettings({ pitDriver: "x" }).pitDriver).toBe("");
    expect(normalizeSettings({}).pitLossOwn).toEqual({});
    expect(
      normalizeSettings({ pitLossOwn: { "39": { normal: 24.46, vsc: null }, "7": { normal: 99, vsc: 2 }, x: { normal: 20 }, "2": "no" } }).pitLossOwn,
    ).toEqual({ "39": { normal: 24.5, vsc: null } });
    expect(normalizeSettings({}).scLossShare).toBe(55);
    expect(normalizeSettings({}).vscLossShare).toBe(70);
    expect(normalizeSettings({ scLossShare: 10 }).scLossShare).toBe(30);
    expect(normalizeSettings({ vscLossShare: 99 }).vscLossShare).toBe(90);
    expect(normalizeSettings({ scLossShare: 52 }).scLossShare).toBe(50);
    expect(normalizeSettings({ vscLossShare: "60" }).vscLossShare).toBe(70);
  });
});

describe("appearance of the configuration window", () => {
  it("follows macOS by default", () => {
    expect(DEFAULT_SETTINGS.appearance).toBe("auto");
    expect(normalizeSettings({}).appearance).toBe("auto");
  });

  it("keeps dark and light, and drops anything else", () => {
    expect(normalizeSettings({ appearance: "dark" }).appearance).toBe("dark");
    expect(normalizeSettings({ appearance: "light" }).appearance).toBe("light");
    expect(normalizeSettings({ appearance: "blue" }).appearance).toBe("auto");
    expect(normalizeSettings({ appearance: 1 }).appearance).toBe("auto");
  });
});

describe("opening window profiles by themselves", () => {
  it("is on by default and keeps a saved choice", () => {
    expect(DEFAULT_SETTINGS.autoProfile).toBe(true);
    expect(normalizeSettings({}).autoProfile).toBe(true);
    expect(normalizeSettings({ autoProfile: false }).autoProfile).toBe(false);
    expect(normalizeSettings({ autoProfile: "no" }).autoProfile).toBe(true);
  });
});

describe("looking for updates at startup", () => {
  it("is on by default and keeps a saved choice", () => {
    expect(DEFAULT_SETTINGS.checkUpdates).toBe(true);
    expect(normalizeSettings({}).checkUpdates).toBe(true);
    expect(normalizeSettings({ checkUpdates: false }).checkUpdates).toBe(false);
    expect(normalizeSettings({ checkUpdates: "no" }).checkUpdates).toBe(true);
  });
});
