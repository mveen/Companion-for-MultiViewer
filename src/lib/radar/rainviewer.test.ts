import { describe, expect, it } from "vitest";
import { imageUrl, imageZoom, parseManifest } from "./frames";
import { LEVELS } from "./palette";
import { dbzFromColour, mergeFrames, parseRainViewer, recolourRainViewer } from "./rainviewer";

const list = (...times: number[]) => ({ radar: { past: times.map((time) => ({ time, path: `/v2/radar/r${time}` })) } });
const estimate = parseManifest({
  radar: {
    past: [{ time: 6000, path: "/v2/radar/6000" }],
    nowcast: [{ time: 6600, path: "/v2/radar/a" }, { time: 7200, path: "/v2/radar/b" }],
  },
});

describe("RainViewer", () => {
  it("takes the last 20 minutes and marks them as radar", () => {
    const frames = parseRainViewer(list(3600, 4200, 4800, 5400, 6000));
    expect(frames.map((f) => f.time)).toEqual([4800, 5400, 6000]);
    expect(frames.every((f) => f.real && !f.forecast)).toBe(true);
    expect(parseRainViewer(null)).toEqual([]);
    expect(parseRainViewer({ radar: { past: [{ time: 1, path: "https://elsewhere/x" }] } })).toEqual([]);
  });

  it("joins its past to the estimate's forecast without going back in time", () => {
    expect(mergeFrames(estimate, parseRainViewer(list(5400, 6000))).map((f) => f.time)).toEqual([5400, 6000, 6600, 7200]);
    expect(mergeFrames(estimate, parseRainViewer(list(6000, 6600))).map((f) => f.time)).toEqual([6000, 6600, 7200]);
  });

  it("is left out when it lags behind or has nothing", () => {
    expect(mergeFrames(estimate, parseRainViewer(list(4800)))).toBe(estimate);
    expect(mergeFrames(estimate, [])).toBe(estimate);
    expect(mergeFrames(estimate, parseRainViewer(list(5400))).at(0)?.real).toBe(true);
  });

  it("asks its own server, never finer than zoom 7", () => {
    const [frame] = parseRainViewer(list(6000));
    expect(imageZoom(frame, 9)).toBe(7);
    expect(imageZoom(frame, 5)).toBe(5);
    expect(imageUrl(frame, 8, -23.7036, -46.6997)).toBe(
      "https://tilecache.rainviewer.com/v2/radar/r6000/512/7/-23.7036/-46.6997/2/0_0.png",
    );
  });

  // Samples from RainViewer's published table.
  it("reads its colours back to reflectivity", () => {
    expect(dbzFromColour(0, 0, 0, 0)).toBeNull();
    expect(dbzFromColour(0x92, 0x88, 0x71, 0x64)).toBeNull(); // 5 dBZ
    expect(dbzFromColour(0xc2, 0xb4, 0x82, 0x8c)).toBeNull(); // 9 dBZ
    expect(dbzFromColour(0xce, 0xc0, 0x87, 0x96)).toBe(10);
    expect(dbzFromColour(0xde, 0xd0, 0x97, 0xbe)).toBe(10); // 14 dBZ
    expect(dbzFromColour(0x88, 0xdd, 0xee, 0xff)).toBe(15);
    expect(dbzFromColour(0x00, 0xa3, 0xe0, 0xff)).toBe(20);
    expect(dbzFromColour(0xff, 0xee, 0x00, 0xff)).toBe(35);
    expect(dbzFromColour(0xc1, 0x00, 0x00, 0xff)).toBe(50);
    expect(dbzFromColour(0xff, 0xaa, 0xff, 0xff)).toBe(55);
    expect(dbzFromColour(0xff, 0xff, 0xff, 0xff)).toBe(65);
    expect(dbzFromColour(0x00, 0xff, 0x00, 0xff)).toBe(75);
  });

  it("draws them in our own colours", () => {
    const pixels = new Uint8ClampedArray([0x00, 0xa3, 0xe0, 0xff, 0x82, 0x7b, 0x69, 0x49]);
    expect(recolourRainViewer(pixels)).toBe(1);
    expect([...pixels.slice(0, 4)]).toEqual(LEVELS[1].rgba);
    expect(pixels[7]).toBe(0);
  });
});
