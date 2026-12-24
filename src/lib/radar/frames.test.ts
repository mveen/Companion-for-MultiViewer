import { describe, expect, it } from "vitest";
import { ageMinutes, formatOffset, holdMs, imageUrl, latestObserved, offsetMinutes, parseManifest } from "./frames";

const manifest = {
  host: "https://evil.example",
  radar: {
    past: [{ time: 1200, path: "/v2/radar/1200" }, { time: 600, path: "/v2/radar/600" }],
    nowcast: [{ time: 1800, path: "/v2/radar/nowcast_1800" }],
  },
};

describe("radar frames", () => {
  it("reads past and forecast frames in order", () => {
    const frames = parseManifest(manifest);
    expect(frames.map((f) => [f.time, f.forecast])).toEqual([[600, false], [1200, false], [1800, true]]);
    expect(latestObserved(frames)).toBe(1);
    expect(frames.map((f) => offsetMinutes(f, frames))).toEqual([-10, 0, 10]);
  });

  it("survives rubbish", () => {
    for (const raw of [null, 5, {}, { radar: {} }, { radar: { past: "x" } }, { radar: { past: [null, { time: "1" }] } }]) {
      expect(parseManifest(raw)).toEqual([]);
    }
  });

  it("refuses paths that could leave the radar server", () => {
    for (const path of ["https://evil.example/x", "//evil.example/x", "/v2/../x?y", "@evil.example"]) {
      expect(parseManifest({ radar: { past: [{ time: 1, path }] } })).toEqual([]);
    }
  });

  it("drops forecast frames that are older than the newest observation", () => {
    const frames = parseManifest({ radar: { past: manifest.radar.past, nowcast: [{ time: 900, path: "/v2/radar/x" }] } });
    expect(frames.every((f) => !f.forecast)).toBe(true);
  });

  it("shows from 10 minutes back to 1 hour ahead", () => {
    const frame = (minutes: number) => ({ time: 100_000 + minutes * 60, path: `/v2/radar/m${minutes + 500}` });
    const frames = parseManifest({
      radar: { past: [-110, -20, -10, 0].map(frame), nowcast: [10, 60, 70].map(frame) },
    });
    expect(frames.map((f) => offsetMinutes(f, frames))).toEqual([-10, 0, 10, 60]);
  });

  it("builds an image address on the fixed host", () => {
    const frame = parseManifest(manifest)[0];
    expect(imageUrl(frame, 9, -37.8497, 144.968)).toBe("https://api.librewxr.net/v2/radar/600/512/9/-37.8497/144.9680/0/0_0.png");
  });

  it("knows the age and lingers on now", () => {
    expect(ageMinutes(600, 1_200_000)).toBe(10);
    expect(ageMinutes(2000, 1_000_000)).toBe(0);
    const frames = parseManifest(manifest);
    expect(holdMs(0, frames)).toBe(1000);
    expect(holdMs(1, frames)).toBeGreaterThan(holdMs(0, frames));
    expect(holdMs(2, frames)).toBeGreaterThan(holdMs(0, frames));
  });
});

describe("formatOffset", () => {
  it("labels the ends of the timeline", () => {
    expect(formatOffset(-10, "nu")).toBe("\u221210 min");
    expect(formatOffset(0, "nu")).toBe("nu");
    expect(formatOffset(25, "nu")).toBe("+25 min");
    expect(formatOffset(60, "nu")).toBe("+1:00");
    expect(formatOffset(75, "nu")).toBe("+1:15");
  });
});
