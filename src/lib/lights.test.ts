// @ts-expect-error type error without @types/node package
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { baseValue, DEFAULT_LIGHTS, errorKey, isMoment, lightsLine, lightsShort, normalizeLights, readBaseValue, readColour, situationKey, SITUATIONS, type LightsStatus } from "./lights";
import { normalizeSettings } from "./settings";

const rust = (file: string): string => readFileSync(new URL(`../../src-tauri/src/${file}`, import.meta.url), "utf8");
const names = (source: string, name: string) =>
  [...new RegExp(`pub enum ${name} \\{([^}]+)\\}`).exec(source)![1].matchAll(/^\s+([A-Z]\w+),/gm)].map((m) => m[1][0].toLowerCase() + m[1].slice(1));

const scene = { kind: "scene", id: "s-1", smart: false } as const;
const chosen = normalizeLights({ enabled: true, group: "g-1", base: scene });

describe("light settings", () => {
  it("have the same names as the core", () => {
    expect(names(rust("lights.rs"), "Situation").sort()).toEqual([...SITUATIONS].sort());
    for (const error of names(rust("hue.rs"), "HueError")) expect(errorKey(error)).toBe(`lights.error.${error}`);
    expect(errorKey("something new")).toBe("lights.error.other");
  });

  it("start switched off, and are part of all settings", () => {
    expect(normalizeLights(undefined)).toEqual(DEFAULT_LIGHTS);
    expect(normalizeSettings({}).lights).toEqual(DEFAULT_LIGHTS);
    expect(normalizeSettings({ lights: chosen }).lights).toEqual(chosen);
  });

  it("cannot be on without a room and a way back", () => {
    expect(chosen.enabled).toBe(true);
    expect(normalizeLights({ enabled: true, group: "g-1" }).enabled).toBe(false);
    expect(normalizeLights({ enabled: true, base: scene })).toMatchObject({ enabled: false, base: null });
    expect(normalizeLights({ enabled: true, group: "../x", base: scene }).group).toBe("");
  });

  it("repair every bad field by itself", () => {
    const rules = { red: { on: false, colour: "FF00AA", brightness: 500, hold: false, seconds: 0.2 }, crash: { hold: true, colour: "red", seconds: "x" } };
    const out = normalizeLights({ rules }).rules;
    expect(out.red).toEqual({ on: false, colour: "#ff00aa", brightness: 100, hold: false, seconds: 1 });
    // A moment cannot last.
    expect(out.crash).toEqual(DEFAULT_LIGHTS.rules.crash);
    expect(SITUATIONS.filter((s) => isMoment(s) && out[s].hold)).toEqual([]);
  });

  it("read colours", () => {
    expect(readColour(" #A1b2C3 ")).toBe("#a1b2c3");
    for (const wrong of ["", "#fff", "red", 5, null]) expect(readColour(wrong)).toBeNull();
  });

  it("keep every way back the same through the list", () => {
    for (const base of [scene, { ...scene, smart: true }, { kind: "off" } as const]) expect(readBaseValue(baseValue(base))).toEqual(base);
    expect(readBaseValue("colour")).toMatchObject({ kind: "colour" });
    expect([baseValue(null), readBaseValue("")]).toEqual(["", null]);
  });
});

describe("the status line", () => {
  const status: LightsStatus = { bridge: { name: "Hue", model: "BSB002", address: "192.168.1.2" }, error: null, showing: null };

  it("says the most important thing first", () => {
    expect(lightsLine(null, chosen).key).toBe("lights.line.notPaired");
    expect(lightsLine({ ...status, error: "unreachable", showing: "red" }, chosen)).toEqual({ tone: "warn", key: "lights.error.unreachable" });
    expect(lightsLine(status, DEFAULT_LIGHTS).key).toBe("lights.line.incomplete");
    expect(lightsLine({ ...status, showing: "red" }, chosen)).toEqual({ tone: "ok", key: "lights.line.showing", situation: "red" });
    expect(lightsLine(status, chosen).key).toBe("lights.line.ready");
    expect(lightsLine(status, { ...chosen, enabled: false })).toEqual({ tone: "off", key: "lights.line.off" });
  });

  it("says it in a word in the settings window", () => {
    const short = (s: LightsStatus | null, l = chosen) => lightsShort(lightsLine(s, l));
    expect(short(null)).toBe("lights.short.setUp");
    expect(short(status, DEFAULT_LIGHTS)).toBe("lights.short.setUp");
    expect(short({ ...status, error: "unreachable", showing: "red" })).toBe("lights.short.problem");
    expect(short({ ...status, showing: "red" })).toBe(situationKey("red"));
    expect(short(status)).toBe("lights.short.on");
    expect(short(status, { ...chosen, enabled: false })).toBe("lights.short.off");
  });
});
