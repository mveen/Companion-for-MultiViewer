import { describe, expect, it } from "vitest";
import { levelFor, LEVELS, recolour } from "./palette";

describe("radar colours", () => {
  it("has rising levels", () => {
    const from = LEVELS.map((l) => l.from);
    expect([...from].sort((a, b) => a - b)).toEqual(from);
    expect(levelFor(9)).toBeNull();
    expect(levelFor(10)).toBe(LEVELS[0]);
    expect(levelFor(90)).toBe(LEVELS[LEVELS.length - 1]);
  });

  it("recolours raw values, ignores the snow bit and counts rain", () => {
    const px = new Uint8ClampedArray([
      63, 63, 63, 255, // 31 dBZ
      191, 191, 191, 255, // 31 dBZ with snow bit
      33, 33, 33, 255, // 1 dBZ: too faint
      0, 0, 0, 0, // nothing
    ]);
    expect(recolour(px)).toBe(2);
    expect([...px.slice(0, 4)]).toEqual([...LEVELS[2].rgba]);
    expect([...px.slice(4, 8)]).toEqual([...LEVELS[2].rgba]);
    expect(px[11]).toBe(0);
    expect(px[15]).toBe(0);
  });
});
